//! Generic three-tier per-core idle connection dehydration pool.
//!
//! Tier 0 (active) sessions dehydrate at clean protocol boundaries into Tier 1
//! (`IdleSlot<S>` stored inline inside [`IdleTcpSet`]). A hierarchical deadline
//! wheel enforces `idle_session_timeout` and promotes long-idle overlays into
//! Tier 2A `PageArena` blocks.

mod arena;
mod outcome;
mod reclaim;
mod slot;
mod sweep;
mod table;
mod wheel;

use core::{mem::replace, num::NonZeroU64, time::Duration};
use std::{rc::Rc, time::Instant};

use hio_exec::{
  ReclaimId, timeout_at, try_now_ms, try_register_reclaim, try_spawn_local, unregister_reclaim,
};
use hio_net::NetCore;
use hio_slab::SlabKey;
use hio_sync::{AbortSource, AbortToken, mpsc};
use hio_tcp::{TcpStream, idle::IdleTcpSet};
use hio_trait::{ErrorKind, IdleEvent, IdleKey, IdlePollDriver, TcpDriver};

use self::{
  arena::{DeepArena, DeepOverlay},
  reclaim::ReclaimTick,
  slot::{IdleOverlayState, deadline_after, swap_remove_slot},
  wheel::{NO_NODE, TimerWheel},
};
pub use self::{
  outcome::{IdleResume, IdleSweep, IdleTake},
  slot::{IDLE_SLOT_META_BYTE, IdleSlot},
  table::{IdleSlotHandle, IdleSlotObserver},
};
use crate::{
  error::{Error, Result},
  overlay::DehydratedOverlay,
  stream::IdleTls,
};

/// Opt-in dehydration lifecycle implemented by idle-parkable sessions.
pub trait IdleSession {
  /// Relative `idle_session_timeout` duration in milliseconds, or `0` if unlimited.
  fn idle_timeout_ms(&self) -> u64;

  /// Serializes cold session state before the socket moves into [`IdleTcpSet`].
  fn dehydrate_overlay(&mut self) -> Option<DehydratedOverlay>;

  /// Restores cold session state when the parked socket wakes up.
  ///
  /// # Errors
  ///
  /// Returns an error if the dehydrated overlay cannot be decoded.
  fn rehydrate_overlay(&mut self, payload: &[u8]) -> Result<()>;
}

/// Request to park one dehydrated connection into [`IdleConnPool`].
pub struct IdleParkReq<D: TcpDriver, S> {
  /// Plain TCP transport below TLS.
  pub io: TcpStream<D>,
  /// Parked TLS mode and optional userspace state.
  pub tls: IdleTls,
  /// Abort broadcast observed while parked.
  pub abort: AbortToken,
  /// Protocol session state implementing [`IdleSession`].
  pub session: S,
  /// Relative idle timeout in milliseconds (`0` = fallback to [`IdleSession::idle_timeout_ms`]).
  pub idle_timeout_ms: u64,
  /// Relative delay in milliseconds before the overlay moves to Tier 2A (`0` = disabled).
  pub deep_delay_ms: u64,
  /// Optional tenant identifier owning this parked connection.
  pub tenant_id: Option<NonZeroU64>,
  /// Optional precomputed monotonic expiry deadline in milliseconds (`try_now_ms()` domain inside an executor).
  pub deadline_ms: Option<u64>,
}

/// Unparked and rehydrated connection returned from [`IdleConnPool`].
pub struct ResumedConn<D: TcpDriver, S> {
  /// Caller-assigned connection identifier.
  pub id: u64,
  /// Plain TCP transport below TLS.
  pub io: TcpStream<D>,
  /// Parked TLS mode and optional userspace state.
  pub tls: IdleTls,
  /// Abort broadcast observed while parked.
  pub abort: AbortToken,
  /// Bytes already drained by an inline attempt that fell back to unpark.
  pub rx_prefix: Vec<u8>,
  /// Rehydrated protocol session state.
  pub session: S,
}

/// Result of awaiting [`IdleConnPool::next_event`].
pub enum IdleWake {
  /// `n` ready events were written into the caller buffer.
  Ready(usize),
  /// The coarse sweep interval elapsed.
  Sweep,
}

