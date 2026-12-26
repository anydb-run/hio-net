//! Shared accept loops of the stream listeners.
//!
//! A TCP and a Unix listener differ only in how they accept and in what they
//! accept, so the accept-then-handle loops live here once, as the default
//! methods of [`Acceptor`]. [`Acceptor::serve`] keeps the whole flow on the
//! owning core, while [`Acceptor::serve_concurrent`] spawns one local task per
//! accepted connection.

use alloc::rc::Rc;
use core::{
  cell::{Cell, RefCell},
  future::{Future, poll_fn},
  task::{Poll, Waker},
  time::Duration,
};

use hio_exec::{sleep, try_spawn_local};
use hio_trait::{ErrorKind, IoError, IoResult};

/// Default connection backlog of the convenience listener constructors.
pub const DEFAULT_BACKLOG: i32 = 1024;

/// Default upper bound on concurrent in-flight connection tasks per listener.
pub const DEFAULT_MAX_CONCURRENT: usize = 1024;

/// Single-core semaphore gate capping concurrent spawned handler tasks.
struct ConcurrencyGate {
  avail: Cell<usize>,
  waiter: RefCell<Option<Waker>>,
}

/// Clears a pending waiter slot if acquisition is cancelled before completion.
struct WaitClear<'a>(&'a ConcurrencyGate);

impl Drop for WaitClear<'_> {
  fn drop(&mut self) {
    self.0.waiter.borrow_mut().take();
  }
}

/// Permit guard that releases one concurrency slot on task completion, error,
/// or cancellation.
struct PermitGuard {
  gate: Rc<ConcurrencyGate>,
}

impl Drop for PermitGuard {
  fn drop(&mut self) {
    self.gate.avail.set(self.gate.avail.get() + 1);
    if let Some(waker) = self.gate.waiter.borrow_mut().take() {
      waker.wake();
    }
  }
}

impl ConcurrencyGate {
  /// Creates a gate admitting up to `max_concurrent` active handler tasks.
  fn new(max_concurrent: usize) -> Self {
    Self {
      avail: Cell::new(max_concurrent),
      waiter: RefCell::new(None),
    }
  }

  /// Waits until one concurrency permit is available and returns its RAII guard.
  async fn acquire(gate: &Rc<Self>) -> PermitGuard {
    let _clear = WaitClear(gate);
    poll_fn(|cx| {
      let avail = gate.avail.get();
      if avail > 0 {
        gate.avail.set(avail - 1);
        gate.waiter.borrow_mut().take();
        Poll::Ready(PermitGuard {
          gate: Rc::clone(gate),
        })
      } else {
        let mut slot = gate.waiter.borrow_mut();
        if !slot.as_ref().is_some_and(|w| w.will_wake(cx.waker())) {
          *slot = Some(cx.waker().clone());
        }
        Poll::Pending
      }
    })
    .await
  }
}

/// Pause before accepting again after the kernel ran out of descriptors or
/// buffers.
const ACCEPT_BACKOFF: Duration = Duration::from_millis(10);

/// Returns whether a raw OS error inside [`ErrorKind::Other`] represents a
/// transient resource or handshake failure that should back off and retry.
///
/// Uses a strict fail-closed allowlist so permanent handle errors such as
/// `EBADF`, `ENOTSOCK`, `EFAULT`, `ESHUTDOWN`, or code-less `ErrorKind::Other`
/// immediately end the accept loop.
const fn is_transient_accept_os_code(code: i32) -> bool {
  #[cfg(any(target_os = "linux", target_os = "android"))]
  {
    // `ENFILE` (23), `EMFILE` (24), `EPROTO` (71), `ENOBUFS` (105).
    matches!(code, 23 | 24 | 71 | 105)
  }
  #[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "watchos",
    target_os = "visionos",
  ))]
  {
    // `ENFILE` (23), `EMFILE` (24), `ENOBUFS` (55), `EPROTO` (100).
    matches!(code, 23 | 24 | 55 | 100)
  }
  #[cfg(target_os = "freebsd")]
  {
    // `ENFILE` (23), `EMFILE` (24), `ENOBUFS` (55), `EPROTO` (92).
    matches!(code, 23 | 24 | 55 | 92)
  }
  #[cfg(any(target_os = "netbsd", target_os = "openbsd", target_os = "dragonfly"))]
  {
    // `ENFILE` (23), `EMFILE` (24), `ENOBUFS` (55).
    matches!(code, 23 | 24 | 55)
  }
  #[cfg(windows)]
  {
    // `WSAEMFILE` (10024), `WSAENOBUFS` (10055).
    matches!(code, 10024 | 10055)
  }
  #[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "watchos",
    target_os = "visionos",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly",
    windows,
  )))]
  {
    let _ = code;
    false
  }
}

