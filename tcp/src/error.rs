//! Failure of the linear TCP socket builder.
//!
//! The builder steps fail in distinguishable ways: an address of another family
//! and an exhausted candidate source are separate variants instead of two copies
//! of one `InvalidInput` [`IoError`]. Conversions into the standard error keep
//! the transport failure unchanged and map the policy failures onto the
//! invalid-input class.

use std::io::{Error as StdIoError, ErrorKind as StdErrorKind};

use hio_net::NetError;
use hio_trait::{ErrorKind, IoError};
use thiserror::Error as ThisError;

/// Why a step of [`TcpSock`](crate::TcpSock) was rejected.
#[derive(Debug, ThisError)]
pub enum TcpError {
  /// Address conversion or source iteration failed.
  #[error(transparent)]
  Net(#[from] NetError),
  /// An operating-system call failed; forwarded unchanged.
  #[error(transparent)]
  Io(#[from] IoError),
  /// The address source holds addresses, but none of them belongs to the
  /// socket family.
  #[error("no candidate address matches the socket domain")]
  DomainMismatch,
  /// The address source produced no address at all.
  #[error("the address source produced no address")]
  NoAddr,
}

/// Collapses a builder failure into the closest standard error.
impl From<TcpError> for StdIoError {
  #[inline]
  fn from(err: TcpError) -> Self {
    match err {
      TcpError::Net(err) => err.into(),
      TcpError::Io(err) => err.into(),
      err => Self::new(StdErrorKind::InvalidInput, err),
    }
  }
}

/// Collapses a builder failure into the portable error.
impl From<TcpError> for IoError {
  #[inline]
  fn from(err: TcpError) -> Self {
    match err {
      TcpError::Net(err) => err.into(),
      TcpError::Io(err) => err,
      // The portable carrier has no message, so a policy failure keeps only
      // its class.
      _ => IoError::new(ErrorKind::InvalidInput),
    }
  }
}
