//! Batched datagram containers sized for the core buffer pool.
//!
//! One batch turns a burst of datagrams into one system call. [`UdpSendBatch`]
//! queues a payload and a destination per datagram, and [`UdpRecvBatch`] owns
//! one writable block plus one metadata slot per datagram. Both containers are
//! fixed at [`BATCH_CAP`] entries and implement the scatter/gather ownership
//! contracts of [`hio_trait::UdpBatch`] and [`hio_trait::UdpBatchMut`], so the
//! kernel may hold every payload while the batch is in flight and the batch
//! still returns with all of them.
//!
//! [`UdpRecvBatch::from_net_pool`] rents its slots from the core
//! [`NetBufPool`] at a caller-selected size class, so a steady burst recycles
//! pool blocks instead of allocating.

use core::num::NonZeroUsize;
use std::{
  mem::MaybeUninit,
  net::{Ipv4Addr, SocketAddr, SocketAddrV4},
  slice::from_raw_parts_mut,
};

use hio_buf::{PooledBuf, SizeClass};
use hio_net::NetBufPool;
use hio_trait::{
  GSO_SEG_CAP, IoBuf, IoBufMut, IoResult, IoSliceMutRaw, IoSliceRaw, IoVecBuf, IoVecBufMut,
  NetDriver, UdpBatch, UdpBatchMut, UdpDriver, UdpPktMeta,
};

use crate::error::{Result, UdpError};

/// Datagrams one batch moves with a single system call.
///
/// Both containers keep their tables at this length or shorter, so a burst is
/// bounded once here instead of at every call site.
pub const BATCH_CAP: usize = GSO_SEG_CAP;

/// Non-zero form of [`BATCH_CAP`], used by the default constructor.
const BATCH_CAP_NZ: NonZeroUsize = match NonZeroUsize::new(BATCH_CAP) {
  Some(cap) => cap,
  None => NonZeroUsize::MIN,
};

/// Metadata entry of a slot that holds no datagram.
const EMPTY_META: UdpPktMeta = UdpPktMeta {
  addr: SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)),
  len: 0,
  gso_seg: 0,
  ecn: 0,
  truncated: false,
};

/// Owner token of a decomposed `Vec<B>` payload table.
type PayloadRaw<B> = <Vec<B> as IoVecBuf>::Raw;

/// Owner token of a decomposed `Vec<B>` slot table.
type SlotRaw<B> = <Vec<B> as IoVecBufMut>::Raw;

/// Initializes the tail a slot does not expose yet, without changing its length.
///
/// A non-blocking receive hands the whole capacity of every slot to the kernel,
/// which needs those bytes to be initialized even though they are not visible
/// yet. The bytes below the visible length are initialized by the buffer
/// contract, so zeroing the tail completes the invariant once per slot.
fn init_tail<B: IoBufMut>(buf: &mut B) {
  let len = buf.buf_len();
  // `IoBufMut` guarantees `as_uninit()` spans exactly `buf_cap()` bytes and
  // `SetLen` keeps `buf_len() <= buf_cap()`, so a contract violation panics here
  // instead of surfacing later as uninitialized bytes handed to the kernel.
  // SAFETY: only `len..buf_cap()` is overwritten with initialized zeroes, so
  // the visible prefix stays initialized.
  unsafe { buf.as_uninit()[len..].fill(MaybeUninit::new(0)) };
}

/// Fixed-capacity queue of datagrams sent with one system call.
///
/// Payloads and destinations are kept in two parallel tables, so a backend can
/// read the address of a datagram by index without walking a second structure.
/// The queue never grows past the capacity it was created with.
pub struct UdpSendBatch<B: IoBuf = PooledBuf> {
  /// Payload of every queued datagram.
  pub(crate) buf_li: Vec<B>,
  /// Destination paired with `buf_li` by index.
  pub(crate) addr_li: Vec<SocketAddr>,
  /// First live datagram; earlier entries were already accepted by the kernel.
  pub(crate) head: usize,
  /// Datagram limit this batch was created with.
  cap: usize,
}

