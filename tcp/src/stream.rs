//! Connected TCP stream: managed receives and a send path that selects zero
//! copy for large payloads, all on a compact state that keeps an idle
//! connection under 128 bytes.
//!
//! The stream never pre-allocates a kernel buffer. Plain reads borrow the
//! caller's buffer, and [`TcpStream::recv_managed`] rents a block from the
//! driver pool only when the caller asks for one. A pending managed window is
//! kept in a small slot beside the handle and is consumed before any later
//! single-buffer read, so the two styles mix without losing a byte. That slot
//! is an empty one-word pointer until a managed receive parks bytes, so a
//! stream that never mixes the styles allocates nothing. A vector read cannot
//! adopt a pending window and reports an error until it is consumed.
//!
//! One read and one write may be outstanding at a time. Both directions can run
//! at once through the halves, but the readiness layer keeps a single waiter per
//! direction, so a second task must not park on the same direction.

use core::ptr::copy_nonoverlapping;
use std::{
  iter::once,
  net::{SocketAddr, TcpStream as StdTcpStream},
  rc::Rc,
  time::Duration,
};

use hio_net::{NetCore, NetError, OwnedSock, SockDropGuard, ToSockAddr, Unbound};
use hio_trait::{
  AsDriverSock, AsKtlsFd, AsyncReadManaged, AsyncReadRent, AsyncReadRentVec, AsyncReadable,
  AsyncWriteRent, AsyncWriteRentVec, BufResult, Domain, ErrorKind, IoBuf, IoBufMut, IoError,
  IoResult, IoVecBuf, IoVecBufMut, KtlsKey, NetDriver, NetExtDriver, NetStdDriver, Shutdown,
  SockCfg, SockKeepAlive, SockType, TcpDriver,
};

use crate::{
  error::TcpError,
  split::{OwnedReadHalf, OwnedWriteHalf, ReadHalf, WriteHalf},
};

/// Payload size from which a send takes the zero-copy path.
///
/// A smaller payload is cheaper to copy into the kernel than to register for a
/// zero-copy completion, so the threshold keeps small frames on the plain path.
const SEND_ZC_THRESHOLD: usize = 16 * 1024;

/// Error reported by a vector read while a managed window is still pending.
#[inline]
pub(crate) fn pending_vec_err() -> IoError {
  IoError::new(ErrorKind::InvalidInput)
}

/// Reports the local address of `sock`.
pub(crate) fn local_addr_of<D: TcpDriver>(
  core: &NetCore<D>,
  sock: &D::Sock,
) -> IoResult<SocketAddr> {
  core.driver().tcp_local_addr(sock)
}

/// Reports the peer address of `sock`.
pub(crate) fn peer_addr_of<D: TcpDriver>(
  core: &NetCore<D>,
  sock: &D::Sock,
) -> IoResult<SocketAddr> {
  core.driver().tcp_peer_addr(sock)
}

/// Sends `buf` through the path its size selects.
pub(crate) async fn send_adaptive<D: TcpDriver, B: IoBuf>(
  driver: &D,
  sock: &D::Sock,
  buf: B,
) -> BufResult<usize, B> {
  if buf.buf_len() >= SEND_ZC_THRESHOLD {
    driver.tcp_send_zc(sock, buf).await
  } else {
    driver.tcp_send(sock, buf).await
  }
}

/// Fills the pending window from `sock` when it is empty, then lends it.
///
/// The window block is allocated on the first call that actually parks bytes,
/// so a stream that only reads and writes borrowed buffers never pays for it.
pub(crate) async fn fill_window<'a, D: TcpDriver>(
  slot: &'a mut RxSlot<D>,
  core: &NetCore<D>,
  sock: &D::Sock,
) -> IoResult<&'a [u8]> {
  if !window_pending(slot) {
    let buf = recv_managed_of(core, sock).await?;
    if buf.buf_len() == 0 {
      return Ok(&[]);
    }
    slot
      .get_or_insert_with(|| Box::new(RxWindow::new()))
      .set_buf(buf);
  }
  Ok(slot.as_ref().map_or(&[], |rx| rx.pending_slice()))
}

/// Pending managed receive window of one stream, allocated on demand.
///
/// A stream keeps this slot empty until a managed receive parks bytes, so an
/// idle connection owns no window block at all.
pub(crate) type RxSlot<D> = Option<Box<RxWindow<D>>>;

