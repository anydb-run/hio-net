//! Behaviour of the shared network base: lazy buffer pools, reclaim
//! registration and linear socket handles moving between threads.
//!
//! The suite names no atomic, lock or shared map, so it also runs unchanged under
//! Miri. The reclaim tests use [`CoreContext`] directly instead of a full
//! executor, which keeps the 1 Hz tick deterministic.

#![expect(
  clippy::disallowed_methods,
  reason = "the test crosses a real thread boundary to exercise the cross-core wake and process path"
)]
use std::{
  cell::{Cell, RefCell},
  collections::VecDeque,
  future::{Future, poll_fn},
  io,
  mem::size_of,
  net::{SocketAddr, TcpStream, UdpSocket},
  num::{NonZeroU16, NonZeroU32},
  pin::pin,
  ptr,
  rc::Rc,
  task::{Context, Poll, Waker},
  thread,
  time::Duration,
};

use hio_buf::{PoolCfg, SizeClass};
use hio_exec::{CoreContext, Executor, RECLAIM_INTERVAL_NS};
use hio_mock::{MockDriver, MockUnboundSock};
use hio_net::*;
use hio_trait::{
  AsDriverSock, AsKtlsFd, Domain, DriverCfg, ErrorKind, IoDriver, IoError, IoResult, KtlsCipher,
  KtlsKey, KtlsVersion, NetDriver, NetStdDriver, RemoteWake, SockCfg, SockType,
};

/// Socket handle returned by the stub driver.
struct TestSock {
  /// Value reported as the raw descriptor to the ktls bridge.
  fd: i32,
  /// Transmit key length seen by the last `install_ktls` call.
  tx_len: Cell<u8>,
  /// Receive key length seen by the last `install_ktls` call.
  rx_len: Cell<u8>,
}

impl TestSock {
  /// Creates a stub handle that reports `fd` to the ktls bridge.
  fn new(fd: i32) -> Self {
    Self {
      fd,
      tx_len: Cell::new(0),
      rx_len: Cell::new(0),
    }
  }
}

impl AsKtlsFd for TestSock {
  fn ktls_supported(&self) -> bool {
    true
  }

  fn ktls_raw_fd(&self) -> Option<i32> {
    Some(self.fd)
  }

  fn install_ktls(&self, tx: &KtlsKey, rx: &KtlsKey) -> IoResult<()> {
    self.tx_len.set(tx.cipher.key_len() as u8);
    self.rx_len.set(rx.cipher.key_len() as u8);
    Ok(())
  }
}

/// Managed buffer pool returned by the stub driver.
struct TestBufPool {
  /// Capacity requested from the driver.
  cap: u16,
  /// Buffer length requested from the driver.
  len: u32,
}

/// Wake handle of the stub loop.
#[derive(Clone, Copy)]
struct TestWake;

impl RemoteWake for TestWake {
  fn wake(&self) -> IoResult<()> {
    Ok(())
  }
}

/// Minimal single-thread driver used where [`MockDriver`] would carry state that
/// must not cross a thread boundary.
struct TestDriver {
  /// Fails the next `buf_pool_new` call, then clears itself.
  fail_first: Cell<bool>,
  /// Number of `buf_pool_new` calls, including failed attempts.
  buf_pool_new_cnt: Cell<u32>,
  /// Number of handles adopted through `sock_adopt`.
  adopted_cnt: Cell<u32>,
  /// Number of handles released through `sock_drop`.
  drop_call: Cell<u32>,
}

impl TestDriver {
  /// Creates a calm driver that never fails a pool creation.
  fn new() -> Self {
    Self {
      fail_first: Cell::new(false),
      buf_pool_new_cnt: Cell::new(0),
      adopted_cnt: Cell::new(0),
      drop_call: Cell::new(0),
    }
  }
}

impl IoDriver for TestDriver {
  type Wake = TestWake;

  fn flush_submit(&self) -> IoResult<usize> {
    Ok(0)
  }

  fn submit_wait(&self, _timeout: Option<Duration>) -> IoResult<usize> {
    Ok(0)
  }

  fn local_wake(&self) -> Self::Wake {
    TestWake
  }
}

