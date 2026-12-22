//! RFC 8305 Happy Eyeballs v2 dual-stack resolution and connection racing.
//!
//! Resolution runs `AAAA` and `A` at the same time. A successful family is used
//! at once; when `A` answers first the other family gets [`AAAA_HEAD_START`] to
//! catch up before its task is cancelled, while a family that failed first keeps
//! the race waiting for the other one under its own query timeout.
//!
//! Connection attempts start at [`CONNECT_DELAY`] intervals over an interleaved
//! IPv6/IPv4 list. An address is dialled as soon as its family answers, and the
//! racer only waits for the slower query when every arrived address already
//! failed, so a lost `A` query no longer delays an immediate `AAAA` answer. One
//! coordinator task owns the single stagger timer and spawns one racer per
//! address; a failure with no sibling attempt in flight starts the next address
//! immediately. The first success aborts the coordinator and every pending racer,
//! so a cancelled attempt drops its socket instead of leaving a background probe
//! behind.

use core::{
  cell::{Cell, RefCell},
  future::Future,
};
use std::{
  net::{IpAddr, SocketAddr},
  rc::Rc,
  time::Duration,
};

use hio_exec::{JoinHandle, spawn_local, timeout};
use hio_sync::Notify;
#[cfg(feature = "tcp")]
use hio_tcp::TcpStream;
#[cfg(feature = "tcp")]
use hio_trait::TcpDriver;
use hio_trait::{Clock, IoError, IoResult, UdpDriver};

#[cfg(feature = "tcp")]
use crate::conf::CONNECT_DELAY;
use crate::{
  AddrList,
  codec::AddrQType,
  conf::AAAA_HEAD_START,
  error::{DnsError, Result},
  resolver::Resolver,
};

/// Builds the attempt list by alternating IPv6 and IPv4 addresses.
pub fn interleave_addr_li(v6_li: &[IpAddr], v4_li: &[IpAddr], port: u16) -> Vec<SocketAddr> {
  let mut out = Vec::with_capacity(v6_li.len() + v4_li.len());
  let mut idx = 0usize;
  loop {
    let mut pushed = false;
    if let Some(addr) = v6_li.get(idx) {
      out.push(SocketAddr::new(*addr, port));
      pushed = true;
    }
    if let Some(addr) = v4_li.get(idx) {
      out.push(SocketAddr::new(*addr, port));
      pushed = true;
    }
    if !pushed {
      return out;
    }
    idx += 1;
  }
}

/// Shared state of one connection race.
struct RaceState<Conn> {
  /// First successful connection.
  out: RefCell<Option<Conn>>,
  /// Last failure, reported when only one address was raced.
  err: RefCell<Option<IoError>>,
  /// Resolution failure of a dual-stack feed that produced no address.
  res_err: RefCell<Option<DnsError>>,
  /// Set once a connection succeeded.
  done: Cell<bool>,
  /// Set once the coordinator spawned every attempt.
  coord_done: Cell<bool>,
  /// Attempts that have not finished yet.
  live_cnt: Cell<usize>,
  /// Attempts the coordinator spawned, which decides the single-address rule.
  raced_cnt: Cell<usize>,
  /// Wakes the waiting [`race_connect`] call.
  notify: Notify,
  /// Wakes the coordinator when its only live attempt already failed.
  wake: Notify,
  /// `true` while the coordinator waits out the stagger delay.
  ///
  /// A failure may only signal `wake` inside that window: a failure while the
  /// coordinator waits for the next address would otherwise leave a stale
  /// permit that collapses the next stagger to zero.
  wake_armed: Cell<bool>,
}

impl<Conn> RaceState<Conn> {
  /// Creates an idle race state.
  fn new() -> Self {
    Self {
      out: RefCell::new(None),
      err: RefCell::new(None),
      res_err: RefCell::new(None),
      done: Cell::new(false),
      coord_done: Cell::new(false),
      live_cnt: Cell::new(0),
      raced_cnt: Cell::new(0),
      notify: Notify::new(),
      wake: Notify::new(),
      wake_armed: Cell::new(false),
    }
  }
}

