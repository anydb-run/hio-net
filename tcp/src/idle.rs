//! Ultra-compact idle TCP connection batch watch.
//!
//! Servers holding tens of thousands of quiet connections move parked streams
//! into [`IdleTcpSet<D, T>`]. Parked descriptors live in a generation-checked,
//! page-reclaimable batch set alongside optional caller metadata `T`, and can
//! handle short non-blocking request/response bursts directly via
//! [`IdleTcpSet::try_recv`], [`IdleTcpSet::try_send`], and [`IdleTcpSet::rearm`]
//! without paying unpark/re-park round trips.

use std::rc::Rc;

use hio_net::NetCore;
use hio_trait::{
  ErrorKind, IdleEvent, IdleKey, IdleParkResult, IdlePollDriver, IoError, IoResult,
  TXT_FOREIGN_HANDLE, foreign_handle,
};

use crate::stream::{RawSockParts, TcpStream};

/// Failure of [`IdleTcpSet::park_with`]: the un-parked stream, caller metadata
/// and the error, so neither the handle nor the state is lost.
type ParkErr<D, T> = (TcpStream<D>, T, IoError);

/// Driver-checked stream parts and caller metadata ready to park.
type SplitResult<D, T> = Result<(RawSockParts<D>, T), ParkErr<D, T>>;

/// Batch watch of idle TCP connections and optional inline caller metadata `T`.
pub struct IdleTcpSet<D: IdlePollDriver, T = ()> {
  /// Backend batch watch state.
  ///
  /// Declared before `core` so parked probes and sockets drop while the
  /// underlying event-loop driver is still alive.
  set: D::IdleSet<T>,
  /// Core that drives unparked connections and keeps the driver alive.
  core: NetCore<D>,
}

impl<D: IdlePollDriver, T> IdleTcpSet<D, T> {
  /// Creates an empty batch watch set on `core`.
  ///
  /// # Errors
  ///
  /// Reports a backend that failed to allocate its watch state.
  pub fn new(core: NetCore<D>) -> IoResult<Self> {
    let set = core.driver().idle_set_new()?;
    Ok(Self { set, core })
  }

  /// Number of live parked connections.
  #[inline]
  pub fn len(&self) -> usize {
    D::idle_len(&self.set)
  }

  /// Whether no connections are currently parked.
  #[inline]
  pub fn is_empty(&self) -> bool {
    self.len() == 0
  }

  /// Backing slab page count currently allocated.
  #[inline]
  pub fn page_cnt(&self) -> usize {
    D::idle_page_cnt(&self.set)
  }

  /// Whether at least one empty slab page exceeds the steady-state headroom budget.
  #[inline]
  pub fn has_reclaimable(&self) -> bool {
    D::idle_has_reclaim(&self.set)
  }

  /// Socket identifiers are local to one driver, even across cores of the same type.
  fn split_stream(&self, stream: TcpStream<D>, meta: T) -> SplitResult<D, T> {
    if !Rc::ptr_eq(self.core.driver_rc(), stream.net_core().driver_rc()) {
      return Err((stream, meta, foreign_handle(TXT_FOREIGN_HANDLE)));
    }
    match stream.into_raw_sock() {
      Ok(parts) => Ok((parts, meta)),
      Err(stream) => Err((stream, meta, IoError::new(ErrorKind::WouldBlock))),
    }
  }

  /// Parks `stream` alongside `meta`, returning stream, metadata and error on failure.
  ///
  /// A stream whose managed receive window holds unconsumed bytes is rejected
  /// with [`ErrorKind::WouldBlock`].
  ///
  /// # Errors
  ///
  /// Returns `(stream, meta, err)` for a different driver instance
  /// ([`ErrorKind::InvalidInput`]), buffered data or backend failures.
  pub fn park_with(&mut self, stream: TcpStream<D>, meta: T) -> Result<IdleKey, ParkErr<D, T>> {
    let ((core, sock), meta) = self.split_stream(stream, meta)?;
    match self.core.driver().idle_park(&mut self.set, sock, meta) {
      Ok(key) => Ok(key),
      Err(((sock, meta), err)) => Err((TcpStream::from_raw_sock(core, sock), meta, err)),
    }
  }

  /// Parks `stream` alongside `meta`, awaiting settled in-flight cancellation on
  /// backends like `io_uring` if immediate detach returns `WouldBlock`.
  ///
  /// # Errors
  ///
  /// Returns the stream and metadata on the same errors as [`Self::park_with`].
  pub async fn park_settled_with(
    &mut self,
    stream: TcpStream<D>,
    meta: T,
  ) -> Result<IdleKey, ParkErr<D, T>> {
    let ((core, sock), meta) = self.split_stream(stream, meta)?;
    match self
      .core
      .driver()
      .idle_park_settled(&mut self.set, sock, meta)
      .await
    {
      Ok(key) => Ok(key),
      Err(((sock, meta), err)) => Err((TcpStream::from_raw_sock(core, sock), meta, err)),
    }
  }

  /// Borrows caller metadata for `key`.
  #[inline]
  pub fn get(&self, key: IdleKey) -> Option<&T> {
    D::idle_get(&self.set, key)
  }