impl NetDriver for TestDriver {
  type UnboundSock = MockUnboundSock;
  type Sock = TestSock;
  type BufPool = TestBufPool;
  type ManagedBuf = Vec<u8>;

  fn sock_open(
    &self,
    _domain: Domain,
    _ty: SockType,
    _cfg: &SockCfg,
  ) -> IoResult<Self::UnboundSock> {
    Err(io::Error::other("stub driver does not open socket").into())
  }

  fn sock_adopt(&self, _unbound: Self::UnboundSock) -> IoResult<Self::Sock> {
    let cnt = self.adopted_cnt.get();
    self.adopted_cnt.set(cnt + 1);
    Ok(TestSock::new(0))
  }

  fn buf_pool_new(&self, buf_cap: u16, buf_len: u32) -> IoResult<Self::BufPool> {
    let cnt = self.buf_pool_new_cnt.get();
    self.buf_pool_new_cnt.set(cnt + 1);
    if self.fail_first.replace(false) {
      return Err(io::Error::other("first pool creation fails").into());
    }
    Ok(TestBufPool {
      cap: buf_cap,
      len: buf_len,
    })
  }

  async fn sock_close(&self, _sock: Self::Sock) -> IoResult<()> {
    Ok(())
  }

  fn sock_drop(&self, _sock: Self::Sock) {
    let cnt = self.drop_call.get();
    self.drop_call.set(cnt + 1);
  }
}

/// Compile-time proof that a generic value may cross a thread boundary.
fn assert_send_static<T: Send + 'static>() {}

#[test]
fn pool_cfg_holds_non_zero_sizes() {
  let cfg = NetBufPoolCfg::new();
  assert_eq!(cfg.driver_buf_cap(), DEFAULT_DRIVER_BUF_CAP);
  assert_eq!(cfg.driver_buf_len(), DEFAULT_DRIVER_BUF_LEN);
  assert_eq!(cfg.local_cfg(), PoolCfg::new());
  assert_eq!(cfg, NetBufPoolCfg::default());

  let cap = NonZeroU16::new(8).unwrap();
  let len = NonZeroU32::new(1024).unwrap();
  let cfg = cfg.with_driver_buf_cap(cap).with_driver_buf_len(len);
  assert_eq!(cfg.driver_buf_cap(), cap);
  assert_eq!(cfg.driver_buf_len(), len);
}