/// Aborts every task of one race when it ends or is cancelled.
///
/// A connection race owns a coordinator that appends its racers to the shared
/// slot, while a dual-stack resolution only owns the two query tasks. Both
/// shapes reduce to a set of handles that must be aborted exactly once, so one
/// guard covers them and dropping it is the cancellation path.
struct TaskGuard {
  /// Coordinator that spawns the racers, when the race has one.
  coord: Option<JoinHandle<()>>,
  /// Handles appended by the coordinator or by the caller.
  task_li: Rc<RefCell<Vec<JoinHandle<()>>>>,
}

impl TaskGuard {
  /// Creates an empty guard for a race with no coordinator.
  fn new() -> Self {
    Self {
      coord: None,
      task_li: Rc::new(RefCell::new(Vec::new())),
    }
  }

  /// Takes ownership of the coordinator handle and the slot it fills.
  fn with_coord(coord: JoinHandle<()>, task_li: Rc<RefCell<Vec<JoinHandle<()>>>>) -> Self {
    Self {
      coord: Some(coord),
      task_li,
    }
  }

  /// Takes ownership of one spawned task.
  fn push(&mut self, handle: JoinHandle<()>) {
    self.task_li.borrow_mut().push(handle);
  }

  /// Aborts every task once, whether the race won, lost or was cancelled.
  fn stop(&mut self) {
    if let Some(handle) = self.coord.take() {
      handle.abort();
    }
    for handle in self.task_li.borrow_mut().drain(..) {
      handle.abort();
    }
  }
}

impl Drop for TaskGuard {
  fn drop(&mut self) {
    self.stop();
  }
}

/// Spawns one racer for `addr` and records it in `task_li`.
fn spawn_attempt<Conn, F, Fut>(
  addr: SocketAddr,
  dial: Rc<RefCell<F>>,
  state: Rc<RaceState<Conn>>,
  task_li: Rc<RefCell<Vec<JoinHandle<()>>>>,
) where
  Conn: 'static,
  F: FnMut(SocketAddr) -> Fut + 'static,
  Fut: Future<Output = IoResult<Conn>> + 'static,
{
  state.live_cnt.set(state.live_cnt.get().saturating_add(1));
  let handle = spawn_local(async move {
    let fut = {
      let mut dial = dial.borrow_mut();
      dial(addr)
    };
    let res = fut.await;
    let mut failed = false;
    if !state.done.get() {
      match res {
        Ok(conn) => {
          *state.out.borrow_mut() = Some(conn);
          state.done.set(true);
        }
        Err(err) => {
          *state.err.borrow_mut() = Some(err);
          failed = true;
        }
      }
    }
    state.live_cnt.set(state.live_cnt.get().saturating_sub(1));
    state.notify.notify_one();
    // RFC 8305 §5: when the only live attempt failed, the next address starts
    // at once instead of waiting out the stagger delay.
    if failed && state.live_cnt.get() == 0 && !state.done.get() && state.wake_armed.replace(false) {
      state.wake.notify_one();
    }
  });
  task_li.borrow_mut().push(handle);
}

/// Races `dial` over `addr_li`, starting one attempt every `delay`.
///
/// The first successful attempt wins and every pending racer is cancelled, which
/// drops its socket. A name with one address reports that address's error; a
/// longer list reports [`DnsError::AllConnectFailed`] once every attempt failed.
///
/// This is the fixed-list entry of the shared `race_connect_feed` coordinator.
pub async fn race_connect<Conn, F, Fut>(
  addr_li: Vec<SocketAddr>,
  delay: Duration,
  dial: F,
) -> Result<Conn>
where
  Conn: 'static,
  F: FnMut(SocketAddr) -> Fut + 'static,
  Fut: Future<Output = IoResult<Conn>> + 'static,
{
  race_connect_feed(AddrFeed::Fixed { addr_li, idx: 0 }, delay, dial).await
}