impl<D: IdlePollDriver, S: IdleSession> Drop for IdleConnPool<D, S> {
  fn drop(&mut self) {
    if let Some(id) = self.reclaim_id.take() {
      let _ = unregister_reclaim(id);
    }
    // Cancel every live external abort watcher and drop its pending entries, so
    // the watcher futures release their wake sender, shared inbox, and abort
    // token. The slot table itself stays intact, keeping external read-only
    // `IdleSlotHandle` clones usable after the pool is gone.
    self.slot_handle.abort_inbox().borrow_mut().clear();
  }
}

/// Protocol-agnostic per-core three-tier idle connection pool.
pub struct IdleConnPool<D: IdlePollDriver, S: IdleSession> {
  /// Parked sockets keyed to their slot in the shared slot table.
  set: IdleTcpSet<D, SlabKey>,
  /// Shared parked-slot table reachable by cancellation and activity reads.
  slot_handle: IdleSlotHandle<S>,
  /// Live keys in `set`, enabling linear coarse sweeps and O(1) swap-remove.
  key_li: Vec<IdleKey>,
  /// Reusable scratch event buffer for [`IdleTcpSet::wait_ready`].
  event_li: Vec<IdleEvent>,
  /// Shared Tier 2A overlay arena.
  arena: DeepArena,
  /// Hierarchical deadline wheel over parked connection deadlines.
  wheel: TimerWheel,
  /// Scratch list of keys whose wheel deadline fired.
  due_li: Vec<IdleKey>,
  /// Scratch list of aborted keys drained from the slot table.
  abort_li: Vec<IdleKey>,
  /// Monotonic instant of the pool creation, the base of every parked deadline.
  start: Instant,
  /// Reclaim flag shared with the executor tick.
  reclaim: Rc<ReclaimTick>,
  /// Registered reclaim hook handle, absent outside an executor context.
  reclaim_id: Option<ReclaimId>,
}

impl<D: IdlePollDriver, S: IdleSession> IdleConnPool<D, S> {
  /// Creates an empty idle connection pool on `core`.
  ///
  /// # Errors
  ///
  /// Returns the driver failure of the underlying idle set.
  pub fn new(core: NetCore<D>, batch: usize) -> Result<Self> {
    let (wake, _rx) = mpsc::channel(1);
    Self::new_with_wake(core, batch, wake)
  }

  /// Creates an empty idle pool whose reclaim and abort notifications wake the driver.
  ///
  /// # Errors
  ///
  /// Returns the driver failure of the underlying idle set.
  pub fn new_with_wake(core: NetCore<D>, batch: usize, wake: mpsc::Sender<()>) -> Result<Self> {
    let set = IdleTcpSet::new(core)?;
    let reclaim = Rc::new(ReclaimTick::new(wake));
    let start = Instant::now();
    Ok(Self {
      set,
      slot_handle: IdleSlotHandle::default(),
      key_li: Vec::new(),
      event_li: vec![
        IdleEvent {
          key: IdleKey::from_u64(0),
          hup: false,
        };
        batch.max(1)
      ],
      arena: DeepArena::new(),
      wheel: TimerWheel::new(),
      due_li: Vec::new(),
      abort_li: Vec::new(),
      start,
      reclaim,
      reclaim_id: None,
    })
  }

