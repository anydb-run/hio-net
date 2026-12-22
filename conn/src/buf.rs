//! Pool-backed receive and write buffer shared across protocol transports.

use hio_buf::{BufPool, PooledBuf, Slice, WriteRentExt};
use hio_trait::{AsyncReadRent, AsyncWriteRent, AsyncWriteRentVec, BufResult, IoBufMut, IoResult};

/// Buffer that leases blocks from the core buffer pool with heap fallback.
///
/// A pooled block covers normal frame sizes and returns to the pool as soon as
/// the buffer is dropped. Payloads above the largest pool class fall back to a
/// heap vector so the pool ceiling never caps a protocol message.
pub enum RecvBuf {
  /// Block leased from the per-core buffer pool.
  Pooled(PooledBuf),
  /// Heap fallback for payloads larger than every pool class.
  Heap(Vec<u8>),
}

impl RecvBuf {
  /// Allocates a buffer with at least `size` writable bytes.
  #[inline]
  #[must_use]
  pub fn alloc(pool: &BufPool, size: usize) -> Self {
    match pool.alloc_for(size.max(1)) {
      Some(buf) => Self::Pooled(buf),
      None => Self::Heap(Vec::with_capacity(size.max(1))),
    }
  }

  /// Visible initialized byte count.
  #[inline]
  #[must_use]
  pub fn len(&self) -> usize {
    match self {
      Self::Pooled(buf) => buf.len(),
      Self::Heap(vec) => vec.len(),
    }
  }

  /// Whether no initialized byte is visible.
  #[inline]
  #[must_use]
  pub fn is_empty(&self) -> bool {
    self.len() == 0
  }

  /// Writable byte count of the whole block.
  #[inline]
  #[must_use]
  pub fn cap(&self) -> usize {
    match self {
      Self::Pooled(buf) => buf.cap(),
      Self::Heap(vec) => vec.capacity(),
    }
  }

  /// Visible initialized bytes.
  #[inline]
  #[must_use]
  pub fn as_slice(&self) -> &[u8] {
    match self {
      Self::Pooled(buf) => buf.as_slice(),
      Self::Heap(vec) => vec,
    }
  }

  /// Hides every visible byte without releasing the block.
  #[inline]
  pub fn clear(&mut self) {
    match self {
      Self::Pooled(buf) => buf.clear(),
      Self::Heap(vec) => vec.clear(),
    }
  }

  /// Appends `src`, growing the block when the remaining capacity is too small.
  #[inline]
  pub fn push(&mut self, src: &[u8]) {
    if src.is_empty() {
      return;
    }
    match self {
      Self::Pooled(buf) => {
        let at = buf.len();
        if buf.cap() - at < src.len() {
          let want = at.saturating_add(src.len());
          let mut grown = Vec::with_capacity(want.max(buf.cap().saturating_mul(2)));
          grown.extend_from_slice(buf.as_slice());
          grown.extend_from_slice(src);
          *self = Self::Heap(grown);
          return;
        }
        buf.open_mut(at, src.len()).copy_from_slice(src);
      }
      Self::Heap(vec) => vec.extend_from_slice(src),
    }
  }

  /// Appends two adjacent slices with one capacity check and one length update.
  #[inline]
  pub fn push_pair(&mut self, prefix: &[u8], body: &[u8]) {
    let total = prefix.len().saturating_add(body.len());
    if total == 0 {
      return;
    }
    match self {
      Self::Pooled(buf) => {
        let at = buf.len();
        if buf.cap() - at >= total {
          let dst = buf.open_mut(at, total);
          let (head, tail) = dst.split_at_mut(prefix.len());
          head.copy_from_slice(prefix);
          tail.copy_from_slice(body);
          return;
        }
      }
      Self::Heap(vec) => {
        vec.reserve(total);
        vec.extend_from_slice(prefix);
        vec.extend_from_slice(body);
        return;
      }
    }
    self.push(prefix);
    self.push(body);
  }

  /// Moves the live bytes starting at `from` to the front and drops the rest.
  #[inline]
  pub fn compact(&mut self, from: usize) {
    if from == 0 {
      return;
    }
    let len = self.len();
    if from >= len {
      self.clear();
      return;
    }
    let live = len - from;
    match self {
      Self::Pooled(buf) => {
        buf.as_mut_slice().copy_within(from..len, 0);
        buf.truncate(live);
      }
      Self::Heap(vec) => {
        vec.copy_within(from.., 0);
        vec.truncate(live);
      }
    }
  }

  /// Writes every visible byte of this buffer and hands ownership back.
  pub async fn write_all<S: AsyncWriteRent>(self, io: &mut S) -> (IoResult<()>, Self) {
    match self {
      Self::Pooled(buf) => {
        let (res, buf) = io.write_all(buf).await;
        (res, Self::Pooled(buf))
      }
      Self::Heap(buf) => {
        let (res, buf) = io.write_all(buf).await;
        (res, Self::Heap(buf))
      }
    }
  }

  /// Writes both visible prefixes in one vectored submission and hands both
  /// buffers back.
  pub async fn write_pair_all<S: AsyncWriteRentVec>(
    first: Self,
    second: Self,
    io: &mut S,
  ) -> (IoResult<()>, Self, Self) {
    match (first, second) {
      (Self::Pooled(a), Self::Pooled(b)) => {
        let (res, a, b) = io.write_pair_all(a, b).await;
        (res, Self::Pooled(a), Self::Pooled(b))
      }
      (Self::Heap(a), Self::Heap(b)) => {
        let (res, a, b) = io.write_pair_all(a, b).await;
        (res, Self::Heap(a), Self::Heap(b))
      }
      (Self::Pooled(a), Self::Heap(b)) => {
        let (res, a, b) = io.write_pair_all(a, b).await;
        (res, Self::Pooled(a), Self::Heap(b))
      }
      (Self::Heap(a), Self::Pooled(b)) => {
        let (res, a, b) = io.write_pair_all(a, b).await;
        (res, Self::Heap(a), Self::Pooled(b))
      }
    }
  }

  /// Reads into `start..end` of this buffer and hands ownership back.
  pub async fn read_into<S: AsyncReadRent>(
    self,
    io: &mut S,
    start: usize,
    end: usize,
  ) -> (IoResult<usize>, Self) {
    match self {
      Self::Pooled(buf) => {
        let (res, buf) = read_window(io, buf, start, end).await;
        (res, Self::Pooled(buf))
      }
      Self::Heap(buf) => {
        let (res, buf) = read_window(io, buf, start, end).await;
        (res, Self::Heap(buf))
      }
    }
  }
}

/// Validates both initialized prefix and capacity before calling `io.read`.
async fn read_window<S: AsyncReadRent, B: IoBufMut>(
  io: &mut S,
  buf: B,
  start: usize,
  end: usize,
) -> BufResult<usize, B> {
  let view = match Slice::new_mut_keep(buf, start, end) {
    Ok(view) => view,
    Err((err, buf)) => return (Err(err.into()), buf),
  };
  let (res, view) = io.read(view).await;
  (res, view.into_inner())
}
