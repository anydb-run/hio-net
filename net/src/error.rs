//! Policy failure of the shared network base layer.

use core::{net::AddrParseError, result::Result as CoreResult};
#[cfg(feature = "std")]
use std::io::{Error as StdIoError, ErrorKind as StdErrorKind};

use hio_trait::IoError;
use thiserror::Error as ThisError;

/// Why an address conversion was rejected.
#[derive(Debug, ThisError)]
pub enum NetError {
  /// Text could not be parsed as a socket address.
  #[error("invalid socket address: {0}")]
  InvalidAddr(#[from] AddrParseError),
  /// The address source yielded no socket address.
  #[error("no socket address produced")]
  EmptyAddr,
}

/// Convenience alias shared by the network base layer.
pub type Result<T> = CoreResult<T, NetError>;

/// Collapses a network failure into the closest standard error.
#[cfg(feature = "std")]
impl From<NetError> for StdIoError {
  #[inline]
  fn from(err: NetError) -> Self {
    Self::new(StdErrorKind::InvalidInput, err)
  }
}

impl From<NetError> for IoError {
  #[inline]
  fn from(err: NetError) -> Self {
    #[cfg(feature = "std")]
    {
      StdIoError::from(err).into()
    }
    // The portable carrier has no message, so a policy failure keeps only its
    // class.
    #[cfg(not(feature = "std"))]
    {
      let _ = err;
      IoError::new(hio_trait::ErrorKind::InvalidInput)
    }
  }
}