/// Races `dial` over the addresses `feed` yields, starting one attempt every
/// `delay`.
///
/// The first successful attempt wins and every pending racer is cancelled, which
/// drops its socket. A feed that produced one address reports that address's
/// error; a longer list reports [`DnsError::AllConnectFailed`] once every attempt
/// failed, and an addressless feed reports its resolution failure.
///
/// # Panics
///
/// Polling the returned future outside a core context panics, because the racers
/// are spawned on the entered executor.
async fn race_connect_feed<Conn, F, Fut>(feed: AddrFeed, delay: Duration, dial: F) -> Result<Conn>
where
  Conn: 'static,
  F: FnMut(SocketAddr) -> Fut + 'static,
  Fut: Future<Output = IoResult<Conn>> + 'static,
{
  let state = Rc::new(RaceState::new());
  let dial = Rc::new(RefCell::new(dial));
  let task_li = Rc::new(RefCell::new(Vec::new()));
  let coord = {
    let state = Rc::clone(&state);
    let dial = Rc::clone(&dial);
    let task_li = Rc::clone(&task_li);
    spawn_local(async move {
      let mut feed = feed;
      while let Some(addr) = feed.next().await {
        if state.done.get() {
          break;
        }
        spawn_attempt(
          addr,
          Rc::clone(&dial),
          Rc::clone(&state),
          Rc::clone(&task_li),
        );
        state.raced_cnt.set(state.raced_cnt.get() + 1);
        // The stagger ends early when the only live attempt failed first. The
        // arm flag keeps a failure outside this window from storing a permit
        // that would collapse a later stagger to zero.
        state.wake_armed.set(true);
        let _ = timeout(delay, state.wake.notified()).await;
        state.wake_armed.set(false);
      }
      if state.raced_cnt.get() == 0 {
        *state.res_err.borrow_mut() = Some(feed.no_addr_err());
      }
      // Both family queries end with the coordinator, so a cancelled or failed
      // dual-stack race leaves no lookup running behind it.
      drop(feed);
      state.coord_done.set(true);
      state.notify.notify_one();
    })
  };
  let mut guard = TaskGuard::with_coord(coord, Rc::clone(&task_li));
  loop {
    if state.done.get() {
      break;
    }
    if state.coord_done.get() && state.live_cnt.get() == 0 {
      break;
    }
    state.notify.notified().await;
  }
  guard.stop();
  if let Some(conn) = state.out.borrow_mut().take() {
    return Ok(conn);
  }
  if let Some(err) = state.res_err.borrow_mut().take() {
    return Err(err);
  }
  if state.raced_cnt.get() == 1
    && let Some(err) = state.err.borrow_mut().take()
  {
    return Err(err.into());
  }
  Err(DnsError::AllConnectFailed)
}

/// Address source of one connection race.
enum AddrFeed {
  /// A ready-made list, taken in order.
  Fixed {
    /// Addresses to dial in list order.
    addr_li: Vec<SocketAddr>,
    /// Next position in `addr_li`.
    idx: usize,
  },
  /// The two family queries of a dual-stack race, taken round-robin.
  #[cfg_attr(
    not(feature = "tcp"),
    expect(dead_code, reason = "only the tcp race constructs a dual feed")
  )]
  Dual {
    /// Queries that keep the not-yet-arrived family alive.
    race: AddrRace,
    /// Port every address is paired with.
    port: u16,
    /// Position in the round-robin sequence; even positions prefer `AAAA`.
    pos: usize,
    /// Next unused address of the `AAAA` list.
    v6_idx: usize,
    /// Next unused address of the `A` list.
    v4_idx: usize,
  },
}

impl AddrFeed {
  /// Yields the next address to dial, or `None` once no address can follow.
  ///
  /// A dual-stack feed prefers `AAAA` on even positions and `A` on odd ones. A
  /// family with no unused address hands the turn to the other one at once, so
  /// an already arrived family never waits for the slower query; only two
  /// families that both ran dry before finishing make the feed wait.
  async fn next(&mut self) -> Option<SocketAddr> {
    match self {
      Self::Fixed { addr_li, idx } => {
        let addr = addr_li.get(*idx).copied();
        *idx += usize::from(addr.is_some());
        addr
      }
      Self::Dual {
        race,
        port,
        pos,
        v6_idx,
        v4_idx,
      } => loop {
        let pick = if pos.is_multiple_of(2) {
          take_family(&race.slot6, v6_idx, *port)
            .or_else(|| take_family(&race.slot4, v4_idx, *port))
        } else {
          take_family(&race.slot4, v4_idx, *port)
            .or_else(|| take_family(&race.slot6, v6_idx, *port))
        };
        if let Some(addr) = pick {
          *pos += 1;
          return Some(addr);
        }
        if race.finished() {
          return None;
        }
        race.notify.notified().await;
      },
    }
  }

