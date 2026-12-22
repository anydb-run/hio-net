//! Datagram socket ownership, port pools, tuning and the non-blocking fast path.
//!
//! [`UdpSock`] owns one bound datagram handle and every operation the driver
//! offers on it. [`ConnectedUdp`] fixes the peer, so a caller that already knows
//! the destination skips the address argument on every call. The batch and
//! coalesced entries live in [`self::batch_io`], and the fixed-peer wrapper in
//! [`self::connected`].
//!
//! A datagram stack has two speeds, and both are reachable here. The
//! asynchronous methods park the task until the kernel makes progress; the
//! `try_` family issues one system call and returns at once with `None` when the
//! socket is empty, so a reactor drains a burst of up to [`crate::BATCH_CAP`]
//! datagrams before it pays a single wake-up.

use std::{
  fmt::{self, Debug, Formatter},
  net::{SocketAddr, UdpSocket as StdUdpSocket},
  num::NonZeroUsize,
  rc::Rc,
};

use hio_net::{NetCore, OwnedSock, ToSockAddr, Unbound};
use hio_trait::{
  AsDriverSock, BufResult, Domain, IoBuf, IoBufMut, IoResult, NetStdDriver, SockCfg, SockType,
  UdpDriver, UdpPktMeta,
};

use crate::error::{Result, UdpError};

mod batch_io;
mod connected;

pub use connected::ConnectedUdp;

/// Ports a pool can span from any base port, and the largest pool it can bind.
const PORT_CNT: usize = u16::MAX as usize + 1;

/// Bound datagram socket.
///
/// The value owns exactly one driver handle. Dropping it, or calling
/// [`UdpSock::close`], releases that handle through the driver; converting it
/// with [`UdpSock::into_connected`] moves the handle into the connected
/// wrapper instead of closing it.
pub struct UdpSock<D: UdpDriver> {
  /// Registered handle together with the core that drives it.
  sock: OwnedSock<D>,
}

impl<D: UdpDriver> UdpSock<D> {
  /// Wraps a handle the driver already registered.
  #[inline]
  fn from_raw_sock(core: NetCore<D>, sock: D::Sock) -> Self {
    Self {
      sock: OwnedSock::new(core, sock),
    }
  }

  /// Binds a datagram socket to the first address produced by `addr`.
  ///
  /// The handle is opened with the default options, so a caller that needs
  /// address or port reuse takes [`UdpSock::bind_with_cfg`] instead.
  ///
  /// # Errors
  ///
  /// Returns the address conversion, open, adopt or bind failure. A handle that
  /// fails to bind is released synchronously before the error returns.
  #[inline]
  pub fn bind(core: NetCore<D>, addr: impl ToSockAddr) -> IoResult<Self> {
    Self::bind_with_cfg(core, addr, &SockCfg::new())
  }

  /// Binds a datagram socket to the first address produced by `addr`, opening
  /// the handle with `cfg`.
  ///
  /// # Errors
  ///
  /// Returns the address conversion, open, adopt or bind failure. A handle that
  /// fails to bind is released synchronously before the error returns.
  pub fn bind_with_cfg(core: NetCore<D>, addr: impl ToSockAddr, cfg: &SockCfg) -> IoResult<Self> {
    let addr = addr.first_sock_addr()?;
    let sock = core
      .open_unbound(Domain::from_addr(addr), SockType::Dgram, cfg)?
      .adopt(core.driver())?;
    // The owned wrapper releases the handle when the bind fails, so no early
    // return can leak a descriptor.
    let bound = OwnedSock::new(core, sock);
    bound.core().driver().udp_bind(bound.sock(), addr)?;
    Ok(Self { sock: bound })
  }

