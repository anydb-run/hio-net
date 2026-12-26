//! Behaviour of the shared accept loops: a handler failure closes only its own
//! connection and never ends the accept loop.

use std::{
  cell::{Cell, RefCell},
  collections::VecDeque,
  future::{Future, pending, poll_fn},
  pin::pin,
  rc::Rc,
  task::{Context, Poll, Waker},
};

use hio_exec::{Executor, JoinHandle, JoinResultExt, now_ns, spawn_local, yield_now};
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

#[test]
fn serve_concurrent_with_limit_caps_inflight_and_releases_on_error() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    // Limit == 0 fails fast with InvalidInput.
    let zero_err = TestAcceptor::new(1)
      .serve_concurrent_with_limit(0, async |_conn| Ok(()))
      .await
      .expect_err("zero concurrency limit must fail");
    assert_eq!(zero_err.kind(), ErrorKind::InvalidInput);

    // Accept up to 5 connections with max_concurrent == 2.
    let gate_open = Rc::new(Cell::new(false));
    let active = Rc::new(Cell::new(0usize));
    let peak = Rc::new(Cell::new(0usize));
    let done = Rc::new(RefCell::new(Vec::new()));
    let accepted = Rc::new(Cell::new(0usize));

    struct CountingAcceptor {
      total: usize,
      accepted: Rc<Cell<usize>>,
    }

    impl Acceptor for CountingAcceptor {
      type Conn = usize;

      fn accept_next(&self) -> impl Future<Output = IoResult<usize>> {
        let accepted = Rc::clone(&self.accepted);
        let total = self.total;
        poll_fn(move |_| {
          let idx = accepted.get();
          accepted.set(idx + 1);
          Poll::Ready(if idx < total {
            Ok(idx)
          } else {
            Err(IoError::new(ErrorKind::InvalidInput))
          })
        })
      }
    }

    let listener = CountingAcceptor {
      total: 5,
      accepted: Rc::clone(&accepted),
    };
    let srv_gate = Rc::clone(&gate_open);
    let srv_active = Rc::clone(&active);
    let srv_peak = Rc::clone(&peak);
    let srv_done = Rc::clone(&done);
    let srv = spawn_local(async move {
      listener
        .serve_concurrent_with_limit(2, move |conn: usize| {
          let gate = Rc::clone(&srv_gate);
          let active = Rc::clone(&srv_active);
          let peak = Rc::clone(&srv_peak);
          let done = Rc::clone(&srv_done);
          async move {
            let now = active.get() + 1;
            active.set(now);
            peak.set(peak.get().max(now));
            while !gate.get() {
              yield_now().await;
            }
            active.set(active.get() - 1);
            done.borrow_mut().push(conn);
            if conn % 2 == 0 {
              Err(IoError::new(ErrorKind::BrokenPipe))
            } else {
              Ok(())
            }
          }
        })
        .await
    });

    for _ in 0..8 {
      yield_now().await;
    }
    // Exactly 2 handlers may run concurrently; the 3rd connection is NOT accepted yet.
    assert_eq!(active.get(), 2);
    assert_eq!(peak.get(), 2);
    assert_eq!(accepted.get(), 2);

    // Open the gate so tasks finish (half with Err, half with Ok) and release permits.
    gate_open.set(true);
    let out = srv.await.expect("serve task join");
    assert_eq!(
      out.expect_err("accept exhaustion ends loop").kind(),
      ErrorKind::InvalidInput
    );
    assert_eq!(active.get(), 0);
    assert_eq!(peak.get(), 2);
    assert_eq!(done.borrow().len(), 5);
  });
}