  /// Error reported when the feed produced no address at all.
  ///
  /// A fixed list is addressless up front; a dual-stack race takes the family
  /// error once both queries ended.
  fn no_addr_err(&self) -> DnsError {
    match self {
      Self::Fixed { .. } => DnsError::AllConnectFailed,
      Self::Dual { race, .. } => race.fail(),
    }
  }
}

/// Takes the next unused address of `slot`, if its query already answered.
fn take_family(
  slot: &RefCell<Option<Result<AddrList>>>,
  idx: &mut usize,
  port: u16,
) -> Option<SocketAddr> {
  let slot = slot.borrow();
  let Some(Ok(addr_li)) = slot.as_ref() else {
    return None;
  };
  let addr = addr_li.get(*idx).copied()?;
  *idx += 1;
  Some(SocketAddr::new(addr, port))
}

/// Whether `slot` already holds at least one address.
fn has_addr(slot: &RefCell<Option<Result<AddrList>>>) -> bool {
  matches!(slot.borrow().as_ref(), Some(Ok(li)) if !li.is_empty())
}

/// Waits until `slot` holds a result.
async fn wait_slot(notify: &Notify, slot: &RefCell<Option<Result<AddrList>>>) {
  while slot.borrow().is_none() {
    notify.notified().await;
  }
}

/// The two family queries of one dual-stack race.
///
/// A successful family does not cancel the other: the IPv4 list stays the
/// fallback once every IPv6 attempt failed, and the connection racer dials
/// whichever family answered first. Dropping the race aborts both queries.
struct AddrRace {
  /// Aborts both query tasks when the race ends or is cancelled.
  guard: TaskGuard,
  /// Wakes a waiter after either query finished.
  notify: Rc<Notify>,
  /// `AAAA` result once its query ended.
  slot6: Rc<RefCell<Option<Result<AddrList>>>>,
  /// `A` result once its query ended.
  slot4: Rc<RefCell<Option<Result<AddrList>>>>,
}

impl AddrRace {
  /// Spawns both family queries of `host`.
  fn spawn<F6, Fut6, F4, Fut4>(host: &str, query6: F6, query4: F4) -> Self
  where
    F6: Fn(String) -> Fut6 + 'static,
    Fut6: Future<Output = Result<AddrList>> + 'static,
    F4: Fn(String) -> Fut4 + 'static,
    Fut4: Future<Output = Result<AddrList>> + 'static,
  {
    let notify = Rc::new(Notify::new());
    let slot6 = Rc::new(RefCell::new(None));
    let slot4 = Rc::new(RefCell::new(None));
    let mut guard = TaskGuard::new();
    guard.push(spawn_query(
      Rc::clone(&notify),
      Rc::clone(&slot6),
      host,
      query6,
    ));
    guard.push(spawn_query(
      Rc::clone(&notify),
      Rc::clone(&slot4),
      host,
      query4,
    ));
    Self {
      guard,
      notify,
      slot6,
      slot4,
    }
  }

  /// Whether both queries ended, successfully or not.
  fn finished(&self) -> bool {
    self.slot6.borrow().is_some() && self.slot4.borrow().is_some()
  }

  /// Splits both results into address lists and the error to report when
  /// neither family produced an address.
  ///
  /// The `AAAA` failure wins over the `A` one, matching the order the answers
  /// were requested in.
  fn split(&self) -> (AddrList, AddrList, Option<DnsError>) {
    let out6 = self.slot6.borrow_mut().take();
    let out4 = self.slot4.borrow_mut().take();
    let mut err = None;
    let v6_li = match out6 {
      Some(Ok(addr_li)) => addr_li,
      Some(Err(fail)) => {
        err = Some(fail);
        AddrList::new()
      }
      None => AddrList::new(),
    };
    let v4_li = match out4 {
      Some(Ok(addr_li)) => addr_li,
      Some(Err(fail)) => {
        err.get_or_insert(fail);
        AddrList::new()
      }
      None => AddrList::new(),
    };
    (v6_li, v4_li, err)
  }

  /// Error reported when neither family produced a usable address.
  fn fail(&self) -> DnsError {
    self.split().2.unwrap_or(DnsError::NoRecord)
  }

