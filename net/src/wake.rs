//! Core-local ready-slot waker multiplexer for non-`'static` futures.
//!
//! A parent task driving multiple non-`'static` futures inside a single
//! `poll_fn` (for example per-connection futures borrowing a zone table or
//! abort token) allocates one [`WakeSlot`] per active slot. Each slot hands its
//! own [`Waker`] to its child future so only slots whose waker fired are
//! polled on the next wakeup, avoiding `O(N)` full-set scans over idle slots.

use alloc::{collections::VecDeque, rc::Rc, vec::Vec};
use core::{
  cell::{Cell, RefCell},
  task::{RawWaker, RawWakerVTable, Waker},
};

struct WakeHub {
  parent: Option<Waker>,
  ready_li: VecDeque<usize>,
}

struct SlotTarget {
  hub: Rc<RefCell<WakeHub>>,
  slot: usize,
  queued: Cell<bool>,
  alive: Cell<bool>,
}

impl SlotTarget {
  fn wake_by_ref(&self) {
    if !self.alive.get() || self.queued.replace(true) {
      return;
    }
    let parent = {
      let mut hub = self.hub.borrow_mut();
      hub.ready_li.push_back(self.slot);
      hub.parent.take()
    };
    if let Some(waker) = parent {
      waker.wake();
    }
  }
}

static SLOT_VTABLE: RawWakerVTable =
  RawWakerVTable::new(slot_clone, slot_wake, slot_wake_by_ref, slot_drop);

/// Clones a slot waker without atomic operations on the owning core.
///
/// # Safety
///
/// `data` must be a non-null pointer previously produced by `Rc::into_raw` on
/// a live `SlotTarget` with strong count at least one.
unsafe fn slot_clone(data: *const ()) -> RawWaker {
  let ptr = data.cast::<SlotTarget>();
  // SAFETY: `data` came from `Rc::into_raw` on a live `SlotTarget` whose
  // strong count remains >= 1 for the duration of this clone.
  unsafe { Rc::increment_strong_count(ptr) };
  RawWaker::new(data, &SLOT_VTABLE)
}

/// Wakes the target slot and consumes this waker's strong reference.
///
/// # Safety
///
/// `data` must own one strong reference produced by `Rc::into_raw`.
unsafe fn slot_wake(data: *const ()) {
  // SAFETY: `wake` consumes this waker's strong reference to `SlotTarget`.
  let target = unsafe { Rc::from_raw(data.cast::<SlotTarget>()) };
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
  // `SlotTarget` remains valid and only uses interior mutability.
  let target = unsafe { &*ptr };
  target.wake_by_ref();
}

/// Releases one strong reference to the target slot.
///
/// # Safety
///
/// `data` must own one strong reference produced by `Rc::into_raw`.
unsafe fn slot_drop(data: *const ()) {
  // SAFETY: `drop` consumes this waker's strong reference to `SlotTarget`.
  drop(unsafe { Rc::from_raw(data.cast::<SlotTarget>()) });
}

/// Per-slot wakeup handle owned alongside its child future.
///
/// Dropping the slot marks it dead so any outstanding waker clones held by
/// drivers or timers become no-ops before the child future is dropped.
pub struct WakeSlot {
  target: Rc<SlotTarget>,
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
    self.target.alive.set(false);
  }
}

/// Single-core ready-slot multiplexer tracking which child slots woke since the
/// last parent poll.
pub struct LocalWakeSet {
  hub: Rc<RefCell<WakeHub>>,
}

impl LocalWakeSet {
  /// Creates an empty ready-slot multiplexer.
  #[inline]
  pub fn new() -> Self {
    Self {
      hub: Rc::new(RefCell::new(WakeHub {
        parent: None,
        ready_li: VecDeque::new(),
      })),
    }
  }

  /// Stores `parent_waker` if changed so the next child wake notifies the
  /// parent task.
  #[inline]
  pub fn arm_parent(&self, parent_waker: &Waker) {
    let same = self
      .hub
      .borrow()
      .parent
      .as_ref()
      .is_some_and(|existing| existing.will_wake(parent_waker));
    if same {
      return;
    }
    let cloned = parent_waker.clone();
    let displaced = self.hub.borrow_mut().parent.replace(cloned);
    drop(displaced);
  }

  /// Allocates a [`WakeSlot`] bound to `slot` index.
  pub fn alloc_slot(&self, slot: usize) -> WakeSlot {
    let target = Rc::new(SlotTarget {
      hub: Rc::clone(&self.hub),
      slot,
      queued: Cell::new(false),
      alive: Cell::new(true),
    });
    let raw = RawWaker::new(Rc::into_raw(Rc::clone(&target)).cast::<()>(), &SLOT_VTABLE);
    // SAFETY: `SLOT_VTABLE` obeys `RawWaker` clone/wake/wake_by_ref/drop
    // reference-counting contracts for `Rc<SlotTarget>` on the owning core.
    let waker = unsafe { Waker::from_raw(raw) };
    WakeSlot { target, waker }
  }

  /// Clears the queued flag on `slot` immediately before polling its child
  /// future so a wake arriving during the poll is preserved.
  #[inline]
  pub fn prepare_poll(slot: &WakeSlot) {
    slot.target.queued.set(false);
  }

  /// Drains all currently ready slot indices into `out` and returns the count.
  #[inline]
  pub fn drain_ready(&self, out: &mut Vec<usize>) -> usize {
    out.clear();
    let mut hub = self.hub.borrow_mut();
    while let Some(slot) = hub.ready_li.pop_front() {
      out.push(slot);
    }
    out.len()
  }
}

impl Default for LocalWakeSet {
  #[inline]
  fn default() -> Self {
    Self::new()
  }
}