  /// Binds `cnt` sockets on consecutive ports starting at `addr`.
  ///
  /// An explicit port `P` binds `P, P + 1, …`; port zero binds one ephemeral
  /// socket first and continues from the port the kernel chose, so the pool
  /// stays contiguous even when the caller does not pick the base. Every socket
  /// of the pool shares the core of `core`.
  ///
  /// # Errors
  ///
  /// Returns the address conversion, open, adopt, bind or port-space failure.
  /// A request that cannot fit the port space is rejected before any socket is
  /// opened; on any later failure every socket already bound is dropped, which
  /// releases its handle synchronously, so a rejected pool leaves no descriptor
  /// behind.
  ///
  /// A pool anchored on an ephemeral port fails as a whole when the port the
  /// kernel chose leaves no room for the remaining sockets; it never retries
  /// with another base.
  #[inline]
  pub fn bind_pool(
    core: NetCore<D>,
    addr: impl ToSockAddr,
    cnt: NonZeroUsize,
  ) -> Result<Vec<Self>> {
    Self::bind_pool_with_cfg(core, addr, cnt, &SockCfg::new())
  }

  /// Binds `cnt` sockets on consecutive ports starting at `addr`, opening every
  /// handle with `cfg`.
  ///
  /// The pool behaves exactly like [`UdpSock::bind_pool`], and every socket
  /// shares the core of `core` as well as the options of `cfg`; a pool that
  /// carries a per-socket option such as `dont_frag` uses this entry point.
  ///
  /// # Errors
  ///
  /// Returns the address conversion, open, adopt, bind or port-space failure. A
  /// request that cannot fit the port space is rejected before any socket is
  /// opened; on any later failure every socket already bound is dropped, which
  /// releases its handle synchronously, so a rejected pool leaves no descriptor
  /// behind.
  pub fn bind_pool_with_cfg(
    core: NetCore<D>,
    addr: impl ToSockAddr,
    cnt: NonZeroUsize,
    cfg: &SockCfg,
  ) -> Result<Vec<Self>> {
    let base = addr.first_sock_addr()?;
    let cnt = cnt.get();
    let span = cnt - 1;
    if cnt > PORT_CNT || (base.port() != 0 && base.port() as usize + span > u16::MAX as usize) {
      return Err(UdpError::PortOverflow);
    }
    let mut sock_li = Vec::with_capacity(cnt);
    let mut port = base.port();
    for slot in 0..cnt {
      let mut next = base;
      if slot != 0 {
        // `slot <= cnt - 1 <= u16::MAX` keeps the cast lossless, and either the
        // explicit-port pre-check above or the ephemeral bound check below
        // guarantees `port + slot` never leaves the 16-bit port space, so the
        // sum cannot overflow.
        next.set_port(port + slot as u16);
      }
      let sock = Self::bind_with_cfg(core.clone(), next, cfg)?;
      if slot == 0 && port == 0 {
        port = sock.local_addr()?.port();
        // The ephemeral port the kernel picked must leave room for the rest of
        // the pool, so an anchor near the top of the port space fails now,
        // before the first extra socket is opened.
        if usize::from(port) + span > usize::from(u16::MAX) {
          return Err(UdpError::PortOverflow);
        }
      }
      sock_li.push(sock);
    }
    Ok(sock_li)
  }

  /// Takes over an already bound standard datagram socket without reopening it.
  ///
  /// The descriptor is adopted as is, so an address chosen outside the runtime —
  /// the output of a hole punch, for example — keeps its port and kernel state.
  ///
  /// # Errors
  ///
  /// Reports a backend that cannot adopt a standard descriptor.
  pub fn from_std(core: NetCore<D>, sock: StdUdpSocket) -> IoResult<Self>
  where
    D: NetStdDriver,
  {
    let sock = core.driver().sock_from_std_udp(sock)?;
    Ok(Self::from_raw_sock(core, sock))
  }

  /// Takes over an already bound standard datagram socket and applies the
  /// best-effort options of `cfg`.
  ///
  /// # Errors
  ///
  /// Reports a backend that cannot adopt a standard descriptor.
  pub fn from_std_with_cfg(core: NetCore<D>, sock: StdUdpSocket, cfg: &SockCfg) -> IoResult<Self>
  where
    D: NetStdDriver,
  {
    let sock = core.driver().sock_from_std_udp_with_cfg(sock, cfg)?;
    Ok(Self::from_raw_sock(core, sock))
  }