#[test]
fn net_err_maps_to_io_err() {
  let bad = "not an address".parse::<SocketAddr>().unwrap_err();
  for err in [NetError::InvalidAddr(bad), NetError::EmptyAddr] {
    let msg = err.to_string();
    let std_err = io::Error::from(err);
    assert_eq!(std_err.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(std_err.to_string(), msg);
    let out = IoError::from(std_err);
    assert_eq!(out.kind(), io::ErrorKind::InvalidInput);
  }
}

#[test]
fn local_alloc_rejects_out_of_range_size() {
  let pool = NetBufPool::<TestDriver>::new();
  assert!(pool.local_pool().alloc_for(0).is_none());
  assert!(pool.local_pool().alloc_for(usize::MAX).is_none());
  assert!(
    pool
      .local_pool()
      .alloc_for(SizeClass::K64.block_size() + 1)
      .is_none()
  );

  // The rejected calls still leave a usable, initialised local pool.
  assert!(pool.is_local_init());
  assert!(
    pool
      .local_pool()
      .alloc_for(SizeClass::K64.block_size())
      .is_some()
  );
}

#[test]
fn trim_idle_rss_after_local_init() {
  let pool = NetBufPool::<TestDriver>::new();
  let buf = pool.alloc_class(SizeClass::K1);
  assert_eq!(pool.local_pool().live_arena_cnt(SizeClass::K1), 1);

  // A live block pins its arena: idle ticks never reach the threshold.
  pool.trim_idle_rss(RECLAIM_INTERVAL_NS);
  pool.trim_idle_rss(RECLAIM_INTERVAL_NS * 2);
  assert_eq!(pool.local_pool().live_arena_cnt(SizeClass::K1), 1);

  // An idle arena is unmapped once the configured idle tick count passes.
  drop(buf);
  pool.trim_idle_rss(RECLAIM_INTERVAL_NS * 3);
  pool.trim_idle_rss(RECLAIM_INTERVAL_NS * 4);
  assert_eq!(pool.local_pool().live_arena_cnt(SizeClass::K1), 0);
  assert!(pool.is_local_init());

  // The pool keeps serving blocks afterwards.
  let again = pool.alloc_class(SizeClass::K1);
  assert_eq!(again.class(), SizeClass::K1);
  assert_eq!(again.cap(), SizeClass::K1.block_size());
}

#[test]
fn pool_defers_every_allocation() {
  let pool = NetBufPool::<TestDriver>::new();
  assert!(!pool.is_driver_init());
  assert!(!pool.is_local_init());
  assert!(!pool.is_reclaim_registered());

  // Trimming an untouched pool must not create it.
  pool.trim_idle_rss(RECLAIM_INTERVAL_NS);
  assert!(!pool.is_local_init());
  assert!(!pool.is_reclaim_registered());
}

#[test]
fn driver_pool_is_created_once() {
  let driver = Rc::new(TestDriver::new());
  let core = NetCore::new(Rc::clone(&driver));
  assert!(!core.pool().is_driver_init());

  let first = core.driver_pool().expect("driver pool is created");
  assert_eq!(first.cap, DEFAULT_DRIVER_BUF_CAP.get());
  assert_eq!(first.len, DEFAULT_DRIVER_BUF_LEN.get());
  assert!(core.pool().is_driver_init());

  let second = core.driver_pool().expect("driver pool is cached");
  assert!(ptr::eq(first, second));
  assert_eq!(driver.buf_pool_new_cnt.get(), 1);
}

#[test]
fn failed_driver_pool_is_not_cached() {
  let driver = Rc::new(TestDriver::new());
  driver.fail_first.set(true);
  let core = NetCore::new(Rc::clone(&driver));

  assert!(core.driver_pool().is_err());
  assert!(!core.pool().is_driver_init());

  let second = core.driver_pool().expect("retry succeeds");
  assert_eq!(second.cap, DEFAULT_DRIVER_BUF_CAP.get());
  assert!(core.pool().is_driver_init());
  assert_eq!(driver.buf_pool_new_cnt.get(), 2);
}

#[test]
fn local_pool_without_context_stays_unregistered() {
  let pool = NetBufPool::<TestDriver>::new();
  let buf = pool.alloc_class(SizeClass::K2);
  assert_eq!(buf.cap(), 2048);
  assert!(pool.is_local_init());
  assert!(!pool.is_reclaim_registered());
}

#[test]
fn local_pool_registers_with_entered_context() {
  let pool = NetBufPool::<TestDriver>::new();
  let ctx = CoreContext::with_now_ns(0);
  {
    let _guard = ctx.enter();

    let small = pool
      .local_pool()
      .alloc_for(1024)
      .expect("1 KiB fits a class");
    assert_eq!(small.cap(), 1024);
    assert_eq!(small.class(), SizeClass::K1);

    let medium = pool.alloc_class(SizeClass::K4);
    assert_eq!(medium.class(), SizeClass::K4);
    assert_eq!(medium.cap(), 4096);

    assert!(pool.is_local_init());
    assert!(pool.is_reclaim_registered());
    assert!(ctx.has_dirty_reclaim());
    assert_eq!(ctx.next_reclaim_ns(), Some(RECLAIM_INTERVAL_NS));

    // The first reclaim tick runs the registered hook exactly once.
    let stat = ctx.advance_time(RECLAIM_INTERVAL_NS);
    assert_eq!(stat.reclaimed, 1);
    assert_eq!(ctx.next_reclaim_ns(), Some(RECLAIM_INTERVAL_NS * 2));

    // Dropping inside the entered context unregisters the hook at once.
    drop(pool);
    assert!(!ctx.has_dirty_reclaim());
  }
}

#[test]
fn unbound_adopts_the_opened_handle_once() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let unbound = Unbound::<MockDriver>::open(&driver, Domain::V6, SockType::Dgram, &SockCfg::new())
    .expect("mock opens a handle");
  let _sock = unbound.adopt(&driver).expect("mock adopts its own handle");
}

