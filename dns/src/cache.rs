//! Bounded TTL answer cache with a compact LRU and in-flight coalescing.
//!
//! A successful answer is copied into a fixed-capacity slot table. Slots are
//! reused from a free list, so a cache at its bound never grows; the least
//! recently used answer leaves first. Every entry carries an absolute expiry
//! reading of the clock the cache was built with, and the 1 Hz
//! [`ReclaimHook`] drains expired entries while the core is otherwise idle.
//!
//! Two callers that ask for the same `(name, type)` at the same time share one
//! network query. The first call becomes the leader, every later call waits on
//! the leader's [`Notify`] and reads the same `Rc` result.

use core::cell::{Cell, RefCell};
use std::rc::Rc;

use hio_exec::{ReclaimSlot, SystemClock, WeakReclaim};
use hio_sync::Notify;
use hio_trait::{Clock, NS_PER_SEC, ReclaimHook};
use ihash::{HashMap, HashMapExt};

use crate::{
  AddrList,
  codec::AddrQType,
  conf::normalize_name_into,
  error::{DnsError, Result},
};

/// Which negative reply a cached failure stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NegKind {
  /// The name does not exist.
  NxDomain,
  /// The name exists but has no record of the requested type.
  NoRecord,
}

impl NegKind {
  /// The error this negative entry reports.
  #[inline]
  pub(crate) const fn err(self) -> DnsError {
    match self {
      Self::NxDomain => DnsError::NxDomain,
      Self::NoRecord => DnsError::NoRecord,
    }
  }
}

/// Outcome a cache slot holds: an address list or a negative answer.
#[derive(Debug, Clone)]
pub(crate) enum Answer {
  /// Address records of a successful answer.
  Addr(Rc<AddrList>),
  /// Cached negative answer.
  Negative(NegKind),
}

/// Slot index that names no entry.
const NIL: usize = usize::MAX;
/// Number of record types a host can cache at once.
const QTYPE_CNT: usize = 2;

/// Position of `qtype` in a per-host slot array.
const fn qtype_idx(qtype: AddrQType) -> usize {
  match qtype {
    AddrQType::A => 0,
    AddrQType::Aaaa => 1,
  }
}

/// Identity of one cached or in-flight lookup.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct QueryKey {
  /// Normalized lower-case host name, shared with the cache index.
  host: Rc<str>,
  /// Record type of the lookup.
  qtype: AddrQType,
}

impl QueryKey {
  /// Normalizes `host` and pairs it with `qtype`.
  ///
  /// # Errors
  ///
  /// Returns [`DnsError::InvalidName`] for an empty name, an empty label or an
  /// oversized name.
  pub fn new(host: &str, qtype: AddrQType) -> Result<Self> {
    let norm = normalize_name_into(host).ok_or(DnsError::InvalidName)?;
    Ok(Self {
      host: Rc::from(norm.name.as_ref()),
      qtype,
    })
  }

  /// Pairs an already normalized host name with `qtype`.
  ///
  /// The resolver normalizes on the stack before it reaches this point, so the
  /// name copies once, straight into the shared `Rc`, and only when a network
  /// query is unavoidable.
  #[inline]
  pub(crate) fn from_normalized(host: &str, qtype: AddrQType) -> Self {
    Self {
      host: Rc::from(host),
      qtype,
    }
  }

  /// Normalized host name.
  #[inline]
  pub fn host(&self) -> &str {
    &self.host
  }

  /// Record type of the lookup.
  #[inline]
  pub const fn qtype(&self) -> AddrQType {
    self.qtype
  }
}

/// One answer held in the slot table.
struct CacheNode {
  /// Key the answer belongs to.
  key: QueryKey,
  /// Answer shared with every reader of the entry.
  answer: Answer,
  /// Absolute clock reading after which the answer is stale.
  expire_ns: u64,
  /// Less recently used neighbour.
  prev: usize,
  /// More recently used neighbour.
  next: usize,
}