impl<B: IoBuf> UdpSendBatch<B> {
  /// Creates an empty queue holding up to [`BATCH_CAP`] datagrams.
  #[inline]
  pub fn new() -> Self {
    Self::with_capacity(BATCH_CAP_NZ)
  }

  /// Creates an empty queue holding up to `cap` datagrams.
  ///
  /// A `cap` above [`BATCH_CAP`] is clamped, so one batch never exceeds the
  /// system call limit the constant stands for.
  pub fn with_capacity(cap: NonZeroUsize) -> Self {
    let cap = cap.get().min(BATCH_CAP);
    Self {
      buf_li: Vec::with_capacity(cap),
      addr_li: Vec::with_capacity(cap),
      head: 0,
      cap,
    }
  }

  /// Appends one datagram, or reports that the queue is full.
  ///
  /// A full queue drops `buf` and `addr` instead of growing, so a caller that
  /// must keep the payload checks [`UdpSendBatch::len`] against
  /// [`UdpSendBatch::cap`] first, or drains the queue with
  /// [`UdpSendBatch::drain_front`].
  pub fn push(&mut self, buf: B, addr: SocketAddr) -> Result<()> {
    if self.head == self.buf_li.len() {
      // Everything was sent: rewind the cursor instead of shifting the tables.
      self.buf_li.clear();
      self.addr_li.clear();
      self.head = 0;
    }
    if self.buf_li.len() - self.head >= self.cap {
      return Err(UdpError::BatchFull);
    }
    self.buf_li.push(buf);
    self.addr_li.push(addr);
    Ok(())
  }

  /// Drops the first `cnt` datagrams, which a partially accepted send already
  /// transmitted, and keeps the rest queued.
  ///
  /// A batched send reports how many datagrams the kernel took; the accepted
  /// prefix is exactly the first `cnt` entries of the queue. `cnt` is clamped to
  /// the queued length.
  pub fn drain_front(&mut self, cnt: usize) {
    self.head += cnt.min(self.len());
    if self.head == self.buf_li.len() {
      self.buf_li.clear();
      self.addr_li.clear();
      self.head = 0;
    } else if self.head >= self.cap {
      // Never let a long run of partial sends grow the tables without bound.
      // Amortised over at least `cap` drained entries, the move is O(1).
      self.buf_li.drain(..self.head);
      self.addr_li.drain(..self.head);
      self.head = 0;
    }
  }

  /// Number of queued datagrams.
  #[inline]
  pub fn len(&self) -> usize {
    self.buf_li.len() - self.head
  }

  /// Whether no datagram is queued.
  #[inline]
  pub fn is_empty(&self) -> bool {
    self.head == self.buf_li.len()
  }

  /// Datagram limit of this queue.
  #[inline]
  pub fn cap(&self) -> usize {
    self.cap
  }

  /// Drops every queued datagram and keeps the allocated tables.
  #[inline]
  pub fn clear(&mut self) {
    self.buf_li.clear();
    self.addr_li.clear();
    self.head = 0;
  }

  /// Consumes the queue and yields every queued payload buffer, skipping any
  /// prefix already committed via [`UdpSendBatch::drain_front`].
  #[inline]
  pub fn into_bufs(self) -> impl Iterator<Item = B> {
    self.buf_li.into_iter().skip(self.head)
  }
}

impl<B: IoBuf> Default for UdpSendBatch<B> {
  #[inline]
  fn default() -> Self {
    Self::new()
  }
}

// SAFETY: `into_raw_batch` decomposes every payload with `IoBuf::into_raw`,
// keeps the owner tokens in `Raw` through the vector decomposition of
// `hio_trait`, writes exactly `min(batch_len, slice_li.len(), addr_li.len())`
// entries into both tables, and `from_raw_batch` rebuilds the queue from
// exactly that token table. The vector decomposition restores every token it
// already produced if a split panics, so no payload leaks on an unwind.
unsafe impl<B: IoBuf> UdpBatch for UdpSendBatch<B> {
  type Raw = (PayloadRaw<B>, Vec<SocketAddr>, usize);

  #[inline]
  fn batch_len(&self) -> usize {
    self.buf_li.len() - self.head
  }

