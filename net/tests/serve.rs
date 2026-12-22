//! Behaviour of the shared accept loops: a handler failure closes only its own
//! connection and never ends the accept loop.

use std::{
  cell::{Cell, RefCell},
  collections::VecDeque,
  future::{Future, poll_fn},
  task::Poll,
};

use hio_net::Acceptor;
use hio_test_support::block_on;
use hio_trait::{ErrorKind, IoError, IoResult};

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
