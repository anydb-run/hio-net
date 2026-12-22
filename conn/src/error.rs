//! Error vocabulary and result alias for the connection layer.

use core::{error::Error as CoreError, result::Result as CoreResult};

use hio_buf::BufError;
use hio_cert::CertError;
use hio_signal::SignalError;
use hio_tls::TlsError;
use hio_trait::{ErrorKind, IoError};
use thiserror::Error;

/// Failures raised while dialing, listening, framing, upgrading TLS, or
/// dehydrating idle connections.
#[derive(Debug, Error)]
pub enum Error {
  /// Transport or driver failure.
  #[error(transparent)]
  Io(#[from] IoError),
  /// TLS handshake or record-layer failure.
  #[error(transparent)]
  Tls(#[from] TlsError),
  /// Signal watch installation or runtime failure.
  #[error(transparent)]
  Signal(#[from] SignalError),
  /// Certificate parsing, loading, or cache failure.
  #[error(transparent)]
  Cert(#[from] CertError),
  /// Buffer pool or page-arena allocation failure.
  #[error(transparent)]
  Buf(#[from] BufError),
  /// Parked connection still held unread bytes or could not detach cleanly.
  #[error("idle connection cannot dehydrate without blocking")]
  IdleWouldBlock,
  /// Operation requires a TCP listener or TCP stream.
  #[error("operation requires a TCP stream or listener")]
  NotTcp,
  /// Invalid channel, listener, TLS, or overlay state transition.
  #[error("{0}")]
  State(&'static str),
  /// Wire length field smaller than the protocol minimum.
  #[error("frame length {len} is smaller than minimum {min}")]
  FrameLength {
    /// Declared frame length.
    len: usize,
    /// Minimum valid frame length.
    min: usize,
  },
  /// Frame exceeded the configured ceiling.
  #[error("frame length {len} exceeds limit {limit}")]
  FrameTooLarge {
    /// Declared or attempted frame length.
    len: usize,
    /// Configured frame ceiling.
    limit: usize,
  },
  /// Peer closed the stream cleanly or inside an incomplete frame.
  #[error("unexpected end of stream")]
  UnexpectedEof,
  /// Configured per-frame idle deadline elapsed.
  #[error("connection read timed out")]
  IdleTimeout,
  /// In-flight transfer or channel operation was cancelled or poisoned.
  #[error("connection operation cancelled")]
  Cancelled,
  /// Protocol-supplied error string.
  #[error("{0}")]
  Protocol(Box<str>),
  /// Opaque external protocol error.
  #[error(transparent)]
  Other(Box<dyn CoreError>),
}

impl Error {
  /// Constructs a protocol error from an owned or borrowed message.
  #[inline]
  pub fn protocol(msg: impl Into<Box<str>>) -> Self {
    Self::Protocol(msg.into())
  }

  /// Wraps an arbitrary error from a protocol implementation.
  #[inline]
  pub fn other(err: impl CoreError + 'static) -> Self {
    Self::Other(Box::new(err))
  }

  /// Returns `true` when the failure is a transient `WouldBlock` condition.
  #[inline]
  #[must_use]
  pub fn is_would_block(&self) -> bool {
    matches!(self, Self::IdleWouldBlock)
      || matches!(self, Self::Io(err) if err.kind() == ErrorKind::WouldBlock)
  }

  /// Returns `true` when the failure represents an EOF condition.
  #[inline]
  #[must_use]
  pub fn is_eof(&self) -> bool {
    matches!(self, Self::UnexpectedEof)
      || matches!(self, Self::Io(err) if err.kind() == ErrorKind::UnexpectedEof)
  }
}

/// Convenience result alias for the connection layer.
pub type Result<T> = CoreResult<T, Error>;
