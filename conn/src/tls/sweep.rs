//! Lazy expiry sweep of one SNI certificate store.

use core::time::Duration;

use hio_exec::{Either, JoinHandle, select, timeout, try_spawn_local};
use hio_sync::mpsc;

use super::{SniStore, TlsSourceTable};

/// Interval between sweep passes while an SNI store holds cached answers.
const SWEEP_INTERVAL: Duration = Duration::from_secs(60 * 60);

/// Lazy background sweep of one certificate store.
pub(super) enum SweepTask {
  /// No runtime was active when the store was built.
  Idle,
  /// Task waiting for the next lazy pass.
  Armed {
    /// Latch that ends the task when the state is replaced.
    stop: mpsc::Sender<()>,
    /// Detached task handle, released with the sender.
    _join: JoinHandle<()>,
  },
}

impl SweepTask {
  /// Arms the lazy sweep when an `hio` executor is active on this thread.
  pub(super) fn arm(store: SniStore, table: &TlsSourceTable) -> Self {
    let (stop, stop_rx) = mpsc::channel(1);
    let (wake, wake_rx) = mpsc::channel(1);
    match try_spawn_local(sweep_loop(store, wake_rx, stop_rx)) {
      Ok(join) => {
        table.set_wake(wake);
        Self::Armed { stop, _join: join }
      }
      Err(_) => Self::Idle,
    }
  }
}

impl Drop for SweepTask {
  fn drop(&mut self) {
    if let Self::Armed { stop, .. } = self {
      let _ = stop.try_send(());
    }
  }
}

/// Sweeps a store once per interval after its first load, and idles otherwise.
async fn sweep_loop(
  store: SniStore,
  mut wake_rx: mpsc::Receiver<()>,
  mut stop_rx: mpsc::Receiver<()>,
) {
  loop {
    match select(wake_rx.recv(), stop_rx.recv()).await {
      Either::Left(Some(())) => {}
      Either::Left(None) | Either::Right(_) => return,
    }
    loop {
      if timeout(SWEEP_INTERVAL, stop_rx.recv()).await.is_ok() {
        return;
      }
      store.sweep().await;
      if store.cert_cnt() == 0 && store.neg_cnt() == 0 {
        break;
      }
    }
  }
}
