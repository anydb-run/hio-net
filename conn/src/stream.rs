//! Plain TCP, local socket, and TLS transports with ALPN/SNI capture and idle dehydration.

use core::future::Future;
use std::{net::SocketAddr, rc::Rc};

use hio_buf::BufPool;
use hio_tcp::TcpStream;
use hio_tls::{TlsState, TlsStream};
use hio_trait::{
  AsDriverSock, AsKtlsFd, AsyncReadManaged, AsyncReadRent, AsyncReadRentVec, AsyncReadable,
  AsyncWriteRent, AsyncWriteRentVec, BufResult, ErrorKind, IoBuf, IoBufMut, IoError, IoResult,
  IoVecBuf, IoVecBufMut, TcpDriver, UdsDriver,
};
use hio_uds::UnixStream;

use crate::{
  error::{Error, Result},
  tls::TlsAcceptorSlot,
};

/// Error reported by a transport that has no scatter/gather call.
#[cold]
#[inline(never)]
fn vec_unsupported() -> IoError {
  IoError::new(ErrorKind::Unsupported)
}

/// Accepted raw transport before any protocol negotiation or TLS upgrade.
pub enum RawConn<D: TcpDriver + UdsDriver> {
  /// Plain TCP stream and its peer address.
  Tcp(TcpStream<D>, SocketAddr),
  /// Local Unix domain socket stream.
  Uds(UnixStream<D>),
}

/// How a parked TCP transport protects its records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleTlsMode {
  /// Plaintext TCP.
  Plain,
  /// Kernel TLS; no userspace state is retained.
  Ktls,
  /// Userspace TLS; the handshake state is parked beside the socket.
  UserTls,
}

/// Compact TLS payload of one parked connection.
pub enum IdleTls {
  /// Plaintext TCP.
  Plain,
  /// Kernel TLS; no userspace state is retained.
  Ktls,
  /// Userspace TLS; the handshake state is parked beside the socket.
  UserTls(Box<TlsState>),
}

impl IdleTls {
  /// Record protection mode of this parked transport.
  #[inline]
  #[must_use]
  pub const fn mode(&self) -> IdleTlsMode {
    match self {
      Self::Plain => IdleTlsMode::Plain,
      Self::Ktls => IdleTlsMode::Ktls,
      Self::UserTls(_) => IdleTlsMode::UserTls,
    }
  }

  /// Whether a parked userspace TLS state still holds unread records or
  /// decrypted plaintext.
  #[inline]
  #[must_use]
  pub fn has_buffered_read(&self) -> bool {
    match self {
      Self::UserTls(state) => state.has_buffered_read(),
      Self::Plain | Self::Ktls => false,
    }
  }
}

/// Transport selected after startup negotiation.
///
/// Every variant implements the `hio` ownership-lending contracts, so protocol
/// channels see a single stream type whether the connection is TCP, a local
/// socket, or a TCP connection upgraded to TLS.
pub enum IoStream<D: TcpDriver + UdsDriver>
where
  D::Sock: AsKtlsFd,
{
  /// Plaintext TCP connection.
  Tcp(TcpStream<D>),
  /// Unix domain socket connection.
  Uds(UnixStream<D>),
  /// TCP connection upgraded to TLS.
  Tls(TlsStream<TcpStream<D>>),
}

impl<D: TcpDriver + UdsDriver> IoStream<D>
where
  D::Sock: AsKtlsFd,
{
  /// Whether the connection negotiated TLS.
  #[inline]
  #[must_use]
  pub const fn is_tls(&self) -> bool {
    matches!(self, Self::Tls(_))
  }

  /// Application protocol negotiated during the TLS handshake, if any.
  #[inline]
  pub(crate) fn alpn_protocol(&self) -> Option<&[u8]> {
    match self {
      Self::Tls(io) => io.alpn_protocol(),
      Self::Tcp(_) | Self::Uds(_) => None,
    }
  }

  /// Dehydrates the transport into a raw TCP handle and parked TLS state.
  ///
  /// # Errors
  ///
  /// Returns [`Error::IdleWouldBlock`] when unread data remains buffered and
  /// [`Error::NotTcp`] for UDS.
  pub fn into_idle(self, pool: Rc<BufPool>) -> Result<IdleTransport<D>> {
    if self.has_buffered_read() {
      return Err(Error::IdleWouldBlock);
    }
    match self {
      Self::Tcp(io) => Ok(IdleTransport {
        io,
        tls: IdleTls::Plain,
        pool,
      }),
      Self::Uds(_) => Err(Error::NotTcp),
      Self::Tls(tls) => {
        let (io, state) = tls.into_parts();
        Ok(IdleTransport {
          io,
          tls: IdleTls::UserTls(Box::new(state)),
          pool,
        })
      }
    }
  }

  /// Rebuilds a transport from a dehydrated one.
  #[must_use]
  pub fn from_idle(transport: IdleTransport<D>) -> Self {
    match transport.tls {
      IdleTls::Plain | IdleTls::Ktls => Self::Tcp(transport.io),
      IdleTls::UserTls(state) => Self::Tls(TlsStream::from_parts(transport.io, *state)),
    }
  }
}