  #[inline]
  fn batch_cap(&self) -> usize {
    self.cap
  }

  fn into_raw_batch(
    self,
    slice_li: &mut [IoSliceRaw],
    addr_li: &mut [SocketAddr],
  ) -> (Self::Raw, usize) {
    let Self {
      mut buf_li,
      addr_li: mut queued_li,
      head,
      cap,
    } = self;
    // Drop the prefix the kernel already accepted; at most one batch worth of
    // entries moves, and only when a batch is actually sent.
    buf_li.drain(..head);
    queued_li.drain(..head);
    let cnt = buf_li.len().min(slice_li.len()).min(addr_li.len());
    let (raw, wrote) = buf_li.into_raw_vec(&mut slice_li[..cnt]);
    // `take` bounds the copy by both tables, so nothing here can panic and the
    // owner tokens above always reach the caller.
    for (slot, addr) in addr_li.iter_mut().take(cnt).zip(&queued_li) {
      *slot = *addr;
    }
    ((raw, queued_li, cap), wrote)
  }

  /// # Safety
  /// Inherits the contract of the corresponding trait method.
  unsafe fn from_raw_batch(raw: Self::Raw) -> Self {
    let (raw, addr_li, cap) = raw;
    // SAFETY: `raw` is one un-restored token table produced by
    // `into_raw_batch` above.
    let buf_li = unsafe { <Vec<B> as IoVecBuf>::from_raw(raw) };
    Self {
      buf_li,
      addr_li,
      head: 0,
      cap,
    }
  }
}

/// Fixed-capacity table of receive slots and their datagram metadata.
///
/// Every slot owns a writable block whose whole capacity the kernel may fill
/// in one batched receive, and the matching metadata records the source
/// address, payload length, offload segment size and ECN bits of what arrived.
pub struct UdpRecvBatch<B: IoBufMut = PooledBuf> {
  /// One writable block per datagram slot.
  pub(crate) buf_li: Vec<B>,
  /// Metadata of the datagrams the last receive published.
  ///
  /// The table keeps one entry per slot for the whole life of the batch, so a
  /// receive writes it in place and publishes a prefix through `recv_cnt`.
  pub(crate) meta_li: Vec<UdpPktMeta>,
  /// Datagrams the last receive published.
  recv_cnt: usize,
  /// Whether every slot capacity was initialized for the kernel.
  ///
  /// The blocking `try_recv_batch` contract hands the kernel plain `&mut [u8]`,
  /// so the capacity of a slot must be initialized before the first call. The
  /// zeroing is therefore deferred from construction to that first receive, and
  /// a batch that is built and dropped without receiving pays nothing. Once a
  /// slot is initialized it stays initialized: receives and [`Self::reset`] only
  /// change the visible length, never the backing bytes.
  slot_init: bool,
}

impl UdpRecvBatch<PooledBuf> {
  /// Rents `cnt` blocks of `class` from `pool` as receive slots.
  ///
  /// `cnt` is clamped to [`BATCH_CAP`]. The blocks stay uninitialized until the
  /// first [`UdpSock::try_recv_batch`](crate::UdpSock::try_recv_batch), which
  /// zeroes the capacity it hands to the kernel, so constructing a batch that is
  /// never used zeroes no slot of `class`.
  pub fn from_net_pool<D: NetDriver>(pool: &NetBufPool<D>, cnt: usize, class: SizeClass) -> Self {
    let cnt = cnt.min(BATCH_CAP);
    let buf_li: Vec<PooledBuf> = (0..cnt).map(|_| pool.alloc_class(class)).collect();
    Self {
      buf_li,
      meta_li: vec![EMPTY_META; cnt],
      recv_cnt: 0,
      slot_init: false,
    }
  }
}