/// Mutable state of [`DnsCache`].
struct CacheInner {
  /// Slot table; vacated slots stay `None` until they are reused.
  node_li: Vec<Option<CacheNode>>,
  /// Slots currently free.
  vacant_li: Vec<usize>,
  /// Host name to the slot of each record type, [`NIL`] when absent.
  key_map: HashMap<Rc<str>, [usize; QTYPE_CNT]>,
  /// Most recently used slot.
  head: usize,
  /// Least recently used slot.
  tail: usize,
  /// Number of live entries.
  entry_cnt: usize,
  /// Hard bound on live entries.
  max_entry: usize,
  /// Smallest expiry reading of any live entry, so a sweep before it is a no-op.
  min_expire_ns: u64,
}

impl CacheInner {
  /// Creates an empty slot table.
  fn new(max_entry: usize) -> Self {
    Self {
      node_li: Vec::new(),
      vacant_li: Vec::new(),
      key_map: HashMap::new(),
      head: NIL,
      tail: NIL,
      entry_cnt: 0,
      max_entry,
      min_expire_ns: u64::MAX,
    }
  }

  /// Borrows live slot `idx`.
  fn node(&self, idx: usize) -> Option<&CacheNode> {
    self.node_li.get(idx).and_then(Option::as_ref)
  }

  /// Mutably borrows live slot `idx`.
  fn node_mut(&mut self, idx: usize) -> Option<&mut CacheNode> {
    self.node_li.get_mut(idx).and_then(Option::as_mut)
  }

  /// Unlinks slot `idx` from the LRU chain.
  fn detach(&mut self, idx: usize) {
    let Some((prev, next)) = self.node(idx).map(|node| (node.prev, node.next)) else {
      return;
    };
    if prev == NIL {
      self.head = next;
    } else if let Some(prev_node) = self.node_mut(prev) {
      prev_node.next = next;
    }
    if next == NIL {
      self.tail = prev;
    } else if let Some(next_node) = self.node_mut(next) {
      next_node.prev = prev;
    }
  }

  /// Links slot `idx` at the most recently used end.
  fn push_front(&mut self, idx: usize) {
    let head = self.head;
    let Some(node) = self.node_mut(idx) else {
      return;
    };
    node.prev = NIL;
    node.next = head;
    if head == NIL {
      self.tail = idx;
    } else if let Some(head_node) = self.node_mut(head) {
      head_node.prev = idx;
    }
    self.head = idx;
  }

  /// Removes slot `idx` from the table.
  ///
  /// The host stays in `key_map` while its other record type is still cached,
  /// and leaves once both slots are empty, so a host never leaves an empty
  /// array behind.
  fn remove_slot(&mut self, idx: usize) {
    self.detach(idx);
    let Some(node) = self.node_li.get_mut(idx).and_then(Option::take) else {
      return;
    };
    let host = node.key.host();
    let qidx = qtype_idx(node.key.qtype());
    if let Some(slot) = self.key_map.get_mut(host) {
      slot[qidx] = NIL;
      if slot.iter().all(|&slot_idx| slot_idx == NIL) {
        self.key_map.remove(host);
      }
    }
    self.vacant_li.push(idx);
    self.entry_cnt = self.entry_cnt.saturating_sub(1);
    if self.entry_cnt == 0 {
      // An empty table has no expiry to wait for, so the next sweep returns
      // without walking the vacated slots.
      self.min_expire_ns = u64::MAX;
    }
  }

  /// Looks `(host, qtype)` up and shares the stored answer.
  ///
  /// The entry already owns the answer behind an `Rc`, so a resolver hit can
  /// hand that handle to its caller and copy the list only when the caller
  /// really needs an owned [`AddrList`].
  #[inline]
  fn get_rc_str<C: Clock>(&mut self, host: &str, qtype: AddrQType, clock: &C) -> Option<Answer> {
    let idx = self.key_map.get(host)?[qtype_idx(qtype)];
    if idx == NIL {
      return None;
    }
    // The key lookup comes first, so a miss never reads the clock at all.
    let expire_ns = self.node(idx)?.expire_ns;
    if expire_ns <= clock.now_ns() {
      self.remove_slot(idx);
      return None;
    }
    let answer = self.node(idx)?.answer.clone();
    if self.head != idx {
      self.detach(idx);
      self.push_front(idx);
    }
    Some(answer)
  }

