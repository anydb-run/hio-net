//! Non-zero coalesced segment size.

use core::num::NonZeroU16;

/// Segment size of a coalesced datagram send.
///
/// The value is the only way a segment size reaches a send entry point, so a
/// zero size cannot be expressed and no send has to reject one at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegSize(NonZeroU16);

impl SegSize {
  /// Builds a segment size, reporting `None` for zero.
  #[inline]
  pub const fn new(size: u16) -> Option<Self> {
    match NonZeroU16::new(size) {
      Some(size) => Some(Self(size)),
      None => None,
    }
  }

  /// Segment size in bytes.
  #[inline]
  pub const fn get(self) -> u16 {
    self.0.get()
  }
}
