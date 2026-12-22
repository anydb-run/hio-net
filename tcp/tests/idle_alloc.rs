//! Steady-state allocation gate of the idle park/unpark/reclaim cycle.
//!
//! The counter lives in thread-local cells: the harness runs every integration
//! test on its own thread, and a global atomic would both violate the workspace
//! rule and perturb the measurement.
//!
//! On macOS the parked slot keeps the adopted socket handle, so unparking
//! re-arms the readiness slot instead of rebuilding it. This gate pins that
//! contract: a park/unpark cycle after warmup must not touch the heap.

#![cfg(all(
  feature = "idle",
  not(miri),
  any(target_os = "linux", target_os = "macos")
))]

use std::{
  alloc::{GlobalAlloc, Layout, System},
  cell::Cell,
  future::Future,
  io::Write,
  net::{TcpListener as StdListener, TcpStream as StdStream},
  pin::pin,
  rc::Rc,
  task::{Context, Poll, Waker},
  time::Duration,
};

use hio_net::NetCore;
use hio_tcp::{TcpStream, idle::IdleTcpSet};
use hio_trait::{AsyncReadRent, DriverCfg, IdlePollDriver, IoDriver, NetStdDriver, TcpDriver};

/// Loop steps one real-loop future may spend before the test fails.
const STEP_MAX: usize = 2_000;

thread_local! {
  /// Whether the current thread counts allocations.
  static ARMED: Cell<bool> = const { Cell::new(false) };
  /// Allocations observed on the current thread while armed.
  static ALLOC_CNT: Cell<usize> = const { Cell::new(0) };
}

/// Global allocator that counts allocations made by an armed thread.
struct CountAlloc;

/// Records one allocation when the current thread is armed.
#[inline]
fn note_alloc() {
  ARMED.with(|armed| {
    if armed.get() {
      ALLOC_CNT.with(|cnt| cnt.set(cnt.get() + 1));
    }
  });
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

/// Runs `body` with the counter armed and reports what it allocated.
fn alloc_in<T>(body: impl FnOnce() -> T) -> (T, usize) {
  ALLOC_CNT.with(|cnt| cnt.set(0));
  ARMED.with(|armed| armed.set(true));
  let out = body();
  ARMED.with(|armed| armed.set(false));
  (out, ALLOC_CNT.with(Cell::get))
}

/// Drives one future while a real kernel loop harvests readiness events.
fn block_on_real<D: IoDriver, F: Future>(driver: &D, fut: F) -> F::Output {
  let mut fut = pin!(fut);
  let mut cx = Context::from_waker(Waker::noop());
  for _ in 0..STEP_MAX {
    if let Poll::Ready(out) = fut.as_mut().poll(&mut cx) {
      return out;
    }
    let _ = driver.submit_wait(Some(Duration::from_millis(5)));
  }
  panic!("real-loop idle operation did not finish");
}

/// Opens one connected loopback pair and adopts the server side.
fn open_std_pair<D: TcpDriver + NetStdDriver>(core: &NetCore<D>) -> (StdStream, TcpStream<D>) {
  let listener = StdListener::bind("127.0.0.1:0").expect("bind std listener");
  let addr = listener.local_addr().expect("listener address");
  let client = StdStream::connect(addr).expect("connect std client");
  let (server_std, _peer) = listener.accept().expect("accept std server");
  let server = TcpStream::from_std(core.clone(), server_std).expect("adopt server");
  (client, server)
}

/// Warms every lazily grown table, then asserts one full cycle stays off the heap.
fn assert_zero_alloc_cycle<D>(driver: &Rc<D>)
where
  D: IoDriver + TcpDriver + NetStdDriver + IdlePollDriver + 'static,
{
  let core = NetCore::new(Rc::clone(driver));
  let (mut client, server) = open_std_pair(&core);
  let mut set: IdleTcpSet<D, u32> = IdleTcpSet::new(core).expect("idle set");

  client.write_all(b"w").expect("write warm payload");
  let key = set
    .park_with(server, 1)
    .map_err(|(_, _, err)| err)
    .expect("warm park");
  let (mut server, _) = set.unpark_with(key).expect("warm unpark");
  let (res, buf) = block_on_real(driver.as_ref(), server.read(vec![0u8; 1]));
  assert_eq!(res.expect("warm read"), 1);
  assert_eq!(buf[0], b'w');
  assert!(set.is_empty());

  // Sanity: an obvious allocation must be observed, otherwise the gate below
  // would be vacuous.
  let (_, sanity) = alloc_in(|| drop(Vec::<u8>::with_capacity(64)));
  assert!(sanity > 0, "the allocation counter observed nothing");

  let (parked, park_cnt) = alloc_in(|| set.park_with(server, 2));
  let key = match parked {
    Ok(key) => key,
    Err((_, _, err)) => panic!("measured park failed: {err:?}"),
  };
  assert_eq!(park_cnt, 0, "steady-state park must not allocate");

  let (resumed, resume_cnt) = alloc_in(|| set.unpark_with(key));
  let (server, meta) = match resumed {
    Ok(resumed) => resumed,
    Err(err) => panic!("measured unpark failed: {err:?}"),
  };
  assert_eq!(meta, 2);
  assert!(set.is_empty());
  assert_eq!(resume_cnt, 0, "steady-state unpark must not allocate");

  let (_, reclaim_cnt) = alloc_in(|| set.reclaim_idle());
  assert_eq!(reclaim_cnt, 0, "reclaiming an empty set must not allocate");

  drop(server);
  drop(client);
}

#[cfg(target_os = "macos")]
#[test]
fn mac_park_and_resume_stay_off_the_heap() {
  let (driver, _wake) = hio_mac::MacDriver::new(&DriverCfg::new()).expect("mac driver");
  assert_zero_alloc_cycle(&driver);
}

#[cfg(target_os = "linux")]
#[test]
fn io_uring_park_and_resume_stay_off_the_heap() {
  use hio_linux::{LinuxBackend, LinuxDriver};

  let Ok((driver, _wake)) = LinuxDriver::with_backend(&DriverCfg::new(), LinuxBackend::IoUring)
  else {
    return;
  };
  assert_zero_alloc_cycle(&driver);
}

#[cfg(target_os = "linux")]
#[test]
fn epoll_park_and_resume_stay_off_the_heap() {
  use hio_linux::{LinuxBackend, LinuxDriver};

  // The readiness backend keeps the suspended socket handle in the parked slot,
  // so resuming re-arms the same readiness slot instead of allocating a new
  // `Rc<SockReady>`.
  let Ok((driver, _wake)) = LinuxDriver::with_backend(&DriverCfg::new(), LinuxBackend::Epoll)
  else {
    return;
  };
  assert_zero_alloc_cycle(&driver);
}