  /// Waits for both answers and returns `(v6_li, v4_li)`.
  ///
  /// An `A` answer ends the initial wait after the `AAAA` head start; an `AAAA`
  /// answer alone does not cancel the `A` query, because the IPv4 list is the
  /// fallback once every IPv6 attempt failed. A family that fails simply
  /// contributes an empty list.
  async fn resolve_pair(mut self) -> Result<(AddrList, AddrList)> {
    // An `A` answer ends the wait after the head start for the preferred family.
    // An `AAAA` answer alone must not end it: RFC 8305 §3 keeps the `A` query
    // alive because the IPv4 addresses are the only fallback when every IPv6
    // attempt fails, so the race continues until both queries finished.
    loop {
      if has_addr(&self.slot4) {
        let _ = timeout(AAAA_HEAD_START, wait_slot(&self.notify, &self.slot6)).await;
        break;
      }
      if self.finished() {
        break;
      }
      self.notify.notified().await;
    }
    self.guard.stop();
    let (v6_li, v4_li, err) = self.split();
    if v6_li.is_empty() && v4_li.is_empty() {
      return Err(err.unwrap_or(DnsError::NoRecord));
    }
    Ok((v6_li, v4_li))
  }
}

/// Spawns one family query and publishes its result to `slot`.
fn spawn_query<F, Fut>(
  notify: Rc<Notify>,
  slot: Rc<RefCell<Option<Result<AddrList>>>>,
  host: &str,
  query: F,
) -> JoinHandle<()>
where
  F: Fn(String) -> Fut + 'static,
  Fut: Future<Output = Result<AddrList>> + 'static,
{
  let host = host.to_string();
  spawn_local(async move {
    let out = query(host).await;
    *slot.borrow_mut() = Some(out);
    notify.notify_one();
  })
}

/// Spawns both family queries of `resolver` over `query6` and `query4`.
fn resolver_race<D, C, Q6, Q4, Fut6, Fut4>(
  resolver: &Resolver<D, C>,
  host: &str,
  query6: Q6,
  query4: Q4,
) -> AddrRace
where
  D: UdpDriver + 'static,
  C: Clock + 'static,
  Q6: Fn(Resolver<D, C>, String) -> Fut6 + 'static,
  Fut6: Future<Output = Result<AddrList>> + 'static,
  Q4: Fn(Resolver<D, C>, String) -> Fut4 + 'static,
  Fut4: Future<Output = Result<AddrList>> + 'static,
{
  let resolver6 = resolver.clone();
  let resolver4 = resolver.clone();
  AddrRace::spawn(
    host,
    move |host: String| query6(resolver6.clone(), host),
    move |host: String| query4(resolver4.clone(), host),
  )
}

/// Resolves `AAAA` and `A` together over the datagram path.
///
/// When `A` returns first the `AAAA` query gets [`AAAA_HEAD_START`] to catch up.
/// When `AAAA` returns first the `A` query keeps running, so its addresses stay
/// available as the IPv4 fallback if every IPv6 attempt fails. A family that
/// fails simply contributes an empty list, and an error is returned only when
/// both fail.
///
/// # Panics
///
/// Polling the returned future outside a core context panics, because the two
/// queries are spawned on the entered executor.
pub async fn race_resolve<D: UdpDriver + 'static, C: Clock + 'static>(
  resolver: &Resolver<D, C>,
  host: &str,
) -> Result<(AddrList, AddrList)> {
  race_resolve_pair(
    resolver,
    host,
    |resolver, host| async move { resolver.resolve(&host, AddrQType::Aaaa).await },
    |resolver, host| async move { resolver.resolve(&host, AddrQType::A).await },
  )
  .await
}

/// Runs one family query pair over [`AddrRace::resolve_pair`].
///
/// The only difference between the datagram-only and the TCP-retrying race is
/// the method each family calls, so the clone-and-spawn shape lives in
/// [`resolver_race`].
async fn race_resolve_pair<D, C, Q6, Q4, Fut6, Fut4>(
  resolver: &Resolver<D, C>,
  host: &str,
  query6: Q6,
  query4: Q4,
) -> Result<(AddrList, AddrList)>
where
  D: UdpDriver + 'static,
  C: Clock + 'static,
  Q6: Fn(Resolver<D, C>, String) -> Fut6 + 'static,
  Fut6: Future<Output = Result<AddrList>> + 'static,
  Q4: Fn(Resolver<D, C>, String) -> Fut4 + 'static,
  Fut4: Future<Output = Result<AddrList>> + 'static,
{
  resolver_race(resolver, host, query6, query4)
    .resolve_pair()
    .await
}