  /// Mutably borrows caller metadata for `key`.
  #[inline]
  pub fn get_mut(&mut self, key: IdleKey) -> Option<&mut T> {
    D::idle_get_mut(&mut self.set, key)
  }

  /// Non-blocking receive directly on a parked connection without unparking.
  ///
  /// # Errors
  ///
  /// Reports [`ErrorKind::WouldBlock`] if no bytes are queued, or a socket error.
  #[inline]
  pub fn try_recv(&mut self, key: IdleKey, buf: &mut [u8]) -> IoResult<usize> {
    self.core.driver().idle_try_recv(&mut self.set, key, buf)
  }

  /// Non-blocking send directly on a parked connection without unparking.
  ///
  /// # Errors
  ///
  /// Reports [`ErrorKind::WouldBlock`] if the send buffer is full, or a socket error.
  #[inline]
  pub fn try_send(&mut self, key: IdleKey, buf: &[u8]) -> IoResult<usize> {
    self.core.driver().idle_try_send(&mut self.set, key, buf)
  }

  /// Re-arms one-shot readiness on `key` after draining inline I/O.
  ///
  /// # Errors
  ///
  /// Reports closed keys or backend registration errors.
  #[inline]
  pub fn rearm(&mut self, key: IdleKey) -> IoResult<()> {
    self.core.driver().idle_rearm(&mut self.set, key)
  }

  /// Re-arms one-shot readiness on all `key_li` entries, continuing across
  /// individual errors and returning the first failure encountered.
  ///
  /// # Errors
  ///
  /// Reports closed keys or backend registration errors.
  #[inline]
  pub fn rearm_batch(&mut self, key_li: &[IdleKey]) -> IoResult<()> {
    self.core.driver().idle_rearm_batch(&mut self.set, key_li)
  }

  /// Removes `key` from the set and returns a full [`TcpStream`] alongside `meta`.
  ///
  /// # Errors
  ///
  /// Reports stale/closed keys or backend re-adoption errors.
  pub fn unpark_with(&mut self, key: IdleKey) -> IoResult<(TcpStream<D>, T)> {
    let (sock, meta) = self.core.driver().idle_unpark(&mut self.set, key)?;
    Ok((TcpStream::from_raw_sock(self.core.clone(), sock), meta))
  }

  /// Closes `key` without re-adopting it into the main loop and returns its metadata.
  #[inline]
  pub fn close(&mut self, key: IdleKey) -> Option<T> {
    self.core.driver().idle_close(&mut self.set, key)
  }

  /// Closes every live connection in `key_li`, invoking `on_meta` for each removed
  /// entry, and returns how many connections were closed.
  #[inline]
  pub fn close_batch_with(&mut self, key_li: &[IdleKey], on_meta: impl FnMut(T)) -> usize {
    self
      .core
      .driver()
      .idle_close_batch(&mut self.set, key_li, on_meta)
  }

  /// Closes every live connection in `key_li`, dropping metadata and returning the count closed.
  #[inline]
  pub fn close_batch(&mut self, key_li: &[IdleKey]) -> usize {
    self.close_batch_with(key_li, drop)
  }

  /// Releases empty slab pages (and platform wake pages) back to the allocator.
  #[inline]
  pub fn reclaim_idle(&mut self) -> usize {
    self.core.driver().idle_reclaim(&mut self.set)
  }

  /// Waits until at least one parked connection is ready, writing up to
  /// `out.len()` events into `out`. Passing an empty slice returns `Ok(0)`.
  ///
  /// # Errors
  ///
  /// Reports a backend wait or drain failure.
  pub async fn wait_ready(&mut self, out: &mut [IdleEvent]) -> IoResult<usize> {
    self.core.driver().idle_wait(&mut self.set, out).await
  }
}

impl<D: IdlePollDriver> IdleTcpSet<D, ()> {
  /// Parks `stream` with unit metadata and returns its [`IdleKey`].
  ///
  /// # Errors
  ///
  /// Returns `(stream, err)` if the stream holds buffered bytes or cannot park.
  #[inline]
  pub fn park(&mut self, stream: TcpStream<D>) -> IdleParkResult<TcpStream<D>> {
    self
      .park_with(stream, ())
      .map_err(|(stream, (), err)| (stream, err))
  }

  /// Parks `stream` with unit metadata, settling any cancelled in-flight operations first.
  ///
  /// # Errors
  ///
  /// Returns `(stream, err)` when buffered data remains or backend parking fails.
  #[inline]
  pub async fn park_settled(&mut self, stream: TcpStream<D>) -> IdleParkResult<TcpStream<D>> {
    self
      .park_settled_with(stream, ())
      .await
      .map_err(|(stream, (), err)| (stream, err))
  }

  /// Removes `key` from the set and returns a live [`TcpStream`].
  ///
  /// # Errors
  ///
  /// Reports stale/closed keys or backend re-adoption errors.
  #[inline]
  pub fn unpark(&mut self, key: IdleKey) -> IoResult<TcpStream<D>> {
    let (stream, ()) = self.unpark_with(key)?;
    Ok(stream)
  }
}
