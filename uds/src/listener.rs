//! Local listener with a share-nothing accept loop.
//!
//! A listener owns one bound handle and hands every accepted connection to the
//! caller. The accept-then-handle loops are the [`Acceptor`] default methods:
//! `serve` keeps the whole flow on the owning core with no boxing, while
//! `serve_concurrent` spawns one local task per connection.
//!
//! Stale path handling belongs to the backend: [`UdsDriver::uds_bind`] decides
//! whether an entry at the path may be reclaimed, so this layer never removes a
//! file on its own and cannot delete a live socket or an unrelated file.

use core::future::Future;
use std::path::Path;

use hio_net::{Acceptor, DEFAULT_BACKLOG, NetCore, OwnedSock, Unbound};
use hio_trait::{IntoPathView, IoResult, UdsDriver};

use crate::stream::UnixStream;

/// Bound local socket that accepts incoming connections.
///
/// The handle is linear: dropping the listener closes it through the driver, and
/// [`UnixListener::close`] awaits the driver completion explicitly.
pub struct UnixListener<D: UdsDriver> {
  /// Bound handle, released on drop or through [`UnixListener::close`].
  bound: OwnedSock<D>,
}

impl<D: UdsDriver> UnixListener<D> {
  /// Binds `path` with the default backlog and starts listening.
  ///
  /// # Errors
  ///
  /// Forwards the driver bind or listen failure, including the refusal to
  /// reclaim a live endpoint at `path`.
  pub fn bind(core: NetCore<D>, path: impl AsRef<Path>) -> IoResult<Self> {
    Self::bind_with_backlog(core, path, DEFAULT_BACKLOG)
  }

  /// Binds `path` with an explicit backlog and starts listening.
  ///
  /// # Errors
  ///
  /// Forwards the driver bind or listen failure, including the refusal to
  /// reclaim a live endpoint at `path`.
  pub fn bind_with_backlog(
    core: NetCore<D>,
    path: impl AsRef<Path>,
    backlog: i32,
  ) -> IoResult<Self> {
    let sock = core.driver().uds_bind(path.as_ref().into_path_view())?;
    // The owned wrapper releases the handle when listening fails, so no early
    // return can leak a descriptor.
    let bound = OwnedSock::new(core.clone(), sock);
    core.driver().uds_listen(bound.sock(), backlog)?;
    Ok(Self { bound })
  }

  /// Waits for one connection and returns its unbound handle.
  ///
  /// The handle is still unregistered, so the caller may adopt it on this core
  /// through [`UnixStream::from_unbound`] or move it to another core.
  ///
  /// # Errors
  ///
  /// Forwards the driver accept failure.
  pub async fn accept_unbound(&self) -> IoResult<Unbound<D>> {
    let raw = self
      .bound
      .core()
      .driver()
      .uds_accept_unbound(self.bound.sock())
      .await?;
    Ok(Unbound::from_raw(raw))
  }

  /// Waits for one connection and adopts it on the owning core.
  ///
  /// # Errors
  ///
  /// Forwards the accept failure and the driver adoption failure.
  pub async fn accept(&self) -> IoResult<UnixStream<D>> {
    let unbound = self.accept_unbound().await?;
    UnixStream::from_unbound(self.bound.core().clone(), unbound)
  }

  /// Driver and buffer pool shared by every accepted connection.
  #[inline]
  pub fn net_core(&self) -> &NetCore<D> {
    self.bound.core()
  }

  /// Closes the listener and awaits the driver completion.
  ///
  /// # Errors
  ///
  /// Forwards the driver close failure.
  pub async fn close(self) -> IoResult<()> {
    self.bound.close().await
  }
}

impl<D: UdsDriver> Acceptor for UnixListener<D> {
  type Conn = UnixStream<D>;

  fn accept_next(&self) -> impl Future<Output = IoResult<Self::Conn>> {
    self.accept()
  }
}
