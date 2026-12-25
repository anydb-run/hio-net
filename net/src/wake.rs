//! Core-local ready-slot waker multiplexer for non-`'static` futures.
//!
//! A parent task driving multiple non-`'static` futures inside a single
//! `poll_fn` (for example per-connection futures borrowing a zone table or
//! abort token) allocates one [`WakeSlot`] per active slot. Each slot hands its
//! own [`Waker`] to its child future so only slots whose waker fired are
//! polled on the next wakeup, avoiding `O(N)` full-set scans over idle slots.
//!
//! Because [`core::task::Waker`] is unconditionally `Send + Sync`, a child future
//! may clone its waker and wake it from another core or a blocking worker
//! pool. All waker-reachable state therefore uses atomic reference counting and
//! synchronized readiness queues, while dropping the parent waker or notifying
//! it happens outside the internal lock so re-entrant wakers cannot deadlock.

use alloc::vec::Vec;
use core::task::Waker;

/// Synchronized cross-thread waker storage behind [`LocalWakeSet`] and [`WakeSlot`].
mod sync_wake {
  #![expect(
    clippy::disallowed_types,
    reason = "WakeSlot exposes core::task::Waker which is unconditionally Send + Sync"
  )]

  use alloc::{collections::VecDeque, sync::Arc};
  #[cfg(not(feature = "std"))]
  use core::{
    cell::UnsafeCell,
    hint::spin_loop,
    ops::{Deref, DerefMut},
  };
  use core::{
    sync::atomic::{AtomicBool, Ordering},
    task::{RawWaker, RawWakerVTable, Waker},
  };
  #[cfg(feature = "std")]
  use std::sync::{Mutex, MutexGuard, PoisonError};

  #[cfg(feature = "std")]
  struct HubLock<T>(Mutex<T>);

  #[cfg(feature = "std")]
  impl<T> HubLock<T> {
    #[inline]
    const fn new(val: T) -> Self {
      Self(Mutex::new(val))
    }

    #[inline]
    fn lock(&self) -> MutexGuard<'_, T> {
      self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
  }

  #[cfg(not(feature = "std"))]
  struct HubLock<T> {
    locked: AtomicBool,
    val: UnsafeCell<T>,
  }

  // SAFETY: `locked` enforces exclusive access to `val` across threads when `T: Send`.
  #[cfg(not(feature = "std"))]
  unsafe impl<T: Send> Send for HubLock<T> {}
  // SAFETY: `locked` enforces exclusive access to `val` across threads when `T: Send`.
  #[cfg(not(feature = "std"))]
  unsafe impl<T: Send> Sync for HubLock<T> {}

  #[cfg(not(feature = "std"))]
  struct HubGuard<'a, T>(&'a HubLock<T>);

  #[cfg(not(feature = "std"))]
  impl<T> Deref for HubGuard<'_, T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
      // SAFETY: the guard holds the spin lock exclusively.
      unsafe { &*self.0.val.get() }
    }
  }

  #[cfg(not(feature = "std"))]
  impl<T> DerefMut for HubGuard<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
      // SAFETY: the guard holds the spin lock exclusively.
      unsafe { &mut *self.0.val.get() }
    }
  }

  #[cfg(not(feature = "std"))]
  impl<T> Drop for HubGuard<'_, T> {
    #[inline]
    fn drop(&mut self) {
      self.0.locked.store(false, Ordering::Release);
    }
  }

  #[cfg(not(feature = "std"))]
  impl<T> HubLock<T> {
    #[inline]
    const fn new(val: T) -> Self {
      Self {
        locked: AtomicBool::new(false),
        val: UnsafeCell::new(val),
      }
    }

    #[inline]
    fn lock(&self) -> HubGuard<'_, T> {
      while self
        .locked
        .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
      {
        spin_loop();
      }
      HubGuard(self)
    }
  }

  struct WakeHubState {
    parent: Option<Waker>,
    ready_li: VecDeque<usize>,
  }

  pub(super) struct WakeHub {
    state: HubLock<WakeHubState>,
  }

  impl WakeHub {
    #[inline]
    pub(super) fn new() -> Self {
      Self {
        state: HubLock::new(WakeHubState {
          parent: None,
          ready_li: VecDeque::new(),
        }),
      }
    }

    #[inline]
    pub(super) fn arm_parent(&self, parent_waker: &Waker) {
      let same = self
        .state
        .lock()
        .parent
        .as_ref()
        .is_some_and(|existing| existing.will_wake(parent_waker));
      if same {
        return;
      }
      let cloned = parent_waker.clone();
      let displaced = self.state.lock().parent.replace(cloned);
      drop(displaced);
    }

    #[inline]
    fn push_ready(&self, slot: usize) -> Option<Waker> {
      let mut state = self.state.lock();
      state.ready_li.push_back(slot);
      state.parent.take()
    }

    #[inline]
    pub(super) fn drain_into(&self, out: &mut super::Vec<usize>) -> usize {
      let mut state = self.state.lock();
      while let Some(slot) = state.ready_li.pop_front() {
        out.push(slot);
      }
      out.len()
    }
  }

  pub(super) struct SlotTarget {
    hub: Arc<WakeHub>,
    slot: usize,
    queued: AtomicBool,
    alive: AtomicBool,
  }

  impl SlotTarget {
    fn wake_by_ref(&self) {
      if !self.alive.load(Ordering::Acquire) || self.queued.swap(true, Ordering::AcqRel) {
        return;
      }
      if let Some(waker) = self.hub.push_ready(self.slot) {
        waker.wake();
      }
    }

    #[inline]
    pub(super) fn prepare_poll(&self) {
      self.queued.swap(false, Ordering::AcqRel);
    }

    #[inline]
    pub(super) fn mark_dead(&self) {
      self.alive.store(false, Ordering::Release);
    }
  }

  static SLOT_VTABLE: RawWakerVTable =
    RawWakerVTable::new(slot_clone, slot_wake, slot_wake_by_ref, slot_drop);

  /// Clones a slot waker safely from any thread.
  ///
  /// # Safety
  ///
  /// `data` must be a non-null pointer previously produced by `Arc::into_raw` on
  /// a live `SlotTarget` with strong count at least one.
  unsafe fn slot_clone(data: *const ()) -> RawWaker {
    let ptr = data.cast::<SlotTarget>();
    // SAFETY: `data` came from `Arc::into_raw` on a live `SlotTarget` whose
    // strong count remains >= 1 for the duration of this clone.
    unsafe { Arc::increment_strong_count(ptr) };
    RawWaker::new(data, &SLOT_VTABLE)
  }

  /// Wakes the target slot and consumes this waker's strong reference.
  ///
  /// # Safety
  ///
  /// `data` must own one strong reference produced by `Arc::into_raw`.
  unsafe fn slot_wake(data: *const ()) {
    // SAFETY: `wake` consumes this waker's strong reference to `SlotTarget`.
    let target = unsafe { Arc::from_raw(data.cast::<SlotTarget>()) };
    target.wake_by_ref();
  }

  /// Wakes the target slot without consuming the waker.
  ///
  /// # Safety
  ///
  /// `data` must point to a live `SlotTarget` whose strong count remains >= 1
  /// across this call.
  unsafe fn slot_wake_by_ref(data: *const ()) {
    let ptr = data.cast::<SlotTarget>();
    // SAFETY: caller keeps the waker alive while calling `wake_by_ref`, so
    // `SlotTarget` remains valid and uses only synchronized atomics and locks.
    let target = unsafe { &*ptr };
    target.wake_by_ref();
  }

  /// Releases one strong reference to the target slot.
  ///
  /// # Safety
  ///
  /// `data` must own one strong reference produced by `Arc::into_raw`.
  unsafe fn slot_drop(data: *const ()) {
    // SAFETY: `drop` consumes this waker's strong reference to `SlotTarget`.
    drop(unsafe { Arc::from_raw(data.cast::<SlotTarget>()) });
  }

  #[inline]
  pub(super) fn new_hub() -> Arc<WakeHub> {
    Arc::new(WakeHub::new())
  }

  #[inline]
  pub(super) fn new_slot(hub: &Arc<WakeHub>, slot: usize) -> (Arc<SlotTarget>, Waker) {
    let target = Arc::new(SlotTarget {
      hub: Arc::clone(hub),
      slot,
      queued: AtomicBool::new(false),
      alive: AtomicBool::new(true),
    });
    let raw = RawWaker::new(
      Arc::into_raw(Arc::clone(&target)).cast::<()>(),
      &SLOT_VTABLE,
    );
    // SAFETY: `SLOT_VTABLE` obeys `RawWaker` clone/wake/wake_by_ref/drop
    // reference-counting contracts for `Arc<SlotTarget>` across threads.
    let waker = unsafe { Waker::from_raw(raw) };
    (target, waker)
  }

  /// Handle alias owned by [`super::WakeSlot`].
  pub(super) type SlotHandle = Arc<SlotTarget>;
  /// Hub alias owned by [`super::LocalWakeSet`].
  pub(super) type HubHandle = Arc<WakeHub>;
}