  /// Registers a configured but still unowned handle.
  ///
  /// # Errors
  ///
  /// Reports a backend that rejects the handle.
  pub fn from_unbound(core: NetCore<D>, unbound: Unbound<D>) -> IoResult<Self> {
    let sock = unbound.adopt(core.driver())?;
    Ok(Self::from_raw_sock(core, sock))
  }

  /// Fixes the default destination of the socket to the first address of
  /// `peer`.
  ///
  /// A connected socket may use the cheaper connected-datagram system call for
  /// later sends and receives.
  ///
  /// # Errors
  ///
  /// Returns the address conversion failure or the driver connect failure.
  pub fn connect(&self, peer: impl ToSockAddr) -> IoResult<()> {
    let peer = peer.first_sock_addr()?;
    self
      .sock
      .core()
      .driver()
      .udp_connect(self.sock.sock(), peer)
  }

  /// Connects the socket to the first address of `peer` and returns the
  /// connected wrapper.
  ///
  /// # Errors
  ///
  /// Returns the address conversion failure or the driver connect failure. The
  /// handle stays owned by the error path and is closed there.
  pub fn into_connected(self, peer: impl ToSockAddr) -> IoResult<ConnectedUdp<D>> {
    let peer = peer.first_sock_addr()?;
    // A failed connect drops `self`, whose `OwnedSock` releases the handle.
    self
      .sock
      .core()
      .driver()
      .udp_connect(self.sock.sock(), peer)?;
    Ok(ConnectedUdp::new(self, peer))
  }

  /// Local address of the socket.
  ///
  /// # Errors
  ///
  /// Reports a lookup failure.
  pub fn local_addr(&self) -> IoResult<SocketAddr> {
    self.sock.core().driver().udp_local_addr(self.sock.sock())
  }

  /// Closes the handle and waits for the completion.
  ///
  /// # Errors
  ///
  /// Reports a failed close; the handle is released either way.
  pub async fn close(self) -> IoResult<()> {
    self.sock.close().await
  }

  /// Driver and buffer pools of the owning core.
  #[inline]
  pub fn net_core(&self) -> &NetCore<D> {
    self.sock.core()
  }

  /// Sets the type-of-service or traffic-class byte that carries the ECN bits.
  ///
  /// # Errors
  ///
  /// Reports a rejected option.
  pub fn set_tos_ecn(&self, tos: u8) -> IoResult<()> {
    self.sock.core().driver().set_tos_ecn(self.sock.sock(), tos)
  }

  /// Sets the IPv4 TTL or IPv6 unicast hop limit for outbound datagrams (`1..=255`).
  ///
  /// # Errors
  ///
  /// Reports an invalid hop limit or rejected socket option.
  pub fn set_ttl(&self, ttl: u32) -> IoResult<()> {
    self.sock.core().driver().set_ttl(self.sock.sock(), ttl)
  }

  /// Enables or disables receive-side datagram coalescing.
  ///
  /// A backend without coalescing accepts the request and keeps its current
  /// behaviour, so a caller may ask unconditionally.
  ///
  /// # Errors
  ///
  /// Reports a rejected option.
  pub fn set_gro(&self, enabled: bool) -> IoResult<()> {
    self.sock.core().driver().set_gro(self.sock.sock(), enabled)
  }

  /// Largest payload size one coalesced segment may use.
  ///
  /// One means coalescing is unavailable, so a caller segments only when the
  /// value exceeds one.
  pub fn gso_max_seg(&self) -> u16 {
    self.sock.core().driver().gso_max_seg(self.sock.sock())
  }

  /// Reports whether the kernel has Don't Fragment enabled on this socket.
  #[must_use]
  #[inline]
  pub fn dont_frag_ok(&self) -> bool {
    self.sock.core().driver().dont_frag_ok(self.sock.sock())
  }