/// Owning network core and registered driver socket returned by [`TcpStream::into_raw_sock`].
pub type RawSockParts<D> = (NetCore<D>, <D as NetDriver>::Sock);

/// Whether `slot` still holds bytes a later read must deliver first.
#[inline]
pub(crate) fn window_pending<D: TcpDriver>(slot: &RxSlot<D>) -> bool {
  slot.as_ref().is_some_and(|rx| !rx.is_empty())
}

/// Copies the pending prefix of `slot` into `dst`, returning the byte count.
///
/// Returns `None` when nothing is pending, so a caller falls through to the
/// driver without paying for an empty copy.
#[inline]
pub(crate) fn drain_pending<D: TcpDriver>(
  slot: &mut RxSlot<D>,
  dst: &mut impl IoBufMut,
) -> Option<usize> {
  slot.as_mut().and_then(|rx| rx.try_drain_into(dst))
}

/// Retires `amt` bytes of the pending window of `slot`.
#[inline]
pub(crate) fn consume_pending<D: TcpDriver>(slot: &mut RxSlot<D>, amt: usize) {
  if let Some(rx) = slot.as_mut() {
    rx.consume(amt);
  }
}

/// Pending managed receive window of one stream.
///
/// The buffer is dropped as soon as its last byte is consumed, so an idle
/// connection returns its pooled block instead of pinning it.
pub(crate) struct RxWindow<D: TcpDriver> {
  /// Rented block holding the window, if one is still live.
  buf: Option<D::ManagedBuf>,
  /// Bytes of `buf` already retired.
  pos: usize,
}

impl<D: TcpDriver> RxWindow<D> {
  /// Creates an empty window.
  #[inline]
  pub(crate) const fn new() -> Self {
    Self { buf: None, pos: 0 }
  }

  /// Whether no byte of the window is left.
  #[inline]
  pub(crate) fn is_empty(&self) -> bool {
    match &self.buf {
      Some(buf) => self.pos >= buf.buf_len(),
      None => true,
    }
  }

  /// Bytes of the window that were not retired yet.
  #[inline]
  pub(crate) fn pending_slice(&self) -> &[u8] {
    match &self.buf {
      // `pos` is maintained at or below the visible length by `set_buf` and
      // `consume`.
      Some(buf) => &buf.as_init()[self.pos..],
      None => &[],
    }
  }

  /// Installs a freshly received non-empty block.
  pub(crate) fn set_buf(&mut self, buf: D::ManagedBuf) {
    self.pos = 0;
    self.buf = Some(buf);
  }

  /// Retires `amt` bytes, releasing the block once the window is drained.
  ///
  /// The caller guarantees `amt <=` [`Self::pending_slice`] length.
  pub(crate) fn consume(&mut self, amt: usize) {
    let Some(buf) = &self.buf else {
      return;
    };
    self.pos += amt;
    if self.pos == buf.buf_len() {
      self.buf = None;
      self.pos = 0;
    }
  }

  /// Copies the pending prefix into `dst` when a window is still live.
  ///
  /// Returns `None` when nothing is pending, so a caller falls through to the
  /// driver without paying for an empty copy.
  pub(crate) fn try_drain_into(&mut self, dst: &mut impl IoBufMut) -> Option<usize> {
    if self.is_empty() {
      return None;
    }
    Some(self.drain_into_buf(dst))
  }

  /// Copies the pending prefix into `dst`, replacing its visible prefix.
  ///
  /// Returns how many bytes were copied and retires exactly those bytes. A
  /// `dst` without writable capacity copies nothing and leaves the window
  /// untouched.
  fn drain_into_buf(&mut self, dst: &mut impl IoBufMut) -> usize {
    let src = self.pending_slice();
    // A receive replaces the visible prefix, so the copy starts at the base of
    // the capacity rather than after the bytes the caller left there.
    let cnt = src.len().min(dst.buf_cap());
    if cnt == 0 {
      return 0;
    }
    // SAFETY: `cnt` never exceeds `dst.buf_cap()` or the window length, and the
    // pooled window and the caller's buffer are distinct allocations, so the
    // regions cannot overlap.
    unsafe {
      copy_nonoverlapping(src.as_ptr(), dst.as_uninit().as_mut_ptr().cast::<u8>(), cnt);
    }
    // SAFETY: `cnt` never exceeds `dst.buf_cap()`, and the copy above
    // initialized exactly the first `cnt` bytes.
    unsafe { dst.set_len(cnt) };
    self.consume(cnt);
    cnt
  }
}

