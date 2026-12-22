//! Per-core wake inbox over the shared `hio_mesh` segmented MPSC queue.
//!
//! A protocol that fans events in from other cores needs exactly one consumer
//! and many producers. [`CoreInbox`] keeps that pair together: producers clone
//! the [`InboxTx`] half, the owning core awaits [`CoreInbox::recv`] or drains a
//! bounded batch, and the shared queue provides the single-byte waker instead
//! of a hand-written `AtomicU8` gate.

use hio_mesh::{InboxRx, InboxTx, inbox_channel};

/// Owning consumer end of one per-core wake inbox.
pub struct CoreInbox<T> {
  /// Cloneable producer half held by the owner as the primary sender.
  tx: InboxTx<T>,
  /// Exclusive consumer half.
  rx: InboxRx<T>,
}

impl<T> CoreInbox<T> {
  /// Builds an empty inbox with one producer handle.
  #[inline]
  #[must_use]
  pub fn new() -> Self {
    let (tx, rx) = inbox_channel();
    Self { tx, rx }
  }

  /// Clones the producer half for another core or task.
  #[inline]
  #[must_use]
  pub fn sender(&self) -> InboxTx<T> {
    self.tx.clone()
  }

  /// Pops one queued value without waiting.
  #[inline]
  pub fn try_pop(&mut self) -> Option<T> {
    self.rx.try_pop()
  }

  /// Waits for the next value, or `None` once every producer dropped.
  #[inline]
  pub async fn recv(&mut self) -> Option<T> {
    self.rx.recv().await
  }

  /// Waits for at least one value and drains up to `limit` into `on_val`.
  #[inline]
  pub async fn drain_async(&mut self, limit: usize, on_val: impl FnMut(T)) -> usize {
    self.rx.drain_async(limit, on_val).await
  }

  /// Whether every producer dropped and no value remains queued.
  #[inline]
  #[must_use]
  pub fn is_closed(&self) -> bool {
    self.rx.is_closed()
  }

  /// Releases cached spare queue segments, returning how many were freed.
  #[inline]
  pub fn trim_spare(&mut self) -> usize {
    self.rx.trim_spare()
  }
}

impl<T> Default for CoreInbox<T> {
  #[inline]
  fn default() -> Self {
    Self::new()
  }
}