  /// Receives one datagram together with its source address.
  ///
  /// # Errors
  ///
  /// Returns the transport failure beside the untouched buffer.
  pub async fn recv_from<B: IoBufMut>(&self, buf: B) -> BufResult<(usize, SocketAddr), B> {
    self
      .sock
      .core()
      .driver()
      .udp_recv_from(self.sock.sock(), buf)
      .await
  }

  /// Receives one datagram together with its source address and kernel metadata.
  ///
  /// # Errors
  ///
  /// Returns the transport failure beside the untouched buffer.
  pub async fn recv_meta_from<B: IoBufMut>(&self, buf: B) -> BufResult<UdpPktMeta, B> {
    self
      .sock
      .core()
      .driver()
      .udp_recv_meta_from(self.sock.sock(), buf)
      .await
  }

  /// Receives one datagram into a pooled block, reporting kernel metadata.
  ///
  /// The block is rented from the core's driver pool and handed back with the
  /// payload, so a receive loop that drops each datagram before the next call
  /// allocates nothing per datagram. The reported length never exceeds the pool
  /// block size, so a larger datagram is truncated exactly like a caller-owned
  /// buffer of that size would be.
  ///
  /// # Errors
  ///
  /// Reports an exhausted pool, or a backend that does not implement managed
  /// datagram receives.
  pub async fn recv_managed(&self) -> IoResult<(UdpPktMeta, D::ManagedBuf)>
  where
    D::ManagedBuf: IoBufMut,
  {
    let core = self.sock.core();
    core
      .driver()
      .udp_recv_managed_from(self.sock.sock(), core.driver_pool()?)
      .await
  }

  /// Sends one datagram to the first address of `addr`.
  ///
  /// # Errors
  ///
  /// Returns the address conversion or transport failure beside the untouched
  /// buffer.
  pub async fn send_to<B: IoBuf>(&self, buf: B, addr: impl ToSockAddr) -> BufResult<usize, B> {
    let addr = match addr.first_sock_addr() {
      Ok(addr) => addr,
      Err(err) => return (Err(err.into()), buf),
    };
    self
      .sock
      .core()
      .driver()
      .udp_send_to(self.sock.sock(), buf, addr)
      .await
  }

  /// Sends one datagram on a socket whose peer is already fixed.
  #[inline]
  pub(crate) async fn send_connected<B: IoBuf>(&self, buf: B) -> BufResult<usize, B> {
    self
      .sock
      .core()
      .driver()
      .udp_send_connected(self.sock.sock(), buf)
      .await
  }

  /// Receives one datagram on a socket whose peer is already fixed.
  #[inline]
  pub(crate) async fn recv_connected<B: IoBufMut>(&self, buf: B) -> BufResult<usize, B> {
    self
      .sock
      .core()
      .driver()
      .udp_recv_connected(self.sock.sock(), buf)
      .await
  }

  /// Tries one connected datagram send without waiting.
  #[inline]
  pub(crate) fn try_send_connected(&self, buf: &[u8]) -> Option<IoResult<usize>> {
    self
      .sock
      .core()
      .driver()
      .try_send_connected(self.sock.sock(), buf)
  }

  /// Tries one connected datagram receive without waiting.
  #[inline]
  pub(crate) fn try_recv_connected(&self, buf: &mut [u8]) -> Option<IoResult<usize>> {
    self
      .sock
      .core()
      .driver()
      .try_recv_connected(self.sock.sock(), buf)
  }
}

impl<D: UdpDriver> Debug for UdpSock<D> {
  fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
    // The driver handle type carries no `Debug` bound, so the report names the
    // wrapper instead of the handle itself.
    f.debug_struct("UdpSock").finish_non_exhaustive()
  }
}

impl<D: UdpDriver> AsDriverSock<D> for UdpSock<D> {
  #[inline]
  fn driver(&self) -> &Rc<D> {
    self.sock.driver()
  }

  #[inline]
  fn driver_sock(&self) -> &D::Sock {
    self.sock.driver_sock()
  }
}