impl<D: TcpDriver + UdsDriver> AsyncReadable for IoStream<D>
where
  D::Sock: AsKtlsFd,
{
  #[inline]
  fn has_buffered_read(&self) -> bool {
    match self {
      Self::Tcp(io) => io.has_buffered_read(),
      Self::Tls(io) => <TlsStream<TcpStream<D>> as AsyncReadable>::has_buffered_read(io),
      Self::Uds(_) => false,
    }
  }

  async fn readable(&self) -> IoResult<()> {
    match self {
      Self::Tcp(io) => io.readable().await,
      Self::Tls(io) => io.readable().await,
      Self::Uds(io) => io.driver().tcp_readable(io.driver_sock()).await,
    }
  }
}

impl<D: TcpDriver + UdsDriver> AsyncReadRent for IoStream<D>
where
  D::Sock: AsKtlsFd,
{
  async fn read<B: IoBufMut>(&mut self, buf: B) -> BufResult<usize, B> {
    match self {
      Self::Tcp(io) => io.read(buf).await,
      Self::Uds(io) => io.read(buf).await,
      Self::Tls(io) => io.read(buf).await,
    }
  }
}

impl<D: TcpDriver + UdsDriver> AsyncReadRentVec for IoStream<D>
where
  D::Sock: AsKtlsFd,
{
  async fn read_vec<B: IoVecBufMut>(&mut self, buf: B) -> BufResult<usize, B> {
    match self {
      Self::Tcp(io) => io.read_vec(buf).await,
      Self::Uds(_) => (Err(vec_unsupported()), buf),
      Self::Tls(io) => io.read_vec(buf).await,
    }
  }
}

impl<D: TcpDriver + UdsDriver> AsyncWriteRent for IoStream<D>
where
  D::Sock: AsKtlsFd,
{
  async fn write<B: IoBuf>(&mut self, buf: B) -> BufResult<usize, B> {
    match self {
      Self::Tcp(io) => io.write(buf).await,
      Self::Uds(io) => io.write(buf).await,
      Self::Tls(io) => io.write(buf).await,
    }
  }

  async fn flush(&mut self) -> IoResult<()> {
    match self {
      Self::Tcp(io) => io.flush().await,
      Self::Uds(io) => io.flush().await,
      Self::Tls(io) => io.flush().await,
    }
  }

  async fn shutdown(&mut self) -> IoResult<()> {
    match self {
      Self::Tcp(io) => io.shutdown().await,
      Self::Uds(io) => io.shutdown().await,
      Self::Tls(io) => io.shutdown().await,
    }
  }
}

impl<D: TcpDriver + UdsDriver> AsyncWriteRentVec for IoStream<D>
where
  D::Sock: AsKtlsFd,
{
  async fn write_vec<B: IoVecBuf>(&mut self, buf: B) -> BufResult<usize, B> {
    match self {
      Self::Tcp(io) => io.write_vec(buf).await,
      Self::Uds(_) => (Err(vec_unsupported()), buf),
      Self::Tls(io) => io.write_vec(buf).await,
    }
  }
}

/// Optional zero-copy managed receive capability for framed channels.
///
/// Plain TCP returns slices directly from the driver's managed buffer ring so
/// complete frames avoid both readiness polls and `BufPool` leases. UDS and
/// TLS keep the default fallback to caller-supplied `AsyncReadRent` buffers.
pub trait ManagedFrameRead {
  /// Whether this transport exposes a managed receive window.
  #[inline]
  fn supports_managed_read(&self) -> bool {
    false
  }

  /// Returns unread bytes from the pending managed receive window without
  /// consuming or releasing the underlying buffer.
  #[inline]
  fn managed_buffered_slice(&self) -> &[u8] {
    &[]
  }

  /// Fills the managed receive window and returns its unread slice, or
  /// `Ok(None)` when the transport uses `AsyncReadRent`.
  fn fill_managed_buf(&mut self) -> impl Future<Output = IoResult<Option<&[u8]>>> {
    async { Ok(None) }
  }

  /// Retires `amt` bytes from the pending managed receive window.
  #[inline]
  fn consume_managed(&mut self, _amt: usize) {}
}

impl<D: TcpDriver + UdsDriver> ManagedFrameRead for IoStream<D>
where
  D::Sock: AsKtlsFd,
{
  #[inline]
  fn supports_managed_read(&self) -> bool {
    matches!(self, Self::Tcp(_))
  }

  #[inline]
  fn managed_buffered_slice(&self) -> &[u8] {
    match self {
      Self::Tcp(io) => io.buffered_slice(),
      Self::Uds(_) | Self::Tls(_) => &[],
    }
  }

  async fn fill_managed_buf(&mut self) -> IoResult<Option<&[u8]>> {
    match self {
      Self::Tcp(io) => io.fill_buf().await.map(Some),
      Self::Uds(_) | Self::Tls(_) => Ok(None),
    }
  }

  #[inline]
  fn consume_managed(&mut self, amt: usize) {
    if let Self::Tcp(io) = self {
      io.consume(amt);
    }
  }
}

