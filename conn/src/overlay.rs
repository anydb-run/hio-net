//! Generic versioned codec for compact idle-session overlays.
//!
//! A protocol session serializes its cold fields with [`OverlayWriter`] and
//! restores them with [`OverlayReader`]. Every scalar field is big-endian and
//! every variable-width field carries a `u32` length, so the same payload
//! decodes identically across architectures. The reader never allocates and
//! borrows slices directly out of the parked payload.

use core::str;

use crate::error::{Error, Result};

/// Failure of a field wider than the `u32` length prefix.
const LEN_LIMIT: &str = "overlay field exceeds its u32 length";

/// Compact serialized session state kept while a socket rests in the idle pool.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DehydratedOverlay {
  /// Exact-capacity serialized payload removing any trailing `Vec` slack.
  pub payload: Box<[u8]>,
}

/// Builder for one compact session overlay.
#[derive(Default)]
pub struct OverlayWriter {
  /// Append-only byte buffer holding encoded fields.
  buf: Vec<u8>,
}

impl OverlayWriter {
  /// Creates an empty writer.
  #[inline]
  #[must_use]
  pub fn new() -> Self {
    Self { buf: Vec::new() }
  }

  /// Creates an empty writer with space for `cap` bytes.
  #[inline]
  #[must_use]
  pub fn with_capacity(cap: usize) -> Self {
    Self {
      buf: Vec::with_capacity(cap),
    }
  }

  /// Resets the writer while retaining its allocated capacity for reuse.
  #[inline]
  pub fn clear(&mut self) {
    self.buf.clear();
  }

  /// Appends one byte in place.
  #[inline]
  pub fn push_u8(&mut self, val: u8) {
    self.buf.push(val);
  }

  /// Appends one big-endian 16-bit value in place.
  #[inline]
  pub fn push_u16(&mut self, val: u16) {
    self.buf.extend_from_slice(&val.to_be_bytes());
  }

  /// Appends one big-endian 32-bit value in place.
  #[inline]
  pub fn push_u32(&mut self, val: u32) {
    self.buf.extend_from_slice(&val.to_be_bytes());
  }

  /// Appends one big-endian 64-bit value in place.
  #[inline]
  pub fn push_u64(&mut self, val: u64) {
    self.buf.extend_from_slice(&val.to_be_bytes());
  }

  /// Appends a `u32`-length-prefixed byte slice in place.
  ///
  /// # Errors
  ///
  /// Returns [`Error::State`] when the slice is wider than `u32::MAX`.
  #[inline]
  pub fn push_slice(&mut self, val: &[u8]) -> Result<()> {
    let len = u32::try_from(val.len()).map_err(|_| Error::State(LEN_LIMIT))?;
    self.buf.reserve(4 + val.len());
    self.buf.extend_from_slice(&len.to_be_bytes());
    self.buf.extend_from_slice(val);
    Ok(())
  }

  /// Appends a `u32`-length-prefixed UTF-8 string in place.
  ///
  /// # Errors
  ///
  /// Returns [`Error::State`] when the string is wider than `u32::MAX`.
  #[inline]
  pub fn push_str(&mut self, val: &str) -> Result<()> {
    self.push_slice(val.as_bytes())
  }

  /// Appends one byte.
  #[inline]
  #[must_use]
  pub fn u8(mut self, val: u8) -> Self {
    self.buf.push(val);
    self
  }

  /// Appends one big-endian 16-bit value.
  #[inline]
  #[must_use]
  pub fn u16(mut self, val: u16) -> Self {
    self.buf.extend_from_slice(&val.to_be_bytes());
    self
  }

  /// Appends one big-endian 32-bit value.
  #[inline]
  #[must_use]
  pub fn u32(mut self, val: u32) -> Self {
    self.buf.extend_from_slice(&val.to_be_bytes());
    self
  }

  /// Appends one big-endian 64-bit value.
  #[inline]
  #[must_use]
  pub fn u64(mut self, val: u64) -> Self {
    self.buf.extend_from_slice(&val.to_be_bytes());
    self
  }

  /// Appends a `u32`-length-prefixed byte slice.
  ///
  /// # Errors
  ///
  /// Returns [`Error::State`] when the slice is wider than `u32::MAX`.
  #[inline]
  pub fn slice(mut self, val: &[u8]) -> Result<Self> {
    let len = u32::try_from(val.len()).map_err(|_| Error::State(LEN_LIMIT))?;
    self.buf.reserve(4 + val.len());
    self.buf.extend_from_slice(&len.to_be_bytes());
    self.buf.extend_from_slice(val);
    Ok(self)
  }

