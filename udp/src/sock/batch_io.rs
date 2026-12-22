//! Batched, coalesced and non-blocking datagram transfers of [`UdpSock`].
//!
//! One burst of datagrams or one coalesced buffer reaches the driver in a single
//! call, so a reactor pays one wake-up for many packets. Every `try_` entry
//! issues exactly one system call and reports `None` only when the socket could
//! not make progress without waiting.

use core::{mem::MaybeUninit, slice::from_raw_parts};
use std::net::SocketAddr;

use hio_net::ToSockAddr;
use hio_trait::{
  BufResult, IoBuf, IoBufMut, IoResult, UdpBatch, UdpBatchMut, UdpDriver, UdpPktMeta,
  batch_send_cnt,
};

use super::UdpSock;
use crate::{
  batch::{BATCH_CAP, UdpRecvBatch, UdpSendBatch},
  error::{Result, UdpError},
  seg::SegSize,
};

/// Resolves the destination of a coalesced send.
#[inline]
fn gso_addr(addr: impl ToSockAddr) -> Result<SocketAddr> {
  addr.first_sock_addr().map_err(UdpError::from)
}

impl<D: UdpDriver> UdpSock<D> {
  /// Receives a batch of datagrams with one system call.
  ///
  /// On success the count is the number of datagrams, not a byte count, and the
  /// batch publishes one slot and one metadata entry for each of them.
  ///
  /// # Errors
  ///
  /// Returns the transport failure beside the batch, whose slots then still hold
  /// whatever the previous receive left there.
  pub async fn recv_batch<B: UdpBatchMut>(&self, batch: B) -> BufResult<usize, B> {
    self
      .sock
      .core()
      .driver()
      .udp_recv_batch(self.sock.sock(), batch)
      .await
  }

  /// Sends a batch of datagrams with one system call.
  ///
  /// # Errors
  ///
  /// Returns [`UdpError::EmptyBatch`] beside the untouched batch when it queues
  /// no datagram, and the transport failure otherwise.
  pub async fn send_batch<B: UdpBatch>(&self, batch: B) -> (Result<usize>, B) {
    if batch.batch_len() == 0 {
      return (Err(UdpError::EmptyBatch), batch);
    }
    let (res, batch) = self
      .sock
      .core()
      .driver()
      .udp_send_batch(self.sock.sock(), batch)
      .await;
    (res.map_err(UdpError::from), batch)
  }

  /// Sends `buf` as consecutive `seg`-byte segments with one system call.
  ///
  /// Only the last segment may be shorter. A backend without segmentation sends
  /// the whole buffer as one datagram, and the completion then reports the total
  /// payload bytes accepted, not a segment count.
  ///
  /// # Errors
  ///
  /// Returns the address conversion or transport failure beside the untouched
  /// buffer.
  pub async fn send_gso<B: IoBuf>(
    &self,
    buf: B,
    addr: impl ToSockAddr,
    seg: SegSize,
  ) -> (Result<usize>, B) {
    let addr = match gso_addr(addr) {
      Ok(addr) => addr,
      Err(err) => return (Err(err), buf),
    };
    let (res, buf) = self
      .sock
      .core()
      .driver()
      .udp_send_gso(self.sock.sock(), buf, addr, seg.get())
      .await;
    (res.map_err(UdpError::from), buf)
  }

  /// Tries one receive without waiting.
  ///
  /// `None` means the socket held nothing to read; every other outcome, a hard
  /// error included, comes back as `Some`.
  pub fn try_recv_from(&self, buf: &mut [u8]) -> Option<IoResult<(usize, SocketAddr)>> {
    self
      .sock
      .core()
      .driver()
      .try_recv_from(self.sock.sock(), buf)
  }

  /// Tries one send without waiting.
  ///
  /// `None` means the socket could not take the datagram without waiting; every
  /// other outcome, a hard error or an address conversion failure, comes back as
  /// `Some`.
  pub fn try_send_to(&self, buf: &[u8], addr: impl ToSockAddr) -> Option<IoResult<usize>> {
    let addr = match addr.first_sock_addr() {
      Ok(addr) => addr,
      Err(err) => return Some(Err(err.into())),
    };
    self
      .sock
      .core()
      .driver()
      .try_send_to(self.sock.sock(), buf, addr)
  }

