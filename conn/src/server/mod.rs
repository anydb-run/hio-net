//! Generic per-core protocol-server driver.

mod drain;
mod inline;
mod sched;
mod spawn;
mod task;

use core::{cell::Cell, future::Future, mem::take, time::Duration};
use std::rc::Rc;

use hio_exec::{Either, JoinHandle, select, sleep, try_spawn_local_in};
use hio_mesh::InboxRx;
use hio_sync::{
  AbortSource, AbortToken, Gate, Semaphore, TryRecvError,
  mpsc::{self, Receiver, Sender},
};
use hio_trait::{IdleKey, IdlePollDriver, NetExtDriver, TcpDriver, UdsDriver};
use ihash::HashMap;

use self::{
  inline::InlineStep,
  sched::{BACKGROUND_GROUP, OLTP_GROUP, install_default_share},
  task::{CoreEvent, HandshakePermit, SessionCtx, SessionEnd, pinned, run_conn, run_raw},
};
pub use self::{
  inline::{InlineFlush, classify_flush},
  task::CoreStat,
};
use crate::{
  error::{Error, Result},
  idle::{
    IdleConnPool, IdleParkReq, IdleResume, IdleSession, IdleSlotHandle, IdleTake, IdleWake,
    ResumedConn,
  },
  listener::NetListener,
  shutdown::Shutdown,
  stream::RawConn,
};

/// Upper bound on the shutdown drain, so a stalled session cannot pin the core.
pub(super) const DRAIN_TIMEOUT: Duration = Duration::from_secs(5);
/// Per-connection budget for a shutdown diagnostic.
pub(super) const SHUTDOWN_IDLE_TIMEOUT: Duration = Duration::from_millis(300);
/// Completion bursts served before the idle readiness future gets priority.
const IDLE_FAIR_TURN: u32 = 8;
/// Bounded pause after a transient accept or idle-wait failure.
const SERVER_RETRY_BACKOFF: Duration = Duration::from_millis(100);
/// Bounded accept/completion inbox of one core.
const EVENT_INBOX_CAP: usize = 4096;

/// Result of the protocol handshake over one accepted raw transport.
pub enum HandshakeOutcome<C> {
  /// The peer negotiated a normal session.
  Conn(C),
  /// The peer sent a protocol-level cancel frame already dispatched by the
  /// implementation; the driver only closes the raw transport.
  Cancel,
}

/// Result of one active session run.
pub enum RunOutcome<D: TcpDriver, I> {
  /// The session reached a clean boundary; the driver parks the connection.
  Idle(Box<IdleParkReq<D, I>>),
  /// The session closed; the driver releases its connection identifier.
  Closed,
}

/// Result of an inline handling attempt on a parked connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineOutcome {
  /// The request was handled in place.
  Handled {
    /// Bytes of the receive buffer consumed by the handled request.
    consumed: usize,
  },
  /// The request needs the full unpark path.
  Unpark,
  /// The parked connection must be closed.
  Close,
}

/// Protocol-agnostic cancel message routed to [`CoreServer::with_cancel`].
#[derive(Debug, Clone)]
pub struct CancelMsg {
  /// Opaque target session identifier.
  pub id: u64,
  /// Protocol verification secret bytes.
  pub secret: Box<[u8]>,
}

/// Static-dispatch server contract implemented once per wire protocol.
pub trait ProtocolServer<D: TcpDriver + UdsDriver> {
  /// Negotiated, protocol-typed connection of one active session.
  type Conn;
  /// Protocol session state kept while the socket rests in the idle pool.
  type Idle: IdleSession;

  /// Negotiates one accepted transport into a session or a cancel frame.
  fn handshake(
    &self,
    raw: RawConn<D>,
    abort: AbortToken,
  ) -> impl Future<Output = Result<HandshakeOutcome<Self::Conn>>>;

  /// Runs one active session until it parks or closes.
  fn run_active(
    &self,
    conn: Self::Conn,
    abort: AbortToken,
    idle_park_delay: Duration,
  ) -> impl Future<Output = RunOutcome<D, Self::Idle>>;

