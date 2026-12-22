//! Connected local stream over the path-addressed [`UdsDriver`] contract.
//!
//! The stream owns one registered handle and delegates every byte to the
//! driver, so no platform descriptor, address structure or conditional
//! compilation reaches this module. One read and one write may be outstanding
//! at a time; both directions run at once through [`UnixStream::split`] or
//! [`UnixStream::into_split`], but the readiness layer keeps a single waiter per
//! direction.
//!
//! Closing is linear: [`UnixStream::close`] awaits the driver completion, while
//! the destructor releases the handle synchronously through
//! [`UdsDriver::sock_drop`], so dropping a stream never leaks the descriptor and
//! never needs a running core.

use std::{path::Path, rc::Rc};

use hio_net::{NetCore, OwnedSock, SockDropGuard, Unbound};
use hio_trait::{
  AsDriverSock, AsyncReadRent, AsyncWriteRent, BufResult, IntoPathView, IoBuf, IoBufMut, IoResult,
  Shutdown, UdsDriver, UdsHandlePassDriver,
};

use crate::split::{OwnedReadHalf, OwnedWriteHalf, ReadHalf, WriteHalf};

/// Connected Unix domain stream.
///
/// The value holds one driver handle and the core that owns it; a released
/// handle is only reachable while the value is being consumed by
/// [`UnixStream::close`] or by its destructor.
pub struct UnixStream<D: UdsDriver> {
  /// Registered handle together with the core that drives it.
  sock: OwnedSock<D>,
}

impl<D: UdsDriver> UnixStream<D> {
  /// Wraps an already registered handle.
  #[inline]
  pub(crate) fn from_raw_sock(core: NetCore<D>, sock: D::Sock) -> Self {
    Self {
      sock: OwnedSock::new(core, sock),
    }
  }

  /// Connects to the local endpoint at `path`.
  ///
  /// # Errors
  ///
  /// Forwards the path encoding, open, adopt and connect failure of the
  /// driver.
  pub async fn connect(core: NetCore<D>, path: impl AsRef<Path>) -> IoResult<Self> {
    let sock = core
      .driver()
      .uds_connect(path.as_ref().into_path_view())
      .await?;
    Ok(Self::from_raw_sock(core, sock))
  }

  /// Registers an unbound handle, such as one produced by
  /// [`crate::UnixListener::accept_unbound`].
  ///
  /// # Errors
  ///
  /// Reports a backend that rejects the handle.
  pub fn from_unbound(core: NetCore<D>, unbound: Unbound<D>) -> IoResult<Self> {
    let sock = unbound.adopt(core.driver())?;
    Ok(Self::from_raw_sock(core, sock))
  }

  /// Driver and buffer pools of the owning core.
  #[inline]
  pub fn net_core(&self) -> &NetCore<D> {
    self.sock.core()
  }

  /// Half-closes or fully closes the connection.
  ///
  /// # Errors
  ///
  /// Reports a failed shut-down call.
  pub async fn shutdown(&self, how: Shutdown) -> IoResult<()> {
    shutdown_of(self.sock.core(), self.sock.sock(), how).await
  }

  /// Closes the handle and waits for the completion.
  ///
  /// # Errors
  ///
  /// Reports a failed close; the handle is released either way.
  pub async fn close(self) -> IoResult<()> {
    self.sock.close().await
  }

  /// Sends `buf` together with every handle in `handle_li` within one message.
  ///
  /// On Windows the peer duplicates the handles out of this process, so they
  /// must stay open until the peer reports the frame received; Unix installs
  /// its own descriptors during the receive and needs nothing extra.
  ///
  /// # Errors
  ///
  /// Returns a released handle or the transport failure beside the untouched
  /// buffer.
  pub async fn send_with_handle<B: IoBuf>(
    &self,
    buf: B,
    handle_li: &[D::RawHandle],
  ) -> BufResult<usize, B>
  where
    D: UdsHandlePassDriver,
  {
    self
      .sock
      .core()
      .driver()
      .uds_send_with_handle(self.sock.sock(), buf, handle_li)
      .await
  }

  /// Receives payload bytes into `buf` and appends transferred handles to
  /// `out_handle_li`.
  ///
  /// Every appended handle is new to this process: received through
  /// `SCM_RIGHTS` on Unix and duplicated out of the sender's handle table on
  /// Windows. A frame naming a handle this side cannot obtain is rejected as
  /// invalid data and appends nothing.
  ///
  /// # Errors
  ///
  /// Returns a released handle or the transport failure beside the untouched
  /// buffer.
  pub async fn recv_with_handle<B: IoBufMut>(
    &self,
    buf: B,
    out_handle_li: &mut Vec<D::RawHandle>,
  ) -> BufResult<usize, B>
  where
    D: UdsHandlePassDriver,
  {
    self
      .sock
      .core()
      .driver()
      .uds_recv_with_handle(self.sock.sock(), buf, out_handle_li)
      .await
  }

  /// Splits the stream into borrowed halves without allocating.
  pub fn split(&mut self) -> (ReadHalf<'_, D>, WriteHalf<'_, D>) {
    (
      ReadHalf::new(self.sock.core(), self.sock.sock()),
      WriteHalf::new(self.sock.core(), self.sock.sock()),
    )
  }

  /// Splits the stream into two independently owned halves.
  ///
  /// The shared guard closes the handle once the last half is dropped.
  pub fn into_split(self) -> (OwnedReadHalf<D>, OwnedWriteHalf<D>) {
    let (core, sock) = self.sock.into_parts();
    let (rd_guard, wr_guard) = SockDropGuard::split_pair(core, sock);
    (OwnedReadHalf::new(rd_guard), OwnedWriteHalf::new(wr_guard))
  }
}

/// Half-closes or fully closes a Unix-domain connection.
///
/// One body serves the whole stream and every split half.
pub(crate) async fn shutdown_of<D: UdsDriver>(
  core: &NetCore<D>,
  sock: &D::Sock,
  how: Shutdown,
) -> IoResult<()> {
  core.driver().uds_shutdown(sock, how).await
}

impl<D: UdsDriver> AsyncReadRent for UnixStream<D> {
  async fn read<B: IoBufMut>(&mut self, buf: B) -> BufResult<usize, B> {
    self.split().0.read_impl(buf).await
  }
}

impl<D: UdsDriver> AsyncWriteRent for UnixStream<D> {
  async fn write<B: IoBuf>(&mut self, buf: B) -> BufResult<usize, B> {
    self.split().1.write_impl(buf).await
  }

  async fn flush(&mut self) -> IoResult<()> {
    Ok(())
  }

  async fn shutdown(&mut self) -> IoResult<()> {
    self.split().1.shutdown(Shutdown::Write).await
  }
}

impl<D: UdsDriver> AsDriverSock<D> for UnixStream<D> {
  #[inline]
  fn driver(&self) -> &Rc<D> {
    self.sock.driver()
  }

  #[inline]
  fn driver_sock(&self) -> &D::Sock {
    self.sock.driver_sock()
  }
}