  /// Inserts or refreshes `key` and evicts the least recently used entries.
  fn insert(&mut self, key: QueryKey, answer: Answer, expire_ns: u64) {
    if self.max_entry == 0 {
      return;
    }
    let qidx = qtype_idx(key.qtype());
    let existing = self.key_map.get(key.host()).map_or(NIL, |slot| slot[qidx]);
    if existing != NIL {
      if let Some(node) = self.node_mut(existing) {
        node.answer = answer;
        node.expire_ns = expire_ns;
      }
      if self.head != existing {
        self.detach(existing);
        self.push_front(existing);
      }
      self.min_expire_ns = self.min_expire_ns.min(expire_ns);
      return;
    }
    // A full table has a live tail: `entry_cnt` counts the live slots.
    while self.entry_cnt >= self.max_entry {
      let tail = self.tail;
      self.remove_slot(tail);
    }
    let idx = match self.vacant_li.pop() {
      Some(idx) => idx,
      None => {
        let idx = self.node_li.len();
        self.node_li.push(None);
        idx
      }
    };
    self
      .key_map
      .entry(Rc::clone(&key.host))
      .or_insert([NIL; QTYPE_CNT])[qidx] = idx;
    let node = CacheNode {
      key,
      answer,
      expire_ns,
      prev: NIL,
      next: NIL,
    };
    self.node_li[idx] = Some(node);
    self.entry_cnt += 1;
    self.min_expire_ns = self.min_expire_ns.min(expire_ns);
    self.push_front(idx);
  }

  /// Drops every entry whose expiry reading passed.
  ///
  /// The cached minimum expiry skips the whole scan while no entry can be
  /// stale, which is the common case for a 1 Hz sweep over long TTLs.
  fn evict_expired(&mut self, now_ns: u64) -> usize {
    if now_ns < self.min_expire_ns {
      return 0;
    }
    let mut idx = 0usize;
    let mut cnt = 0usize;
    let mut min_expire_ns = u64::MAX;
    while idx < self.node_li.len() {
      let expire_ns = self.node_li[idx].as_ref().map(|node| node.expire_ns);
      match expire_ns {
        Some(expire_ns) if expire_ns <= now_ns => {
          self.remove_slot(idx);
          cnt += 1;
        }
        Some(expire_ns) => min_expire_ns = min_expire_ns.min(expire_ns),
        None => {}
      }
      idx += 1;
    }
    self.min_expire_ns = min_expire_ns;
    cnt
  }
}

/// Transport leg a coalesced lookup runs over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Leg {
  /// Datagram path.
  Udp,
  /// Stream retry taken after a truncated datagram.
  #[cfg(feature = "tcp")]
  Tcp,
}

/// Identity of one in-flight lookup.
///
/// The answer cache is keyed by [`QueryKey`] alone, but an in-flight query is
/// also bound to its transport: a stream retry must never wait on a datagram
/// leader that is about to report the same truncation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct InflightKey {
  /// Answer key of the lookup.
  key: QueryKey,
  /// Transport leg of the lookup.
  leg: Leg,
}

/// Shared outcome of one in-flight query.
pub(crate) struct Inflight {
  /// Wakes every waiter once the leader stored the outcome or was abandoned.
  notify: Notify,
  /// Outcome of the leader, absent until it finishes. The address list stays
  /// behind an `Rc` and the error is `Copy`, so reading the outcome is cheap.
  out: RefCell<Option<Result<Rc<AddrList>>>>,
  /// Set when the leader vanished without an answer, which is not the same as a
  /// failed query: the waiters must join again instead of reporting an error.
  abandoned: Cell<bool>,
}

/// Why one wait on an [`Inflight`] slot ended.
pub(crate) enum WaitOutcome {
  /// The leader published an outcome, success or failure.
  Done(Result<AddrList>),
  /// The leader was cancelled before it queried, so every waiter has to retry.
  Abandoned,
}