#[test]
fn unbound_sock_moves_between_thread() {
  assert_send_static::<Unbound<MockDriver>>();

  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let raw = driver
    .sock_open(
      Domain::V4,
      SockType::Stream,
      &SockCfg::new().with_reuse_addr(true),
    )
    .expect("mock opens a handle");

  // The handle crosses to a thread that owns no part of the originating driver.
  let adopted_cnt = thread::spawn(move || {
    let stub = TestDriver::new();
    let bound = Unbound::<TestDriver>::from_raw(raw);
    bound.adopt(&stub).expect("stub adopts the moved handle");
    stub.adopted_cnt.get()
  })
  .join()
  .expect("adopting thread finishes");

  assert_eq!(adopted_cnt, 1);
}

#[test]
fn net_core_shares_pool_across_clone() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let core = NetCore::new(Rc::clone(&driver));
  let copy = core.clone();

  // The driver and the pools share one allocation, so a handle is one pointer.
  const {
    assert!(size_of::<NetCore<MockDriver>>() == size_of::<usize>());
  }
  assert!(Rc::ptr_eq(core.driver_rc(), copy.driver_rc()));
  assert!(Rc::ptr_eq(core.pool_rc(), copy.pool_rc()));
  assert!(!core.pool().is_local_init());

  let buf = copy.pool().alloc_class(SizeClass::K1);
  assert_eq!(buf.cap(), SizeClass::K1.block_size());
  assert!(core.pool().is_local_init());

  // Opening through the core wraps the driver handle the same way.
  core
    .open_unbound(Domain::V4, SockType::Stream, &SockCfg::new())
    .expect("core opens a handle");

  let cfg = NetBufPoolCfg::new().with_driver_buf_cap(NonZeroU16::new(8).unwrap());
  let configured = NetCore::<MockDriver>::with_pool_cfg(Rc::clone(&driver), cfg);
  assert_eq!(configured.pool().cfg().driver_buf_cap().get(), 8);
}

impl NetStdDriver for TestDriver {
  fn sock_from_std_tcp(&self, _sock: TcpStream) -> IoResult<Self::Sock> {
    Err(io::Error::other("stub driver does not adopt std TCP").into())
  }

  fn sock_from_std_udp(&self, _sock: UdpSocket) -> IoResult<Self::Sock> {
    Err(io::Error::other("stub driver does not adopt std UDP").into())
  }
}

/// Builds a ktls key entry for `cipher`.
fn ktls_key(cipher: KtlsCipher) -> KtlsKey {
  KtlsKey {
    version: KtlsVersion::Tls13,
    cipher,
    key: [0x3C; 32],
    iv: [0; 12],
    salt: [0; 4],
    seq: 0,
  }
}

#[test]
fn split_pair_shares_one_guard() {
  let driver = Rc::new(TestDriver::new());
  let (rd, wr) = SockDropGuard::split_pair(NetCore::new(Rc::clone(&driver)), TestSock::new(7));

  // Both shares point at the same guard, so they see one payload.
  assert!(Rc::ptr_eq(&rd, &wr));
  assert_eq!(Rc::strong_count(&rd), 2);
  assert!(Rc::ptr_eq(rd.core().driver_rc(), &driver));
  assert!(Rc::ptr_eq(wr.core().driver_rc(), &driver));
  assert_eq!(rd.sock().fd, 7);
  assert_eq!(wr.sock().fd, 7);

  // The handle stays open while any share is alive and closes with the last.
  drop(rd);
  assert_eq!(driver.drop_call.get(), 0);
  drop(wr);
  assert_eq!(driver.drop_call.get(), 1);
}

#[test]
fn reunite_pair_recovers_shared_payload() {
  let driver = Rc::new(TestDriver::new());
  let (rd, wr) = SockDropGuard::split_pair(NetCore::new(Rc::clone(&driver)), TestSock::new(11));

  let Reunited { core, sock } = SockDropGuard::reunite_pair(rd, wr)
    .ok()
    .expect("matching shares reunite");
  assert!(Rc::ptr_eq(core.driver_rc(), &driver));
  assert_eq!(sock.fd, 11);

  // Reuniting takes the payload out, so the handle is not dropped.
  assert_eq!(driver.drop_call.get(), 0);
}