  /// Tries one batched receive without waiting and publishes what arrived.
  ///
  /// Capacity initialization is deferred to the first `try_recv_batch` (see
  /// `UdpRecvBatch::slot_init`), so callers must not read slot tails before
  /// that. A used slot with zero capacity is rejected with `InvalidInput` and
  /// consumes no datagram. `None` means the socket held nothing to read. Either
  /// way, a call that publishes no datagram retires the previous burst.
  pub fn try_recv_batch<B: IoBufMut>(
    &self,
    batch: &mut UdpRecvBatch<B>,
  ) -> Option<IoResult<usize>> {
    batch.try_recv_into(self.sock.core().driver(), self.sock.sock())
  }

  /// Tries one batched send without waiting.
  ///
  /// Every queued packet carries its own destination, so the batch sends
  /// `batch.len()` datagrams or reports that the socket could not take them
  /// without waiting. An empty queue is rejected with [`UdpError::EmptyBatch`]
  /// instead of reaching the driver.
  ///
  /// The count is the number of datagrams the kernel accepted, which may be
  /// shorter than the queue; [`UdpSendBatch::drain_front`] drops exactly that
  /// accepted prefix before the next attempt.
  ///
  /// `None` means the socket could not take the batch without waiting.
  pub fn try_send_batch<B: IoBuf>(&self, batch: &UdpSendBatch<B>) -> Option<Result<usize>> {
    if batch.is_empty() {
      return Some(Err(UdpError::EmptyBatch));
    }
    let buf_li = &batch.buf_li[batch.head..];
    let addr_li = &batch.addr_li[batch.head..];
    let cnt = match batch_send_cnt(buf_li.len(), addr_li.len(), BATCH_CAP) {
      Ok(cnt) => cnt,
      Err(err) => return Some(Err(UdpError::from(err))),
    };
    // The payload table lives on the stack, so a burst send never allocates,
    // and only the entries this call exposes are ever written.
    let mut pkt_li = [MaybeUninit::<&[u8]>::uninit(); BATCH_CAP];
    for (slot, buf) in pkt_li.iter_mut().zip(buf_li) {
      slot.write(buf.as_init());
    }
    // SAFETY: the loop above initialized exactly the first `cnt` entries,
    // which never exceed the table length.
    let pkt_li = unsafe { from_raw_parts(pkt_li.as_ptr().cast::<&[u8]>(), cnt) };
    self
      .sock
      .core()
      .driver()
      .try_send_batch(self.sock.sock(), pkt_li, &addr_li[..cnt])
      .map(|res| res.map_err(UdpError::from))
  }

  /// Tries one coalesced send without waiting.
  ///
  /// `buf` is split into consecutive `seg`-byte segments here, because the
  /// non-blocking driver entry point takes the segments rather than the whole
  /// buffer. One call covers at most [`BATCH_CAP`] segments; a buffer that needs
  /// more is transmitted in further calls over the returned byte count.
  ///
  /// `None` means the socket could not take the segments without waiting.
  pub fn try_send_gso(
    &self,
    buf: &[u8],
    addr: impl ToSockAddr,
    seg: SegSize,
  ) -> Option<Result<usize>> {
    let addr = match gso_addr(addr) {
      Ok(addr) => addr,
      Err(err) => return Some(Err(err)),
    };
    // The segment table lives on the stack, so a coalesced send never
    // allocates, and only the entries this call exposes are ever written. A
    // buffer needing more than `BATCH_CAP` segments is sent in further calls
    // over the returned byte count.
    let mut seg_li = [MaybeUninit::<&[u8]>::uninit(); BATCH_CAP];
    let mut cnt = 0;
    for (slot, chunk) in seg_li.iter_mut().zip(buf.chunks(usize::from(seg.get()))) {
      slot.write(chunk);
      cnt += 1;
    }
    // SAFETY: the loop above initialized exactly the first `cnt` entries,
    // which never exceed the table length.
    let seg_li = unsafe { from_raw_parts(seg_li.as_ptr().cast::<&[u8]>(), cnt) };
    self
      .sock
      .core()
      .driver()
      .try_send_gso(self.sock.sock(), seg_li, addr, seg.get())
      .map(|res| res.map_err(UdpError::from))
  }