  /// Current monotonic millisecond timestamp of this pool.
  #[inline]
  #[must_use]
  pub fn now_ms(&self) -> u64 {
    u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX)
  }

  /// Dehydrates `req.session` and parks `req.io` inside [`IdleTcpSet`].
  ///
  /// # Errors
  ///
  /// Returns [`Error::IdleWouldBlock`] or a driver error.
  pub fn park(&mut self, id: u64, req: IdleParkReq<D, S>) -> Result<()> {
    self.park_keyed(id, req).map(|_key| ())
  }

  /// Parks one connection only after its transport is provably detachable.
  ///
  /// # Errors
  ///
  /// Returns [`Error::IdleWouldBlock`] or a driver error.
  pub async fn park_settled(&mut self, id: u64, req: IdleParkReq<D, S>) -> Result<()> {
    self.park_settled_keyed(id, req).await.map(|_key| ())
  }

  /// Parks one connection after detach settles and returns its key.
  ///
  /// # Errors
  ///
  /// Same conditions as [`Self::park_settled`].
  pub async fn park_settled_keyed(&mut self, id: u64, req: IdleParkReq<D, S>) -> Result<IdleKey> {
    if req.tls.has_buffered_read() {
      return Err(Error::IdleWouldBlock);
    }
    let abort_token = req.abort.clone();
    let now_ms = self.now_ms();
    let (slot, io) = self.make_slot(id, req, now_ms);
    let deadline = slot.wheel_deadline();
    let slot_key = self.slot_handle.insert(slot);
    let key = match self.set.park_settled_with(io, slot_key).await {
      Ok(key) => key,
      Err((_stream, failed, err)) if err.kind() == ErrorKind::WouldBlock => {
        self.slot_handle.remove(failed);
        return Err(Error::IdleWouldBlock);
      }
      Err((_stream, failed, err)) => {
        self.slot_handle.remove(failed);
        return Err(Error::from(err));
      }
    };
    self.finish_park(slot_key, key, deadline, now_ms, abort_token)?;
    Ok(key)
  }

  /// Links a newly parked slot into the timing wheel, external abort watch, and reclaim tick.
  fn finish_park(
    &mut self,
    slot_key: SlabKey,
    key: IdleKey,
    deadline: u64,
    now_ms: u64,
    abort_token: AbortToken,
  ) -> Result<()> {
    if abort_token.is_aborted() {
      let wheel_pos = if deadline == 0 {
        NO_NODE
      } else {
        self.wheel.insert(key, deadline, now_ms)
      };
      self
        .slot_handle
        .bind_key_and_wheel(slot_key, key, wheel_pos);
      self.slot_handle.abort_slot(slot_key);
    } else {
      let token_id = abort_token.id();
      let inbox = self.slot_handle.abort_inbox();
      let attached = inbox.borrow_mut().attach_existing(token_id, slot_key);
      if !attached {
        let inbox_cb = Rc::clone(&inbox);
        let watcher_wake = self.reclaim.wake_clone();
        let Ok(task) = try_spawn_local(async move {
          abort_token.aborted().await;
          inbox_cb.borrow_mut().record_external_abort_group(token_id);
          let _ = watcher_wake.try_send(());
        }) else {
          let _ = self.set.close(key);
          self.slot_handle.remove(slot_key);
          return Err(Error::State(
            "idle abort watch requires an active hio executor",
          ));
        };
        inbox.borrow_mut().insert_watch(token_id, slot_key, task);
      }
      let wheel_pos = if deadline == 0 {
        NO_NODE
      } else {
        self.wheel.insert(key, deadline, now_ms)
      };
      self
        .slot_handle
        .bind_key_and_wheel(slot_key, key, wheel_pos);
    }
    self.key_li.push(key);
    self.mark_reclaim_dirty();
    Ok(())
  }

  /// Builds an `IdleSlot` before registration in `set`.
  fn make_slot(
    &self,
    id: u64,
    mut req: IdleParkReq<D, S>,
    now_ms: u64,
  ) -> (IdleSlot<S>, TcpStream<D>) {
    let rel_timeout_ms = if req.idle_timeout_ms != 0 {
      req.idle_timeout_ms
    } else {
      req.session.idle_timeout_ms()
    };
    let rel_deadline_ms = deadline_after(now_ms, rel_timeout_ms);
    let abs_deadline_ms = req.deadline_ms.map(|dl| {
      let ref_now_ms = try_now_ms().unwrap_or(now_ms);
      let rem_ms = dl.saturating_sub(ref_now_ms);
      now_ms.saturating_add(rem_ms).max(1)
    });
    let idle_deadline_ms = match (rel_deadline_ms, abs_deadline_ms) {
      (0, None) => 0,
      (0, Some(abs)) => abs,
      (rel, None) => rel,
      (rel, Some(abs)) => rel.min(abs),
    };
    let overlay = req
      .session
      .dehydrate_overlay()
      .map_or(IdleOverlayState::None, IdleOverlayState::Hot);
    let slot = IdleSlot {
      slot_idx: u32::try_from(self.key_li.len()).unwrap_or(u32::MAX),
      id,
      key: IdleKey::from_u64(0),
      session: req.session,
      tls: req.tls,
      abort: false,
      abort_token: req.abort,
      overlay,
      idle_deadline_ms,
      deep_at_ms: deadline_after(now_ms, req.deep_delay_ms),
      wheel_pos: NO_NODE,
      tenant_id: req.tenant_id,
    };
    (slot, req.io)
  }

  /// Dehydrates `req.session`, parks `req.io`, and returns the assigned key.
  ///
  /// # Errors
  ///
  /// Same conditions as [`Self::park`].
  pub fn park_keyed(&mut self, id: u64, req: IdleParkReq<D, S>) -> Result<IdleKey> {
    if req.tls.has_buffered_read() {
      return Err(Error::IdleWouldBlock);
    }
    let abort_token = req.abort.clone();
    let now_ms = self.now_ms();
    let (slot, io) = self.make_slot(id, req, now_ms);
    let deadline = slot.wheel_deadline();
    let slot_key = self.slot_handle.insert(slot);
    let key = self
      .set
      .park_with(io, slot_key)
      .map_err(|(_stream, failed, err)| {
        self.slot_handle.remove(failed);
        Error::from(err)
      })?;
    self.finish_park(slot_key, key, deadline, now_ms, abort_token)?;
    Ok(key)
  }

  /// Non-blocking receive directly on a parked connection without unparking.
  ///
  /// # Errors
  ///
  /// Returns `WouldBlock` or a socket error.
  pub fn try_recv(&mut self, key: IdleKey, buf: &mut [u8]) -> Result<usize> {
    self.set.try_recv(key, buf).map_err(Error::from)
  }

  /// Non-blocking send directly on a parked connection without unparking.
  ///
  /// # Errors
  ///
  /// Returns `WouldBlock` or a socket error.
  pub fn try_send(&mut self, key: IdleKey, buf: &[u8]) -> Result<usize> {
    self.set.try_send(key, buf).map_err(Error::from)
  }

  /// Re-arms one-shot readiness on `key` after draining inline I/O.
  ///
  /// # Errors
  ///
  /// Reports closed keys or backend registration failures.
  pub fn rearm(&mut self, key: IdleKey) -> Result<()> {
    self.set.rearm(key).map_err(Error::from)?;
    self.reschedule_key(key);
    Ok(())
  }

  /// Re-arms one-shot readiness on every key of a served readiness batch.
  ///
  /// # Errors
  ///
  /// Reports the first closed key or backend registration failure.
  pub fn rearm_batch(&mut self, key_li: &[IdleKey]) -> Result<()> {
    let res = self.set.rearm_batch(key_li).map_err(Error::from);
    for &key in key_li {
      self.reschedule_key(key);
    }
    res
  }

  /// Arms the 1 Hz reclaim hook when slab pages or arena blocks can be freed.
  fn mark_reclaim_dirty(&mut self) {
    if !self.set.has_reclaimable()
      && !self.arena.has_garbage()
      && !self.slot_handle.has_reclaimable()
    {
      return;
    }
    self.reclaim.mark();
    if self.reclaim_id.is_none() {
      let hook = Rc::clone(&self.reclaim);
      self.reclaim_id = try_register_reclaim(hook).ok();
    }
  }

  /// Unloads the 1 Hz hook once nothing more can be released.
  fn settle_reclaim(&mut self) {
    if self.set.has_reclaimable() || self.arena.has_garbage() || self.slot_handle.has_reclaimable()
    {
      return;
    }
    self.reclaim.settle();
    if let Some(id) = self.reclaim_id.take() {
      let _ = unregister_reclaim(id);
    }
  }

  /// Whether a reclaim pass is pending for this pool.
  #[inline]
  #[must_use]
  pub fn reclaim_pending(&self) -> bool {
    self.reclaim.pending()
  }

  /// Armed timing-wheel nodes and the node storage capacity.
  #[doc(hidden)]
  #[inline]
  #[must_use]
  pub fn wheel_node_stat(&self) -> (usize, usize) {
    self.wheel.node_stat()
  }

  /// Number of cold-overlay block compactions skipped due to allocation failure.
  #[inline]
  #[must_use]
  pub fn compact_err_cnt(&self) -> u64 {
    self.arena.compact_err_cnt()
  }

  /// Arms one wheel node for `key` at its earliest live deadline.
  fn reschedule_key(&mut self, key: IdleKey) {
    let Some((deadline, old_pos)) =
      self.with_slot(key, |slot| (slot.wheel_deadline(), slot.wheel_pos))
    else {
      return;
    };
    if old_pos != NO_NODE {
      self.wheel.remove(old_pos);
    }
    let pos = if deadline == 0 {
      NO_NODE
    } else {
      self.wheel.insert(key, deadline, self.now_ms())
    };
    self.with_slot_mut(key, |slot| slot.wheel_pos = pos);
  }

  /// Removes the wheel node of `key` before the slot disappears.
  fn unschedule_key(&mut self, key: IdleKey) {
    let Some(pos) = self.with_slot(key, |slot| slot.wheel_pos) else {
      return;
    };
    if pos == NO_NODE {
      return;
    }
    self.wheel.remove(pos);
    self.with_slot_mut(key, |slot| slot.wheel_pos = NO_NODE);
  }

  /// Releases one cold overlay and rewrites the handle of the entry that moved.
  fn release_deep(&mut self, deep: &DeepOverlay) {
    let Some((key, pos)) = self.arena.release(deep) else {
      return;
    };
    self.with_slot_mut(key, |slot| {
      if let IdleOverlayState::Deep(deep) = &mut slot.overlay {
        deep.pos = pos as u32;
      }
    });
  }

  /// Consumes the 1 Hz reclaim tick and releases idle slab pages when due.
  pub fn reclaim_tick(&mut self) -> bool {
    if !self.reclaim.take_due() {
      return false;
    }
    self.reclaim_idle();
    true
  }

  /// Consumes an elapsed timing-wheel boundary and reports whether scanning is needed.
  #[inline]
  #[must_use]
  pub fn take_sweep_due(&mut self) -> bool {
    !self.is_empty() && self.wheel.has_due(self.now_ms())
  }

  /// Waits for socket readiness or the next armed deadline without allocating.
  pub(crate) async fn next_event_into(
    set: &mut IdleTcpSet<D, SlabKey>,
    deadline: Option<Instant>,
    out: &mut Vec<IdleEvent>,
  ) -> Result<IdleWake> {
    match deadline {
      None => Ok(IdleWake::Ready(set.wait_ready(out.as_mut_slice()).await?)),
      Some(deadline) => match timeout_at(deadline, set.wait_ready(out.as_mut_slice())).await {
        Ok(Ok(cnt)) => Ok(IdleWake::Ready(cnt)),
        Ok(Err(err)) => Err(Error::from(err)),
        Err(_) => Ok(IdleWake::Sweep),
      },
    }
  }

  /// Waits for socket readiness or the next armed deadline.
  ///
  /// # Errors
  ///
  /// Returns the driver failure of the readiness wait.
  pub async fn next_event(&mut self) -> Result<IdleWake> {
    let deadline = self
      .wheel
      .next_boundary_ms()
      .map(|ms| self.start + Duration::from_millis(ms));
    Self::next_event_into(&mut self.set, deadline, &mut self.event_li).await
  }

  /// Ready events written by the last [`Self::next_event`] call.
  #[inline]
  #[must_use]
  pub fn event_slice(&self, cnt: usize) -> &[IdleEvent] {
    &self.event_li[..cnt.min(self.event_li.len())]
  }

  /// Unparks and rehydrates one connection from a readiness event.
  pub fn resume_event(&mut self, event: IdleEvent) -> IdleResume<D, S> {
    self.resume_key(event.key, event.hup)
  }

  /// Packs one Tier 1 overlay into the shared cold arena in place.
  fn deep_sleep_key(&mut self, key: IdleKey) -> Result<()> {
    let Some(Some(overlay)) = self.with_slot_mut(key, |slot| {
      match replace(&mut slot.overlay, IdleOverlayState::None) {
        IdleOverlayState::Hot(overlay) => Some(overlay),
        state @ (IdleOverlayState::None | IdleOverlayState::Deep(_)) => {
          slot.overlay = state;
          None
        }
      }
    }) else {
      return Ok(());
    };
    match self.arena.store(key, &overlay, self.now_ms()) {
      Ok(deep) => {
        self.with_slot_mut(key, |slot| slot.overlay = IdleOverlayState::Deep(deep));
        self.mark_reclaim_dirty();
        Ok(())
      }
      Err(err) => {
        self.with_slot_mut(key, |slot| slot.overlay = IdleOverlayState::Hot(overlay));
        Err(err)
      }
    }
  }

  /// Number of currently parked connections.
  #[inline]
  #[must_use]
  pub fn len(&self) -> usize {
    self.key_li.len()
  }

  /// Whether no connection is parked.
  #[inline]
  #[must_use]
  pub fn is_empty(&self) -> bool {
    self.key_li.is_empty()
  }

  /// Number of allocated slot metadata pages.
  #[inline]
  #[must_use]
  pub fn slot_page_cnt(&self) -> usize {
    self.slot_handle.page_cnt()
  }

  /// Removes `slot_idx` from `key_li` and updates the swapped tail's `slot_idx`.
  fn remove_slot(&mut self, slot_idx: u32) {
    if let Some(moved) = swap_remove_slot(&mut self.key_li, slot_idx as usize) {
      self.with_slot_mut(moved, |slot| slot.slot_idx = slot_idx);
    }
  }

  /// Unparks one connection and restores its dehydrated overlay, if any.
  fn resume_key(&mut self, key: IdleKey, hup: bool) -> IdleResume<D, S> {
    let Some(slot_key) = self.set.get(key).copied() else {
      return IdleResume::default();
    };
    let Some((id, slot_idx, wheel_pos)) = self
      .slot_handle
      .with(slot_key, |slot| (slot.id(), slot.slot_idx, slot.wheel_pos))
    else {
      return IdleResume::default();
    };
    self.remove_slot(slot_idx);
    if wheel_pos != NO_NODE {
      self.wheel.remove(wheel_pos);
    }
    if hup {
      let _ = self.set.close(key);
      if let Some(slot) = self.slot_handle.remove(slot_key)
        && let IdleOverlayState::Deep(deep) = &slot.overlay
      {
        self.release_deep(deep);
      }
      self.mark_reclaim_dirty();
      return IdleResume::closed(id);
    }
    let (io, slot_key) = match self.set.unpark_with(key) {
      Ok(pair) => pair,
      Err(err) => {
        let _ = self.set.close(key);
        if let Some(slot) = self.slot_handle.remove(slot_key)
          && let IdleOverlayState::Deep(deep) = &slot.overlay
        {
          self.release_deep(deep);
        }
        self.mark_reclaim_dirty();
        return IdleResume::failed(id, Error::from(err));
      }
    };
    self.mark_reclaim_dirty();
    let Some(slot) = self.slot_handle.remove(slot_key) else {
      return IdleResume::failed(id, Error::State("idle slot missing after unpark"));
    };
    let IdleSlot {
      mut session,
      tls,
      abort,
      abort_token,
      overlay,
      ..
    } = slot;
    let abort = if abort {
      let source = AbortSource::new();
      source.abort();
      source.token()
    } else {
      abort_token
    };
    match overlay {
      IdleOverlayState::None => {}
      IdleOverlayState::Hot(overlay) => {
        if let Err(err) = session.rehydrate_overlay(&overlay.payload) {
          return IdleResume::failed(id, err);
        }
      }
      IdleOverlayState::Deep(deep) => {
        let outcome = if deep.block_idx == u32::MAX {
          session.rehydrate_overlay(&[])
        } else {
          let payload = self.arena.slice(&deep);
          session.rehydrate_overlay(payload)
        };
        self.release_deep(&deep);
        if let Err(err) = outcome {
          return IdleResume::failed(id, err);
        }
      }
    }
    IdleResume::resumed(ResumedConn {
      id,
      io,
      tls,
      abort,
      rx_prefix: Vec::new(),
      session,
    })
  }
}