impl<D: TcpDriver> Default for RxWindow<D> {
  #[inline]
  fn default() -> Self {
    Self::new()
  }
}

/// Rents one managed block from the driver pool and receives into it.
pub(crate) async fn recv_managed_of<D: TcpDriver>(
  core: &NetCore<D>,
  sock: &D::Sock,
) -> IoResult<D::ManagedBuf> {
  core
    .driver()
    .tcp_recv_managed(sock, core.driver_pool()?)
    .await
}

/// Opens and adopts one fresh stream handle of `domain`.
pub(crate) fn open_stream<D: TcpDriver>(
  core: &NetCore<D>,
  domain: Domain,
  cfg: &SockCfg,
) -> IoResult<D::Sock> {
  core
    .open_unbound(domain, SockType::Stream, cfg)?
    .adopt(core.driver())
}

/// Connects `sock` to `addr`, closing the handle when the connect fails.
pub(crate) async fn connect_sock<D: TcpDriver>(
  core: &NetCore<D>,
  sock: D::Sock,
  addr: SocketAddr,
) -> IoResult<D::Sock> {
  // The owned wrapper closes the handle on a failed connect and when the caller
  // cancels this future mid-await, so no early return can leak a descriptor.
  let owned = OwnedSock::new(core.clone(), sock);
  core.driver().tcp_connect(owned.sock(), addr).await?;
  Ok(owned.into_parts().1)
}

/// Connects `sock` to `addr` and sends `init`, closing on failure.
pub(crate) async fn connect_with_sock<D: TcpDriver, B: IoBuf>(
  core: &NetCore<D>,
  sock: D::Sock,
  addr: SocketAddr,
  init: B,
) -> BufResult<(D::Sock, usize), B> {
  // A failed or cancelled attempt closes the handle through the owned wrapper
  // while the caller's payload still comes back unchanged.
  let owned = OwnedSock::new(core.clone(), sock);
  let (res, buf) = core
    .driver()
    .tcp_connect_with(owned.sock(), addr, init)
    .await;
  match res {
    Ok(sent) => (Ok((owned.into_parts().1, sent)), buf),
    Err(err) => (Err(err), buf),
  }
}

/// Picks the first candidate of `addr_li` that matches `domain`.
///
/// `None` accepts every family; [`TcpSock`](crate::TcpSock) passes its
/// configured domain. A non-empty source where no address belongs to `domain`
/// reports [`TcpError::DomainMismatch`]; only an empty source reports
/// [`TcpError::NoAddr`]. The first candidate and the remaining iterator are
/// separated exactly once.
pub(crate) fn candidates(
  addr_li: impl Iterator<Item = SocketAddr>,
  domain: Option<Domain>,
) -> Result<(SocketAddr, impl Iterator<Item = SocketAddr>), TcpError> {
  let mut li = DomainCand {
    inner: addr_li,
    domain,
    seen: false,
  };
  let Some(first) = li.next() else {
    return Err(if li.seen {
      TcpError::DomainMismatch
    } else {
      TcpError::NoAddr
    });
  };
  Ok((first, li))
}

/// Iterator over the candidates that belong to `domain`.
struct DomainCand<I> {
  /// Address source.
  inner: I,
  /// Required family, or `None` to accept every family.
  domain: Option<Domain>,
  /// Whether the source produced any address at all.
  seen: bool,
}

impl<I: Iterator<Item = SocketAddr>> Iterator for DomainCand<I> {
  type Item = SocketAddr;

  fn next(&mut self) -> Option<SocketAddr> {
    for addr in self.inner.by_ref() {
      self.seen = true;
      if self
        .domain
        .is_none_or(|domain| Domain::from_addr(addr) == domain)
      {
        return Some(addr);
      }
    }
    None
  }
}