  /// Tries one coalesced send over caller-chosen segments without waiting.
  ///
  /// Unlike [`UdpSock::try_send_gso`], the segments are supplied directly, so a
  /// caller that already holds the payload as separate slices pays no copy.
  /// Every segment is handed to the driver unchanged: a table wider than
  /// [`BATCH_CAP`] is rejected with `InvalidInput` rather than truncated, so the
  /// caller splits it into further calls itself. `None` means the socket could
  /// not take the segments without waiting.
  ///
  /// # Errors
  ///
  /// Returns the address conversion failure, or `InvalidInput` from the driver
  /// when the table carries more than [`BATCH_CAP`] segments.
  pub fn try_send_gso_vec(
    &self,
    seg_li: &[&[u8]],
    addr: impl ToSockAddr,
    seg: SegSize,
  ) -> Option<Result<usize>> {
    let addr = match gso_addr(addr) {
      Ok(addr) => addr,
      Err(err) => return Some(Err(err)),
    };
    self
      .sock
      .core()
      .driver()
      .try_send_gso(self.sock.sock(), seg_li, addr, seg.get())
      .map(|res| res.map_err(UdpError::from))
  }

  /// Tries one batched send of caller-chosen payload slices without waiting.
  ///
  /// `pkt_li` holds one payload per datagram and `addr_li` pairs with it by
  /// index. A single address broadcasts every packet to it, so a multiplexed
  /// path sends a whole burst to one peer without repeating the address. One
  /// call covers at most [`BATCH_CAP`] packets.
  ///
  /// # Errors
  ///
  /// Returns [`UdpError::EmptyBatch`] when either table is empty, because such a
  /// call queues no datagram.
  pub fn try_send_slice_batch(
    &self,
    pkt_li: &[&[u8]],
    addr_li: &[SocketAddr],
  ) -> Option<Result<usize>> {
    if pkt_li.is_empty() || addr_li.is_empty() {
      return Some(Err(UdpError::EmptyBatch));
    }
    // One destination broadcasts to every packet; otherwise the tables pair by
    // index, and one call never exceeds the system-call batch cap.
    let cnt = match batch_send_cnt(pkt_li.len(), addr_li.len(), BATCH_CAP) {
      Ok(cnt) => cnt,
      Err(err) => return Some(Err(UdpError::from(err))),
    };
    self
      .sock
      .core()
      .driver()
      .try_send_batch(self.sock.sock(), &pkt_li[..cnt], addr_li)
      .map(|res| res.map_err(UdpError::from))
  }

  /// Tries one batched receive into caller-chosen slots without waiting.
  ///
  /// `buf_li` supplies one writable slice per slot and `meta_li` receives one
  /// metadata entry per datagram actually read. One call covers at most
  /// [`BATCH_CAP`] slots, and `meta_li` must expose at least as many entries as
  /// the slots actually offered.
  ///
  /// An empty table has nowhere to publish, so the call reports zero datagrams
  /// with `Some(Ok(0))` instead of issuing a system call that could not store
  /// one; a receiver that treats `Some(Ok(0))` like `None` keeps draining
  /// correctly. An empty slot is rejected with `InvalidInput` before the system
  /// call and consumes no datagram. `None` means the socket held nothing to
  /// read.
  pub fn try_recv_slice_batch(
    &self,
    buf_li: &mut [&mut [u8]],
    meta_li: &mut [UdpPktMeta],
  ) -> Option<IoResult<usize>> {
    let cnt = buf_li.len().min(meta_li.len()).min(BATCH_CAP);
    if cnt == 0 {
      return Some(Ok(0));
    }
    self.sock.core().driver().try_recv_batch(
      self.sock.sock(),
      &mut buf_li[..cnt],
      &mut meta_li[..cnt],
    )
  }
}