impl Inflight {
  /// Creates an in-flight slot with no outcome yet.
  fn new() -> Self {
    Self {
      notify: Notify::new(),
      out: RefCell::new(None),
      abandoned: Cell::new(false),
    }
  }

  /// Waits for the leader and returns a private copy of its outcome.
  pub(crate) async fn wait(&self) -> WaitOutcome {
    loop {
      // A finished outcome clones cheaply: the list is `Rc`-shared and the
      // error is `Copy`.
      let out = self.out.borrow().clone();
      if let Some(out) = out {
        return WaitOutcome::Done(out.map(|addr_li| addr_li.as_ref().clone()));
      }
      // `abandon` stores no outcome, so the two flags never race: a slot is
      // either completed once or abandoned once.
      if self.abandoned.get() {
        return WaitOutcome::Abandoned;
      }
      self.notify.notified().await;
    }
  }
}

/// Which half of a coalesced lookup the caller owns.
pub(crate) enum JoinRole {
  /// Caller must run the query and complete the slot.
  Lead(Rc<Inflight>),
  /// Caller must wait for the leader.
  Wait(Rc<Inflight>),
}

/// Bounded TTL cache with in-flight coalescing.
pub struct DnsCache<C: Clock + 'static = SystemClock> {
  /// LRU and TTL state.
  inner: RefCell<CacheInner>,
  /// In-flight lookups keyed by answer key and transport leg.
  inflight_map: RefCell<HashMap<InflightKey, Rc<Inflight>>>,
  /// Clock shared with the resolver that inserts entries.
  clock: Rc<C>,
  /// Registration owning the cache's 1 Hz hook.
  reclaim: ReclaimSlot,
}

impl DnsCache<SystemClock> {
  /// Creates a cache of at most `max_entry` answers on the system clock.
  pub fn new(max_entry: usize) -> Rc<Self> {
    Self::with_clock(max_entry, Rc::new(SystemClock::new()))
  }
}

