//! Inline Tier 1 slot metadata and its Tier 2A cold-overlay handle.

use core::{mem::size_of, num::NonZeroU64};

use hio_sync::AbortToken;
use hio_trait::IdleKey;

use super::arena::DeepOverlay;
use crate::{overlay::DehydratedOverlay, stream::IdleTls};

/// Serialized overlay retained by one parked connection.
pub(super) enum IdleOverlayState {
  /// No overlay is retained.
  None,
  /// Tier 1 hot serialized overlay.
  Hot(DehydratedOverlay),
  /// Tier 2A cold overlay packed into the shared arena.
  Deep(DeepOverlay),
}

/// One dehydrated connection stored inline inside the idle set.
pub struct IdleSlot<S> {
  /// Position in `key_li`, maintained by O(1) swap-remove.
  pub(super) slot_idx: u32,
  /// Unique connection identifier owned by the caller.
  pub(super) id: u64,
  /// Handle of the socket paired with this slot.
  pub(super) key: IdleKey,
  /// Protocol-specific compact session payload.
  pub session: S,
  /// Parked TLS mode and optional userspace state.
  pub tls: IdleTls,
  /// Sole cancellation channel of a parked slot: the cancel path marks it
  /// and the sweep resumes the connection for termination.
  pub abort: bool,
  /// Protocol cancellation token supplied when the connection parked.
  pub(super) abort_token: AbortToken,
  /// Tier 1 hot or Tier 2A cold serialized overlay.
  pub(super) overlay: IdleOverlayState,
  /// Monotonic millisecond deadline when `idle_session_timeout` expires (`0` = unlimited).
  pub(super) idle_deadline_ms: u64,
  /// Monotonic millisecond deadline when Tier 1 moves to Tier 2A (`0` = disabled).
  pub(super) deep_at_ms: u64,
  /// Timing-wheel node index, or the wheel sentinel when no deadline is armed.
  pub(super) wheel_pos: u32,
  /// Optional tenant identifier owning this parked connection.
  pub(super) tenant_id: Option<NonZeroU64>,
}

/// Hard ceiling for the fixed per-connection slot metadata of Tier 1.
const IDLE_SLOT_META_LIMIT_BYTE: usize = 112;

/// Fixed metadata bytes of one parked slot, excluding the protocol session `S`.
pub const IDLE_SLOT_META_BYTE: usize = size_of::<IdleSlot<()>>();

const _: () = assert!(IDLE_SLOT_META_BYTE <= IDLE_SLOT_META_LIMIT_BYTE);

impl<S> IdleSlot<S> {
  /// Returns the caller-assigned connection identifier.
  #[inline]
  #[must_use]
  pub const fn id(&self) -> u64 {
    self.id
  }

  /// Returns the idle pool socket key paired with this slot.
  #[inline]
  #[must_use]
  pub const fn key(&self) -> IdleKey {
    self.key
  }

  /// Returns the optional tenant identifier owning this parked slot.
  #[inline]
  #[must_use]
  pub const fn tenant_id(&self) -> Option<NonZeroU64> {
    self.tenant_id
  }

  /// Returns the pool-relative monotonic idle deadline in milliseconds (`0` = unlimited).
  #[inline]
  #[must_use]
  pub const fn idle_deadline_ms(&self) -> u64 {
    self.idle_deadline_ms
  }

  /// Resident bytes retained by the Tier 1 hot payload or the Tier 2A arena.
  #[inline]
  #[must_use]
  pub fn overlay_byte(&self) -> usize {
    match &self.overlay {
      IdleOverlayState::None => 0,
      IdleOverlayState::Hot(overlay) => overlay.payload.len(),
      IdleOverlayState::Deep(deep) => deep.overlay_byte(),
    }
  }

  /// Earlier deadline the timing wheel should arm for this slot (`0` = none).
  #[inline]
  pub(super) fn wheel_deadline(&self) -> u64 {
    let deep_at_ms = if matches!(self.overlay, IdleOverlayState::Hot(_)) {
      self.deep_at_ms
    } else {
      0
    };
    match (self.idle_deadline_ms, deep_at_ms) {
      (0, 0) => 0,
      (0, deep) => deep,
      (idle, 0) => idle,
      (idle, deep) => idle.min(deep),
    }
  }

  /// Recomputes both monotonic deadlines after an inline request was served.
  pub fn rearm_deadline(&mut self, now_ms: u64, idle_timeout_ms: u64, deep_delay_ms: u64) {
    if idle_timeout_ms != 0 {
      self.idle_deadline_ms = deadline_after(now_ms, idle_timeout_ms);
    }
    if self.deep_at_ms != 0 {
      self.deep_at_ms = deadline_after(now_ms, deep_delay_ms);
    }
  }
}

/// Turns a relative millisecond duration into a monotonic deadline (`0` = disabled).
#[inline]
pub(super) fn deadline_after(now_ms: u64, delay_ms: u64) -> u64 {
  if delay_ms == 0 {
    0
  } else {
    now_ms.saturating_add(delay_ms)
  }
}

/// Swaps the tail key into `slot_idx` and returns the moved key, if any.
pub(super) fn swap_remove_slot(key_li: &mut Vec<IdleKey>, slot_idx: usize) -> Option<IdleKey> {
  let last = key_li.len().checked_sub(1)?;
  if slot_idx > last {
    return None;
  }
  key_li.swap_remove(slot_idx);
  (slot_idx < last).then(|| key_li[slot_idx])
}