  /// Reattaches a rehydrated idle session to a runnable protocol connection.
  fn resume(
    &self,
    idle: ResumedConn<D, Self::Idle>,
    abort: AbortToken,
  ) -> impl Future<Output = Result<Self::Conn>>;

  /// Serves one short request directly on a parked connection.
  fn try_inline_idle(
    &self,
    _slot: &mut Self::Idle,
    _rx_buf: &[u8],
    _tx_buf: &mut Vec<u8>,
  ) -> InlineOutcome {
    InlineOutcome::Unpark
  }

  /// Forwards one cross-core cancel request consumed from the core inbox.
  fn handle_cancel(&self, _id: u64, _secret: &[u8]) -> bool {
    false
  }
}

/// Tunables of one generic core server.
#[derive(Debug, Clone, Copy)]
pub struct CoreCfg {
  /// Hot-connection grace period served in place before dehydration.
  pub idle_park_delay: Duration,
  /// Idle time after which the overlay moves to a cold page arena.
  pub deep_idle: Duration,
  /// Coarse idle sweep interval, normally one second.
  pub idle_sweep: Duration,
  /// Connections harvested from one idle readiness wait.
  pub idle_batch: usize,
  /// How long active sessions may finish after shutdown starts before abort.
  pub shutdown_grace: Duration,
}

impl CoreCfg {
  /// Concurrent unauthenticated handshakes one core admits.
  pub const MAX_HANDSHAKE_CNT: usize = 512;
}

impl Default for CoreCfg {
  #[inline]
  fn default() -> Self {
    Self {
      idle_park_delay: Duration::from_millis(100),
      deep_idle: Duration::from_secs(60),
      idle_sweep: Duration::from_secs(1),
      idle_batch: 16,
      shutdown_grace: Duration::ZERO,
    }
  }
}

/// Lifecycle callbacks a protocol handler observes beside [`CoreServer`].
pub trait CoreHook<D: TcpDriver + UdsDriver, H: ProtocolServer<D>>: 'static {
  /// Admission lease held until the connection closes.
  type Lease: 'static;

  /// Admits a newly accepted raw connection before its protocol handshake runs.
  ///
  /// # Errors
  ///
  /// Rejects the connection when the hook cannot admit another active session.
  fn conn_accept(&self, id: u64) -> Result<Self::Lease>;

  /// Observes a negotiated connection before it starts running.
  fn conn_started(&self, id: u64, conn: &mut H::Conn);

  /// Observes an unparked connection before it resumes running.
  fn conn_resumed(&self, _id: u64, _conn: &mut H::Conn) {}

  /// Releases the protocol state of a connection the driver closed.
  fn conn_closed(&self, id: u64) -> impl Future<Output = ()>;

  /// Reports that shutdown started, before parked connections are drained.
  fn shutdown_started(&self) {}

  /// Delivers the protocol's shutdown diagnostic to one unparked connection.
  fn shutdown_idle(&self, _conn: ResumedConn<D, H::Idle>) -> impl Future<Output = ()> {
    async {}
  }

  /// Delivers the protocol's idle-timeout diagnostic to one unparked connection and closes it.
  fn idle_timeout(&self, _conn: ResumedConn<D, H::Idle>) -> impl Future<Output = ()> {
    async {}
  }

  /// Aborts sessions that outlived the shutdown grace period.
  fn shutdown_abort(&self) {}
}

/// Cloneable callback that schedules an immediate idle-pool sweep on one core.
#[derive(Clone)]
pub struct IdleSweepWaker {
  /// Latched when an external caller requests an immediate sweep.
  requested: Rc<Cell<bool>>,
  /// Producer half of the reclaim-tick wake signal.
  wake: Sender<()>,
}

impl IdleSweepWaker {
  /// Latches the request and wakes the core loop.
  pub fn wake(&self) {
    self.requested.set(true);
    let _ = self.wake.try_send(());
  }
}

