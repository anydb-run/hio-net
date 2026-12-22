//! Protocol-neutral frame codec trait, header types, and configuration.

use core::time::Duration;

use crate::error::{Error, Result};

/// Bytes requested in one read when the buffer has no larger target.
pub const DEFAULT_READ_CHUNK: usize = 16 * 1024;
/// Pending write bytes that trigger an automatic flush.
pub const DEFAULT_FLUSH_THRESHOLD: usize = 64 * 1024;
/// Largest frame accepted by default, including its header.
pub const DEFAULT_MAX_FRAME: usize = 16 * 1024 * 1024;
/// Widest header any supported wire layout writes.
pub const FRAME_HEAD_MAX: usize = 8;

/// Width of a length-prefixed packet header field.
pub(super) const LEN_FIELD_LEN: usize = 4;

/// Tuning of one framed channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameCfg {
  /// Bytes requested per read when no larger target is known.
  pub read_chunk: usize,
  /// Pending write bytes that trigger an automatic flush.
  pub flush_threshold: usize,
  /// Largest frame accepted, including its header.
  pub max_frame: usize,
  /// Per-frame read deadline; `None` waits forever.
  pub idle_timeout: Option<Duration>,
}

impl Default for FrameCfg {
  fn default() -> Self {
    Self {
      read_chunk: DEFAULT_READ_CHUNK,
      flush_threshold: DEFAULT_FLUSH_THRESHOLD,
      max_frame: DEFAULT_MAX_FRAME,
      idle_timeout: None,
    }
  }
}

impl FrameCfg {
  /// Normalizes zero fields to the smallest value that still makes progress.
  #[must_use]
  pub const fn normalized(self) -> Self {
    Self {
      read_chunk: if self.read_chunk == 0 {
        1
      } else {
        self.read_chunk
      },
      flush_threshold: if self.flush_threshold == 0 {
        1
      } else {
        self.flush_threshold
      },
      max_frame: if self.max_frame < FRAME_HEAD_MAX {
        FRAME_HEAD_MAX
      } else {
        self.max_frame
      },
      idle_timeout: self.idle_timeout,
    }
  }
}

/// Header of one wire frame, decoded before the body is buffered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameHead {
  /// Protocol tag carried by the header, or `0` when the layout has none.
  pub tag: u8,
  /// Total frame length, including the header.
  pub total: usize,
  /// Offset of the body inside the frame.
  pub body_at: usize,
}

/// One frame borrowed from the channel's receive buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame<'a> {
  /// Protocol tag carried by the header.
  pub tag: u8,
  /// Body after the header.
  pub body: &'a [u8],
}

/// One length-prefixed packet: a big-endian total length, a protocol code, and
/// the payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LenPacket<'a> {
  /// Protocol code that follows the length field.
  pub code: u32,
  /// Packet payload after the code.
  pub body: &'a [u8],
}

/// Static wire layout of one protocol.
pub trait FrameCodec: 'static {
  /// Bytes that must be buffered before [`Self::parse`] can decode a header.
  const HEAD_LEN: usize;

  /// Decodes one header; `head` holds at least [`Self::HEAD_LEN`] bytes.
  ///
  /// The returned `total` and `body_at` must satisfy
  /// `HEAD_LEN <= body_at <= total <= max_frame`.
  ///
  /// # Errors
  ///
  /// Returns a framing failure when the declared length cannot hold the header
  /// or exceeds `max_frame`.
  fn parse(head: &[u8], max_frame: usize) -> Result<FrameHead>;

  /// Writes the header of a `body_len`-byte body with `tag` into `head`.
  ///
  /// The implementation must fill exactly [`Self::HEAD_LEN`] leading bytes.
  fn encode(tag: u8, body_len: usize, head: &mut [u8; FRAME_HEAD_MAX]);
}

/// Validates a decoded frame header against `head_len` and `max_frame`.
#[inline]
pub(super) fn validate_head(
  head: FrameHead,
  head_len: usize,
  max_frame: usize,
) -> Result<FrameHead> {
  if head.body_at < head_len || head.body_at > head.total {
    return Err(Error::State("frame codec returned an invalid header"));
  }
  if head.total > max_frame {
    return Err(Error::FrameTooLarge {
      len: head.total,
      limit: max_frame,
    });
  }
  Ok(head)
}

/// Decodes a big-endian `u32` field from an optional receive block.
///
/// # Errors
///
/// Returns [`Error::State`] when no block is allocated or the field does not
/// fit.
pub fn decode_be_u32(rbuf: Option<&[u8]>, pos: usize) -> Result<u32> {
  let buf = rbuf.ok_or(Error::State("frame buffer is not allocated"))?;
  let field = buf.get(pos..pos + LEN_FIELD_LEN).ok_or(Error::State(
    "frame buffer is shorter than its length field",
  ))?;
  let bytes: [u8; LEN_FIELD_LEN] = field
    .try_into()
    .map_err(|_| Error::State("frame buffer is shorter than its length field"))?;
  Ok(u32::from_be_bytes(bytes))
}