impl<D: TcpDriver> ManagedFrameRead for TcpStream<D> {
  #[inline]
  fn supports_managed_read(&self) -> bool {
    true
  }

  #[inline]
  fn managed_buffered_slice(&self) -> &[u8] {
    self.buffered_slice()
  }

  async fn fill_managed_buf(&mut self) -> IoResult<Option<&[u8]>> {
    self.fill_buf().await.map(Some)
  }

  #[inline]
  fn consume_managed(&mut self, amt: usize) {
    self.consume(amt);
  }
}

impl<D: UdsDriver> ManagedFrameRead for UnixStream<D> {}

impl<D: TcpDriver> ManagedFrameRead for TlsStream<TcpStream<D>> where D::Sock: AsKtlsFd {}

/// Dehydrated TCP transport and parked TLS state for idle parking.
pub struct IdleTransport<D: TcpDriver> {
  /// Plain TCP transport below TLS.
  pub io: TcpStream<D>,
  /// Parked TLS mode and optional userspace state.
  pub tls: IdleTls,
  /// Per-core buffer pool associated with this connection.
  pub pool: Rc<BufPool>,
}

/// Protocol-agnostic network connection with peer metadata, SNI, and ALPN.
pub struct NetConn<D: TcpDriver + UdsDriver>
where
  D::Sock: AsKtlsFd,
{
  /// Peer address; `None` for a local socket.
  pub peer: Option<SocketAddr>,
  /// Active plain, UDS, or TLS transport.
  pub io: IoStream<D>,
  /// Per-core buffer pool.
  pub pool: Rc<BufPool>,
  /// Client SNI hostname captured during TLS negotiation, if any.
  sni: Option<Box<str>>,
  /// Negotiated ALPN protocol identifier captured during TLS negotiation, if any.
  alpn: Option<Box<[u8]>>,
}

impl<D: TcpDriver + UdsDriver> NetConn<D>
where
  D::Sock: AsKtlsFd,
{
  /// Wraps a transport into a [`NetConn`], capturing ALPN if already TLS.
  pub fn new(peer: Option<SocketAddr>, io: IoStream<D>, pool: Rc<BufPool>) -> Self {
    let alpn = io.alpn_protocol().map(Box::from);
    Self {
      peer,
      io,
      pool,
      sni: None,
      alpn,
    }
  }

  /// Client SNI hostname captured during the TLS handshake, if any.
  #[inline]
  #[must_use]
  pub fn sni_host(&self) -> Option<&str> {
    self.sni.as_deref()
  }

  /// Takes ownership of the captured TLS SNI hostname, if any.
  #[inline]
  pub fn take_sni(&mut self) -> Option<Box<str>> {
    self.sni.take()
  }

  /// Application protocol negotiated during the TLS handshake, if any.
  #[inline]
  #[must_use]
  pub fn alpn(&self) -> Option<&[u8]> {
    self.alpn.as_deref()
  }

  /// Whether the connection negotiated TLS.
  #[inline]
  #[must_use]
  pub const fn is_tls(&self) -> bool {
    self.io.is_tls()
  }

  /// Upgrades a plain TCP connection to TLS using `slot`, capturing SNI and ALPN.
  ///
  /// # Errors
  ///
  /// Returns [`Error::NotTcp`] for UDS, [`Error::State`] if already upgraded,
  /// or the TLS handshake failure.
  pub async fn upgrade_tls(self, slot: &TlsAcceptorSlot) -> Result<Self> {
    let stream = match self.io {
      IoStream::Tcp(stream) => stream,
      IoStream::Uds(_) => return Err(Error::NotTcp),
      IoStream::Tls(_) => return Err(Error::State("connection is already TLS")),
    };
    let acceptor = slot.get();
    let (tls, sni) = acceptor.accept_with_sni(stream).await?;
    let alpn = TlsAcceptorSlot::negotiated_alpn(tls.alpn_protocol());
    Ok(Self {
      peer: self.peer,
      io: IoStream::Tls(tls),
      pool: self.pool,
      sni,
      alpn,
    })
  }

  /// Dehydrates this connection into its raw TCP handle and parked TLS state.
  ///
  /// # Errors
  ///
  /// Returns [`Error::IdleWouldBlock`] when unread data remains buffered in the
  /// transport, and [`Error::NotTcp`] for UDS.
  pub fn into_idle_transport(self) -> Result<IdleTransport<D>> {
    self.io.into_idle(self.pool)
  }

  /// Rebuilds a connection from a dehydrated transport.
  #[must_use]
  pub fn from_idle_transport(peer: Option<SocketAddr>, transport: IdleTransport<D>) -> Self {
    let pool = transport.pool.clone();
    Self::new(peer, IoStream::from_idle(transport), pool)
  }
}
