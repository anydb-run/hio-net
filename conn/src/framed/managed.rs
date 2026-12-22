//! Deferred-consumption helpers over a transport's managed receive window.

use hio_trait::{AsyncReadRent, AsyncWriteRentVec};

use super::{Frame, FrameCodec, FrameHead, FramedStream, TransferGuard, codec::validate_head};
use crate::{
  error::{Error, Result},
  stream::ManagedFrameRead,
};

/// Next step decided after inspecting the pending managed receive slice.
pub(super) enum ManagedStep {
  /// No unread bytes remain in the managed receive window.
  Empty,
  /// A partial frame is buffered and must spill into the staging buffer.
  Spill,
  /// A complete frame is available inside the managed receive window.
  Ready(FrameHead),
}

impl<S: AsyncReadRent + AsyncWriteRentVec + ManagedFrameRead, C: FrameCodec> FramedStream<S, C> {
  /// First unread byte in either the staging block or the managed window.
  #[inline]
  #[must_use]
  pub fn peek_buffered_tag(&self) -> Option<u8> {
    if self.buffered_rbuf() > 0 {
      return self
        .rbuf
        .as_ref()
        .and_then(|rbuf| rbuf.as_slice().get(self.rpos).copied());
    }
    if self.io.supports_managed_read() {
      return self.managed_slice().first().copied();
    }
    None
  }

  /// Whether at least one complete frame sits in the staging block or managed window.
  #[inline]
  pub fn has_complete_buffered_frame(&self) -> Result<bool> {
    if self.buffered_rbuf() > 0 {
      let avail = self.buffered_rbuf();
      if avail < C::HEAD_LEN {
        return Ok(false);
      }
      let rbuf = self.rbuf.as_ref().ok_or(Error::UnexpectedEof)?;
      let head = &rbuf.as_slice()[self.rpos..self.rpos + C::HEAD_LEN];
      let head = validate_head(
        C::parse(head, self.cfg.max_frame)?,
        C::HEAD_LEN,
        self.cfg.max_frame,
      )?;
      return Ok(avail >= head.total);
    }
    if self.io.supports_managed_read() {
      return Ok(matches!(self.next_managed_step()?, ManagedStep::Ready(_)));
    }
    Ok(false)
  }

  /// Borrows one complete frame using an already-validated header.
  #[inline]
  pub(super) fn take_validated_frame(&mut self, head: FrameHead) -> Result<Frame<'_>> {
    if self.rbuf.is_none() && self.io.supports_managed_read() {
      let start = self.managed_consumed + head.body_at;
      let end = self.managed_consumed + head.total;
      self.managed_consumed = end;
      let raw = self.io.managed_buffered_slice();
      return Ok(Frame {
        tag: head.tag,
        body: &raw[start..end],
      });
    }
    let start = self.rpos + head.body_at;
    let end = self.rpos + head.total;
    self.rpos = end;
    let rbuf = self.rbuf.as_ref().ok_or(Error::UnexpectedEof)?;
    Ok(Frame {
      tag: head.tag,
      body: &rbuf.as_slice()[start..end],
    })
  }

  /// Synchronously borrows one complete buffered frame without I/O or copying.
  pub fn try_read_buffered_frame(&mut self) -> Result<Option<Frame<'_>>> {
    self.ensure_rx_live()?;
    if self
      .rbuf
      .as_ref()
      .is_some_and(|rbuf| rbuf.len() == self.rpos)
    {
      self.rbuf = None;
      self.rpos = 0;
    }
    if self.rbuf.is_none() && self.io.supports_managed_read() {
      return match self.next_managed_step()? {
        ManagedStep::Ready(head) => {
          let start = self.managed_consumed + head.body_at;
          let end = self.managed_consumed + head.total;
          self.managed_consumed = end;
          let raw = self.io.managed_buffered_slice();
          Ok(Some(Frame {
            tag: head.tag,
            body: &raw[start..end],
          }))
        }
        ManagedStep::Spill | ManagedStep::Empty => Ok(None),
      };
    }
    let avail = self.buffered_rbuf();
    if avail < C::HEAD_LEN {
      return Ok(None);
    }
    let head = {
      let rbuf = self.rbuf.as_ref().ok_or(Error::UnexpectedEof)?;
      let head = &rbuf.as_slice()[self.rpos..self.rpos + C::HEAD_LEN];
      validate_head(
        C::parse(head, self.cfg.max_frame)?,
        C::HEAD_LEN,
        self.cfg.max_frame,
      )?
    };
    if avail < head.total {
      return Ok(None);
    }
    let start = self.rpos + head.body_at;
    let end = self.rpos + head.total;
    self.rpos = end;
    let rbuf = self.rbuf.as_ref().ok_or(Error::UnexpectedEof)?;
    Ok(Some(Frame {
      tag: head.tag,
      body: &rbuf.as_slice()[start..end],
    }))
  }

  /// Unconsumed bytes currently parked in the transport's managed window.
  #[inline]
  pub(super) fn managed_slice(&self) -> &[u8] {
    let raw = self.io.managed_buffered_slice();
    if self.managed_consumed < raw.len() {
      &raw[self.managed_consumed..]
    } else {
      &[]
    }
  }

  /// Retires any deferred consumption on the transport's managed window.
  #[inline]
  pub(super) fn flush_managed(&mut self) {
    let amt = self.managed_consumed;
    if amt > 0 {
      self.managed_consumed = 0;
      self.io.consume_managed(amt);
    }
  }

  /// Copies any unread managed window bytes into `rbuf` and retires the window.
  pub(super) fn spill_managed(&mut self) {
    let total = self.io.managed_buffered_slice().len();
    let avail = total.saturating_sub(self.managed_consumed);
    if avail > 0 {
      self.reserve_exact(avail);
      if let Some(rbuf) = self.rbuf.as_mut() {
        let raw = self.io.managed_buffered_slice();
        rbuf.push(&raw[self.managed_consumed..]);
      }
      self.managed_consumed = total;
    }
    self.flush_managed();
  }

  /// Decides whether the pending managed slice holds a complete frame.
  pub(super) fn next_managed_step(&self) -> Result<ManagedStep> {
    let avail = self.managed_slice();
    if avail.is_empty() {
      return Ok(ManagedStep::Empty);
    }
    if avail.len() < C::HEAD_LEN {
      return Ok(ManagedStep::Spill);
    }
    let head = validate_head(
      C::parse(&avail[..C::HEAD_LEN], self.cfg.max_frame)?,
      C::HEAD_LEN,
      self.cfg.max_frame,
    )?;
    if avail.len() >= head.total {
      Ok(ManagedStep::Ready(head))
    } else {
      Ok(ManagedStep::Spill)
    }
  }

  /// Fills the transport's managed receive window and returns its unread bytes.
  pub(super) async fn fill_managed(&mut self) -> Result<usize> {
    let poisoned = &self.rx_poisoned;
    let res = {
      let mut guard = TransferGuard {
        poisoned,
        done: false,
      };
      let out = self.io.fill_managed_buf().await;
      guard.done = true;
      out
    };
    match res {
      Ok(Some(slice)) => Ok(slice.len()),
      Ok(None) => Ok(0),
      Err(err) => {
        self.rx_poisoned.set(true);
        Err(err.into())
      }
    }
  }
}