  /// Appends a `u32`-length-prefixed UTF-8 string.
  ///
  /// # Errors
  ///
  /// Returns [`Error::State`] when the string is wider than `u32::MAX`.
  #[inline]
  pub fn str(self, val: &str) -> Result<Self> {
    self.slice(val.as_bytes())
  }

  /// Encoded byte count so far.
  #[inline]
  #[must_use]
  pub fn len(&self) -> usize {
    self.buf.len()
  }

  /// Whether nothing has been encoded yet.
  #[inline]
  #[must_use]
  pub fn is_empty(&self) -> bool {
    self.buf.is_empty()
  }

  /// Returns a borrowed slice of the encoded bytes without freezing.
  #[inline]
  #[must_use]
  pub fn as_slice(&self) -> &[u8] {
    &self.buf
  }

  /// Freezes the payload into an overlay owned by the idle pool.
  #[must_use]
  pub fn finish(self) -> DehydratedOverlay {
    DehydratedOverlay {
      payload: self.buf.into_boxed_slice(),
    }
  }

  /// Copies the encoded bytes into an exact-capacity overlay and resets the
  /// writer while preserving its backing allocation for reuse.
  #[must_use]
  pub fn finish_reuse(&mut self) -> DehydratedOverlay {
    let payload = Box::from(self.buf.as_slice());
    self.buf.clear();
    DehydratedOverlay { payload }
  }
}

/// Borrowing decoder for one compact session overlay.
pub struct OverlayReader<'a> {
  /// Remaining unread bytes inside the overlay payload.
  rem: &'a [u8],
}

impl<'a> OverlayReader<'a> {
  /// Borrows one overlay payload.
  #[inline]
  #[must_use]
  pub const fn new(payload: &'a [u8]) -> Self {
    Self { rem: payload }
  }

  /// Unread byte count.
  #[inline]
  #[must_use]
  pub const fn remaining(&self) -> usize {
    self.rem.len()
  }

  /// Whether every byte was consumed.
  #[inline]
  #[must_use]
  pub const fn is_empty(&self) -> bool {
    self.rem.is_empty()
  }

  /// Reads one byte.
  ///
  /// # Errors
  ///
  /// Returns [`Error::State`] when the payload is truncated.
  #[inline]
  pub fn u8(&mut self) -> Result<u8> {
    let (&val, rest) = self.rem.split_first().ok_or_else(truncated)?;
    self.rem = rest;
    Ok(val)
  }

  /// Reads one big-endian 16-bit value.
  ///
  /// # Errors
  ///
  /// Returns [`Error::State`] when the payload is truncated.
  #[inline]
  pub fn u16(&mut self) -> Result<u16> {
    let (raw, rest) = self.rem.split_first_chunk::<2>().ok_or_else(truncated)?;
    self.rem = rest;
    Ok(u16::from_be_bytes(*raw))
  }

  /// Reads one big-endian 32-bit value.
  ///
  /// # Errors
  ///
  /// Returns [`Error::State`] when the payload is truncated.
  #[inline]
  pub fn u32(&mut self) -> Result<u32> {
    let (raw, rest) = self.rem.split_first_chunk::<4>().ok_or_else(truncated)?;
    self.rem = rest;
    Ok(u32::from_be_bytes(*raw))
  }

  /// Reads one big-endian 64-bit value.
  ///
  /// # Errors
  ///
  /// Returns [`Error::State`] when the payload is truncated.
  #[inline]
  pub fn u64(&mut self) -> Result<u64> {
    let (raw, rest) = self.rem.split_first_chunk::<8>().ok_or_else(truncated)?;
    self.rem = rest;
    Ok(u64::from_be_bytes(*raw))
  }

  /// Reads one `u32`-length-prefixed byte slice.
  ///
  /// # Errors
  ///
  /// Returns [`Error::State`] when the length or the slice is truncated.
  #[inline]
  pub fn slice(&mut self) -> Result<&'a [u8]> {
    let len = self.u32()? as usize;
    let (slice, rest) = self.rem.split_at_checked(len).ok_or_else(truncated)?;
    self.rem = rest;
    Ok(slice)
  }

  /// Reads one `u32`-length-prefixed UTF-8 string.
  ///
  /// # Errors
  ///
  /// Returns [`Error::State`] when the payload is truncated or not UTF-8.
  #[inline]
  pub fn str(&mut self) -> Result<&'a str> {
    str::from_utf8(self.slice()?).map_err(|_| Error::State("overlay string is not UTF-8"))
  }
}

/// Returns the truncation error for [`OverlayReader`].
#[cold]
#[inline(never)]
const fn truncated() -> Error {
  Error::State("overlay payload is truncated")
}
