//! Inline serving of short requests directly on a parked connection.

use core::mem::take;
use std::rc::Rc;

use hio_trait::{ErrorKind, IdleKey, IdlePollDriver, NetExtDriver, UdsDriver};

use super::{CoreHook, CoreServer, InlineOutcome, ProtocolServer};
use crate::{error::Error, idle::IdleSession, stream::IdleTlsMode};

/// How one inline attempt ended.
pub(super) enum InlineStep {
  /// The request was served and the connection stays parked.
  Parked,
  /// The connection needs the full unpark path; `Vec` carries drained bytes.
  Unpark(Vec<u8>),
  /// The protocol asked to close the parked connection.
  Closed,
}

/// Progress of one non-blocking inline response write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineFlush {
  /// Every response byte entered the socket.
  Sent,
  /// Nothing entered the socket and the send buffer was momentarily full.
  Blocked,
  /// The response was only partially written, or the write failed.
  Partial,
}

/// Classifies one inline response write from its byte progress.
#[must_use]
pub const fn classify_flush(off: usize, total: usize, blocked: bool) -> InlineFlush {
  if off == total {
    InlineFlush::Sent
  } else if off == 0 && blocked {
    InlineFlush::Blocked
  } else {
    InlineFlush::Partial
  }
}

impl<D, H, K> CoreServer<D, H, K>
where
  D: IdlePollDriver + UdsDriver + NetExtDriver + 'static,
  H: ProtocolServer<D> + 'static,
  K: CoreHook<D, H>,
  H::Conn: 'static,
  H::Idle: 'static,
{
  /// Serves one short request in place on a parked connection.
  pub(super) async fn try_inline(&mut self, key: IdleKey, hup: bool) -> InlineStep {
    let Some(Some(mode)) = self
      .idle
      .with_slot(key, |slot| (!slot.abort).then(|| slot.tls.mode()))
    else {
      return InlineStep::Unpark(Vec::new());
    };
    if mode == IdleTlsMode::UserTls {
      return InlineStep::Unpark(Vec::new());
    }
    let mut rx = take(&mut self.rx_buf);
    if rx.is_empty() {
      rx.resize(4096, 0);
    }
    let mut tx = take(&mut self.tx_buf);
    tx.clear();
    let step = self.inline_io(key, hup, &mut rx, &mut tx).await;
    self.rx_buf = rx;
    self.tx_buf = tx;
    step
  }

  /// Runs one inline receive/serve/send cycle over the scratch buffers.
  async fn inline_io(
    &mut self,
    key: IdleKey,
    hup: bool,
    rx: &mut [u8],
    tx: &mut Vec<u8>,
  ) -> InlineStep {
    match self.idle.try_recv(key, rx) {
      Err(Error::Io(err)) if err.kind() == ErrorKind::WouldBlock => {
        if hup {
          self.close_parked(key).await;
          InlineStep::Closed
        } else {
          InlineStep::Parked
        }
      }
      Ok(0) => {
        self.close_parked(key).await;
        InlineStep::Closed
      }
      Err(_) => InlineStep::Unpark(Vec::new()),
      Ok(cnt) => {
        let handler = Rc::clone(&self.handler);
        let outcome = self
          .idle
          .with_slot_mut(key, |slot| {
            handler.try_inline_idle(&mut slot.session, &rx[..cnt], tx)
          })
          .unwrap_or(InlineOutcome::Unpark);
        match outcome {
          InlineOutcome::Handled { consumed } => {
            if consumed > cnt {
              log::debug!("hio_conn: inline handler consumed {consumed} of {cnt} bytes");
              self.close_parked(key).await;
              return InlineStep::Closed;
            }
            match self.flush_inline(key, tx) {
              InlineFlush::Sent => self.finish_inline(key, rx, cnt, consumed).await,
              InlineFlush::Blocked => InlineStep::Unpark(rx[..cnt].to_vec()),
              InlineFlush::Partial => {
                self.close_parked(key).await;
                InlineStep::Closed
              }
            }
          }
          InlineOutcome::Unpark => InlineStep::Unpark(rx[..cnt].to_vec()),
          InlineOutcome::Close => {
            self.close_parked(key).await;
            InlineStep::Closed
          }
        }
      }
    }
  }

  /// Writes one inline response without blocking.
  fn flush_inline(&mut self, key: IdleKey, buf: &[u8]) -> InlineFlush {
    let mut off = 0;
    let mut blocked = false;
    while off < buf.len() {
      match self.idle.try_send(key, &buf[off..]) {
        Ok(0) => break,
        Ok(written) => off += written,
        Err(Error::Io(err)) if err.kind() == ErrorKind::WouldBlock => {
          blocked = true;
          break;
        }
        Err(_) => break,
      }
    }
    classify_flush(off, buf.len(), blocked)
  }

  /// Re-arms every key of one served readiness batch.
  pub(super) async fn rearm_parked(&mut self, key_li: &[IdleKey]) {
    if key_li.is_empty() {
      return;
    }
    if self.idle.rearm_batch(key_li).is_ok() {
      return;
    }
    for &key in key_li {
      if let Err(err) = self.idle.rearm(key) {
        log::debug!("hio_conn: idle rearm failed: {err:?}");
        self.close_parked(key).await;
      }
    }
  }

  /// Rearms or unparks after a fully written inline response.
  async fn finish_inline(
    &mut self,
    key: IdleKey,
    rx: &[u8],
    cnt: usize,
    consumed: usize,
  ) -> InlineStep {
    let now_ms = self.idle.now_ms();
    let idle_timeout_ms = self
      .idle
      .with_slot(key, |slot| slot.session.idle_timeout_ms())
      .unwrap_or(0);
    let deep_delay_ms = if self.cfg.deep_idle.is_zero() {
      0
    } else {
      u64::try_from(self.cfg.deep_idle.as_millis()).unwrap_or(u64::MAX)
    };
    self.idle.with_slot_mut(key, |slot| {
      slot.rearm_deadline(now_ms, idle_timeout_ms, deep_delay_ms);
    });
    if consumed >= cnt {
      InlineStep::Parked
    } else {
      InlineStep::Unpark(rx[consumed..cnt].to_vec())
    }
  }
}
