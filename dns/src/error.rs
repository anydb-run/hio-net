//! Failure vocabulary of the DNS layer.

use core::result::Result as CoreResult;
use std::io::Error as StdIoError;

use hio_trait::{ErrorKind, IoError};
use thiserror::Error as ThisError;

/// Why a lookup, a packet parse or a connection race failed.
#[derive(Debug, Clone, Copy, ThisError)]
pub enum DnsError {
  /// An operating system or socket call failed; forwarded unchanged.
  #[error(transparent)]
  Io(#[from] IoError),
  /// The host name is empty, has an empty label or exceeds the wire limit.
  #[error("invalid domain name")]
  InvalidName,
  /// The packet does not follow the RFC 1035 layout.
  #[error("malformed DNS packet")]
  MalformedPkt,
  /// The server marked the datagram as truncated.
  #[error("DNS response is truncated")]
  Truncated,
  /// The server answered with a failure code other than `NXDOMAIN`.
  #[error("DNS server reported a failure")]
  ServerFail,
  /// The server answered that the name does not exist.
  #[error("DNS name does not exist")]
  NxDomain,
  /// The configuration lists no name server.
  #[error("no DNS name server is configured")]
  NoNameServer,
  /// The response carries no address record of the requested type.
  #[error("no address record of the requested type")]
  NoRecord,
  /// Every attempt ended without a response before its deadline.
  #[error("DNS query timed out")]
  Timeout,
  /// Every Happy Eyeballs connection attempt failed.
  #[error("every connection attempt failed")]
  AllConnectFailed,
}

/// Convenience alias shared by the DNS layer.
pub type Result<T> = CoreResult<T, DnsError>;

impl DnsError {
  /// Portable error kind reported when this failure reaches the I/O layer.
  fn io_kind(self) -> ErrorKind {
    match self {
      Self::Io(err) => err.kind(),
      Self::Timeout => ErrorKind::TimedOut,
      Self::AllConnectFailed => ErrorKind::ConnectionRefused,
      Self::NxDomain | Self::NoRecord => ErrorKind::NotFound,
      Self::InvalidName
      | Self::MalformedPkt
      | Self::Truncated
      | Self::ServerFail
      | Self::NoNameServer => ErrorKind::InvalidData,
    }
  }
}

impl From<DnsError> for IoError {
  #[inline]
  fn from(err: DnsError) -> Self {
    match err {
      DnsError::Io(err) => err,
      other => Self::new(other.io_kind()),
    }
  }
}

impl From<DnsError> for StdIoError {
  #[inline]
  fn from(err: DnsError) -> Self {
    match err {
      DnsError::Io(err) => err.into(),
      other => Self::new(other.io_kind().to_std(), other),
    }
  }
}
