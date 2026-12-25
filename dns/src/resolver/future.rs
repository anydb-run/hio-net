//! Ready-or-miss future returned by [`super::Resolver::resolve`].

use core::{
  future::Future,
  mem,
  pin::Pin,
  task::{Context, Poll},
};
use std::{net::IpAddr, rc::Rc};

use hio_trait::{ErrorKind, IoError};

use crate::{
  AddrList,
  error::{DnsError, Result},
};

/// One lookup whose answer is either ready inline or still on the wire.
///
/// A host-table or cache hit resolves on the first poll without building the
/// datagram state machine at all: the answer is already held behind an [`Rc`] or,
/// for the common single-address table entry, stored inline as one [`IpAddr`].
/// A hit therefore keeps this future under one cache line, so the caller moves a
/// couple of registers instead of copying a whole [`AddrList`] into its state.
/// A miss carries the coalesced lookup behind one boxed trait object, because a
/// pinned future cannot move back into the enum without structural pinning,
/// which `#![forbid(unsafe_code)]` rules out. Erasing the concrete future type
/// keeps this type free of the state machine's type parameter, so the ready
/// arms compile to a small match that the awaiting caller inlines instead of a
/// call into a monomorphized drop and poll shim for the whole UDP state machine.
///
/// A caller polls it until the first `Poll::Ready`; polling it again yields an
/// invalid-input I/O error instead of repeating the answer or panicking.
pub(crate) struct ResolveFuture<'s> {
  /// Inline answer or outstanding miss, replaced by [`ResolveState::Done`] once
  /// the answer was handed out.
  state: ResolveState<'s>,
}

/// Boxed lookup future a miss carries, erased so the state type stays concrete.
type MissFut<'s> = Pin<Box<dyn Future<Output = Result<AddrList>> + 's>>;

/// Body of one [`ResolveFuture`].
enum ResolveState<'s> {
  /// Single-address fast hit without moving a full `AddrList`.
  ReadyOne(IpAddr),
  /// Multi-address hit whose list is either shared with the cache or solely
  /// owned by this future.
  ReadyRc(Rc<AddrList>),
  /// Error raised before the network was touched.
  ReadyErr(DnsError),
  /// Miss that continues through the datagram transport.
  Miss(MissFut<'s>),
  /// Future already returned `Poll::Ready`.
  Done,
}

impl<'s> ResolveFuture<'s> {
  /// Builds a future that hands out one address without moving an [`AddrList`].
  #[inline]
  pub(crate) fn ready_one(addr: IpAddr) -> Self {
    Self {
      state: ResolveState::ReadyOne(addr),
    }
  }

  /// Builds a future that is already resolved with a shared answer.
  #[inline]
  pub(crate) fn ready_rc(addr_li: Rc<AddrList>) -> Self {
    Self {
      state: ResolveState::ReadyRc(addr_li),
    }
  }

  /// Builds a future that is already resolved with an owned answer.
  ///
  /// A single-address answer stays inline, so a literal or a one-entry host
  /// table costs neither an allocation nor a list move; any longer answer is
  /// shared like a cache hit, and its sole owner hands it out without a copy.
  #[inline]
  pub(crate) fn hit_list(addr_li: AddrList) -> Self {
    match addr_li.as_slice() {
      [addr] => Self::ready_one(*addr),
      _ => Self::ready_rc(Rc::new(addr_li)),
    }
  }

  /// Builds a future that is already resolved with a pre-network error.
  #[inline]
  pub(crate) fn ready_err(err: DnsError) -> Self {
    Self {
      state: ResolveState::ReadyErr(err),
    }
  }

  /// Builds a future that awaits one coalesced network lookup.
  #[inline]
  pub(crate) fn miss(fut: impl Future<Output = Result<AddrList>> + 's) -> Self {
    Self {
      state: ResolveState::Miss(Box::pin(fut)),
    }
  }

  /// Polls the outstanding network miss and parks it again while pending.
  #[cold]
  #[inline(never)]
  fn poll_miss(&mut self, mut fut: MissFut<'s>, cx: &mut Context<'_>) -> Poll<Result<AddrList>> {
    match fut.as_mut().poll(cx) {
      Poll::Ready(out) => Poll::Ready(out),
      Poll::Pending => {
        self.state = ResolveState::Miss(fut);
        Poll::Pending
      }
    }
  }
}

impl Future for ResolveFuture<'_> {
  type Output = Result<AddrList>;

  #[inline]
  fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
    let this = self.get_mut();
    // One dispatch over the owned state: a ready variant hands its answer out
    // and leaves `Done` behind, so no second poll can observe it again.
    match mem::replace(&mut this.state, ResolveState::Done) {
      ResolveState::ReadyOne(addr) => Poll::Ready(Ok(super::one_addr(addr))),
      ResolveState::ReadyRc(addr_li) => Poll::Ready(Ok(unwrap_rc(addr_li))),
      ResolveState::ReadyErr(err) => Poll::Ready(Err(err)),
      ResolveState::Miss(fut) => this.poll_miss(fut, cx),
      ResolveState::Done => Poll::Ready(Err(DnsError::Io(IoError::new(ErrorKind::InvalidInput)))),
    }
  }
}

/// Hands out a multi-address answer without inflating the single-address arm.
///
/// A locally built `Rc` is the sole owner and moves out for free; one shared
/// with the cache is cloned because the cache keeps its copy. Kept out of line
/// because the common single-address hit must stay small enough to inline.
#[inline(never)]
fn unwrap_rc(addr_li: Rc<AddrList>) -> AddrList {
  Rc::try_unwrap(addr_li).unwrap_or_else(|addr_li| addr_li.as_ref().clone())
}