impl<C: Clock + 'static> DnsCache<C> {
  /// Creates a cache that reads `clock` for TTL bookkeeping.
  pub fn with_clock(max_entry: usize, clock: Rc<C>) -> Rc<Self> {
    let cache = Rc::new(Self {
      inner: RefCell::new(CacheInner::new(max_entry)),
      inflight_map: RefCell::new(HashMap::new()),
      clock,
      reclaim: ReclaimSlot::new(),
    });
    cache.enable_reclaim();
    cache
  }

  /// Registers the 1 Hz eviction hook when a core context is entered.
  ///
  /// The call is idempotent, so a resolver can repeat it on every lookup
  /// without paying more than one `Option` read.
  pub fn enable_reclaim(self: &Rc<Self>) {
    if self.reclaim.is_armed() {
      return;
    }
    let hook: Rc<dyn ReclaimHook> = Rc::new(WeakReclaim::new(self));
    let _ = self.reclaim.arm(hook);
  }

  /// Current clock reading used for TTL bookkeeping.
  #[inline]
  pub fn now_ns(&self) -> u64 {
    self.clock.now_ns()
  }

  /// Number of live entries.
  #[inline]
  pub fn len(&self) -> usize {
    self.inner.borrow().entry_cnt
  }

  /// Whether the cache holds no live entry.
  #[inline]
  pub fn is_empty(&self) -> bool {
    self.len() == 0
  }

  /// Stores `addr_li` under `key` for `ttl` seconds from the current reading.
  pub fn insert(&self, key: QueryKey, addr_li: AddrList, ttl: u32) {
    self.insert_answer(key, Answer::Addr(Rc::new(addr_li)), ttl);
  }

  /// Stores any answer, positive or negative, for `ttl` seconds.
  pub(crate) fn insert_answer(&self, key: QueryKey, answer: Answer, ttl: u32) {
    let ttl_ns = u64::from(ttl).saturating_mul(NS_PER_SEC);
    let expire_ns = self.now_ns().saturating_add(ttl_ns);
    self.inner.borrow_mut().insert(key, answer, expire_ns);
  }

  /// Reads a normalized host name and shares the answer with the cache.
  ///
  /// The hot resolver path never copies the list itself: the cache and the
  /// caller hold the same `Rc`, and only a caller that needs an owned
  /// [`AddrList`] clones it.
  pub(crate) fn get_rc_str(&self, host: &str, qtype: AddrQType) -> Option<Answer> {
    self
      .inner
      .borrow_mut()
      .get_rc_str(host, qtype, &*self.clock)
  }

  /// Reads `key`, refreshing its LRU position.
  ///
  /// A hit returns the stored list behind the cache's own `Rc`, so a caller
  /// that only inspects the answer pays no copy.
  pub fn get(&self, key: &QueryKey) -> Option<Rc<AddrList>> {
    match self
      .inner
      .borrow_mut()
      .get_rc_str(key.host(), key.qtype(), &*self.clock)?
    {
      Answer::Addr(addr_li) => Some(addr_li),
      Answer::Negative(_) => None,
    }
  }

  /// Drops every expired entry and reports how many left.
  pub fn evict_expired(&self) -> usize {
    let now_ns = self.now_ns();
    self.inner.borrow_mut().evict_expired(now_ns)
  }

  /// Joins the in-flight query for `(key, leg)`, or becomes its leader.
  pub(crate) fn join(&self, key: &QueryKey, leg: Leg) -> JoinRole {
    let inflight_key = InflightKey {
      key: key.clone(),
      leg,
    };
    let mut inflight_map = self.inflight_map.borrow_mut();
    if let Some(state) = inflight_map.get(&inflight_key) {
      return JoinRole::Wait(Rc::clone(state));
    }
    let state = Rc::new(Inflight::new());
    inflight_map.insert(inflight_key, Rc::clone(&state));
    JoinRole::Lead(state)
  }

  /// Publishes the leader outcome, caches a success and wakes every waiter.
  ///
  /// The address list travels behind one `Rc`: the cache and the in-flight
  /// slot share it, so completion deep-copies the answer neither for the cache
  /// nor a second time for the leader's own read-back.
  pub(crate) fn complete(
    &self,
    key: &QueryKey,
    leg: Leg,
    state: &Rc<Inflight>,
    cache: Option<(Answer, u32)>,
    out: Result<Rc<AddrList>>,
  ) {
    if let Some((answer, ttl)) = cache
      && ttl > 0
    {
      let ttl_ns = u64::from(ttl).saturating_mul(NS_PER_SEC);
      let expire_ns = self.now_ns().saturating_add(ttl_ns);
      self
        .inner
        .borrow_mut()
        .insert(key.clone(), answer, expire_ns);
    }
    self.remove_inflight(key, leg);
    *state.out.borrow_mut() = Some(out);
    state.notify.notify_waiter_li();
  }

  /// Releases the in-flight entry of `(key, leg)` without an outcome.
  ///
  /// The leader was cancelled by its own caller, so no answer failed and none
  /// arrived: the slot is marked abandoned and the entry leaves the table, which
  /// lets the next lookup of the same key lead the query itself. Reporting a
  /// timeout here would hand every waiter an error that no name server produced.
  pub(crate) fn abandon(&self, key: &QueryKey, leg: Leg, state: &Rc<Inflight>) {
    self.remove_inflight(key, leg);
    state.abandoned.set(true);
    state.notify.notify_waiter_li();
  }

  /// Drops the in-flight entry of `(key, leg)` from the table.
  fn remove_inflight(&self, key: &QueryKey, leg: Leg) {
    let removed = self.inflight_map.borrow_mut().remove(&InflightKey {
      key: key.clone(),
      leg,
    });
    // The `Rc` leaves the borrow before it drops, so a destructor may re-enter
    // the cache.
    drop(removed);
  }
}

/// Evicts expired answers on the executor reclaim tick.
///
/// [`WeakReclaim`] keeps the registry from owning the cache, so the `Rc` held
/// by a resolver stays the only strong reference and a tick that finds the cache
/// gone is a no-op.
impl<C: Clock + 'static> ReclaimHook for DnsCache<C> {
  fn on_reclaim(&self, _now_ns: u64) {
    self.evict_expired();
  }
}