#[test]
fn reunite_pair_rejects_foreign_share() {
  let driver_a = Rc::new(TestDriver::new());
  let driver_b = Rc::new(TestDriver::new());
  let (rd_a, wr_a) =
    SockDropGuard::split_pair(NetCore::new(Rc::clone(&driver_a)), TestSock::new(1));
  let (rd_b, wr_b) =
    SockDropGuard::split_pair(NetCore::new(Rc::clone(&driver_b)), TestSock::new(2));
  drop(wr_a);
  drop(rd_b);

  let (rd, wr) = SockDropGuard::reunite_pair(rd_a, wr_b)
    .err()
    .expect("shares of two guards do not reunite");

  // Each returned share still owns its own payload intact.
  assert_eq!(Rc::strong_count(&rd), 1);
  assert_eq!(Rc::strong_count(&wr), 1);
  assert!(Rc::ptr_eq(rd.core().driver_rc(), &driver_a));
  assert!(Rc::ptr_eq(wr.core().driver_rc(), &driver_b));
  assert_eq!(rd.sock().fd, 1);
  assert_eq!(wr.sock().fd, 2);
  assert_eq!(driver_a.drop_call.get(), 0);
  assert_eq!(driver_b.drop_call.get(), 0);

  // Dropping them afterwards releases both handles exactly once.
  drop(rd);
  drop(wr);
  assert_eq!(driver_a.drop_call.get(), 1);
  assert_eq!(driver_b.drop_call.get(), 1);
}

#[test]
fn reunite_pair_returns_both_shares_while_an_external_clone_lives() {
  let driver = Rc::new(TestDriver::new());
  let (rd, wr) = SockDropGuard::split_pair(NetCore::new(Rc::clone(&driver)), TestSock::new(31));
  let held = Rc::clone(&rd);

  let (rd, wr) = SockDropGuard::reunite_pair(rd, wr)
    .err()
    .expect("an external share keeps the payload alive");
  assert!(Rc::ptr_eq(&rd, &wr));
  assert_eq!(Rc::strong_count(&rd), 3);

  // The handle stays open until every share is gone.
  drop(held);
  assert_eq!(driver.drop_call.get(), 0);
  drop(rd);
  assert_eq!(driver.drop_call.get(), 0);
  drop(wr);
  assert_eq!(driver.drop_call.get(), 1);
}

#[test]
fn split_guard_forwards_driver_bridge() {
  let driver = Rc::new(TestDriver::new());
  let (rd, wr) = SockDropGuard::split_pair(NetCore::new(Rc::clone(&driver)), TestSock::new(3));

  assert!(Rc::ptr_eq(rd.driver(), &driver));
  assert!(Rc::ptr_eq(wr.driver(), &driver));
  assert_eq!(rd.driver_sock().fd, 3);
  assert_eq!(wr.driver_sock().fd, 3);
  assert!(ptr::eq(rd.driver_sock(), rd.sock()));
  assert!(ptr::eq(wr.driver_sock(), wr.sock()));
}

#[test]
fn split_guard_forwards_ktls_view() {
  let driver = Rc::new(TestDriver::new());
  let guard = Rc::new(SockDropGuard::new(
    NetCore::new(Rc::clone(&driver)),
    TestSock::new(21),
  ));

  assert_eq!(guard.ktls_raw_fd(), Some(21));

  let tx = ktls_key(KtlsCipher::Aes128Gcm);
  let rx = ktls_key(KtlsCipher::Aes256Gcm);
  guard
    .install_ktls(&tx, &rx)
    .expect("stub accepts the key pair");
  assert_eq!(guard.sock().tx_len.get(), 16);
  assert_eq!(guard.sock().rx_len.get(), 32);
}