/// Tries each candidate in order, optionally connecting and sending `init`.
///
/// One loop serves both connect shapes: `init` present runs the handshake with
/// a first payload and hands the buffer back on every path, while `None` uses
/// the plain connect. The first candidate is guaranteed non-empty by
/// [`candidates`], so the loop always records the real attempt error.
pub(crate) async fn connect_any<D: TcpDriver, B: IoBuf>(
  core: &NetCore<D>,
  opt: &SockCfg,
  first: SocketAddr,
  rest: impl Iterator<Item = SocketAddr>,
  mut init: Option<B>,
) -> (IoResult<(D::Sock, usize)>, Option<B>) {
  let mut last = IoError::from(NetError::EmptyAddr);
  for addr in once(first).chain(rest) {
    let sock = match open_stream(core, Domain::from_addr(addr), opt) {
      Ok(sock) => sock,
      Err(err) => {
        last = err;
        continue;
      }
    };
    let attempt = match init.take() {
      Some(buf) => {
        let (res, back) = connect_with_sock(core, sock, addr, buf).await;
        init = Some(back);
        res
      }
      None => connect_sock(core, sock, addr).await.map(|sock| (sock, 0)),
    };
    match attempt {
      Ok(pair) => return (Ok(pair), init),
      Err(err) => last = err,
    }
  }
  (Err(last), init)
}

/// Connects to the first reachable candidate without a first payload.
///
/// Thin wrapper over [`connect_any`] that drops the unused payload slot, so
/// callers do not name a payload type.
///
/// # Errors
///
/// Returns the last connect failure.
pub(crate) async fn connect_first<D: TcpDriver>(
  core: &NetCore<D>,
  opt: &SockCfg,
  first: SocketAddr,
  rest: impl Iterator<Item = SocketAddr>,
) -> IoResult<D::Sock> {
  let (res, _) = connect_any::<D, Vec<u8>>(core, opt, first, rest, None).await;
  res.map(|(sock, _)| sock)
}

/// Connected TCP stream.
///
/// The value holds no kernel buffer at rest: one shared driver handle, the
/// registered handle and a slot that only owns a receive window once a managed
/// receive parks bytes.
pub struct TcpStream<D: TcpDriver> {
  /// Managed receive window consumed before the next borrowed read.
  ///
  /// Declared before the handle so the window block returns to the pool before
  /// the core that owns that pool can be released.
  rx: RxSlot<D>,
  /// Registered handle together with the core that drives it.
  sock: OwnedSock<D>,
}

impl<D: TcpDriver> TcpStream<D> {
  /// Wraps an already registered handle.
  #[inline]
  pub fn from_raw_sock(core: NetCore<D>, sock: D::Sock) -> Self {
    Self {
      rx: None,
      sock: OwnedSock::new(core, sock),
    }
  }

  /// Wraps an already registered handle together with a pending window.
  #[inline]
  pub(crate) fn from_window(core: NetCore<D>, sock: D::Sock, rx: RxSlot<D>) -> Self {
    Self {
      rx,
      sock: OwnedSock::new(core, sock),
    }
  }

  /// Connects to the first reachable address of `addr`.
  ///
  /// Each attempt opens a fresh socket, so a failed connect never leaves a
  /// half-configured handle behind.
  ///
  /// # Errors
  ///
  /// Returns the last connect failure, or an invalid-input error when the
  /// source produced no address at all.
  pub async fn connect(core: NetCore<D>, addr: impl ToSockAddr) -> IoResult<Self> {
    let (first, rest) = candidates(addr.to_sock_addr()?, None)?;
    let sock = connect_first(&core, &SockCfg::new(), first, rest).await?;
    Ok(Self::from_raw_sock(core, sock))
  }

  /// Connects to `addr` and sends `init` as the first payload.
  ///
  /// # Errors
  ///
  /// Returns the last connect failure together with the untouched buffer, or
  /// an invalid-input error when the source produced no address.
  pub async fn connect_with<B: IoBuf>(
    core: NetCore<D>,
    addr: impl ToSockAddr,
    init: B,
  ) -> BufResult<(Self, usize), B> {
    let (first, rest) = match addr.to_sock_addr().map_err(IoError::from) {
      Ok(addr_li) => match candidates(addr_li, None) {
        Ok(pair) => pair,
        Err(err) => return (Err(err.into()), init),
      },
      Err(err) => return (Err(err), init),
    };
    let (res, buf) = connect_any(&core, &SockCfg::new(), first, rest, Some(init)).await;
    let buf = buf.expect("a with-payload attempt always returns its buffer");
    match res {
      Ok((sock, sent)) => (Ok((Self::from_raw_sock(core, sock), sent)), buf),
      Err(err) => (Err(err), buf),
    }
  }

