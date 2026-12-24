//! Generic shared parked-slot table with generation-checked slab storage.

use core::{cell::RefCell, mem::take, num::NonZeroU64};
use std::rc::Rc;

use hio_slab::{PagedGenSlab, SlabKey};
use hio_sync::AbortToken;
use hio_trait::{IdleKey, TcpDriver};

use super::{
  IdleConnPool,
  slot::{IdleOverlayState, IdleSlot},
  wheel::NO_NODE,
};
use crate::stream::IdleTls;

/// Observer notified whenever a parked slot enters, leaves, or clears the table.
///
/// Implementations run synchronously inside table mutations on the owning core
/// and must not re-enter [`IdleSlotHandle`] methods from inside a callback.
pub trait IdleSlotObserver<S> {
  /// Called immediately after `slot` is inserted at `key`.
  fn on_insert(&mut self, key: SlabKey, slot: &IdleSlot<S>);

  /// Called immediately after `slot` at `key` is removed.
  fn on_remove(&mut self, key: SlabKey, slot: &IdleSlot<S>);

  /// Called when every slot in the table is dropped by a forced close.
  fn on_clear(&mut self);
}

/// Paged table of parked slots plus the aborted list.
pub(super) struct IdleSlotTable<S> {
  /// Generation-guarded slot storage shared with the socket set.
  slot_slab: PagedGenSlab<IdleSlot<S>>,
  /// Slots marked aborted, pending a sweep.
  aborted: Vec<SlabKey>,
  /// Optional per-core lifecycle observer for external secondary indices.
  observer: Option<Box<dyn IdleSlotObserver<S>>>,
}

impl<S> Default for IdleSlotTable<S> {
  fn default() -> Self {
    Self {
      slot_slab: PagedGenSlab::new(),
      aborted: Vec::new(),
      observer: None,
    }
  }
}

/// Cloneable protocol-agnostic handle over one parked-slot table.
pub struct IdleSlotHandle<S> {
  /// Shared table guarded by single-core `RefCell`.
  inner: Rc<RefCell<IdleSlotTable<S>>>,
}

impl<S> Clone for IdleSlotHandle<S> {
  fn clone(&self) -> Self {
    Self {
      inner: Rc::clone(&self.inner),
    }
  }
}

impl<S> Default for IdleSlotHandle<S> {
  fn default() -> Self {
    Self {
      inner: Rc::new(RefCell::new(IdleSlotTable::default())),
    }
  }
}

impl<S> IdleSlotHandle<S> {
  /// Installs a per-core observer and replays any already live slots to it.
  pub fn set_observer(&self, mut observer: impl IdleSlotObserver<S> + 'static) {
    let mut table = self.inner.borrow_mut();
    for (key, slot) in table.slot_slab.iter() {
      observer.on_insert(key, slot);
    }
    table.observer = Some(Box::new(observer));
  }

  /// Removes any installed slot observer.
  pub fn clear_observer(&self) {
    self.inner.borrow_mut().observer = None;
  }

  /// Inserts one parked slot and returns its generation-checked key.
  pub(super) fn insert(&self, slot: IdleSlot<S>) -> SlabKey {
    let mut table = self.inner.borrow_mut();
    let IdleSlotTable {
      slot_slab,
      observer,
      ..
    } = &mut *table;
    let key = slot_slab.insert(slot);
    if let Some(obs) = observer.as_deref_mut()
      && let Some(slot_ref) = slot_slab.get(key)
    {
      obs.on_insert(key, slot_ref);
    }
    key
  }

  /// Removes one slot by key.
  pub(super) fn remove(&self, key: SlabKey) -> Option<IdleSlot<S>> {
    let mut table = self.inner.borrow_mut();
    let IdleSlotTable {
      slot_slab,
      observer,
      ..
    } = &mut *table;
    let removed = slot_slab.remove(key)?;
    if let Some(obs) = observer.as_deref_mut() {
      obs.on_remove(key, &removed);
    }
    Some(removed)
  }