/// Generic per-core server driver over one protocol implementation.
pub struct CoreServer<
  D: IdlePollDriver + UdsDriver,
  H: ProtocolServer<D> + 'static,
  K: CoreHook<D, H>,
> {
  /// Protocol implementation shared with every session task.
  handler: Rc<H>,
  /// Lifecycle observer called by the core loop.
  hook: Rc<K>,
  /// Tunables.
  cfg: CoreCfg,
  /// Listener taken by [`Self::run`].
  listener: Option<NetListener<D>>,
  /// Shared three-tier idle pool.
  idle: IdleConnPool<D, H::Idle>,
  /// Admission gate closed before drain begins reaping queued accepts.
  accept_gate: Rc<Gate>,
  /// In-flight work gate used by graceful shutdown.
  gate: Rc<Gate>,
  /// Cross-core cancel inbox, when routed to this core.
  cancel: Option<InboxRx<CancelMsg>>,
  /// Stop latch.
  stop: Shutdown,
  /// Accepted connections and finished sessions waiting for the main loop.
  event_rx: Receiver<CoreEvent<D, H::Idle>>,
  /// Producer half kept open for the lifetime of the server.
  event_tx: Sender<CoreEvent<D, H::Idle>>,
  /// Reclaim-tick wake signal shared with the idle pool.
  wake: Receiver<()>,
  /// Producer half cloned into idle-sweep wakers.
  wake_tx: Sender<()>,
  /// Latched when an external caller requests an immediate idle-pool sweep.
  sweep_requested: Rc<Cell<bool>>,
  /// Abort broadcast every unauthenticated handshake observes at drain entry.
  handshake_abort: AbortSource,
  /// Abort broadcast every live session observes after the grace period.
  shutdown_abort: AbortSource,
  /// Accept task, awaited and reclaimed during shutdown.
  accept_task: Option<JoinHandle<()>>,
  /// Cancel pump task, awaited and reclaimed during shutdown.
  cancel_task: Option<JoinHandle<()>>,
  /// Handshake permits capped at [`CoreCfg::MAX_HANDSHAKE_CNT`].
  handshake: Rc<Semaphore>,
  /// Live connection counters.
  stat: CoreStat,
  /// Active connection admission leases awaiting final close.
  live_lease_li: HashMap<u64, K::Lease>,
  /// Next connection identifier.
  next_id: u64,
  /// Reusable inline receive buffer.
  rx_buf: Vec<u8>,
  /// Reusable inline transmit buffer.
  tx_buf: Vec<u8>,
  /// Reusable list of parked keys awaiting a batched rearm.
  rearm_buf: Vec<IdleKey>,
}

