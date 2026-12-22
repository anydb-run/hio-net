//! Datagram socket with a fixed peer.

use std::{
  fmt::{self, Debug, Formatter},
  net::SocketAddr,
  rc::Rc,
};

use hio_net::NetCore;
use hio_trait::{
  AsDriverSock, BufResult, IoBuf, IoBufMut, IoResult, UdpBatchMut, UdpDriver, UdpPktMeta,
};

use super::UdpSock;
use crate::{UdpRecvBatch, error::Result, seg::SegSize};

/// Datagram socket with a fixed peer.
///
/// The wrapper saves the address argument on every call and matches the shape a
/// multiplexed path uses: one connected socket per link, so the kernel may take
/// the connected-datagram fast path.
pub struct ConnectedUdp<D: UdpDriver> {
  /// Socket that owns the connected handle.
  sock: UdpSock<D>,
  /// Fixed peer of the connection.
  peer: SocketAddr,
}

impl<D: UdpDriver> ConnectedUdp<D> {
  /// Wraps a connected socket around its peer address.
  #[inline]
  pub(super) fn new(sock: UdpSock<D>, peer: SocketAddr) -> Self {
    Self { sock, peer }
  }

  /// Sends one datagram to the peer.
  ///
  /// # Errors
  ///
  /// Returns the transport failure beside the untouched buffer.
  #[inline]
  pub async fn send<B: IoBuf>(&self, buf: B) -> BufResult<usize, B> {
    self.sock.send_connected(buf).await
  }

  /// Receives one datagram from the peer.
  ///
  /// The kernel has already filtered every other sender, so the address is not
  /// returned; callers that need it use [`Self::peer_addr`]. The backend takes
  /// the address-free connected receive path.
  ///
  /// # Errors
  ///
  /// Returns the transport failure beside the untouched buffer.
  #[inline]
  pub async fn recv<B: IoBufMut>(&self, buf: B) -> BufResult<usize, B> {
    self.sock.recv_connected(buf).await
  }

  /// Tries one send without waiting.
  #[inline]
  pub fn try_send(&self, buf: &[u8]) -> Option<IoResult<usize>> {
    self.sock.try_send_connected(buf)
  }

  /// Tries one connected receive without waiting.
  ///
  /// `None` means the socket held nothing from the peer to read.
  #[inline]
  pub fn try_recv(&self, buf: &mut [u8]) -> Option<IoResult<usize>> {
    self.sock.try_recv_connected(buf)
  }

  /// Sends `buf` as consecutive `seg`-byte segments to the peer.
  ///
  /// # Errors
  ///
  /// Returns the transport failure beside the untouched buffer.
  #[inline]
  pub async fn send_gso<B: IoBuf>(&self, buf: B, seg: SegSize) -> (Result<usize>, B) {
    self.sock.send_gso(buf, self.peer, seg).await
  }

  /// Tries one coalesced send to the peer without waiting.
  ///
  /// `None` means the socket could not take the segments without waiting.
  #[inline]
  pub fn try_send_gso(&self, buf: &[u8], seg: SegSize) -> Option<Result<usize>> {
    self.sock.try_send_gso(buf, self.peer, seg)
  }

  /// Fixed peer of the connection.
  #[inline]
  pub fn peer_addr(&self) -> SocketAddr {
    self.peer
  }

  /// Driver and buffer pools of the owning core.
  #[inline]
  pub fn net_core(&self) -> &NetCore<D> {
    self.sock.net_core()
  }

  /// Local address of the socket.
  ///
  /// # Errors
  ///
  /// Reports a lookup failure.
  #[inline]
  pub fn local_addr(&self) -> IoResult<SocketAddr> {
    self.sock.local_addr()
  }

  /// Sets the type-of-service or traffic-class byte that carries the ECN bits.
  ///
  /// # Errors
  ///
  /// Reports a rejected option.
  #[inline]
  pub fn set_tos_ecn(&self, tos: u8) -> IoResult<()> {
    self.sock.set_tos_ecn(tos)
  }

  /// Sets the IPv4 TTL or IPv6 unicast hop limit for outbound datagrams (`1..=255`).
  ///
  /// # Errors
  ///
  /// Reports an invalid hop limit or rejected socket option.
  #[inline]
  pub fn set_ttl(&self, ttl: u32) -> IoResult<()> {
    self.sock.set_ttl(ttl)
  }

  /// Enables or disables receive-side datagram coalescing.
  ///
  /// # Errors
  ///
  /// Reports a rejected option.
  #[inline]
  pub fn set_gro(&self, enabled: bool) -> IoResult<()> {
    self.sock.set_gro(enabled)
  }

  /// Largest payload size one coalesced segment may use.
  #[inline]
  pub fn gso_max_seg(&self) -> u16 {
    self.sock.gso_max_seg()
  }

  /// Reports whether the kernel has Don't Fragment enabled on this socket.
  #[must_use]
  #[inline]
  pub fn dont_frag_ok(&self) -> bool {
    self.sock.dont_frag_ok()
  }

  /// Receives one datagram together with its source address and kernel metadata.
  ///
  /// # Errors
  ///
  /// Returns the transport failure beside the untouched buffer.
  #[inline]
  pub async fn recv_meta_from<B: IoBufMut>(&self, buf: B) -> BufResult<UdpPktMeta, B> {
    self.sock.recv_meta_from(buf).await
  }

  /// Receives one datagram into a pooled block, reporting kernel metadata.
  ///
  /// # Errors
  ///
  /// Reports an exhausted pool, or a backend that does not implement managed
  /// datagram receives.
  #[inline]
  pub async fn recv_managed(&self) -> IoResult<(UdpPktMeta, D::ManagedBuf)>
  where
    D::ManagedBuf: IoBufMut,
  {
    self.sock.recv_managed().await
  }

  /// Receives a batch of datagrams with one system call.
  ///
  /// # Errors
  ///
  /// Returns the transport failure beside the batch.
  #[inline]
  pub async fn recv_batch<B: UdpBatchMut>(&self, batch: B) -> BufResult<usize, B> {
    self.sock.recv_batch(batch).await
  }

  /// Tries one batched receive without waiting and publishes what arrived.
  ///
  /// `None` means the socket held nothing to read.
  #[inline]
  pub fn try_recv_batch<B: IoBufMut>(
    &self,
    batch: &mut UdpRecvBatch<B>,
  ) -> Option<IoResult<usize>> {
    self.sock.try_recv_batch(batch)
  }

  /// Returns the underlying bound socket, keeping the connection in place.
  #[inline]
  pub fn into_sock(self) -> UdpSock<D> {
    self.sock
  }

  /// Closes the handle and waits for the completion.
  ///
  /// # Errors
  ///
  /// Reports a failed close; the handle is released either way.
  #[inline]
  pub async fn close(self) -> IoResult<()> {
    self.sock.close().await
  }
}

impl<D: UdpDriver> Debug for ConnectedUdp<D> {
  fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
    f.debug_struct("ConnectedUdp")
      .field("peer", &self.peer)
      .finish_non_exhaustive()
  }
}

impl<D: UdpDriver> AsDriverSock<D> for ConnectedUdp<D> {
  #[inline]
  fn driver(&self) -> &Rc<D> {
    AsDriverSock::driver(&self.sock)
  }

  #[inline]
  fn driver_sock(&self) -> &D::Sock {
    AsDriverSock::driver_sock(&self.sock)
  }
}