#[test]
fn serve_concurrent_with_limit_releases_permit_when_loop_or_handler_drops() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    struct DropCountingAcceptor {
      total: usize,
      accepted: Rc<Cell<usize>>,
      stall_after: usize,
    }

    impl Acceptor for DropCountingAcceptor {
      type Conn = usize;

      fn accept_next(&self) -> impl Future<Output = IoResult<usize>> {
        let accepted = Rc::clone(&self.accepted);
        let total = self.total;
        let stall_after = self.stall_after;
        poll_fn(move |_| {
          let idx = accepted.get();
          if idx >= stall_after && idx < total {
            return Poll::Pending;
          }
          accepted.set(idx + 1);
          Poll::Ready(if idx < total {
            Ok(idx)
          } else {
            Err(IoError::new(ErrorKind::InvalidInput))
          })
        })
      }
    }

    // 1. Cancel/drop the accept loop future while it is suspended waiting for a permit
    //    (max_concurrent == 2 saturated), then let in-flight handlers finish cleanly.
    let gate_loop = Rc::new(Cell::new(false));
    let active_loop = Rc::new(Cell::new(0usize));
    let accepted_loop = Rc::new(Cell::new(0usize));
    let completed_loop = Rc::new(Cell::new(0usize));

    let loop_listener = DropCountingAcceptor {
      total: 4,
      accepted: Rc::clone(&accepted_loop),
      stall_after: usize::MAX,
    };
    let h_gate = Rc::clone(&gate_loop);
    let h_active = Rc::clone(&active_loop);
    let h_done = Rc::clone(&completed_loop);
    let srv = spawn_local(async move {
      loop_listener
        .serve_concurrent_with_limit(2, move |_conn: usize| {
          let gate = Rc::clone(&h_gate);
          let active = Rc::clone(&h_active);
          let done = Rc::clone(&h_done);
          async move {
            struct Guard(Rc<Cell<usize>>);
            impl Drop for Guard {
              fn drop(&mut self) {
                self.0.set(self.0.get() - 1);
              }
            }
            active.set(active.get() + 1);
            let _guard = Guard(active);
            while !gate.get() {
              yield_now().await;
            }
            done.set(done.get() + 1);
            Ok(())
          }
        })
        .await
    });

    for _ in 0..8 {
      yield_now().await;
    }
    assert_eq!(active_loop.get(), 2);
    assert_eq!(accepted_loop.get(), 2);

    // Cancel and drop the accept-loop future while suspended inside permit acquisition.
    srv.cancel();
    assert!(srv.await.is_cancelled());

    // Release the two in-flight handlers; their permits drop cleanly after the semaphore waiter cleared.
    gate_loop.set(true);
    for _ in 0..8 {
      yield_now().await;
    }
    assert_eq!(active_loop.get(), 0);
    assert_eq!(completed_loop.get(), 2);
    assert_eq!(accepted_loop.get(), 2);

    // 2. Drop a pinned accept-loop future while it is suspended in `accept_next` holding a permit.
    let accepted_stall = Rc::new(Cell::new(0usize));
    let stall_listener = DropCountingAcceptor {
      total: 4,
      accepted: Rc::clone(&accepted_stall),
      stall_after: 0,
    };
    {
      let mut pinned_loop = pin!(stall_listener.serve_concurrent_with_limit(1, async |_| Ok(())));
      let mut cx = Context::from_waker(Waker::noop());
      assert!(matches!(pinned_loop.as_mut().poll(&mut cx), Poll::Pending));
    }
    assert_eq!(accepted_stall.get(), 0);

    // 3. Cancel a spawned task via JoinHandle::cancel() while max_concurrent == 2 is saturated;
    //    verify the permit is returned so subsequent connections 2 and 3 are accepted and finish.
    let gate_1 = Rc::new(Cell::new(false));
    let active = Rc::new(Cell::new(0usize));
    let peak = Rc::new(Cell::new(0usize));
    let accepted = Rc::new(Cell::new(0usize));
    let completed = Rc::new(RefCell::new(Vec::new()));
    let cancel_slot: Rc<RefCell<Option<JoinHandle<()>>>> = Rc::new(RefCell::new(None));

    let listener = DropCountingAcceptor {
      total: 4,
      accepted: Rc::clone(&accepted),
      stall_after: usize::MAX,
    };
    let s_gate1 = Rc::clone(&gate_1);
    let s_active = Rc::clone(&active);
    let s_peak = Rc::clone(&peak);
    let s_done = Rc::clone(&completed);
    let s_cancel = Rc::clone(&cancel_slot);
    let srv2 = spawn_local(async move {
      listener
        .serve_concurrent_with_limit(2, move |conn: usize| {
          let gate1 = Rc::clone(&s_gate1);
          let active = Rc::clone(&s_active);
          let peak = Rc::clone(&s_peak);
          let done = Rc::clone(&s_done);
          let cancel_slot = Rc::clone(&s_cancel);
          async move {
            struct Guard(Rc<Cell<usize>>);
            impl Drop for Guard {
              fn drop(&mut self) {
                self.0.set(self.0.get() - 1);
              }
            }
            active.set(active.get() + 1);
            peak.set(peak.get().max(active.get()));
            let _guard = Guard(active);
            if conn == 0 {
              let child = spawn_local(pending::<()>());
              *cancel_slot.borrow_mut() = Some(child);
              while cancel_slot
                .borrow()
                .as_ref()
                .is_some_and(|h| !h.is_finished())
              {
                yield_now().await;
              }
              return Err(IoError::new(ErrorKind::Interrupted));
            }
            if conn == 1 {
              while !gate1.get() {
                yield_now().await;
              }
            }
            done.borrow_mut().push(conn);
            Ok(())
          }
        })
        .await
    });

    for _ in 0..8 {
      yield_now().await;
    }
    assert_eq!(active.get(), 2);
    assert_eq!(accepted.get(), 2);

    // Externally cancel the spawned work for conn 0; its handler drops its permit
    // and the live loop accepts and completes conn 2 while conn 1 stays active.
    if let Some(child) = cancel_slot.borrow().as_ref() {
      child.cancel();
    }
    for _ in 0..8 {
      yield_now().await;
    }
    assert!(
      accepted.get() >= 3,
      "releasing conn 0 permit must admit conn 2, accepted={}",
      accepted.get()
    );
    assert!(peak.get() <= 2);

    gate_1.set(true);
    let srv2_res = srv2.await;
    assert!(matches!(
      srv2_res,
      Ok(Err(ref err)) if err.kind() == ErrorKind::InvalidInput
    ));
    for _ in 0..8 {
      yield_now().await;
    }
    assert_eq!(active.get(), 0);
    assert_eq!(peak.get(), 2);
    assert_eq!(*completed.borrow(), [2, 3, 1]);
  });
}