impl<B: IoBufMut> UdpRecvBatch<B> {
  /// Wraps an existing slot table, clamping it to [`BATCH_CAP`] entries.
  ///
  /// The caller keeps ownership of the blocks: a slot is filled only when a
  /// receive publishes a datagram into it. The uninitialized tail is zeroed by
  /// the first [`UdpSock::try_recv_batch`](crate::UdpSock::try_recv_batch), not
  /// here, so an unused batch touches no slot byte.
  pub fn with_buf_li(mut buf_li: Vec<B>) -> Self {
    buf_li.truncate(BATCH_CAP);
    let cap = buf_li.len();
    Self {
      buf_li,
      meta_li: vec![EMPTY_META; cap],
      recv_cnt: 0,
      slot_init: false,
    }
  }

  /// Number of datagram slots this batch holds.
  #[inline]
  pub fn len(&self) -> usize {
    self.buf_li.len()
  }

  /// Whether the batch holds no slot at all.
  #[inline]
  pub fn is_empty(&self) -> bool {
    self.buf_li.is_empty()
  }

  /// Datagrams the last receive published.
  #[inline]
  pub fn recv_cnt(&self) -> usize {
    self.recv_cnt
  }

  /// Payload and metadata of slot `idx`, when that slot holds a datagram.
  #[inline]
  pub fn pkt(&self, idx: usize) -> Option<(&[u8], &UdpPktMeta)> {
    if idx >= self.recv_cnt {
      return None;
    }
    // A published slot carries exactly `meta.len` bytes, because `apply_len`
    // sized both the slot and the entry together.
    let meta = &self.meta_li[idx];
    Some((&self.buf_li[idx].as_init()[..meta.len], meta))
  }

  /// Metadata of every datagram the last receive published.
  #[inline]
  pub fn meta_li(&self) -> &[UdpPktMeta] {
    &self.meta_li[..self.recv_cnt]
  }

  /// Hides every received datagram and keeps the slots for the next receive.
  pub fn reset(&mut self) {
    self.recv_cnt = 0;
    for buf in &mut self.buf_li {
      // SAFETY: a zero length fits every capacity and needs no initialized byte.
      unsafe { buf.set_len(0) };
    }
  }

  /// Returns the slot blocks to the caller.
  #[inline]
  pub fn into_buf_li(self) -> Vec<B> {
    self.buf_li
  }

  /// Runs one non-blocking batch receive on `sock` and publishes what arrived.
  ///
  /// The `None` rule is the driver's: only `WouldBlock` or `EAGAIN` yields
  /// `None`, so an empty socket is distinguishable from a hard error. A call
  /// that publishes no datagram, whether it read nothing or failed, retires the
  /// previous burst by leaving `recv_cnt` at zero.
  pub(crate) fn try_recv_into<D: UdpDriver>(
    &mut self,
    driver: &D,
    sock: &D::Sock,
  ) -> Option<IoResult<usize>> {
    // Construction limits the slot table to `BATCH_CAP`, so the stack slice
    // table always has room for every slot.
    let slot_cnt = self.buf_li.len();
    // The blocking contract hands the kernel initialized slices, so the slot
    // capacities are zeroed on the first receive rather than at construction.
    if !self.slot_init {
      for buf in &mut self.buf_li {
        init_tail(buf);
      }
      self.slot_init = true;
    }
    // The slice table lives on the stack, so draining a burst never allocates,
    // and only the entries this call exposes are ever written.
    let mut slot_li = [const { MaybeUninit::<&mut [u8]>::uninit() }; BATCH_CAP];
    for (slot, buf) in slot_li.iter_mut().zip(&mut self.buf_li) {
      let cap = buf.buf_cap();
      // SAFETY: the tail below `buf_cap()` was zeroed by `init_tail`, and later
      // transfers only change the visible length, so the whole capacity handed
      // to the kernel stays initialized.
      slot.write(unsafe { from_raw_parts_mut(buf.buf_mut_ptr(), cap) });
    }
    // SAFETY: the loop above initialized exactly the first `slot_cnt` entries,
    // which never exceed the table length.
    let slot_li = unsafe { from_raw_parts_mut(slot_li.as_mut_ptr().cast::<&mut [u8]>(), slot_cnt) };
    let Some(res) = driver.try_recv_batch(sock, slot_li, &mut self.meta_li) else {
      // Nothing arrived, so no earlier result may stay published.
      self.recv_cnt = 0;
      return None;
    };
    Some(match res {
      Ok(cnt) => {
        // SAFETY: the driver reports at most `min(buf_li.len(), meta_li.len())`
        // datagrams, the two tables are always the same length here, and it
        // reported one metadata entry for each written slot.
        unsafe { self.apply_len(cnt) };
        Ok(cnt)
      }
      Err(err) => {
        self.recv_cnt = 0;
        Err(err)
      }
    })
  }