  /// Borrows one slot through the shared table.
  pub fn with<R>(&self, key: SlabKey, f: impl FnOnce(&IdleSlot<S>) -> R) -> Option<R> {
    let table = self.inner.borrow();
    table.slot_slab.get(key).map(f)
  }

  /// Mutably borrows one slot through the shared table.
  pub fn with_mut<R>(&self, key: SlabKey, f: impl FnOnce(&mut IdleSlot<S>) -> R) -> Option<R> {
    let mut table = self.inner.borrow_mut();
    table.slot_slab.get_mut(key).map(f)
  }

  /// Updates the socket key and wheel node index paired with an already parked slot.
  pub(super) fn bind_key_and_wheel(&self, slot_key: SlabKey, key: IdleKey, wheel_pos: u32) {
    let mut table = self.inner.borrow_mut();
    if let Some(slot) = table.slot_slab.get_mut(slot_key) {
      slot.key = key;
      slot.wheel_pos = wheel_pos;
    }
  }

  /// Drains the slots marked aborted into `out` as socket keys to resume.
  pub(super) fn take_aborted_into(&self, out: &mut Vec<IdleKey>) {
    out.clear();
    let mut table = self.inner.borrow_mut();
    if table.aborted.is_empty() {
      return;
    }
    let aborted = take(&mut table.aborted);
    for slot_key in &aborted {
      if let Some(slot) = table.slot_slab.get(*slot_key) {
        out.push(slot.key);
      }
    }
    let mut reusable = aborted;
    reusable.clear();
    table.aborted = reusable;
  }

  /// Collects every parked slot whose `AbortToken` fired into `out` in a single borrow.
  pub(super) fn collect_aborted_tokens_into(&self, out: &mut Vec<IdleKey>) {
    out.clear();
    let table = self.inner.borrow();
    for (_, slot) in table.slot_slab.iter() {
      if slot.abort_token.is_aborted() {
        out.push(slot.key);
      }
    }
  }

  /// Clears every slot and pending abort entry during a forced close.
  pub(super) fn clear(&self) {
    let mut table = self.inner.borrow_mut();
    table.slot_slab = PagedGenSlab::new();
    table.aborted.clear();
    if let Some(obs) = table.observer.as_deref_mut() {
      obs.on_clear();
    }
  }

  /// Whether empty slot pages can be returned to the allocator.
  pub(super) fn has_reclaimable(&self) -> bool {
    self.inner.borrow().slot_slab.has_reclaimable()
  }

  /// Releases empty slot pages above the steady-state watermark.
  pub(super) fn reclaim_idle(&self, now_ns: u64) -> usize {
    self.inner.borrow_mut().slot_slab.reclaim_idle(now_ns)
  }

  /// Number of live parked slots.
  #[inline]
  #[must_use]
  pub fn live_cnt(&self) -> usize {
    self.inner.borrow().slot_slab.len()
  }

  /// Number of allocated slot pages.
  #[inline]
  #[must_use]
  pub fn page_cnt(&self) -> usize {
    self.inner.borrow().slot_slab.page_cnt()
  }

  /// Marks the parked slot at `key` aborted and returns whether it existed.
  pub fn abort_slot(&self, key: SlabKey) -> bool {
    let mut table = self.inner.borrow_mut();
    let Some(slot) = table.slot_slab.get_mut(key) else {
      return false;
    };
    if !slot.abort {
      slot.abort = true;
      table.aborted.push(key);
    }
    true
  }

  /// Marks every parked slot aborted and returns the matched count.
  pub fn abort_all(&self) -> usize {
    let mut table = self.inner.borrow_mut();
    let mut fresh = Vec::new();
    let mut cnt = 0_usize;
    for (slot_key, slot) in table.slot_slab.iter_mut() {
      cnt += 1;
      if !slot.abort {
        slot.abort = true;
        fresh.push(slot_key);
      }
    }
    table.aborted.extend(fresh);
    cnt
  }

  /// Counts parked slots matching `pred`.
  pub fn count_where(&self, mut pred: impl FnMut(&IdleSlot<S>) -> bool) -> usize {
    let table = self.inner.borrow();
    table
      .slot_slab
      .iter()
      .filter(|(_, slot)| pred(slot))
      .count()
  }

