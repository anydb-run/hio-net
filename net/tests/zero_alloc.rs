//! Proves that every `ToSockAddr` implementation and an untouched
//! `NetBufPool` stay off the heap.
//!
//! The target is declared with `harness = false`, so it runs on the main
//! thread only. That lets the allocation counter live in a plain
//! `UnsafeCell` instead of an atomic, which the workspace bans and which would
//! also perturb the measurement.

use core::{cell::UnsafeCell, fmt::Debug, hint::black_box};
use std::{
  alloc::{GlobalAlloc, Layout, System},
  iter::ExactSizeIterator,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6},
};

use hio_mock::MockDriver;
use hio_net::{NetBufPool, NetBufPoolCfg, NetError, ToSockAddr};

const TEXT4: &str = "127.0.0.1:8080";
const TEXT6: &str = "[::1]:8080";
const IP4_TXT: &str = "127.0.0.1";
const IP6_TXT: &str = "::1";
const PORT: u16 = 8080;

/// Armed flag and allocation count, mutated only from the main thread.
struct AllocStat(UnsafeCell<(bool, usize)>);

// SAFETY: `harness = false` keeps this binary single-threaded, so `main` is the
// only thread that arms the counter and every observed allocation happens on
// that same thread while it is armed.
unsafe impl Sync for AllocStat {}

static ALLOC_STAT: AllocStat = AllocStat(UnsafeCell::new((false, 0)));

/// Global allocator that counts allocations while a [`Track`] is armed.
struct CountAlloc;

/// Records one allocation when the counter is armed.
#[inline]
fn note_alloc() {
  // SAFETY: only the main thread mutates `ALLOC_STAT`, and the `Sync` comment
  // above establishes that no other thread can observe it concurrently.
  unsafe {
    let stat = &mut *ALLOC_STAT.0.get();
    if stat.0 {
      stat.1 += 1;
    }
  }
}

// SAFETY: every method forwards to `System` with the caller's pointer and
// layout unchanged, so the `GlobalAlloc` contract is preserved.
unsafe impl GlobalAlloc for CountAlloc {
  unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
    // SAFETY: `layout` is forwarded unchanged from the caller.
    let ptr = unsafe { System.alloc(layout) };
    if !ptr.is_null() {
      note_alloc();
    }
    ptr
  }

  unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
    // SAFETY: `layout` is forwarded unchanged from the caller.
    let ptr = unsafe { System.alloc_zeroed(layout) };
    if !ptr.is_null() {
      note_alloc();
    }
    ptr
  }

  unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
    // SAFETY: the caller upholds the `GlobalAlloc::realloc` contract and all
    // arguments are forwarded unchanged.
    let out = unsafe { System.realloc(ptr, layout, new_size) };
    if !out.is_null() {
      note_alloc();
    }
    out
  }

  unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
    // SAFETY: the caller upholds the `GlobalAlloc::dealloc` contract and all
    // arguments are forwarded unchanged.
    unsafe { System.dealloc(ptr, layout) }
  }
}

#[global_allocator]
static GLOBAL_ALLOC: CountAlloc = CountAlloc;

/// RAII scope that arms [`ALLOC_STAT`] until dropped.
struct Track;

impl Track {
  /// Arm the counter and reset it to zero.
  fn arm() -> Self {
    // SAFETY: only the main thread mutates `ALLOC_STAT`; two overlapping
    // measurements would corrupt each other, which the assertion rules out.
    unsafe {
      let stat = &mut *ALLOC_STAT.0.get();
      assert!(!stat.0, "allocation tracking is already armed");
      stat.0 = true;
      stat.1 = 0;
    }
    Self
  }

  /// Allocations observed since [`Track::arm`].
  fn alloc_cnt(&self) -> usize {
    // SAFETY: the guard is still alive, so this runs on the arming thread.
    unsafe { (*ALLOC_STAT.0.get()).1 }
  }
}

impl Drop for Track {
  fn drop(&mut self) {
    // SAFETY: the guard was armed on this thread and is dropped on it too.
    unsafe {
      (*ALLOC_STAT.0.get()).0 = false;
    }
  }
}

/// Run `body` with the counter armed and return the observed allocation count.
fn alloc_in(body: impl FnOnce()) -> usize {
  let track = Track::arm();
  body();
  track.alloc_cnt()
}

/// Assert that a source yields exactly `want` without allocating.
fn expect_one<A: ToSockAddr>(source: A, want: SocketAddr) {
  let cnt = alloc_in(|| {
    assert_eq!(source.first_sock_addr().unwrap(), want);
  });
  assert_eq!(cnt, 0, "first_sock_addr allocated");

  let cnt = alloc_in(|| {
    let mut iter = source.to_sock_addr().unwrap();
    assert_eq!(iter.next(), Some(want));
    assert!(iter.next().is_none());
    assert!(iter.next().is_none());
  });
  assert_eq!(cnt, 0, "to_sock_addr allocated");
}

/// Assert that a source yields exactly the addresses in `want_li` without
/// allocating.
fn expect_seq<A: ToSockAddr>(source: A, want_li: &[SocketAddr]) {
  let cnt = alloc_in(|| {
    let mut iter = source.to_sock_addr().unwrap();
    for expected in want_li {
      assert_eq!(iter.next().as_ref(), Some(expected));
    }
    assert!(iter.next().is_none());
    assert!(iter.next().is_none());
  });
  assert_eq!(cnt, 0, "address sequence allocated");
}

/// Exercise the blanket `&T` implementation of a single-address source.
fn expect_one_ref<A>(source: &A, want: SocketAddr)
where
  A: ToSockAddr + ?Sized,
{
  expect_one(source, want);
}