/// Resolves `AAAA` and `A` together with a TCP retry for truncated replies.
///
/// The dual-stack race is identical to [`race_resolve`]; each family only uses
/// [`Resolver::resolve_auto`] so a `TC=1` datagram retries the question over
/// TCP instead of losing the answer.
///
/// # Panics
///
/// Polling the returned future outside a core context panics.
#[cfg(feature = "tcp")]
pub async fn race_resolve_auto<D: UdpDriver + TcpDriver + 'static, C: Clock + 'static>(
  resolver: &Resolver<D, C>,
  host: &str,
) -> Result<(AddrList, AddrList)> {
  race_resolve_pair(
    resolver,
    host,
    |resolver, host| async move { resolver.resolve_auto(&host, AddrQType::Aaaa).await },
    |resolver, host| async move { resolver.resolve_auto(&host, AddrQType::A).await },
  )
  .await
}

/// Resolves `host` and races the resulting addresses with a caller-supplied
/// dial.
///
/// Both families are resolved at once, a truncated datagram reply retries over
/// TCP, and the first address to arrive is dialled at once. Later addresses join
/// the race at [`CONNECT_DELAY`] intervals, alternating families, while the
/// still running query stays alive as the fallback. The first success wins and
/// every pending attempt is cancelled, so a losing probe drops whatever it owns
/// instead of running in the background.
///
/// # Errors
///
/// Returns the resolution failure, or the error of the race when every
/// connection attempt failed.
///
/// # Panics
///
/// Polling the returned future outside a core context panics.
#[cfg(feature = "tcp")]
pub async fn connect_happy_with<D, C, Conn, F, Fut>(
  resolver: &Resolver<D, C>,
  host: &str,
  port: u16,
  dial: F,
) -> IoResult<(Conn, SocketAddr)>
where
  D: UdpDriver + TcpDriver + 'static,
  C: Clock + 'static,
  Conn: 'static,
  F: FnMut(SocketAddr) -> Fut + 'static,
  Fut: Future<Output = IoResult<Conn>> + 'static,
{
  let feed = AddrFeed::Dual {
    race: resolver_race(
      resolver,
      host,
      |resolver, host| async move { resolver.resolve_auto(&host, AddrQType::Aaaa).await },
      |resolver, host| async move { resolver.resolve_auto(&host, AddrQType::A).await },
    ),
    port,
    pos: 0,
    v6_idx: 0,
    v4_idx: 0,
  };
  // The winning attempt is the one that produced the connection, so pairing the
  // two here saves every caller from encoding the address in `Conn`.
  let mut dial = dial;
  race_connect_feed(feed, CONNECT_DELAY, move |addr| {
    let attempt = dial(addr);
    async move { attempt.await.map(|conn| (conn, addr)) }
  })
  .await
  .map_err(IoError::from)
}

/// Resolves `host` and connects with Happy Eyeballs v2.
///
/// The name is resolved for both families, retrying a truncated UDP reply over
/// TCP, and the first arriving address is dialled at once while the other
/// family may still land as a fallback. The winning stream is returned together
/// with the address that produced it.
///
/// # Errors
///
/// Returns the resolution failure, or the error of the race when every
/// connection attempt failed.
///
/// # Panics
///
/// Polling the returned future outside a core context panics.
#[cfg(feature = "tcp")]
pub async fn connect_happy<D: UdpDriver + TcpDriver + 'static, C: Clock + 'static>(
  resolver: &Resolver<D, C>,
  host: &str,
  port: u16,
) -> IoResult<(D::Sock, SocketAddr)> {
  let core = resolver.core().clone();
  // A losing or cancelled racer drops its stream and closes the probe socket;
  // the winner has no buffered read yet, so unwrapping the raw handle is
  // infallible.
  let (stream, peer) = connect_happy_with(resolver, host, port, move |addr| {
    let core = core.clone();
    async move { TcpStream::connect(core, addr).await }
  })
  .await?;
  let (_, sock) = stream
    .into_raw_sock()
    .unwrap_or_else(|_| unreachable!("a fresh connection holds no buffered read"));
  Ok((sock, peer))
}
