//! Executor reclaim flag shared by the idle pool and its driver loop.

use core::cell::Cell;

use hio_sync::mpsc;
use hio_trait::ReclaimHook;

/// Shared flag set by the 1 Hz executor reclaim tick.
pub(super) struct ReclaimTick {
  /// Whether a reclaim pass is due.
  due: Cell<bool>,
  /// Whether slab pages or arena blocks may still need a reclaim pass.
  dirty: Cell<bool>,
  /// Driver wake-up so an empty pool still runs the reclaim pass.
  wake: mpsc::Sender<()>,
}

impl ReclaimTick {
  /// Creates a flag that is not yet due and wakes the driver when it fires.
  pub(super) fn new(wake: mpsc::Sender<()>) -> Self {
    Self {
      due: Cell::new(false),
      dirty: Cell::new(false),
      wake,
    }
  }

  /// Whether a reclaim pass is pending.
  #[inline]
  pub(super) fn pending(&self) -> bool {
    self.dirty.get()
  }

  /// Clears the dirty flag once a pass found nothing more to release.
  #[inline]
  pub(super) fn settle(&self) {
    self.dirty.set(false);
  }

  /// Marks pending reclaim work and consumes a due tick.
  #[inline]
  pub(super) fn take_due(&self) -> bool {
    self.due.replace(false)
  }

  /// Arms the hook for one pending reclaim pass.
  #[inline]
  pub(super) fn mark(&self) {
    self.dirty.set(true);
  }

  /// Returns a handle that wakes the owning idle driver loop.
  #[inline]
  pub(super) fn wake_clone(&self) -> mpsc::Sender<()> {
    self.wake.clone()
  }
}

impl ReclaimHook for ReclaimTick {
  #[inline]
  fn on_reclaim(&self, _now_ns: u64) {
    self.due.set(true);
    let _ = self.wake.try_send(());
  }

  #[inline]
  fn has_reclaim(&self) -> bool {
    self.dirty.get()
  }
}