  /// Marks every parked slot matching `pred` aborted and returns the matched count.
  pub fn abort_where(&self, mut pred: impl FnMut(&IdleSlot<S>) -> bool) -> usize {
    let mut table = self.inner.borrow_mut();
    let mut fresh = Vec::new();
    let mut cnt = 0_usize;
    for (slot_key, slot) in table.slot_slab.iter_mut() {
      if !pred(slot) {
        continue;
      }
      cnt += 1;
      if !slot.abort {
        slot.abort = true;
        fresh.push(slot_key);
      }
    }
    table.aborted.extend(fresh);
    cnt
  }

  /// Counts parked slots owned by `tenant_id`.
  #[must_use]
  pub fn count_tenant(&self, tenant_id: NonZeroU64) -> usize {
    self.count_where(|slot| slot.tenant_id == Some(tenant_id))
  }

  /// Marks every parked slot owned by `tenant_id` aborted and returns the matched count.
  pub fn abort_tenant(&self, tenant_id: NonZeroU64) -> usize {
    self.abort_where(|slot| slot.tenant_id == Some(tenant_id))
  }

  /// Visits every live parked slot with its `SlabKey`.
  pub fn for_each(&self, mut f: impl FnMut(SlabKey, &IdleSlot<S>)) {
    let table = self.inner.borrow();
    for (key, slot) in table.slot_slab.iter() {
      f(key, slot);
    }
  }

  /// Creates an empty handle with no socket set, for table-level tests.
  #[doc(hidden)]
  #[must_use]
  pub fn new_test() -> Self {
    Self::default()
  }

  /// Inserts one test slot into the shared table and returns its key.
  #[doc(hidden)]
  pub fn test_insert(&self, id: u64, session: S, abort_token: AbortToken) -> SlabKey {
    let slot = IdleSlot {
      slot_idx: 0,
      id,
      key: IdleKey::from_u64(0),
      session,
      tls: IdleTls::Plain,
      abort: false,
      abort_token,
      overlay: IdleOverlayState::None,
      idle_deadline_ms: 0,
      deep_at_ms: 0,
      wheel_pos: NO_NODE,
      tenant_id: None,
    };
    self.insert(slot)
  }

  /// Removes a slot from the shared table for tests.
  #[doc(hidden)]
  pub fn test_remove(&self, key: SlabKey) -> bool {
    self.remove(key).is_some()
  }

  /// Reports whether `key` carries the abort mark.
  #[doc(hidden)]
  #[must_use]
  pub fn test_is_aborted(&self, key: SlabKey) -> bool {
    self
      .inner
      .borrow()
      .slot_slab
      .get(key)
      .is_some_and(|slot| slot.abort)
  }
}

impl<D: hio_trait::IdlePollDriver + TcpDriver, S: super::IdleSession> IdleConnPool<D, S> {
  /// Borrows the metadata of one parked connection.
  #[inline]
  pub fn with_slot<R>(&self, key: IdleKey, f: impl FnOnce(&IdleSlot<S>) -> R) -> Option<R> {
    let slot_key = *self.set.get(key)?;
    self.slot_handle.with(slot_key, f)
  }

  /// Mutably borrows the metadata of one parked connection.
  #[inline]
  pub fn with_slot_mut<R>(
    &mut self,
    key: IdleKey,
    f: impl FnOnce(&mut IdleSlot<S>) -> R,
  ) -> Option<R> {
    let slot_key = *self.set.get(key)?;
    self.slot_handle.with_mut(slot_key, f)
  }

  /// Returns the shared parked-slot handle used for slot queries and cancellation.
  #[inline]
  #[must_use]
  pub fn slot_handle(&self) -> IdleSlotHandle<S> {
    self.slot_handle.clone()
  }

  /// Resident bytes retained by every parked overlay.
  #[must_use]
  pub fn overlay_byte(&self) -> usize {
    let table = self.slot_handle.inner.borrow();
    table
      .slot_slab
      .iter()
      .map(|(_, slot)| slot.overlay_byte())
      .sum()
  }
}
