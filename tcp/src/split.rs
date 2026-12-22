//! Borrowed and owned halves of a [`TcpStream`].
//!
//! [`TcpStream::split`] hands out two views that borrow the stream, so
//! splitting allocates nothing and costs no reference count. [`TcpStream::into_split`]
//! hands out two values that each own a share of the handle, which lets two
//! tasks read and write at the same time without a lock or an atomic: the last
//! half dropped closes the descriptor through [`SockDropGuard`].
//!
//! The shared half views of `hio_net` carry the driver and the handle, so this
//! module only adds the receive window and the TCP send path.
//!
//! A read half never holds its receive window across an `.await`, so a
//! cancelled read cannot leave the cell locked. One read and one write may be
//! outstanding at a time: the shared-reference implementations exist so one
//! task can read while another writes, not so two tasks can park on the same
//! direction, because the readiness layer keeps a single waiter per direction.
//!
//! [`AsyncWriteRent::write`] on every half selects zero copy for payloads of
//! at least `SEND_ZC_THRESHOLD` bytes and the plain send path below it.

use std::{net::SocketAddr, rc::Rc};

use hio_net::stream_halves;
use hio_trait::{
  AsDriverSock, AsKtlsFd, AsyncReadManaged, AsyncReadRent, AsyncReadRentVec, AsyncWriteRent,
  AsyncWriteRentVec, BufResult, IoBuf, IoBufMut, IoResult, IoVecBuf, IoVecBufMut, KtlsKey,
  Shutdown, TcpDriver,
};

use crate::stream::{
  RxSlot, TcpStream, consume_pending, drain_pending, fill_window, local_addr_of, peer_addr_of,
  pending_vec_err, recv_managed_of, send_adaptive, shutdown_of, window_pending,
};

/// Emits the address lookups shared by the four TCP halves.
///
/// Every half reaches the registered handle through the same `half` field, so
/// the two lookups are written once instead of four times.
macro_rules! tcp_addr {
  ($($ty:ty),+ $(,)?) => {
    $(
      impl<D: TcpDriver> $ty {
        /// Local address of the connection.
        ///
        /// # Errors
        ///
        /// Reports a failed lookup.
        #[inline]
        pub fn local_addr(&self) -> IoResult<SocketAddr> {
          local_addr_of(self.half.core(), self.half.sock())
        }

        /// Peer address of the connection.
        ///
        /// # Errors
        ///
        /// Reports a failed lookup.
        #[inline]
        pub fn peer_addr(&self) -> IoResult<SocketAddr> {
          peer_addr_of(self.half.core(), self.half.sock())
        }
      }
    )+
  };
}

/// Emits the managed receive shared by the two TCP read halves.
macro_rules! tcp_recv_managed {
  ($($ty:ty),+ $(,)?) => {
    $(
      impl<D: TcpDriver> $ty {
        /// Receives one managed block rented from the core pool.
        ///
        /// # Errors
        ///
        /// Reports an exhausted pool or a failed receive.
        ///
        /// A window left pending by [`AsyncReadManaged::fill_buf`] is not
        /// consulted here, so drain it before mixing the two receive styles.
        pub async fn recv_managed(&self) -> IoResult<D::ManagedBuf> {
          recv_managed_of(self.half.core(), self.half.sock()).await
        }
      }
    )+
  };
}

