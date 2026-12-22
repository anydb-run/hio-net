//! Linear TCP socket builder.
//!
//! [`TcpSock`] holds the address family and the options applied while the
//! handle is opened, and [`BoundTcpSock`] is the value `bind` hands back, so the
//! bound state is a type instead of a runtime flag. Every step consumes and
//! returns the value, so a socket is either moved into a listener or a stream or
//! closed exactly once on drop. The builder mirrors the hole-punching flow of
//! `mpath-link-tcp`: reuse flags first, then bind the local address, then
//! connect to the peer.

use std::net::SocketAddr;

use hio_net::{NetCore, OwnedSock, ToSockAddr};
use hio_trait::{BufResult, Domain, IoBuf, SockCfg, TcpDriver};

use crate::{
  error::TcpError,
  listener::TcpListener,
  stream::{TcpStream, candidates, connect_any, connect_first, open_stream},
};

/// Configures and opens one TCP socket without binding it.
///
/// Options are latched when `bind` or `connect` opens the handle, so a value
/// that is never handed to the kernel opens no descriptor.
pub struct TcpSock<D: TcpDriver> {
  /// Driver and buffer pool of the owning core.
  core: NetCore<D>,
  /// Address family negotiated at construction.
  domain: Domain,
  /// Options applied when the handle is opened.
  opt: SockCfg,
}

impl<D: TcpDriver> TcpSock<D> {
  /// Creates an IPv4 builder with default options.
  #[inline]
  pub fn new_v4(core: NetCore<D>) -> Self {
    Self::with_opt(core, Domain::V4, SockCfg::new())
  }

  /// Creates an IPv6 builder with default options.
  #[inline]
  pub fn new_v6(core: NetCore<D>) -> Self {
    Self::with_opt(core, Domain::V6, SockCfg::new())
  }

  /// Creates a builder for `domain` with explicit options.
  #[inline]
  pub fn with_opt(core: NetCore<D>, domain: Domain, opt: SockCfg) -> Self {
    Self { core, domain, opt }
  }

  /// Binds the socket to the first address of `addr` that belongs to the
  /// configured family.
  ///
  /// # Errors
  ///
  /// Returns [`TcpError::DomainMismatch`] when a non-empty source has no address
  /// of the configured family, [`TcpError::NoAddr`] when the source is empty,
  /// and forwards the driver open, adopt or bind failure otherwise. An adopted
  /// handle that fails to bind is released synchronously before the error
  /// returns.
  pub fn bind(self, addr: impl ToSockAddr) -> Result<BoundTcpSock<D>, TcpError> {
    let (addr, _) = candidates(addr.to_sock_addr()?, Some(self.domain))?;
    let sock = open_stream(&self.core, self.domain, &self.opt)?;
    // The owned wrapper releases the handle when the bind fails, so no early
    // return can leak a descriptor.
    let bound = OwnedSock::new(self.core.clone(), sock);
    self.core.driver().tcp_bind(bound.sock(), addr)?;
    Ok(BoundTcpSock {
      core: self.core,
      domain: self.domain,
      sock: bound,
    })
  }

  /// Connects to the first address of `addr` that matches the socket family.
  ///
  /// One handle is opened per candidate of the configured family, and every
  /// handle whose connect fails is released before the next candidate is tried.
  ///
  /// # Errors
  ///
  /// Returns [`TcpError::DomainMismatch`] when a non-empty source has no
  /// candidate of the socket family, [`TcpError::NoAddr`] when the source is
  /// empty, and the last connect error when every candidate failed.
  pub async fn connect(self, addr: impl ToSockAddr) -> Result<TcpStream<D>, TcpError> {
    let (first, rest) = candidates(addr.to_sock_addr()?, Some(self.domain))?;
    let sock = connect_first(&self.core, &self.opt, first, rest).await?;
    Ok(TcpStream::from_raw_sock(self.core, sock))
  }