/// Per-slot wakeup handle owned alongside its child future.
///
/// Dropping the slot marks it dead so any outstanding waker clones held by
/// drivers, timers, or worker threads become no-ops before the child future is
/// dropped.
pub struct WakeSlot {
  target: sync_wake::SlotHandle,
  waker: Waker,
}

impl WakeSlot {
  /// Returns the [`Waker`] bound to this slot.
  #[inline]
  pub fn waker(&self) -> &Waker {
    &self.waker
  }
}

impl Drop for WakeSlot {
  #[inline]
  fn drop(&mut self) {
    self.target.mark_dead();
  }
}

/// Ready-slot multiplexer tracking which child slots woke since the last parent
/// poll while permitting cross-thread wakeups through child [`Waker`] clones.
pub struct LocalWakeSet {
  hub: sync_wake::HubHandle,
}

impl LocalWakeSet {
  /// Creates an empty ready-slot multiplexer.
  #[inline]
  pub fn new() -> Self {
    Self {
      hub: sync_wake::new_hub(),
    }
  }

  /// Stores `parent_waker` if changed so the next child wake notifies the
  /// parent task.
  #[inline]
  pub fn arm_parent(&self, parent_waker: &Waker) {
    self.hub.arm_parent(parent_waker);
  }

  /// Allocates a [`WakeSlot`] bound to `slot` index.
  pub fn alloc_slot(&self, slot: usize) -> WakeSlot {
    let (target, waker) = sync_wake::new_slot(&self.hub, slot);
    WakeSlot { target, waker }
  }

  /// Clears the queued flag on `slot` immediately before polling its child
  /// future so a wake arriving during the poll is preserved.
  #[inline]
  pub fn prepare_poll(slot: &WakeSlot) {
    slot.target.prepare_poll();
  }

  /// Drains all currently ready slot indices into `out` and returns the count.
  #[inline]
  pub fn drain_ready(&self, out: &mut Vec<usize>) -> usize {
    out.clear();
    self.hub.drain_into(out)
  }
}

impl Default for LocalWakeSet {
  #[inline]
  fn default() -> Self {
    Self::new()
  }
}