#[test]
fn ktls_supported_forwards_through_socket_wrappers() {
  let driver = Rc::new(TestDriver::new());
  let core = NetCore::new(Rc::clone(&driver));

  // The owned handle reports the capability of the driver handle.
  let owned = OwnedSock::new(core.clone(), TestSock::new(31));
  assert!(AsKtlsFd::ktls_supported(&owned));

  // A borrowed half forwards the same answer without owning the handle.
  let borrowed = BorrowedHalf::new(&core, owned.sock());
  assert!(AsKtlsFd::ktls_supported(&borrowed));

  // The guard and its owning half both forward through the wrapped handle.
  let guard = Rc::new(SockDropGuard::new(core, TestSock::new(32)));
  assert!(AsKtlsFd::ktls_supported(guard.as_ref()));
  let half = OwnedHalf::new(Rc::clone(&guard));
  assert!(AsKtlsFd::ktls_supported(&half));
}

/// Accept source that yields a scripted sequence of results and connections.
struct ScriptedAcceptor {
  /// Results handed out in order by [`Acceptor::accept_next`].
  step_li: RefCell<VecDeque<IoResult<u16>>>,
}

impl ScriptedAcceptor {
  /// Creates an acceptor that yields `step_li` in order.
  fn new(step_li: Vec<IoResult<u16>>) -> Self {
    Self {
      step_li: RefCell::new(step_li.into()),
    }
  }
}

impl Acceptor for ScriptedAcceptor {
  type Conn = u16;

  async fn accept_next(&self) -> IoResult<u16> {
    self
      .step_li
      .borrow_mut()
      .pop_front()
      .expect("the loop stopped before exhausting the script")
  }
}

/// Drives one future to completion with a no-op waker.
fn run_ready<F: Future>(fut: F) -> F::Output {
  let mut fut = pin!(fut);
  let mut cx = Context::from_waker(Waker::noop());
  for _ in 0..1024 {
    if let Poll::Ready(out) = fut.as_mut().poll(&mut cx) {
      return out;
    }
  }
  panic!("the accept loop did not settle");
}

#[test]
fn accept_loop_retries_a_connection_lost_during_accept() {
  let handled = Rc::new(RefCell::new(Vec::new()));
  let sink = Rc::clone(&handled);
  let acceptor = ScriptedAcceptor::new(vec![
    Err(IoError::from(ErrorKind::ConnectionAborted)),
    Ok(7),
    Err(IoError::from(ErrorKind::InvalidInput)),
  ]);

  let out = run_ready(acceptor.serve(move |conn| {
    let sink = Rc::clone(&sink);
    async move {
      sink.borrow_mut().push(conn);
      Ok(())
    }
  }));

  // The aborted accept is retried, the next connection reaches the handler and
  // only the invalid-input failure ends the listener.
  assert_eq!(*handled.borrow(), [7]);
  assert_eq!(
    out.expect_err("an invalid accept ends the loop").kind(),
    ErrorKind::InvalidInput
  );
}

#[test]
fn local_wake_set_only_polls_woken_slots_and_guards_dropped_slots() {
  let wake_set = LocalWakeSet::new();
  let mut slots = Vec::with_capacity(1000);
  let mut poll_cnt = Vec::with_capacity(1000);
  let mut stored_wakers = Vec::with_capacity(1000);

  for idx in 0..1000 {
    let slot = wake_set.alloc_slot(idx);
    stored_wakers.push(slot.waker().clone());
    slots.push(Some(slot));
    poll_cnt.push(0usize);
  }

  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(driver);
  let rounds = Rc::new(Cell::new(0usize));
  let rounds_ref = Rc::clone(&rounds);
  exec.block_on(async {
    let mut round = 0usize;
    let fut = poll_fn(|cx| {
      wake_set.arm_parent(cx.waker());
      let mut ready = Vec::new();
      wake_set.drain_ready(&mut ready);
      for &idx in &ready {
        if let Some(slot) = slots[idx].as_ref() {
          LocalWakeSet::prepare_poll(slot);
          poll_cnt[idx] += 1;
        }
      }
      round += 1;
      if round == 1 {
        stored_wakers[999].wake_by_ref();
        stored_wakers[999].wake_by_ref();
        Poll::Pending
      } else if round == 2 {
        // Drop slot 0 before waking its cloned waker; stale wake must not enqueue slot 0.
        slots[0] = None;
        stored_wakers[0].wake_by_ref();
        stored_wakers[500].wake_by_ref();
        Poll::Pending
      } else {
        rounds_ref.set(round);
        Poll::Ready(())
      }
    });
    fut.await;
  });

  assert_eq!(rounds.get(), 3);
  assert_eq!(poll_cnt[0], 0, "dropped slot must ignore stale wake");
  assert_eq!(poll_cnt[500], 1, "woken slot 500 must be polled once");
  assert_eq!(
    poll_cnt[999], 1,
    "duplicate wakes before poll must coalesce into one poll"
  );
  let total_idle: usize =
    poll_cnt[1..500].iter().sum::<usize>() + poll_cnt[501..999].iter().sum::<usize>();
  assert_eq!(total_idle, 0, "idle slots must never be polled");
}

