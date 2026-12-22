//! Single-core resolver: hosts table, TTL cache, UDP transport and TCP fallback.
//!
//! A lookup walks three levels in order. A static host table answers without the
//! network, the TTL cache answers without leaving the core, and only a miss
//! reaches the name server. Concurrent misses for the same key share one query
//! through [`DnsCache`].
//!
//! The UDP path reuses one bound socket per name server with its send and
//! receive windows, encodes one question carrying an EDNS0 `OPT` record into
//! the send window and waits for the reply in the receive window under
//! [`hio_exec::timeout`]. A reply with the truncation flag becomes
//! [`DnsError::Truncated`] in the UDP-only path; the TCP-capable impl retries
//! the same question over a two-byte length-prefixed stream.
//!
//! The state shared by every clone of one resolver lives behind a single
//! [`Rc`], so cloning a resolver costs one reference-count increment.

mod future;
#[cfg(feature = "tcp")]
mod tcp;
mod udp;

use std::{
  cell::{Cell, RefCell},
  future::Future,
  net::{IpAddr, SocketAddr},
  rc::Rc,
};

use fastrand::Rng;
use hio_exec::SystemClock;
use hio_net::NetCore;
use hio_trait::{Clock, UdpDriver};
use ihash::{HashMap, HashMapExt};

use self::future::ResolveFuture;
use crate::{
  AddrList,
  cache::{Answer, DnsCache, Inflight, JoinRole, Leg, NegKind, QueryKey, WaitOutcome},
  codec::{AddrQType, DnsReply, RCODE_NXDOMAIN},
  conf::{DEFAULT_CACHE_ENTRY, DnsCfg, NormName, normalize_name_into},
  error::{DnsError, Result},
};

/// Fixed mixing constant of the transaction identifier seed.
const SEED_FALLBACK: u64 = 0x9E37_79B9_7F4A_7C15;

/// First multiplier of the SplitMix64 finalizer.
const MIX_A: u64 = 0xBF58_476D_1CE4_E5B9;
/// Second multiplier of the SplitMix64 finalizer.
const MIX_B: u64 = 0x94D0_49BB_1331_11EB;

/// Retries one lookup may make after its leader was cancelled.
///
/// A leader cancelled by its own caller — a Happy Eyeballs family task stopped
/// once the other family answered, for example — never queried, so the waiter
/// must retry rather than report a timeout no name server produced. The bound
/// keeps a leader that is cancelled over and over by another task from trapping
/// this caller in a join/abandon spin: past it the caller reports
/// [`DnsError::Timeout`], which is what the cancelled leader used to publish.
const ABANDON_RETRY_MAX: u8 = 2;

/// Spreads a clock reading into a well-distributed random seed.
///
/// A monotonic clock read starts from a small value, so the SplitMix64
/// finalizer — Steele, Lea and Flood, "Fast Splittable Pseudorandom Number
/// Generators", OOPSLA 2014 — mixes every input bit before it seeds the
/// transaction identifier generator.
#[inline]
fn seed_state(val: u64) -> u64 {
  let mut z = val.wrapping_add(SEED_FALLBACK);
  z = (z ^ (z >> 30)).wrapping_mul(MIX_A);
  z = (z ^ (z >> 27)).wrapping_mul(MIX_B);
  z ^ (z >> 31)
}

/// One answer plus its TTL.
struct Lookup {
  /// Address records or cached negative answer.
  answer: Answer,
  /// Smallest TTL of the answer records or RFC 2308 negative TTL, in seconds.
  ttl: u32,
}

/// Outcome of the host-table and cache fast path.
enum FastLookup {
  /// An answer owned by the resolver, moved straight into the future.
  List(AddrList),
  /// An answer shared with the cache that already owns it.
  Shared(Rc<AddrList>),
  /// A cached negative answer that needs no network query.
  Negative(NegKind),
  /// Miss that continues through the network with this key.
  Miss(QueryKey),
}

