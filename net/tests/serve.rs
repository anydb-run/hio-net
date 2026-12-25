//! Behaviour of the shared accept loops: a handler failure closes only its own
//! connection and never ends the accept loop.

use std::{
  cell::{Cell, RefCell},
  collections::VecDeque,
  future::{Future, poll_fn},
  rc::Rc,
  task::Poll,
};

use hio_exec::{Executor, now_ns};
use hio_mock::MockDriver;
use hio_net::{Acceptor, retry_accept};
use hio_test_support::block_on;
use hio_trait::{DriverCfg, ErrorKind, IoError, IoResult};

/// Acceptor that yields `total` connections and then fails forever.
struct TestAcceptor {
  /// Connections handed out before the accept failure.
  total: usize,
  /// Index of the next connection.
  next: Cell<usize>,
}

impl TestAcceptor {
  /// Builds an acceptor of `total` connections.
  fn new(total: usize) -> Self {
    Self {
      total,
      next: Cell::new(0),
    }
  }
}

impl Acceptor for TestAcceptor {
  type Conn = usize;

  fn accept_next(&self) -> impl Future<Output = IoResult<usize>> {
    let idx = self.next.get();
    self.next.set(idx + 1);
    poll_fn(move |_| {
      Poll::Ready(if idx < self.total {
        Ok(idx)
      } else {
        Err(IoError::new(ErrorKind::InvalidInput))
      })
    })
  }
}

/// Acceptor that yields a scripted sequence of accept outcomes.
struct ScriptAcceptor {
  /// Outcomes handed out in order; an exhausted script fails the accept.
  script: RefCell<VecDeque<IoResult<usize>>>,
}

impl ScriptAcceptor {
  fn new(script: impl IntoIterator<Item = IoResult<usize>>) -> Self {
    Self {
      script: RefCell::new(script.into_iter().collect()),
    }
  }
}

impl Acceptor for ScriptAcceptor {
  type Conn = usize;

  fn accept_next(&self) -> impl Future<Output = IoResult<usize>> {
    let next = self
      .script
      .borrow_mut()
      .pop_front()
      .unwrap_or_else(|| Err(IoError::new(ErrorKind::InvalidInput)));
    poll_fn(move |_| Poll::Ready(next))
  }
}

#[test]
fn serve_keeps_accepting_after_a_handler_error() {
  let listener = TestAcceptor::new(4);
  let seen = RefCell::new(Vec::new());
  let out = block_on(listener.serve(async |conn: usize| {
    seen.borrow_mut().push(conn);
    Err::<(), IoError>(IoError::new(ErrorKind::BrokenPipe))
  }));
  // Every connection reached the handler, and only the accept failure ended
  // the loop.
  assert_eq!(*seen.borrow(), [0, 1, 2, 3]);
  assert_eq!(
    out.expect_err("accept failure ends the loop").kind(),
    ErrorKind::InvalidInput
  );
}

#[test]
fn serve_with_reports_every_handler_error() {
  let listener = TestAcceptor::new(3);
  let err_cnt = Cell::new(0usize);
  let out = block_on(listener.serve_with(
    async |_conn: usize| Err::<(), IoError>(IoError::new(ErrorKind::UnexpectedEof)),
    |_err| err_cnt.set(err_cnt.get() + 1),
  ));
  assert_eq!(err_cnt.get(), 3);
  assert_eq!(
    out.expect_err("accept failure ends the loop").kind(),
    ErrorKind::InvalidInput
  );
}

#[test]
fn serve_ends_after_a_closed_listener() {
  let listener = ScriptAcceptor::new([Err(IoError::closed())]);
  let out = block_on(listener.serve(async |_conn: usize| Ok(())));
  assert_eq!(
    out.expect_err("a closed listener ends the loop").kind(),
    ErrorKind::Other
  );
}

#[test]
fn serve_retries_an_aborted_connection() {
  let listener = ScriptAcceptor::new([Err(IoError::new(ErrorKind::ConnectionAborted)), Ok(7)]);
  let seen = Cell::new(usize::MAX);
  let out = block_on(listener.serve(async |conn: usize| {
    seen.set(conn);
    Ok(())
  }));
  assert_eq!(seen.get(), 7);
  assert_eq!(
    out.expect_err("accept failure ends the loop").kind(),
    ErrorKind::InvalidInput
  );
}

