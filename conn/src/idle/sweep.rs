//! Periodic sweep, drain batching, and reclamation passes of [`IdleConnPool`].

use core::mem::take;

use hio_trait::{IdleKey, IdlePollDriver};

use super::{
  IdleConnPool, IdleSession, outcome::IdleSweep, slot::IdleOverlayState, wheel::NO_NODE,
};

impl<D: IdlePollDriver, S: IdleSession> IdleConnPool<D, S> {
  /// Resolves aborted connections and every timing-wheel deadline that elapsed.
  pub fn sweep(&mut self) -> IdleSweep<D, S> {
    let now_ms = self.now_ms();
    let mut out = IdleSweep::default();
    if self.key_li.is_empty() {
      return out;
    }
    let mut abort_li = take(&mut self.abort_li);
    self.slot_handle.take_aborted_into(&mut abort_li);
    if !abort_li.is_empty() {
      out.resumed_li.reserve(abort_li.len());
      for key in abort_li.drain(..) {
        out.absorb(self.resume_key(key, false));
      }
    }
    let scan_abort = !self.wheel.has_due(now_ms)
      || self
        .last_abort_scan_ms
        .is_none_or(|last| now_ms.saturating_sub(last) >= self.sweep_ms());
    if scan_abort {
      self.last_abort_scan_ms = Some(now_ms);
      self.slot_handle.collect_aborted_tokens_into(&mut abort_li);
      if !abort_li.is_empty() {
        out.resumed_li.reserve(abort_li.len());
        for key in abort_li.drain(..) {
          out.absorb(self.resume_key(key, false));
        }
      }
    }
    self.abort_li = abort_li;

    let mut due_li = take(&mut self.due_li);
    due_li.clear();
    self.wheel.drain(now_ms, &mut due_li);
    for &key in &due_li {
      self.with_slot_mut(key, |slot| slot.wheel_pos = NO_NODE);
    }
    out.expired_li.reserve(due_li.len());
    for key in due_li.drain(..) {
      self.resolve_due(key, now_ms, &mut out);
    }
    self.due_li = due_li;
    out
  }

  /// Applies one elapsed timing-wheel deadline to its parked connection.
  fn resolve_due(&mut self, key: IdleKey, now_ms: u64, out: &mut IdleSweep<D, S>) {
    let Some((idle_due, deep_due)) = self.with_slot(key, |slot| {
      let idle_due = slot.idle_deadline_ms != 0 && slot.idle_deadline_ms <= now_ms;
      let deep_due = matches!(&slot.overlay, IdleOverlayState::Hot(_))
        && slot.deep_at_ms != 0
        && slot.deep_at_ms <= now_ms;
      (idle_due, deep_due)
    }) else {
      return;
    };
    if idle_due {
      out.absorb_expired(self.resume_key(key, false));
      return;
    }
    if deep_due
      && let Err(err) = self.deep_sleep_key(key)
      && out.first_err.is_none()
    {
      out.first_err = Some(err);
    }
    self.reschedule_key(key);
  }

  /// Unparks and rehydrates at most `max_cnt` parked connections for shutdown.
  pub fn drain_batch(&mut self, max_cnt: usize) -> IdleSweep<D, S> {
    let batch = max_cnt.min(self.key_li.len());
    let mut out = IdleSweep {
      resumed_li: Vec::with_capacity(batch),
      ..IdleSweep::default()
    };
    for _ in 0..batch {
      let Some(&key) = self.key_li.last() else {
        break;
      };
      let before = self.key_li.len();
      out.absorb(self.resume_key(key, false));
      if self.key_li.len() == before {
        self.key_li.pop();
      }
    }
    out
  }

  /// Closes every remaining parked socket without re-adopting it into the reactor.
  pub fn close_remaining(&mut self) -> Vec<u64> {
    let key_li = take(&mut self.key_li);
    for &key in &key_li {
      self.unschedule_key(key);
    }
    let mut id_li = Vec::with_capacity(key_li.len());
    let slot_handle = self.slot_handle.clone();
    self.set.close_batch_with(&key_li, |slot_key| {
      if let Some(slot) = slot_handle.remove(slot_key) {
        id_li.push(slot.id());
      }
    });
    self.slot_handle.clear();
    self.arena.clear();
    self.mark_reclaim_dirty();
    id_li
  }

  /// Releases empty slab and wake pages after a burst of disconnections.
  pub fn reclaim_idle(&mut self) -> usize {
    let now_ms = self.now_ms();
    let freed = self.set.reclaim_idle()
      + self
        .slot_handle
        .reclaim_idle(now_ms.saturating_mul(1_000_000));
    let moved = self.arena.reclaim(now_ms);
    for (key, deep) in moved {
      self.with_slot_mut(key, |slot| {
        if matches!(slot.overlay, IdleOverlayState::Deep(_)) {
          slot.overlay = IdleOverlayState::Deep(deep);
        }
      });
    }
    let live = self.key_li.len();
    if live == 0 {
      self.key_li = Vec::new();
    } else if self.key_li.capacity() > live.saturating_mul(2) {
      self.key_li.shrink_to(live);
    }
    self.settle_reclaim();
    freed
  }

  /// Closes one parked connection without re-adopting it into the reactor.
  pub fn close_key(&mut self, key: IdleKey) -> Option<u64> {
    let slot_key = *self.set.get(key)?;
    let (id, slot_idx) = self
      .slot_handle
      .with(slot_key, |slot| (slot.id(), slot.slot_idx))?;
    self.remove_slot(slot_idx);
    self.unschedule_key(key);
    let _ = self.set.close(key);
    let slot = self.slot_handle.remove(slot_key)?;
    if let IdleOverlayState::Deep(deep) = &slot.overlay {
      self.release_deep(deep);
    }
    self.mark_reclaim_dirty();
    Some(id)
  }
}