/// Whether the reply on this leg is unusable and only the stream transport can
/// answer the question.
#[inline]
pub(super) fn needs_stream(err: &DnsError) -> bool {
  matches!(err, DnsError::Truncated | DnsError::MalformedPkt)
}

/// Builds a one-address answer inline.
#[inline]
fn one_addr(addr: IpAddr) -> AddrList {
  smallvec::smallvec![addr]
}

/// Turns a decoded reply into a [`Lookup`] and rejects a truncated one.
///
/// A negative reply stays `Ok` so its SOA-derived TTL can reach the cache:
/// [`RCODE_NXDOMAIN`] maps to [`NegKind::NxDomain`], and an empty `NOERROR`
/// answer maps to [`NegKind::NoRecord`]. Without an SOA the TTL is zero, which
/// RFC 2308 makes uncacheable while the caller still sees the error.
fn reply_to_lookup(reply: DnsReply) -> Result<Lookup> {
  if reply.truncated {
    return Err(DnsError::Truncated);
  }
  if reply.rcode == RCODE_NXDOMAIN || reply.addr_li.is_empty() {
    let kind = if reply.rcode == RCODE_NXDOMAIN {
      NegKind::NxDomain
    } else {
      NegKind::NoRecord
    };
    return Ok(Lookup {
      answer: Answer::Negative(kind),
      ttl: reply.neg_ttl.unwrap_or(0),
    });
  }
  Ok(Lookup {
    answer: Answer::Addr(Rc::new(reply.addr_li)),
    ttl: reply.min_ttl,
  })
}

/// Publishes a leader outcome even when the leader future is cancelled.
///
/// A caller that drops a lookup while it leads the singleflight would otherwise
/// leave the in-flight entry in place, so every later lookup for the same key
/// would wait forever. The guard releases the entry and wakes the waiters on
/// drop unless the leader already completed. It marks the slot abandoned instead
/// of publishing an outcome: the leader was cancelled by its own caller, so no
/// query failed, and a waiter that reported [`DnsError::Timeout`] here would
/// receive an error no name server produced.
struct LeaderGuard<'a, C: Clock + 'static> {
  /// Cache that owns the in-flight table.
  cache: &'a DnsCache<C>,
  /// Key of the query.
  key: QueryKey,
  /// Transport leg of the query.
  leg: Leg,
  /// Slot that waiters share.
  state: Rc<Inflight>,
  /// Whether the outcome still has to be published.
  armed: bool,
}

impl<'a, C: Clock + 'static> LeaderGuard<'a, C> {
  /// Arms a guard for one leader.
  fn new(cache: &'a DnsCache<C>, key: &QueryKey, leg: Leg, state: &Rc<Inflight>) -> Self {
    Self {
      cache,
      key: key.clone(),
      leg,
      state: Rc::clone(state),
      armed: true,
    }
  }

  /// Publishes the real outcome and disarms the guard.
  fn publish(mut self, cache: Option<(Answer, u32)>, out: Result<Rc<AddrList>>) {
    self
      .cache
      .complete(&self.key, self.leg, &self.state, cache, out);
    self.armed = false;
  }
}

impl<C: Clock + 'static> Drop for LeaderGuard<'_, C> {
  fn drop(&mut self) {
    if self.armed {
      self.cache.abandon(&self.key, self.leg, &self.state);
    }
  }
}

/// Idle datagram slots keyed by the name server they were bound for.
type UdpIdlePool<D> = RefCell<HashMap<SocketAddr, Vec<udp::UdpSlot<D>>>>;

/// State shared by every clone of one resolver.
struct ResolverInner<D: UdpDriver, C: Clock + 'static> {
  /// Driver, pools and socket helpers of this core.
  core: NetCore<D>,
  /// Name server list, host table and timeouts.
  cfg: DnsCfg,
  /// TTL cache and in-flight table.
  cache: Rc<DnsCache<C>>,
  /// Random state of the transaction identifier generator.
  rng: RefCell<Rng>,
  /// Monotonic part of the transaction identifier.
  seq: Cell<u16>,
  /// Idle bound datagram sockets of every name server.
  udp_idle: UdpIdlePool<D>,
}