#[cfg(any(target_os = "linux", target_os = "android"))]
const fn test_os_codes() -> (i32, i32, i32, i32, i32, i32) {
  // (ENOTSOCK, EFAULT, ESHUTDOWN, EMFILE, ENFILE, ENOBUFS)
  (88, 14, 108, 24, 23, 105)
}

#[cfg(any(
  target_os = "macos",
  target_os = "ios",
  target_os = "tvos",
  target_os = "watchos",
  target_os = "visionos",
  target_os = "freebsd",
  target_os = "netbsd",
  target_os = "openbsd",
  target_os = "dragonfly",
))]
const fn test_os_codes() -> (i32, i32, i32, i32, i32, i32) {
  (38, 14, 58, 24, 23, 55)
}

#[cfg(windows)]
const fn test_os_codes() -> (i32, i32, i32, i32, i32, i32) {
  (10038, 10014, 10058, 10024, 10024, 10055)
}

#[test]
fn retry_accept_fails_closed_on_permanent_other_and_sleeps_only_on_transient() {
  const ACCEPT_BACKOFF_NS: u64 = 10_000_000;
  let (enotsock, efault, eshutdown, emfile, enfile, enobufs) = test_os_codes();
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    // 1. Permanent `Other` errors must return Err immediately without sleeping.
    for fatal_err in [
      IoError::from_os(ErrorKind::Other, enotsock),
      IoError::from_os(ErrorKind::Other, efault),
      IoError::from_os(ErrorKind::Other, eshutdown),
      IoError::closed(),
      IoError::new(ErrorKind::Other),
    ] {
      let t0 = now_ns();
      let res = retry_accept(fatal_err).await;
      let elapsed = now_ns().saturating_sub(t0);
      assert!(
        res.is_err(),
        "permanent error {fatal_err:?} must not be retried"
      );
      assert!(
        elapsed < ACCEPT_BACKOFF_NS,
        "permanent error {fatal_err:?} slept {elapsed}ns unexpectedly"
      );
    }

    // 2. Transient peer/signal errors retry immediately without sleeping.
    for kind in [
      ErrorKind::ConnectionAborted,
      ErrorKind::ConnectionReset,
      ErrorKind::Interrupted,
      ErrorKind::WouldBlock,
    ] {
      let t0 = now_ns();
      retry_accept(IoError::new(kind))
        .await
        .expect("transient kind must retry");
      assert!(now_ns().saturating_sub(t0) < ACCEPT_BACKOFF_NS);
    }

    // 3. Explicit transient resource exhaustion errors back off for ACCEPT_BACKOFF and retry.
    for backoff_err in [
      IoError::from_os(ErrorKind::Other, emfile),
      IoError::from_os(ErrorKind::Other, enfile),
      IoError::from_os(ErrorKind::Other, enobufs),
      IoError::new(ErrorKind::OutOfMemory),
    ] {
      let t0 = now_ns();
      retry_accept(backoff_err)
        .await
        .expect("resource exhaustion error must back off and retry");
      let elapsed = now_ns().saturating_sub(t0);
      assert!(
        elapsed >= ACCEPT_BACKOFF_NS,
        "backoff error {backoff_err:?} did not sleep full backoff ({elapsed}ns)"
      );
    }

    // 4. Acceptor::serve exits immediately on ENOTSOCK without touching subsequent connections.
    let listener = ScriptAcceptor::new([Err(IoError::from_os(ErrorKind::Other, enotsock)), Ok(9)]);
    let seen = Cell::new(0usize);
    let out = listener
      .serve(async |conn: usize| {
        seen.set(conn);
        Ok(())
      })
      .await;
    assert_eq!(seen.get(), 0);
    let err = out.expect_err("ENOTSOCK must exit Acceptor::serve");
    assert_eq!(err.kind(), ErrorKind::Other);
    assert_eq!(err.raw_os_error(), Some(enotsock));
  });
}