/// Emits the shut-down path shared by the two TCP write halves.
macro_rules! tcp_shutdown {
  ($($ty:ty),+ $(,)?) => {
    $(
      impl<D: TcpDriver> $ty {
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

impl<D: TcpDriver> ReadHalf<'_, D> {
  /// Drains a pending managed window, then receives into `buf`.
  ///
  /// Once a stream has entered managed receive mode (`self.rx.is_some()`),
  /// reads stay on the managed/multishot path so they never overtake queued
  /// `MultiRecv` buffers inside the driver.
  pub(crate) async fn read_impl<B: IoBufMut>(&mut self, mut buf: B) -> BufResult<usize, B> {
    if let Some(cnt) = drain_pending(self.rx, &mut buf) {
      return (Ok(cnt), buf);
    }
    if self.rx.is_some() {
      if buf.buf_cap() == 0 {
        return (Ok(0), buf);
      }
      match fill_window(self.rx, self.half.core(), self.half.sock()).await {
        Ok([]) => return (Ok(0), buf),
        Ok(_) => {
          let cnt = drain_pending(self.rx, &mut buf).unwrap_or(0);
          return (Ok(cnt), buf);
        }
        Err(err) => return (Err(err), buf),
      }
    }
    self
      .half
      .core()
      .driver()
      .tcp_recv(self.half.sock(), buf)
      .await
  }

  /// Vector receive, rejected while a managed window is still pending.
  pub(crate) async fn read_vec_impl<B: IoVecBufMut>(&mut self, buf: B) -> BufResult<usize, B> {
    if window_pending(self.rx) {
      return (Err(pending_vec_err()), buf);
    }
    self
      .half
      .core()
      .driver()
      .tcp_recv_vec(self.half.sock(), buf)
      .await
  }
}

impl<D: TcpDriver> AsyncReadManaged for ReadHalf<'_, D> {
  async fn fill_buf(&mut self) -> IoResult<&[u8]> {
    fill_window(self.rx, self.half.core(), self.half.sock()).await
  }

  fn consume(&mut self, amt: usize) {
    consume_pending(self.rx, amt);
  }
}

impl<D: TcpDriver> WriteHalf<'_, D> {
  /// Send path that selects zero copy by payload size.
  pub(crate) async fn write_impl<B: IoBuf>(&self, buf: B) -> BufResult<usize, B> {
    send_adaptive(self.half.core().driver(), self.half.sock(), buf).await
  }

  /// Vector send path.
  pub(crate) async fn write_vec_impl<B: IoVecBuf>(&self, buf: B) -> BufResult<usize, B> {
    self
      .half
      .core()
      .driver()
      .tcp_send_vec(self.half.sock(), buf)
      .await
  }
}

impl<D: TcpDriver> OwnedReadHalf<D> {
  /// Shared body of the plain read path, callable through a borrowed half.
  ///
  /// The window slot is taken through the cell instead of `get_mut`, so the
  /// owned and the shared-reference impls run this one body.
  async fn read_shared<B: IoBufMut>(&self, mut buf: B) -> BufResult<usize, B> {
    let pending = {
      let mut rx = self.rx.borrow_mut();
      drain_pending(&mut rx, &mut buf)
    };
    if let Some(cnt) = pending {
      return (Ok(cnt), buf);
    }
    let half = &self.half;
    half.core().driver().tcp_recv(half.sock(), buf).await
  }

  /// Shared body of the vector read path, callable through a borrowed half.
  async fn read_vec_shared<B: IoVecBufMut>(&self, buf: B) -> BufResult<usize, B> {
    if window_pending(&self.rx.borrow()) {
      return (Err(pending_vec_err()), buf);
    }
    let half = &self.half;
    half.core().driver().tcp_recv_vec(half.sock(), buf).await
  }
}

impl<D: TcpDriver> AsyncReadManaged for OwnedReadHalf<D> {
  async fn fill_buf(&mut self) -> IoResult<&[u8]> {
    fill_window(self.rx.get_mut(), self.half.core(), self.half.sock()).await
  }

  fn consume(&mut self, amt: usize) {
    consume_pending(self.rx.get_mut(), amt);
  }
}

impl<D: TcpDriver> OwnedWriteHalf<D> {
  /// Shared body of the send path, callable through a borrowed half.
  ///
  /// The driver is reached through a shared borrow, so the owned and the
  /// shared-reference impls of [`AsyncWriteRent`] run this one body.
  async fn write_shared<B: IoBuf>(&self, buf: B) -> BufResult<usize, B> {
    let half = &self.half;
    send_adaptive(half.core().driver(), half.sock(), buf).await
  }

  /// Shared body of the vector send path, callable through a borrowed half.
  async fn write_vec_shared<B: IoVecBuf>(&self, buf: B) -> BufResult<usize, B> {
    let half = &self.half;
    half.core().driver().tcp_send_vec(half.sock(), buf).await
  }
}

stream_halves! {
  driver = D: TcpDriver;
  stream = TcpStream;
  into = TcpStream::from_window;
  extra = rx: RxSlot<D>;
  ktls = ktls;
  read = read_impl / read_shared;
  read_vec = read_vec_impl / read_vec_shared;
  write = write_impl / write_shared;
  write_vec = write_vec_impl / write_vec_shared;
}

tcp_addr!(
  ReadHalf<'_, D>,
  WriteHalf<'_, D>,
  OwnedReadHalf<D>,
  OwnedWriteHalf<D>
);
tcp_recv_managed!(ReadHalf<'_, D>, OwnedReadHalf<D>);
tcp_shutdown!(WriteHalf<'_, D>, OwnedWriteHalf<D>);