/// DNS resolver bound to one core.
pub struct Resolver<D: UdpDriver, C: Clock + 'static = SystemClock> {
  /// Driver, configuration, cache and transports shared by every clone.
  inner: Rc<ResolverInner<D, C>>,
}

impl<D: UdpDriver, C: Clock + 'static> Clone for Resolver<D, C> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      inner: Rc::clone(&self.inner),
    }
  }
}

impl<D: UdpDriver> Resolver<D, SystemClock> {
  /// Creates a resolver with the default cache on the system clock.
  pub fn new(core: NetCore<D>, cfg: DnsCfg) -> Self {
    Self::with_cache(core, cfg, DnsCache::new(DEFAULT_CACHE_ENTRY))
  }
}

impl<D: UdpDriver, C: Clock + 'static> Resolver<D, C> {
  /// Creates a resolver over an explicit cache.
  pub fn with_cache(core: NetCore<D>, cfg: DnsCfg, cache: Rc<DnsCache<C>>) -> Self {
    // The cache clock is monotonic and works under Miri isolation, unlike the
    // wall clock, so it seeds the transaction identifiers without an unsupported
    // system call.
    let seed = seed_state(cache.now_ns());
    Self {
      inner: Rc::new(ResolverInner {
        core,
        cfg,
        cache,
        rng: RefCell::new(Rng::with_seed(seed)),
        seq: Cell::new(0),
        udp_idle: RefCell::new(HashMap::new()),
      }),
    }
  }

  /// Network core that owns the driver and the buffer pools.
  #[inline]
  pub fn core(&self) -> &NetCore<D> {
    &self.inner.core
  }

  /// Active configuration.
  #[inline]
  pub fn cfg(&self) -> &DnsCfg {
    &self.inner.cfg
  }

  /// Shared answer cache.
  #[inline]
  pub fn cache(&self) -> &Rc<DnsCache<C>> {
    &self.inner.cache
  }

  /// Resolves `host` into records of `qtype`.
  ///
  /// # Errors
  ///
  /// Returns [`DnsError::InvalidName`] for a malformed name,
  /// [`DnsError::NoNameServer`] when the configuration is empty,
  /// [`DnsError::NxDomain`] for a negative answer, [`DnsError::Truncated`] when
  /// the datagram is too large for UDP and [`DnsError::Timeout`] when every
  /// attempt expires.
  ///
  /// # Panics
  ///
  /// Polling the returned future panics when a network attempt is needed and no
  /// core context is entered, because the receive timeout arms a timer on that
  /// context.
  ///
  /// Inlined unconditionally: the host-table hit is a handful of instructions,
  /// and only inlining lets the caller build the answer in place instead of
  /// moving a return slot that holds the miss state.
  #[inline(always)]
  pub fn resolve<'s>(
    &'s self,
    host: &str,
    qtype: AddrQType,
  ) -> impl Future<Output = Result<AddrList>> + use<'s, D, C> {
    if let Some(addr) = self.host_map_one(host, qtype) {
      return ResolveFuture::ready_one(addr);
    }
    self.resolve_slow(host, qtype)
  }

  /// Answers a single-address static table entry without building a future.
  ///
  /// A caller that only needs one address of a name configured in the host
  /// table can take it synchronously, which costs one hash lookup and no
  /// future construction or poll. The name must already be normalized and must
  /// not be an IP literal, exactly like the probe [`Self::resolve`] runs before
  /// it falls back to the cache and the wire; anything else returns `None` and
  /// is settled by awaiting [`Self::resolve`].
  ///
  /// A table entry with several addresses for `qtype` returns `None` so the
  /// caller sees the full answer; single IPv4 + single IPv6 entries still hit
  /// the requested family directly.
  #[inline(always)]
  pub fn resolve_one(&self, host: &str, qtype: AddrQType) -> Option<IpAddr> {
    self.host_map_one(host, qtype)
  }

  /// Answers a lookup the single-address probe could not settle.
  ///
  /// Kept out of line so [`Resolver::resolve`] stays small enough for the
  /// compiler to inline it into the awaiting caller; the table probe and the
  /// `ReadyOne` construction then cost no call and no return-slot copy.
  #[inline(never)]
  fn resolve_slow(&self, host: &str, qtype: AddrQType) -> ResolveFuture<'_> {
    match self.resolve_fast(host, qtype) {
      Ok(FastLookup::List(addr_li)) => ResolveFuture::hit_list(addr_li),
      Ok(FastLookup::Shared(addr_li)) => ResolveFuture::ready_rc(addr_li),
      Ok(FastLookup::Negative(kind)) => ResolveFuture::ready_err(kind.err()),
      Ok(FastLookup::Miss(key)) => ResolveFuture::miss(self.lookup_udp_key(key)),
      Err(err) => ResolveFuture::ready_err(err),
    }
  }

  /// Answers a single-address host-table entry without normalizing the name.
  ///
  /// The table is keyed by a normalized non-literal
  /// [`HostName`](crate::conf::HostName), so an exact probe of an already
  /// normalized name is equivalent to the normalizing path. Multi-address or
  /// missing entries return `None` and leave the answer to that path, which is
  /// also where the cache reclaim hook is registered.
  #[inline(always)]
  fn host_map_one(&self, host: &str, qtype: AddrQType) -> Option<IpAddr> {
    self.inner.cfg.host_map.get(host)?.one(qtype)
  }

  /// Runs the reclaim hook, name normalization, host table and cache lookup.
  ///
  /// The miss key only allocates when a network query is unavoidable, and the
  /// normalized name copies once, straight into the key's shared `Rc`.
  #[inline]
  fn resolve_fast(&self, host: &str, qtype: AddrQType) -> Result<FastLookup> {
    self.inner.cache.enable_reclaim();
    let norm = normalize_name_into(host).ok_or(DnsError::InvalidName)?;
    match self.local_lookup(&norm, qtype) {
      Some(Ok(addr_li)) => return Ok(FastLookup::List(addr_li)),
      Some(Err(err)) => return Err(err),
      None => {}
    }
    if let Some(answer) = self.inner.cache.get_rc_str(norm.name.as_ref(), qtype) {
      return Ok(match answer {
        Answer::Addr(addr_li) => FastLookup::Shared(addr_li),
        Answer::Negative(kind) => FastLookup::Negative(kind),
      });
    }
    Ok(FastLookup::Miss(self.miss_key(&norm, qtype)))
  }

  /// Builds the key of the coalesced query a host-table and cache miss needs.
  #[cold]
  #[inline(never)]
  fn miss_key(&self, norm: &NormName<'_>, qtype: AddrQType) -> QueryKey {
    QueryKey::from_normalized(norm.name.as_ref(), qtype)
  }

  /// Resolves through the host table, then the cache, then one coalesced query.
  async fn lookup_udp_key(&self, key: QueryKey) -> Result<AddrList> {
    self
      .lookup_with(
        key,
        Leg::Udp,
        |key| async move { self.query_udp(&key).await },
      )
      .await
  }

  /// Runs one coalesced lookup and lets `query` fill the cache on a miss.
  ///
  /// A waiter whose leader was cancelled joins the key again instead of
  /// reporting the leader's cancellation as its own failure. The retry is
  /// bounded by [`ABANDON_RETRY_MAX`].
  async fn lookup_with<F, Fut>(&self, key: QueryKey, leg: Leg, query: F) -> Result<AddrList>
  where
    F: Fn(QueryKey) -> Fut,
    Fut: Future<Output = Result<Lookup>>,
  {
    let mut abandon_cnt = 0u8;
    loop {
      // An abandoned leader may have filled the cache between this caller's
      // first probe and this retry, so a cached answer, positive or negative,
      // settles the lookup without another query.
      if let Some(answer) = self.inner.cache.get_rc_str(key.host(), key.qtype()) {
        return match answer {
          Answer::Addr(addr_li) => Ok(addr_li.as_ref().clone()),
          Answer::Negative(kind) => Err(kind.err()),
        };
      }
      match self.inner.cache.join(&key, leg) {
        JoinRole::Wait(state) => match state.wait().await {
          // A published outcome, success or failure, is this caller's answer.
          WaitOutcome::Done(out) => return out,
          // The leader was cancelled before it queried, so this caller never
          // reached the network: re-join and lead the query itself.
          WaitOutcome::Abandoned => {
            abandon_cnt += 1;
            if abandon_cnt > ABANDON_RETRY_MAX {
              return Err(DnsError::Timeout);
            }
          }
        },
        JoinRole::Lead(state) => {
          let guard = LeaderGuard::new(self.inner.cache.as_ref(), &key, leg, &state);
          let res = query(key.clone()).await;
          // One `Rc` serves the cache and the waiters, so completion no longer
          // deep-copies the answer twice before the leader reads its own copy.
          let (cache, out) = match res {
            Ok(lookup) => {
              let ttl = lookup.ttl;
              match lookup.answer {
                Answer::Addr(addr_li) => {
                  let out = Ok(Rc::clone(&addr_li));
                  (Some((Answer::Addr(addr_li), ttl)), out)
                }
                Answer::Negative(kind) => (Some((Answer::Negative(kind), ttl)), Err(kind.err())),
              }
            }
            Err(err) => (None, Err(err)),
          };
          guard.publish(cache, out.clone());
          return out.map(|addr_li| addr_li.as_ref().clone());
        }
      }
    }
  }

  /// Answers from the static host table or from an IP literal.
  ///
  /// A host-table entry of another family falls through to the network, because
  /// the table may only name the IPv4 address of a dual-stack host.
  ///
  /// The literal hint comes from the normalization pass, so a name that cannot
  /// be an address never pays for the failed parse and no byte is scanned twice.
  fn local_lookup(&self, norm: &NormName<'_>, qtype: AddrQType) -> Option<Result<AddrList>> {
    let host = norm.name.as_ref();
    if norm.literal
      && let Ok(addr) = host.parse::<IpAddr>()
    {
      return Some(if qtype.matches(addr) {
        Ok(one_addr(addr))
      } else {
        Err(DnsError::NoRecord)
      });
    }
    let addr_li = &self.inner.cfg.host_map.get(host)?.addr_li;
    // A matching address is copied inline either way, so one entry and many
    // entries share this path; an entry of another family leaves the answer to
    // the network, because the table may only name the IPv4 address of a
    // dual-stack host.
    let out: AddrList = addr_li
      .iter()
      .copied()
      .filter(|addr| qtype.matches(*addr))
      .collect();
    (!out.is_empty()).then_some(Ok(out))
  }

  /// Runs `send` against every configured name server and retry round.
  ///
  /// A truncated reply ends the rotation at once: only the stream transport can
  /// carry the full answer, so another datagram or server cannot fix it.
  async fn retry_nameserver<F, Fut, T>(&self, mut send: F) -> Result<T>
  where
    F: FnMut(SocketAddr) -> Fut,
    Fut: Future<Output = Result<T>>,
  {
    if self.inner.cfg.nameserver_li.is_empty() {
      return Err(DnsError::NoNameServer);
    }
    let round_cnt = self.inner.cfg.attempt_cnt.get();
    let mut last_err = None;
    for _ in 0..round_cnt {
      for nameserver in &self.inner.cfg.nameserver_li {
        match send(*nameserver).await {
          Ok(value) => return Ok(value),
          Err(err) if needs_stream(&err) => return Err(err),
          Err(err) => last_err = Some(err),
        }
      }
    }
    Err(last_err.expect("a non-empty name server list records one failure per round"))
  }

  /// Returns a fresh transaction identifier.
  fn next_id(&self) -> u16 {
    let seq = self.inner.seq.get().wrapping_add(1);
    self.inner.seq.set(seq);
    self.inner.rng.borrow_mut().u16(..) ^ seq
  }
}