  /// Takes over a connected standard stream without reopening it.
  ///
  /// # Errors
  ///
  /// Reports a backend that cannot adopt a standard descriptor.
  pub fn from_std(core: NetCore<D>, std_sock: StdTcpStream) -> IoResult<Self>
  where
    D: NetStdDriver,
  {
    let sock = core.driver().sock_from_std_tcp(std_sock)?;
    Ok(Self::from_raw_sock(core, sock))
  }

  /// Whether decrypted or managed bytes are already waiting locally.
  ///
  /// A parked managed window means a read would make progress without touching
  /// the transport, so [`Self::readable`] can answer immediately.
  #[inline]
  pub fn has_buffered_read(&self) -> bool {
    window_pending(&self.rx)
  }

  /// Returns the unread bytes of the pending managed receive window without
  /// consuming or releasing the underlying buffer.
  #[inline]
  pub fn buffered_slice(&self) -> &[u8] {
    self.rx.as_ref().map_or(&[], |rx| rx.pending_slice())
  }

  /// Waits until a read would make progress.
  ///
  /// A buffered window answers at once; otherwise the wait parks on the driver
  /// without consuming a byte.
  ///
  /// # Errors
  ///
  /// Reports a backend that cannot observe readiness.
  pub async fn readable(&self) -> IoResult<()> {
    if self.has_buffered_read() {
      return Ok(());
    }
    self
      .sock
      .core()
      .driver()
      .tcp_readable(self.sock.sock())
      .await
  }

  /// Sets the `TCP_USER_TIMEOUT` value of the connection.
  ///
  /// # Errors
  ///
  /// Reports a backend that cannot express the option.
  pub fn set_tcp_user_timeout(&self, dur: Duration) -> IoResult<()>
  where
    D: NetExtDriver,
  {
    self
      .sock
      .core()
      .driver()
      .set_tcp_user_timeout(self.sock.sock(), dur)
  }

  /// Updates keep-alive configuration on this stream.
  pub fn set_keepalive(&self, cfg: SockKeepAlive) -> IoResult<()>
  where
    D: NetExtDriver,
  {
    self
      .sock
      .core()
      .driver()
      .set_keepalive(self.sock.sock(), cfg)
  }

  /// Unwraps the owning core and driver socket when no read window holds
  /// buffered bytes.
  ///
  /// # Errors
  ///
  /// Returns the unchanged stream when a managed receive window still holds
  /// unconsumed bytes.
  #[inline]
  pub fn into_raw_sock(self) -> Result<RawSockParts<D>, Self> {
    if self.has_buffered_read() {
      return Err(self);
    }
    let Self { rx, sock } = self;
    drop(rx);
    Ok(sock.into_parts())
  }

  /// Registers an unbound handle, such as one produced by an accept.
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

  /// Local address of the connection.
  ///
  /// # Errors
  ///
  /// Reports a lookup failure.
  pub fn local_addr(&self) -> IoResult<SocketAddr> {
    local_addr_of(self.sock.core(), self.sock.sock())
  }

  /// Peer address of the connection.
  ///
  /// # Errors
  ///
  /// Reports a lookup failure.
  pub fn peer_addr(&self) -> IoResult<SocketAddr> {
    peer_addr_of(self.sock.core(), self.sock.sock())
  }