  /// Connects and sends `init` as the first payload.
  ///
  /// A backend stack that supports `TCP_FASTOPEN`, or an equivalent handshake
  /// carry, saves one wake-up per connection; otherwise the payload is sent as
  /// soon as the handshake completes. The buffer always comes back, including
  /// on every failure path.
  ///
  /// # Errors
  ///
  /// Returns [`TcpError::DomainMismatch`] or [`TcpError::NoAddr`] collapsed to
  /// its portable class inside the buffer pair when the source has no address
  /// of the configured domain, and forwards open, adopt or connect failures
  /// with the untouched payload otherwise.
  pub async fn connect_with<B: IoBuf>(
    self,
    addr: impl ToSockAddr,
    init: B,
  ) -> BufResult<(TcpStream<D>, usize), B> {
    let (first, rest) = match addr.to_sock_addr() {
      Ok(addr_li) => match candidates(addr_li, Some(self.domain)) {
        Ok(pair) => pair,
        Err(err) => return (Err(err.into()), init),
      },
      Err(err) => return (Err(err.into()), init),
    };
    let (res, buf) = connect_any(&self.core, &self.opt, first, rest, Some(init)).await;
    let buf = buf.expect("a with-payload attempt always returns its buffer");
    match res {
      Ok((sock, sent)) => (Ok((TcpStream::from_raw_sock(self.core, sock), sent)), buf),
      Err(err) => (Err(err), buf),
    }
  }
}

/// Local handle already bound to an address.
///
/// The value is produced by [`TcpSock::bind`] and offers the steps that require
/// a bound handle, so a second `bind` or a `listen` on an unbound socket is not
/// expressible.
pub struct BoundTcpSock<D: TcpDriver> {
  /// Driver and buffer pool of the owning core.
  core: NetCore<D>,
  /// Address family of the bound handle.
  domain: Domain,
  /// Bound handle, released on drop.
  sock: OwnedSock<D>,
}

impl<D: TcpDriver> BoundTcpSock<D> {
  /// Local address of the bound socket.
  ///
  /// # Errors
  ///
  /// Forwards the driver lookup failure.
  pub fn local_addr(&self) -> Result<SocketAddr, TcpError> {
    Ok(self.core.driver().tcp_local_addr(self.sock.sock())?)
  }

  /// Starts listening and turns the bound socket into a listener.
  ///
  /// # Errors
  ///
  /// Forwards the driver listen failure. A handle that fails to listen is
  /// released synchronously before the error returns.
  pub fn listen(self, backlog: i32) -> Result<TcpListener<D>, TcpError> {
    self.core.driver().tcp_listen(self.sock.sock(), backlog)?;
    let (core, sock) = self.sock.into_parts();
    Ok(TcpListener::from_raw_sock(core, self.domain, sock))
  }

  /// Connects the bound socket to the first address of `addr` that matches the
  /// socket family.
  ///
  /// The socket keeps its local address and is connected as is, which is the
  /// hole-punching path.
  ///
  /// # Errors
  ///
  /// Returns [`TcpError::DomainMismatch`] or [`TcpError::NoAddr`] for an address
  /// of another source, and forwards the driver connect failure otherwise.
  pub async fn connect(self, addr: impl ToSockAddr) -> Result<TcpStream<D>, TcpError> {
    let (target, _) = candidates(addr.to_sock_addr()?, Some(self.domain))?;
    // The owned wrapper closes the handle on a failed or cancelled connect.
    self
      .core
      .driver()
      .tcp_connect(self.sock.sock(), target)
      .await?;
    let sock = self.sock.into_parts().1;
    Ok(TcpStream::from_raw_sock(self.core, sock))
  }

  /// Connects the bound socket and sends `init` as the first payload.
  ///
  /// # Errors
  ///
  /// Returns [`TcpError::DomainMismatch`] or [`TcpError::NoAddr`] collapsed to
  /// its portable class inside the buffer pair, and forwards the driver failure
  /// with the untouched payload otherwise.
  pub async fn connect_with<B: IoBuf>(
    self,
    addr: impl ToSockAddr,
    init: B,
  ) -> BufResult<(TcpStream<D>, usize), B> {
    let target = match addr
      .to_sock_addr()
      .map_err(TcpError::from)
      .and_then(|addr_li| candidates(addr_li, Some(self.domain)).map(|(target, _)| target))
    {
      Ok(target) => target,
      Err(err) => return (Err(err.into()), init),
    };
    // The owned wrapper closes the handle on a failed or cancelled connect while
    // the caller's payload still comes back unchanged.
    let (res, buf) = self
      .core
      .driver()
      .tcp_connect_with(self.sock.sock(), target, init)
      .await;
    match res {
      Ok(sent) => (
        Ok((
          TcpStream::from_raw_sock(self.core, self.sock.into_parts().1),
          sent,
        )),
        buf,
      ),
      Err(err) => (Err(err), buf),
    }
  }
}
