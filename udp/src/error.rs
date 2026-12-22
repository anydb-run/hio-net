//! Failure type of the datagram layer.
//!
//! One enum names every way a datagram operation can fail, so a caller matches
//! once instead of unwrapping a nested `IoError`. Conversions into the standard
//! error keep the original message, while the portable [`IoError`] keeps the
//! kind and the raw OS code.

use core::result;
use std::io::{Error as StdIoError, ErrorKind as StdErrorKind};

use hio_net::NetError;
use hio_trait::{ErrorKind, IoError};
use thiserror::Error as ThisError;

/// Message of a send queue that already holds the maximum datagram count.
const TXT_BATCH_FULL: &str = "udp batch already holds the maximum datagram count";
/// Message of a port pool that would run past the last usable port.
const TXT_PORT_OVERFLOW: &str = "udp port pool runs past the last usable port";

/// Why a datagram operation failed.
#[derive(Debug, ThisError)]
pub enum UdpError {
  /// Address conversion failed.
  #[error(transparent)]
  Net(#[from] NetError),
  /// An operating-system call failed; forwarded unchanged.
  #[error(transparent)]
  Io(#[from] IoError),
  /// A batch operation found no datagram to work on.
  #[error("udp batch is empty")]
  EmptyBatch,
  /// A send queue already holds the maximum number of datagrams.
  #[error("{TXT_BATCH_FULL}")]
  BatchFull,
  /// A port pool would run past the last usable port.
  #[error("{TXT_PORT_OVERFLOW}")]
  PortOverflow,
}

/// Convenience alias of the datagram layer.
pub type Result<T> = result::Result<T, UdpError>;

impl From<UdpError> for StdIoError {
  #[inline]
  fn from(err: UdpError) -> Self {
    match err {
      UdpError::Net(err) => err.into(),
      UdpError::Io(err) => err.into(),
      err @ (UdpError::EmptyBatch | UdpError::BatchFull | UdpError::PortOverflow) => {
        Self::new(StdErrorKind::InvalidInput, err)
      }
    }
  }
}

impl From<UdpError> for IoError {
  #[inline]
  fn from(err: UdpError) -> Self {
    match err {
      UdpError::Net(err) => err.into(),
      UdpError::Io(err) => err,
      // The portable carrier has no message, so a policy failure keeps only
      // its class.
      _ => IoError::new(ErrorKind::InvalidInput),
    }
  }
}