  /// Applies the recorded metadata to the slots and records the count.
  ///
  /// # Safety
  ///
  /// The metadata entries must describe datagrams the kernel wrote into the
  /// matching slots, every reported length must fit its slot, and the bytes
  /// below those lengths must be initialized.
  unsafe fn apply_len(&mut self, cnt: usize) {
    debug_assert!(
      cnt <= self.buf_li.len() && cnt <= self.meta_li.len(),
      "more metadata entries than datagram slots"
    );
    for (buf, meta) in self.buf_li.iter_mut().zip(&self.meta_li[..cnt]) {
      // SAFETY: the driver reports a length that fits its slot, and the caller
      // guarantees the bytes below it are initialized.
      unsafe { buf.set_len(meta.len) };
    }
    for buf in &mut self.buf_li[cnt..] {
      // SAFETY: a zero length fits every capacity and needs no initialized byte.
      unsafe { buf.set_len(0) };
    }
    self.recv_cnt = cnt;
  }
}

// SAFETY: `into_raw_mut_batch` decomposes every slot with `IoBufMut::into_raw_mut`
// and keeps the owner tokens and the fixed metadata table in `Raw` through the
// vector decomposition of `hio_trait`, writes exactly
// `min(batch_len, slice_li.len())` entries, and `from_raw_mut_batch` rebuilds
// the slot table from exactly that token table and restores the metadata
// unchanged, so a driver that returns an error without publishing keeps the
// previous result. `set_batch_len` copies one metadata entry per datagram in
// order into the fixed table, sizes each slot to its reported length, zeroes the
// slots past the last datagram, publishes the count and leaves `batch_len`
// unchanged. A panic inside the decomposition restores every token it already
// produced, so no slot block leaks on an unwind.
unsafe impl<B: IoBufMut> UdpBatchMut for UdpRecvBatch<B> {
  type Raw = (SlotRaw<B>, Vec<UdpPktMeta>, usize, bool);

  #[inline]
  fn batch_len(&self) -> usize {
    self.buf_li.len()
  }

  #[inline]
  fn batch_cap(&self) -> usize {
    self.buf_li.len()
  }

  fn into_raw_mut_batch(self, slice_li: &mut [IoSliceMutRaw]) -> (Self::Raw, usize) {
    let Self {
      buf_li,
      meta_li,
      recv_cnt,
      slot_init,
    } = self;
    let cnt = buf_li.len().min(slice_li.len());
    let (raw, wrote) = buf_li.into_raw_mut_vec(&mut slice_li[..cnt]);
    ((raw, meta_li, recv_cnt, slot_init), wrote)
  }

  /// # Safety
  /// Inherits the contract of the corresponding trait method.
  unsafe fn from_raw_mut_batch(raw: Self::Raw) -> Self {
    let (raw, meta_li, recv_cnt, slot_init) = raw;
    // SAFETY: `raw` is one un-restored token table produced by
    // `into_raw_mut_batch` above.
    let buf_li = unsafe { <Vec<B> as IoVecBufMut>::from_raw(raw) };
    Self {
      buf_li,
      meta_li,
      recv_cnt,
      slot_init,
    }
  }

  /// # Safety
  /// Inherits the contract of the corresponding trait method.
  unsafe fn set_batch_len(&mut self, meta_li: &[UdpPktMeta]) {
    debug_assert!(
      meta_li.len() <= self.buf_li.len(),
      "more metadata entries than datagram slots"
    );
    self.meta_li[..meta_li.len()].copy_from_slice(meta_li);
    // SAFETY: forwarded from this method's contract; the metadata length is a
    // slot index.
    unsafe { self.apply_len(meta_li.len()) };
  }
}
