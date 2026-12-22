//! Event-driven graceful-shutdown latch.
//!
//! The latch is one single-core [`AbortSource`]: a delivery, or a programmatic
//! [`Shutdown::trigger`], aborts every waiter that awaits
//! [`Shutdown::wait`]. [`Shutdown::arm_with`] installs `SIGINT`/`SIGTERM`
//! through [`watch_shutdown_with`] and keeps the watch handle, so stopping the
//! core cancels the signal task instead of detaching it for the runtime's life.
//!
//! The signal closure observes the shared state through a weak reference, and
//! the state cancels its watch on drop, so an armed host never forms an `Rc`
//! cycle with the runtime's signal task.

use core::cell::RefCell;
use std::rc::Rc;

use hio_exec::{Either, select, spawn_local};
use hio_signal::{SignalError, SignalWatch, watch_shutdown_with};
use hio_sync::AbortSource;
use hio_trait::SignalDriver;

/// Shareable graceful-shutdown token.
///
/// Cloning shares one abort source and one signal watch. Call
/// [`Shutdown::arm_with`] on a core to turn process signals into a latch hit, or
/// [`Shutdown::trigger`] to stop waiters from code.
#[derive(Clone)]
pub struct Shutdown {
  /// Shared latch state; the signal task holds only a weak reference to it.
  inner: Rc<ShutdownInner>,
}

/// State shared by every clone of one latch.
struct ShutdownInner {
  /// Latched shutdown broadcast every waiter observes.
  source: AbortSource,
  /// Installed signal watch, cancelled on shutdown or drop.
  watch: RefCell<Option<SignalWatch>>,
}

impl ShutdownInner {
  /// Sets the latch and stops the installed signal watch.
  fn trigger(&self) {
    self.source.abort();
    if let Some(watch) = self.watch.borrow_mut().take() {
      watch.cancel();
    }
  }
}

impl Drop for ShutdownInner {
  fn drop(&mut self) {
    // The signal task holds only a weak reference, so cancelling here is what
    // ends it once the last token owner disappears.
    if let Some(watch) = self.watch.get_mut().take() {
      watch.cancel();
    }
  }
}

impl Default for Shutdown {
  #[inline]
  fn default() -> Self {
    Self {
      inner: Rc::new(ShutdownInner {
        source: AbortSource::new(),
        watch: RefCell::new(None),
      }),
    }
  }
}

impl Shutdown {
  /// Creates an idle token.
  #[inline]
  #[must_use]
  pub fn new() -> Self {
    Self::default()
  }

  /// Arms `SIGINT` and `SIGTERM` on the given runtime driver.
  ///
  /// A previous watch is cancelled so re-arming never leaks a second signal
  /// task.
  ///
  /// # Errors
  ///
  /// Returns the backend failure raised while installing the watch.
  pub fn arm_with<D: SignalDriver + 'static>(&self, driver: Rc<D>) -> Result<(), SignalError> {
    let weak = Rc::downgrade(&self.inner);
    let watch = watch_shutdown_with(driver, move |_| {
      if let Some(inner) = weak.upgrade() {
        inner.trigger();
      }
    })?;
    let previous = self.inner.watch.replace(Some(watch));
    if let Some(previous) = previous {
      previous.cancel();
    }
    Ok(())
  }

  /// Whether a signal or a manual request already set the latch.
  #[inline]
  #[must_use]
  pub fn hit(&self) -> bool {
    self.inner.source.is_aborted()
  }

  /// Sets the latch manually and wakes every waiter.
  ///
  /// The first cause wins and the installed signal watch is cancelled, so a
  /// stopped core does not keep a signal task alive.
  pub fn trigger(&self) {
    self.inner.trigger();
  }

  /// Builds a child latch that also fires when this parent stops.
  ///
  /// A child trigger never propagates back to the parent. The watcher task
  /// keeps the child alive until the parent stops.
  #[must_use]
  pub fn child(&self) -> Self {
    let child = Self::new();
    let parent = self.clone();
    let child_wait = child.clone();
    let child_trigger = child.clone();
    spawn_local(async move {
      if let Either::Left(()) = select(parent.wait(), child_wait.wait()).await {
        child_trigger.trigger();
      }
    });
    child
  }

  /// Awaits the latch becoming hit.
  ///
  /// Must run inside an `hio` executor because the abort future wakes through
  /// the runtime waker. A token that was already triggered returns immediately.
  pub async fn wait(&self) {
    if self.hit() {
      return;
    }
    self.inner.source.aborted().await;
  }
}