/// Exercise the blanket `&T` implementation of a multi-address source.
fn expect_seq_ref<A>(source: &A, want_li: &[SocketAddr])
where
  A: ToSockAddr + ?Sized,
{
  expect_seq(source, want_li);
}

/// Assert that an empty source fails with [`NetError::EmptyAddr`] without
/// allocating.
fn expect_empty<A: ToSockAddr>(source: A)
where
  A::Iter: Debug,
{
  let cnt = alloc_in(|| {
    let err = source.first_sock_addr().unwrap_err();
    assert!(matches!(err, NetError::EmptyAddr));
  });
  assert_eq!(cnt, 0, "empty address source allocated");
}

/// Assert that unparsable text fails with [`NetError::InvalidAddr`] without
/// allocating.
fn expect_invalid<A: ToSockAddr>(source: A)
where
  A::Iter: Debug,
{
  let cnt = alloc_in(|| {
    let err = source.to_sock_addr().unwrap_err();
    assert!(matches!(err, NetError::InvalidAddr(_)));
  });
  assert_eq!(cnt, 0, "invalid address source allocated");
}

fn main() {
  // Sanity check: an obvious heap allocation must be observed, otherwise the
  // zero-allocation assertions below would be vacuous.
  let cnt = alloc_in(|| {
    let text = black_box(String::with_capacity(8));
    assert!(black_box(text).capacity() >= 8);
  });
  assert!(cnt > 0, "allocation counter did not observe an allocation");

  let ip4 = Ipv4Addr::new(127, 0, 0, 1);
  let ip6 = Ipv6Addr::LOCALHOST;
  let addr4 = SocketAddr::new(IpAddr::V4(ip4), PORT);
  let addr6 = SocketAddr::new(IpAddr::V6(ip6), PORT);
  let sock4 = SocketAddrV4::new(ip4, PORT);
  let sock6 = SocketAddrV6::new(ip6, PORT, 0, 0);

  // Already-built addresses and tuples of its parts.
  expect_one(addr4, addr4);
  expect_one(addr6, addr6);
  expect_one(sock4, addr4);
  expect_one(sock6, addr6);
  expect_one((IpAddr::V4(ip4), PORT), addr4);
  expect_one((IpAddr::V6(ip6), PORT), addr6);
  expect_one((ip4, PORT), addr4);
  expect_one((ip6, PORT), addr6);
  expect_one((ip4.octets(), PORT), addr4);
  expect_one((ip6.octets(), PORT), addr6);
  expect_one_ref(&addr4, addr4);
  expect_one_ref(&sock4, addr4);
  expect_one_ref(&sock6, addr6);

  // Numeric text is parsed in place.
  expect_one(TEXT4, addr4);
  expect_one(TEXT6, addr6);
  expect_one((IP4_TXT, PORT), addr4);
  expect_one((IP6_TXT, PORT), addr6);

  // Owned text, built before the measurement so only conversion is counted.
  let text4 = String::from(TEXT4);
  expect_one_ref(&text4, addr4);
  let ip_text4 = String::from(IP4_TXT);
  expect_one((ip_text4, PORT), addr4);
  expect_one(text4, addr4);

  // Arrays feed the stack iterator in order.
  let pair = [addr4, addr6];
  expect_seq(pair, &pair);
  expect_seq_ref(&pair, &pair);

  // `SingleAddrIter` reports its remaining length and stays fused.
  let cnt = alloc_in(|| {
    let mut iter = addr4.to_sock_addr().unwrap();
    assert_eq!(iter.len(), 1);
    assert_eq!(iter.next(), Some(addr4));
    assert_eq!(iter.len(), 0);
    assert!(iter.next().is_none());
  });
  assert_eq!(cnt, 0, "SingleAddrIter allocated");

  // The array iterator reports its remaining length too.
  let cnt = alloc_in(|| {
    let mut iter = [addr4, addr6].to_sock_addr().unwrap();
    assert_eq!(iter.len(), 2);
    assert_eq!(iter.next(), Some(addr4));
    assert_eq!(iter.len(), 1);
    assert_eq!(iter.next(), Some(addr6));
    assert_eq!(iter.len(), 0);
    assert!(iter.next().is_none());
  });
  assert_eq!(cnt, 0, "array address iterator allocated");

  // Failure paths also stay off the heap.
  expect_invalid("localhost:80");
  expect_invalid(("localhost", PORT));
  expect_invalid("bad");
  expect_invalid("");
  let none: [SocketAddr; 0] = [];
  expect_empty(none);
  expect_seq(none, &[]);

  // A pool that is only created and queried must not touch the heap.
  let cnt = alloc_in(|| {
    let pool = NetBufPool::<MockDriver>::new();
    assert!(!pool.is_driver_init());
    assert!(!pool.is_local_init());
    assert!(!pool.is_reclaim_registered());
    pool.trim_idle_rss(100);
  });
  assert_eq!(cnt, 0, "untouched NetBufPool allocated");

  // Configuration validation and construction also stay off the heap. The
  // backing pools are created lazily, and their arena mappings come from
  // `mmap`, which the global allocator counter cannot observe.
  let cnt = alloc_in(|| {
    let cfg = NetBufPoolCfg::new();
    let pool = NetBufPool::<MockDriver>::with_cfg(cfg);
    assert!(!pool.is_driver_init());
    assert!(!pool.is_local_init());
  });
  assert_eq!(cnt, 0, "NetBufPool::with_cfg allocated");
}