#[test]
fn local_wake_set_cross_thread_clone_wake_and_drop_is_sound() {
  const WORKER_CNT: usize = 4;
  const ITERS: usize = 1000;

  let wake_set = LocalWakeSet::new();
  let stale_slot = wake_set.alloc_slot(0);
  let stale_waker = stale_slot.waker().clone();
  drop(stale_slot);

  let mut active_slots = Vec::with_capacity(WORKER_CNT);
  let mut done_slots = Vec::with_capacity(WORKER_CNT);
  let mut worker_wakers = Vec::with_capacity(WORKER_CNT);
  let mut done_wakers = Vec::with_capacity(WORKER_CNT);

  for idx in 0..WORKER_CNT {
    let slot = wake_set.alloc_slot(idx + 1);
    let done = wake_set.alloc_slot(100 + idx);
    worker_wakers.push(slot.waker().clone());
    done_wakers.push(done.waker().clone());
    active_slots.push(slot);
    done_slots.push(done);
  }

  let stale_handle = thread::spawn(move || {
    for _ in 0..ITERS {
      let cloned = stale_waker.clone();
      cloned.wake_by_ref();
      cloned.wake();
    }
  });

  let mut handles = Vec::with_capacity(WORKER_CNT + 1);
  handles.push(stale_handle);
  for (waker, done_waker) in worker_wakers.into_iter().zip(done_wakers) {
    handles.push(thread::spawn(move || {
      for _ in 0..ITERS {
        let cloned = waker.clone();
        cloned.wake();
        waker.wake_by_ref();
      }
      drop(waker);
      done_waker.wake();
    }));
  }

  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(driver);
  let active_polls = Rc::new(RefCell::new([0usize; WORKER_CNT]));
  let done_seen = Rc::new(RefCell::new([false; WORKER_CNT]));
  let stale_polls = Rc::new(Cell::new(0usize));

  let active_ref = Rc::clone(&active_polls);
  let done_ref = Rc::clone(&done_seen);
  let stale_ref = Rc::clone(&stale_polls);

  exec.block_on(async move {
    let mut ready = Vec::new();
    poll_fn(|cx| {
      wake_set.arm_parent(cx.waker());
      wake_set.drain_ready(&mut ready);
      for &slot_idx in &ready {
        if slot_idx == 0 {
          stale_ref.set(stale_ref.get() + 1);
        } else if (1..=WORKER_CNT).contains(&slot_idx) {
          let i = slot_idx - 1;
          LocalWakeSet::prepare_poll(&active_slots[i]);
          let mut counts = active_ref.borrow_mut();
          counts[i] += 1;
        } else if (100..100 + WORKER_CNT).contains(&slot_idx) {
          let i = slot_idx - 100;
          LocalWakeSet::prepare_poll(&done_slots[i]);
          done_ref.borrow_mut()[i] = true;
        }
      }
      if done_ref.borrow().iter().all(|&done| done) {
        Poll::Ready(())
      } else {
        Poll::Pending
      }
    })
    .await;
  });

  for handle in handles {
    handle
      .join()
      .expect("worker thread must complete without UB");
  }
  assert_eq!(
    stale_polls.get(),
    0,
    "dropped slot must never become ready from cross-thread wakes"
  );
  assert!(
    active_polls.borrow().iter().all(|&cnt| cnt >= 1),
    "every active slot must be woken at least once across threads"
  );
}