  /// Selects whether Nagle's algorithm is disabled.
  ///
  /// # Errors
  ///
  /// Reports a rejected option.
  pub fn set_nodelay(&self, nodelay: bool) -> IoResult<()> {
    self
      .sock
      .core()
      .driver()
      .tcp_set_nodelay(self.sock.sock(), nodelay)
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
  pub async fn close(mut self) -> IoResult<()> {
    self.rx = None;
    self.sock.close().await
  }

  /// Receives one managed block rented from the core pool.
  ///
  /// # Errors
  ///
  /// Reports an exhausted pool or a failed receive.
  ///
  /// A window left pending by [`AsyncReadManaged::fill_buf`] is not consulted
  /// here, so drain it before mixing the two receive styles.
  pub async fn recv_managed(&self) -> IoResult<D::ManagedBuf> {
    recv_managed_of(self.sock.core(), self.sock.sock()).await
  }

  /// Splits the stream into borrowed halves without allocating.
  pub fn split(&mut self) -> (ReadHalf<'_, D>, WriteHalf<'_, D>) {
    let Self { sock, rx } = self;
    (
      ReadHalf::new(sock.core(), sock.sock(), rx),
      WriteHalf::new(sock.core(), sock.sock()),
    )
  }

  /// Splits the stream into two independently owned halves.
  ///
  /// The shared guard closes the handle once the last half is dropped.
  pub fn into_split(self) -> (OwnedReadHalf<D>, OwnedWriteHalf<D>) {
    let Self { sock, rx } = self;
    let (core, sock) = sock.into_parts();
    let (rd_guard, wr_guard) = SockDropGuard::split_pair(core, sock);
    (
      OwnedReadHalf::new(rd_guard, rx),
      OwnedWriteHalf::new(wr_guard),
    )
  }
}

/// Half-closes or fully closes a TCP connection.
///
/// One body serves the whole stream and every split half.
pub(crate) async fn shutdown_of<D: TcpDriver>(
  core: &NetCore<D>,
  sock: &D::Sock,
  how: Shutdown,
) -> IoResult<()> {
  core.driver().tcp_shutdown(sock, how).await
}

impl<D: TcpDriver> AsyncReadRent for TcpStream<D> {
  /// A zero-capacity destination reads nothing and returns `Ok(0)` without an
  /// EOF implication.
  async fn read<B: IoBufMut>(&mut self, buf: B) -> BufResult<usize, B> {
    self.split().0.read_impl(buf).await
  }
}

impl<D: TcpDriver> AsyncReadRentVec for TcpStream<D> {
  async fn read_vec<B: IoVecBufMut>(&mut self, buf: B) -> BufResult<usize, B> {
    self.split().0.read_vec_impl(buf).await
  }
}

impl<D: TcpDriver> AsyncWriteRent for TcpStream<D> {
  /// Selects zero copy for payloads of at least `SEND_ZC_THRESHOLD` bytes and
  /// the plain send path below it.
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

impl<D: TcpDriver> AsyncWriteRentVec for TcpStream<D> {
  async fn write_vec<B: IoVecBuf>(&mut self, buf: B) -> BufResult<usize, B> {
    self.split().1.write_vec_impl(buf).await
  }
}

impl<D: TcpDriver> AsyncReadManaged for TcpStream<D> {
  async fn fill_buf(&mut self) -> IoResult<&[u8]> {
    fill_window(&mut self.rx, self.sock.core(), self.sock.sock()).await
  }

  fn consume(&mut self, amt: usize) {
    consume_pending(&mut self.rx, amt);
  }
}

impl<D: TcpDriver> AsyncReadable for TcpStream<D> {
  #[inline]
  fn has_buffered_read(&self) -> bool {
    TcpStream::has_buffered_read(self)
  }

  async fn readable(&self) -> IoResult<()> {
    TcpStream::readable(self).await
  }
}

impl<D: TcpDriver> AsDriverSock<D> for TcpStream<D> {
  #[inline]
  fn driver(&self) -> &Rc<D> {
    self.sock.driver()
  }

  #[inline]
  fn driver_sock(&self) -> &D::Sock {
    self.sock.driver_sock()
  }
}

impl<D: TcpDriver> AsKtlsFd for TcpStream<D>
where
  D::Sock: AsKtlsFd,
{
  #[inline]
  fn ktls_supported(&self) -> bool {
    self.sock.ktls_supported()
  }

  #[inline]
  fn ktls_raw_fd(&self) -> Option<i32> {
    self.sock.ktls_raw_fd()
  }

  #[inline]
  fn install_ktls(&self, tx: &KtlsKey, rx: &KtlsKey) -> IoResult<()> {
    self.sock.install_ktls(tx, rx)
  }

  #[inline]
  fn ktls_consume_close_notify(&self) -> bool {
    self.sock.ktls_consume_close_notify()
  }
}
