//! Shared TCP and local-socket dialer for protocol clients.

use std::{
  net::{IpAddr, SocketAddr},
  path::Path,
};

use hio_dns::{Resolver, connect_happy_with};
use hio_net::NetCore;
use hio_tcp::{TcpSock, TcpStream};
use hio_trait::{AsKtlsFd, Domain, ErrorKind, IoError, SockCfg, TcpDriver, UdpDriver, UdsDriver};
use hio_uds::UnixStream;

use crate::{
  error::{Error, Result},
  framed::{FrameCfg, FrameCodec, FramedStream},
  picker::{DialContext, DialOutcome, SourceIpPickerSpi},
  stream::IoStream,
};

/// Destination of one client connection.
pub enum Endpoint<'a> {
  /// Host name or numeric address dialed with Happy Eyeballs v2.
  Tcp {
    /// Host name or numeric address.
    host: &'a str,
    /// Destination port.
    port: u16,
  },
  /// Unix domain socket path.
  Uds(&'a Path),
}

/// Dials any supported destination into a framed channel on `core`.
///
/// # Errors
///
/// Returns the resolution, connect, or socket-option failure.
pub async fn dial<D: TcpDriver + UdsDriver + UdpDriver, C: FrameCodec>(
  core: NetCore<D>,
  resolver: &Resolver<D>,
  endpoint: Endpoint<'_>,
  cfg: FrameCfg,
) -> Result<FramedStream<IoStream<D>, C>>
where
  D::Sock: AsKtlsFd,
{
  let pool = core.shared_pool();
  let io = match endpoint {
    Endpoint::Tcp { host, port } => connect_tcp(core, resolver, host, port).await?,
    Endpoint::Uds(path) => connect_uds(core, path).await?,
  };
  Ok(FramedStream::with_pool(io, cfg, pool))
}

/// Dials a host name or numeric address on `core` with `TCP_NODELAY`.
///
/// # Errors
///
/// Returns the resolution, connect, or socket-option failure.
pub async fn connect_tcp<D: TcpDriver + UdsDriver + UdpDriver>(
  core: NetCore<D>,
  resolver: &Resolver<D>,
  host: &str,
  port: u16,
) -> Result<IoStream<D>>
where
  D::Sock: AsKtlsFd,
{
  let stream = if let Ok(ip) = host.parse::<IpAddr>() {
    TcpStream::connect(core, SocketAddr::new(ip, port)).await?
  } else {
    let racer_core = core.clone();
    let (tcp, _peer) = connect_happy_with(resolver, host, port, move |addr| {
      let dial_core = racer_core.clone();
      async move { TcpStream::connect(dial_core, addr).await }
    })
    .await?;
    tcp
  };
  stream.set_nodelay(true)?;
  Ok(IoStream::Tcp(stream))
}

fn outcome_from_io(err: &IoError) -> DialOutcome {
  match err.kind() {
    ErrorKind::ConnectionRefused => DialOutcome::ConnectRefused,
    ErrorKind::TimedOut => DialOutcome::Timeout,
    _ => DialOutcome::Other,
  }
}

fn outcome_from_err(err: &Error) -> DialOutcome {
  match err {
    Error::Io(io_err) => outcome_from_io(io_err),
    Error::IdleTimeout => DialOutcome::Timeout,
    _ => DialOutcome::Other,
  }
}

/// Dials a concrete socket address on `core` using a per-core source IP picker.
///
/// When `picker` returns `Some(src_ip)` matching the address family of `target`,
/// the socket is opened with `freebind`, `bind_address_no_port`, and `nodelay`
/// before binding to `(src_ip, 0)` and connecting. Otherwise the dial falls back
/// to the OS-selected source address and applies `TCP_NODELAY` after connecting.
/// Regardless of dial success or failure, `picker.report_outcome` is invoked.
///
/// # Errors
///
/// Returns the picker error (wrapped as [`Error::Protocol`]), bind failure,
/// connect failure, or socket-option failure.
pub async fn connect_tcp_with_picker<D: TcpDriver, P: SourceIpPickerSpi>(
  core: NetCore<D>,
  target: SocketAddr,
  target_host: &str,
  sender_domain: &str,
  attempt: u16,
  picker: &P,
) -> Result<TcpStream<D>> {
  let ctx = DialContext {
    target_host,
    target_addr: target,
    sender_domain,
    attempt,
  };
  let picked = picker
    .pick_source(&ctx)
    .await
    .map_err(|err| Error::protocol(err.to_string()))?;
  let matched_src = picked.filter(|src| {
    matches!(
      (src, target),
      (IpAddr::V4(_), SocketAddr::V4(_)) | (IpAddr::V6(_), SocketAddr::V6(_))
    )
  });

  let res: Result<TcpStream<D>> = if let Some(src_ip) = matched_src {
    let cfg = SockCfg::new()
      .with_freebind(true)
      .with_bind_address_no_port(true)
      .with_nodelay(true);
    match TcpSock::with_opt(core, Domain::from_addr(target), cfg).bind(SocketAddr::new(src_ip, 0)) {
      Ok(bound) => bound
        .connect(target)
        .await
        .map_err(|err| Error::Io(IoError::from(err))),
      Err(err) => Err(Error::Io(IoError::from(err))),
    }
  } else {
    match TcpStream::connect(core, target).await {
      Ok(stream) => stream.set_nodelay(true).map(|()| stream).map_err(Error::Io),
      Err(err) => Err(Error::Io(err)),
    }
  };

  match res {
    Ok(stream) => {
      picker
        .report_outcome(&ctx, matched_src, DialOutcome::Connected)
        .await;
      Ok(stream)
    }
    Err(err) => {
      picker
        .report_outcome(&ctx, matched_src, outcome_from_err(&err))
        .await;
      Err(err)
    }
  }
}

/// Dials a Unix domain socket on `core`.
///
/// # Errors
///
/// Returns the connect failure.
pub async fn connect_uds<D: TcpDriver + UdsDriver>(
  core: NetCore<D>,
  path: impl AsRef<Path>,
) -> Result<IoStream<D>>
where
  D::Sock: AsKtlsFd,
{
  let stream = UnixStream::connect(core, path).await?;
  Ok(IoStream::Uds(stream))
}