impl<D, H, K> CoreServer<D, H, K>
where
  D: IdlePollDriver + UdsDriver + NetExtDriver + 'static,
  H: ProtocolServer<D> + 'static,
  K: CoreHook<D, H>,
  H::Conn: 'static,
  H::Idle: 'static,
{
  /// Builds the driver around one listener, protocol handler, and lifecycle hook.
  ///
  /// # Errors
  ///
  /// Returns the idle-pool construction failure.
  pub fn build(
    listener: NetListener<D>,
    handler: H,
    hook: K,
    cfg: CoreCfg,
    stop: Shutdown,
  ) -> Result<Self> {
    let stat = CoreStat::new();
    let (event_tx, event_rx) = mpsc::channel(EVENT_INBOX_CAP);
    let (wake_tx, wake) = mpsc::channel(1);
    let idle = IdleConnPool::new_with_wake(
      listener.core().clone(),
      cfg.idle_sweep,
      cfg.idle_batch,
      wake_tx.clone(),
    )?;
    Ok(Self {
      handler: Rc::new(handler),
      hook: Rc::new(hook),
      cfg,
      listener: Some(listener),
      idle,
      accept_gate: Rc::new(Gate::new()),
      gate: Rc::new(Gate::new()),
      cancel: None,
      stop,
      event_rx,
      event_tx,
      wake,
      wake_tx,
      sweep_requested: Rc::new(Cell::new(false)),
      handshake_abort: AbortSource::new(),
      shutdown_abort: AbortSource::new(),
      accept_task: None,
      cancel_task: None,
      handshake: Rc::new(Semaphore::new(CoreCfg::MAX_HANDSHAKE_CNT)),
      stat,
      live_lease_li: HashMap::default(),
      next_id: 1,
      rx_buf: vec![0_u8; 4096],
      tx_buf: Vec::new(),
      rearm_buf: Vec::new(),
    })
  }

  /// Routes one cross-core cancel inbox into this server.
  #[must_use]
  pub fn with_cancel(mut self, port: InboxRx<CancelMsg>) -> Self {
    self.cancel = Some(port);
    self
  }

  /// Publishes the live counters into a caller-owned [`CoreStat`].
  #[must_use]
  pub fn with_stat(mut self, stat: CoreStat) -> Self {
    self.stat = stat;
    self
  }

  /// Live connection counters of this core.
  #[inline]
  #[must_use]
  pub fn stat(&self) -> CoreStat {
    self.stat.clone()
  }

  /// Returns a callback that schedules an immediate idle-pool sweep on this core.
  #[must_use]
  pub fn idle_sweep_waker(&self) -> IdleSweepWaker {
    IdleSweepWaker {
      requested: Rc::clone(&self.sweep_requested),
      wake: self.wake_tx.clone(),
    }
  }

  /// Returns the shared parked-slot handle of this core's idle pool.
  #[must_use]
  pub fn idle_slot_handle(&self) -> IdleSlotHandle<H::Idle> {
    self.idle.slot_handle()
  }

  /// Serves accepted connections until the stop latch fires.
  ///
  /// # Errors
  ///
  /// Returns a listener ownership or executor error; per-connection failures
  /// close only that connection.
  pub async fn run(mut self) -> Result<()> {
    let Some(listener) = self.listener.take() else {
      return Err(Error::State("core server is already running"));
    };
    let _ = install_default_share();
    let event_tx = self.event_tx.clone();
    let handshake = Rc::clone(&self.handshake);
    let accept_stop = self.stop.clone();
    let accept_task = try_spawn_local_in(OLTP_GROUP, async move {
      loop {
        if accept_stop.hit() {
          break;
        }
        let acquired = select(accept_stop.wait(), handshake.acquire(1)).await;
        let permit = match acquired {
          Either::Left(()) => break,
          Either::Right(Ok(permit)) => permit,
          Either::Right(Err(err)) => {
            log::debug!("hio_conn: handshake admission failed: {err:?}");
            break;
          }
        };
        let outcome = select(accept_stop.wait(), listener.accept_raw()).await;
        match outcome {
          Either::Left(()) => break,
          Either::Right(Ok(raw)) => {
            let permit = HandshakePermit::new(Rc::clone(&handshake), permit);
            let event = CoreEvent::Incoming((raw, permit));
            match select(accept_stop.wait(), event_tx.send(event)).await {
              Either::Left(()) => break,
              Either::Right(Ok(())) => {}
              Either::Right(Err(_)) => break,
            }
          }
          Either::Right(Err(err)) => {
            drop(permit);
            log::debug!("hio_conn: accept failed: {err:?}");
            if let Either::Left(()) = select(accept_stop.wait(), sleep(SERVER_RETRY_BACKOFF)).await
            {
              break;
            }
          }
        }
      }
      if let Err(err) = listener.close().await {
        log::debug!("hio_conn: listener close failed: {err:?}");
      }
    })
    .map_err(|_| Error::State("no hio executor on this thread"))?;
    self.accept_task = Some(accept_task);
    self.start_cancel_pump();

    let mut idle_turn = 0_u32;
    loop {
      self.reap_event().await;
      if self.stop.hit() {
        break;
      }
      self.publish_stat();
      self.idle.reclaim_tick();
      if self.idle.take_sweep_due() || self.sweep_requested.replace(false) {
        self.drive_idle(Ok(IdleWake::Sweep)).await;
        idle_turn = 0;
        continue;
      }
      let stop = self.stop.clone();
      if self.idle.is_empty() {
        match select(stop.wait(), select(self.event_rx.recv(), self.wake.recv())).await {
          Either::Left(()) => break,
          Either::Right(Either::Left(Some(event))) => {
            self.handle_event(event).await;
            idle_turn = 0;
          }
          Either::Right(Either::Left(None)) | Either::Right(Either::Right(None)) => break,
          Either::Right(Either::Right(Some(()))) => idle_turn = 0,
        }
        continue;
      }
      let idle_fut = self.idle.next_event();
      if idle_turn >= IDLE_FAIR_TURN {
        idle_turn = 0;
        match select(
          stop.wait(),
          select(idle_fut, select(self.event_rx.recv(), self.wake.recv())),
        )
        .await
        {
          Either::Left(()) => break,
          Either::Right(Either::Left(wake)) => self.drive_idle(wake).await,
          Either::Right(Either::Right(Either::Left(Some(event)))) => {
            self.handle_event(event).await;
          }
          Either::Right(Either::Right(Either::Left(None)))
          | Either::Right(Either::Right(Either::Right(None))) => break,
          Either::Right(Either::Right(Either::Right(Some(())))) => {}
        }
      } else {
        match select(
          stop.wait(),
          select(self.event_rx.recv(), select(self.wake.recv(), idle_fut)),
        )
        .await
        {
          Either::Left(()) => break,
          Either::Right(Either::Left(Some(event))) => {
            self.handle_event(event).await;
            idle_turn = idle_turn.saturating_add(1);
          }
          Either::Right(Either::Left(None)) | Either::Right(Either::Right(Either::Left(None))) => {
            break;
          }
          Either::Right(Either::Right(Either::Left(Some(())))) => {
            idle_turn = idle_turn.saturating_add(1);
          }
          Either::Right(Either::Right(Either::Right(wake))) => {
            idle_turn = 0;
            self.drive_idle(wake).await;
          }
        }
      }
    }
    self.shutdown_drain().await;
    Ok(())
  }

  /// Applies one idle wait result.
  async fn drive_idle(&mut self, wake: Result<IdleWake>) {
    match wake {
      Ok(wake) => {
        self.handle_wake(wake).await;
        self.publish_stat();
      }
      Err(err) => {
        log::debug!("hio_conn: idle wait failed: {err:?}");
        let _ = select(self.stop.wait(), sleep(SERVER_RETRY_BACKOFF)).await;
      }
    }
  }

  /// Handles one idle readiness batch or coarse sweep.
  async fn handle_wake(&mut self, wake: IdleWake) {
    match wake {
      IdleWake::Sweep => {
        let outcome = self.idle.sweep();
        for expired in outcome.expired_li {
          self.spawn_idle_timeout(expired).await;
        }
        for resumed in outcome.resumed_li {
          self.spawn_resume(resumed).await;
        }
        for lost_id in outcome.lost_id_li {
          log::debug!("hio_conn: idle slot {lost_id} was lost");
          self.close_id(lost_id).await;
        }
        if let Some(err) = outcome.first_err {
          log::debug!("hio_conn: idle sweep failed: {err:?}");
        }
        self.idle.reclaim_tick();
      }
      IdleWake::Ready(cnt) => {
        let mut rearm_li = take(&mut self.rearm_buf);
        rearm_li.clear();
        for idx in 0..cnt {
          let Some(mut event) = self.idle.event_slice(cnt).get(idx).copied() else {
            break;
          };
          let prefix = match self.try_inline(event.key, event.hup).await {
            InlineStep::Parked => {
              rearm_li.push(event.key);
              continue;
            }
            InlineStep::Closed => continue,
            InlineStep::Unpark(prefix) => prefix,
          };
          if !prefix.is_empty() {
            event.hup = false;
          }
          let outcome = self.idle.resume_event(event);
          self.apply_resume(outcome, prefix).await;
        }
        self.rearm_parked(&rearm_li).await;
        self.rearm_buf = rearm_li;
      }
    }
  }

  /// Applies every accept or completion event already queued for this core.
  async fn reap_event(&mut self) {
    loop {
      match self.event_rx.try_recv() {
        Ok(event) => self.handle_event(event).await,
        Err(TryRecvError::Empty) => break,
        Err(TryRecvError::Closed) => break,
      }
    }
  }

  /// Applies one accept or completion event.
  async fn handle_event(&mut self, event: CoreEvent<D, H::Idle>) {
    match event {
      CoreEvent::Incoming((raw, permit)) => {
        let shutdown = self.shutdown_abort.token();
        let handshake = self.handshake_abort.token();
        self.spawn_raw(raw, permit, shutdown, handshake).await;
      }
      CoreEvent::Done(end) => self.handle_done(end).await,
    }
  }

  /// Applies one session completion.
  async fn handle_done(&mut self, end: SessionEnd<D, H::Idle>) {
    match end {
      SessionEnd::Parked(id, park) => self.park_session(id, *park).await,
      SessionEnd::Closed(id) => self.close_id(id).await,
    }
  }

  /// Closes one parked connection and releases its identifier.
  async fn close_parked(&mut self, key: IdleKey) {
    if let Some(id) = self.idle.close_key(key) {
      self.close_id(id).await;
    }
  }

  /// Releases one connection identifier and notifies the protocol hook.
  async fn close_id(&mut self, id: u64) {
    if let Some(lease) = self.live_lease_li.remove(&id) {
      drop(lease);
      pinned(|| self.hook.conn_closed(id)).await;
    }
  }

  /// Applies one unpark result.
  async fn apply_resume(&mut self, outcome: IdleResume<D, H::Idle>, prefix: Vec<u8>) {
    if let Some(lost_id) = outcome.lost_id {
      log::debug!("hio_conn: idle connection {lost_id} was lost");
      self.close_id(lost_id).await;
    }
    match outcome.take {
      Some(IdleTake::Resumed(mut resumed)) => {
        resumed.rx_prefix = prefix;
        self.spawn_resume(*resumed).await;
      }
      Some(IdleTake::Closed(id)) => {
        log::debug!("hio_conn: idle connection {id} hung up");
        self.close_id(id).await;
      }
      None => {}
    }
    if let Some(err) = outcome.err {
      log::debug!("hio_conn: idle unpark failed: {err:?}");
    }
  }

  /// Spawns the task that consumes cross-core cancel requests until shutdown.
  fn start_cancel_pump(&mut self) {
    let Some(mut port) = self.cancel.take() else {
      return;
    };
    let handler = Rc::clone(&self.handler);
    let stop = self.stop.clone();
    match try_spawn_local_in(BACKGROUND_GROUP, async move {
      loop {
        if stop.hit() {
          break;
        }
        match select(stop.wait(), port.recv()).await {
          Either::Left(()) => break,
          Either::Right(Some(req)) => {
            if !handler.handle_cancel(req.id, &req.secret) {
              log::debug!("hio_conn: cancel request for id {} was not matched", req.id);
            }
          }
          Either::Right(None) => break,
        }
      }
    }) {
      Ok(handle) => self.cancel_task = Some(handle),
      Err(err) => log::debug!("hio_conn: failed to spawn cancel pump: {err}"),
    }
  }

  /// Publishes the live active and parked connection counts.
  fn publish_stat(&self) {
    self
      .stat
      .publish(self.gate.active_cnt() as u64, self.idle.len() as u64);
  }

  /// Allocates one connection identifier.
  fn alloc_id(&mut self) -> u64 {
    let id = self.next_id;
    self.next_id = self.next_id.wrapping_add(1).max(1);
    id
  }
}

impl<D: IdlePollDriver + UdsDriver, H: ProtocolServer<D> + 'static, K: CoreHook<D, H>> Drop
  for CoreServer<D, H, K>
{
  fn drop(&mut self) {
    if let Some(task) = self.accept_task.take() {
      task.cancel();
    }
    if let Some(task) = self.cancel_task.take() {
      task.cancel();
    }
    self.handshake_abort.abort();
    self.shutdown_abort.abort();
  }
}
