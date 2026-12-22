//! Borrowed and owned halves of a [`UnixStream`].
//!
//! [`UnixStream::split`] hands out two views that borrow the stream, so
//! splitting allocates nothing and costs no reference count.
//! [`UnixStream::into_split`] hands out two values that each own a share of the
//! handle, which lets two tasks read and write at the same time without a lock
//! or an atomic: the last half dropped closes the descriptor through
//! [`SockDropGuard`].
//!
//! The shared half views of `hio_net` carry the driver and the handle, so this
//! module only adds the local receive and send path. One read and one write may
//! be outstanding at a time. The shared-reference implementations of the owned
//! halves exist so one task can read while another writes, not so two tasks can
//! park on the same direction, because the readiness layer keeps a single waiter
//! per direction.

use std::rc::Rc;

use hio_net::stream_halves;
use hio_trait::{
  AsDriverSock, AsyncReadRent, AsyncWriteRent, BufResult, IoBuf, IoBufMut, IoResult, Shutdown,
  UdsDriver,
};

use crate::stream::{UnixStream, shutdown_of};

/// Emits the shut-down path shared by the four UDS halves.
macro_rules! uds_shutdown {
  ($($ty:ty),+ $(,)?) => {
    $(
      impl<D: UdsDriver> $ty {
        /// Half-closes or fully closes the connection.
        ///
        /// # Errors
        ///
        /// Reports a failed shut-down call.
        pub async fn shutdown(&self, how: Shutdown) -> IoResult<()> {
          let half = &self.half;
          shutdown_of(half.core(), half.sock(), how).await
        }
      }
    )+
  };
}

impl<D: UdsDriver> ReadHalf<'_, D> {
  /// Receives into `buf` through the local socket.
  pub(crate) async fn read_impl<B: IoBufMut>(&mut self, buf: B) -> BufResult<usize, B> {
    self
      .half
      .core()
      .driver()
      .uds_recv(self.half.sock(), buf)
      .await
  }
}

impl<D: UdsDriver> WriteHalf<'_, D> {
  /// Sends `buf` through the local socket.
  pub(crate) async fn write_impl<B: IoBuf>(&self, buf: B) -> BufResult<usize, B> {
    self
      .half
      .core()
      .driver()
      .uds_send(self.half.sock(), buf)
      .await
  }
}

impl<D: UdsDriver> OwnedReadHalf<D> {
  /// Shared body of the plain read path, callable through a borrowed half.
  ///
  /// The driver is reached through a shared borrow, so the owned and the
  /// shared-reference impls of [`AsyncReadRent`] run this one body.
  async fn read_shared<B: IoBufMut>(&self, buf: B) -> BufResult<usize, B> {
    let half = &self.half;
    half.core().driver().uds_recv(half.sock(), buf).await
  }
}

impl<D: UdsDriver> OwnedWriteHalf<D> {
  /// Shared body of the plain send path, callable through a borrowed half.
  ///
  /// The driver is reached through a shared borrow, so the owned and the
  /// shared-reference impls of [`AsyncWriteRent`] run this one body.
  async fn write_shared<B: IoBuf>(&self, buf: B) -> BufResult<usize, B> {
    let half = &self.half;
    half.core().driver().uds_send(half.sock(), buf).await
  }
}

stream_halves! {
  driver = D: UdsDriver;
  stream = UnixStream;
  into = UnixStream::from_raw_sock;
  read = read_impl / read_shared;
  write = write_impl / write_shared;
}

uds_shutdown!(
  ReadHalf<'_, D>,
  WriteHalf<'_, D>,
  OwnedReadHalf<D>,
  OwnedWriteHalf<D>
);