/// Waits out a failed accept that did not invalidate the listener.
///
/// A connection aborted or reset before it reached the accept queue is gone,
/// not the listener. Running out of descriptors or buffers is temporary and
/// backs off so the holders can release one. Any unrecognized `ErrorKind::Other`
/// or fatal handle failure (including `EBADF`, `ENOTSOCK`, `EFAULT`, and
/// `ESHUTDOWN`) ends the loop immediately.
pub async fn retry_accept(err: IoError) -> IoResult<()> {
  match err.kind() {
    ErrorKind::ConnectionAborted
    | ErrorKind::ConnectionReset
    | ErrorKind::Interrupted
    | ErrorKind::WouldBlock => Ok(()),
    ErrorKind::OutOfMemory => {
      sleep(ACCEPT_BACKOFF).await;
      Ok(())
    }
    ErrorKind::Other if err.raw_os_error().is_some_and(is_transient_accept_os_code) => {
      sleep(ACCEPT_BACKOFF).await;
      Ok(())
    }
    _ => Err(err),
  }
}

/// Accepts one connection, retrying the failures that do not invalidate the
/// listener.
async fn accept_retry<A: Acceptor>(acceptor: &A) -> IoResult<A::Conn> {
  loop {
    match acceptor.accept_next().await {
      Ok(conn) => return Ok(conn),
      Err(err) => retry_accept(err).await?,
    }
  }
}

/// Source of accepted connections consumed by the shared accept loops.
pub trait Acceptor: Sized {
  /// Connection handed to the handler.
  type Conn;

  /// Waits for one connection.
  fn accept_next(&self) -> impl Future<Output = IoResult<Self::Conn>>;

  /// Accepts connections and runs `handler` on this core for each of them.
  ///
  /// A handler failure closes only the connection it was handed: the failure is
  /// dropped and the loop keeps accepting, so one bad exchange can never stop
  /// the listener. A failed accept ends the loop only when it names the
  /// listening handle; a connection lost during accept is retried. A caller
  /// that needs the handler failures uses [`Acceptor::serve_with`].
  ///
  /// # Errors
  ///
  /// Returns the accept error.
  fn serve<F>(self, mut handler: F) -> impl Future<Output = IoResult<()>>
  where
    F: AsyncFnMut(Self::Conn) -> IoResult<()>,
  {
    async move {
      loop {
        let conn = accept_retry(&self).await?;
        let _ = handler(conn).await;
      }
    }
  }

  /// Accepts connections and reports every handler failure to `on_err`.
  ///
  /// The accept contract matches [`Acceptor::serve`], and `on_err` runs on the
  /// core that handled the connection, so a counter, a metric or a log sink
  /// needs no synchronization.
  ///
  /// # Errors
  ///
  /// Returns the accept error.
  fn serve_with<F, E>(self, mut handler: F, mut on_err: E) -> impl Future<Output = IoResult<()>>
  where
    F: AsyncFnMut(Self::Conn) -> IoResult<()>,
    E: FnMut(IoError),
  {
    async move {
      loop {
        let conn = accept_retry(&self).await?;
        if let Err(err) = handler(conn).await {
          on_err(err);
        }
      }
    }
  }

  /// Accepts connections and spawns up to `DEFAULT_MAX_CONCURRENT` (1024)
  /// local tasks at a time.
  ///
  /// Every accepted connection is handled by an independent task on this core,
  /// so a slow handler does not delay the accept loop while backpressure at the
  /// concurrency ceiling bounds in-flight tasks and buffers. A spawn failure
  /// ends the loop and is returned; handler errors are confined to their own
  /// task.
  ///
  /// # Errors
  ///
  /// Returns the accept error or the executor spawn error.
  fn serve_concurrent<F>(self, handler: F) -> impl Future<Output = IoResult<()>>
  where
    Self::Conn: 'static,
    F: AsyncFn(Self::Conn) -> IoResult<()> + 'static,
  {
    self.serve_concurrent_with_limit(DEFAULT_MAX_CONCURRENT, handler)
  }

  /// Accepts connections and spawns up to `max_concurrent` local tasks at a
  /// time.
  ///
  /// A permit is acquired before each `accept_next`, so excess connections stay
  /// in the kernel accept queue rather than spawning unbounded tasks. The
  /// permit is released via RAII when the handler finishes, fails, or is
  /// cancelled.
  ///
  /// # Errors
  ///
  /// Returns [`ErrorKind::InvalidInput`] when `max_concurrent == 0`, the accept
  /// error, or the executor spawn error.
  fn serve_concurrent_with_limit<F>(
    self,
    max_concurrent: usize,
    handler: F,
  ) -> impl Future<Output = IoResult<()>>
  where
    Self::Conn: 'static,
    F: AsyncFn(Self::Conn) -> IoResult<()> + 'static,
  {
    async move {
      if max_concurrent == 0 {
        return Err(IoError::new(ErrorKind::InvalidInput));
      }
      let handler = Rc::new(handler);
      let gate = Rc::new(ConcurrencyGate::new(max_concurrent));
      loop {
        let permit = ConcurrencyGate::acquire(&gate).await;
        let conn = accept_retry(&self).await?;
        let handler = Rc::clone(&handler);
        try_spawn_local(async move {
          let _permit = permit;
          let res = (*handler)(conn).await;
          drop(_permit);
          res
        })?;
      }
    }
  }
}
