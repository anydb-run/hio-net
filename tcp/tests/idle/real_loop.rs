#[cfg(target_os = "linux")]
use std::net::Shutdown;
use std::{
  future::Future,
  io::{Read, Write},
  net::{Ipv6Addr, TcpListener as StdListener, TcpStream as StdStream},
  pin::pin,
  task::{Context, Poll, Waker},
  time::Duration,
};

use hio_trait::{AsyncReadRent, ErrorKind, NetStdDriver};

use super::*;

/// Loop steps one real-loop future may spend before the test fails.
const REAL_STEP_MAX: usize = 2_000;

/// Drives one future while a real kernel loop harvests readiness or IOCP events.
fn block_on_real<D: IoDriver, F: Future>(driver: &D, fut: F) -> F::Output {
  let mut fut = pin!(fut);
  let mut cx = Context::from_waker(Waker::noop());
  for _ in 0..REAL_STEP_MAX {
    if let Poll::Ready(out) = fut.as_mut().poll(&mut cx) {
      return out;
    }
    let _ = driver.submit_wait(Some(Duration::from_millis(5)));
  }
  panic!("real-loop idle operation did not finish");
}

/// Opens one connected loopback pair and wraps the server side in `TcpStream`.
fn open_std_pair<D: TcpDriver + NetStdDriver>(core: &NetCore<D>) -> (StdStream, TcpStream<D>) {
  let listener = StdListener::bind("127.0.0.1:0").expect("bind std listener");
  let addr = listener.local_addr().expect("listener address");
  let client = StdStream::connect(addr).expect("connect std client");
  let (server_std, _peer) = listener.accept().expect("accept std server");
  let server = TcpStream::from_std(core.clone(), server_std).expect("adopt server");
  (client, server)
}

/// Exercises park_with, inline try_recv/try_send/rearm, selective wake, unpark, and peer close.
fn verify_driver_idle<D>(driver: &Rc<D>)
where
  D: IoDriver + TcpDriver + NetStdDriver + IdlePollDriver + 'static,
{
  let core = NetCore::new(Rc::clone(driver));
  let (mut client, server) = open_std_pair(&core);
  let mut set: IdleTcpSet<D, u32> = IdleTcpSet::new(core.clone()).expect("idle set");
  assert_eq!(
    block_on_real(driver.as_ref(), set.wait_ready(&mut [])).expect("empty out"),
    0
  );

  client.write_all(b"x").expect("write payload");
  let key = set
    .park_with(server, 90)
    .map_err(|(_, _, err)| err)
    .expect("park server");

  let mut out = [ZERO_EVENT; 4];
  let cnt = block_on_real(driver.as_ref(), set.wait_ready(&mut out)).expect("wait ready");
  assert_eq!(cnt, 1);
  assert_eq!(out[0].key, key);
  assert!(!out[0].hup);
  assert_eq!(set.get(key), Some(&90));

  // Inline fast path: recv -> send -> rearm -> second wait without unparking.
  let mut buf = [0u8; 8];
  let n = set.try_recv(key, &mut buf).expect("inline try_recv");
  assert_eq!(&buf[..n], b"x");
  assert!(matches!(
    set.try_recv(key, &mut buf),
    Err(err) if err.kind() == ErrorKind::WouldBlock
  ));
  assert_eq!(set.try_send(key, b"y").expect("inline try_send"), 1);
  let mut reply = [0u8; 1];
  client
    .read_exact(&mut reply)
    .expect("client read inline echo");
  assert_eq!(&reply, b"y");

  set.rearm(key).expect("inline rearm");
  client.write_all(b"z").expect("write second payload");
  let cnt = block_on_real(driver.as_ref(), set.wait_ready(&mut out)).expect("wait rearmed");
  assert_eq!(cnt, 1);
  assert_eq!(out[0].key, key);
  assert!(!out[0].hup);

  let (mut server, meta) = set.unpark_with(key).expect("unpark server");
  assert_eq!(meta, 90);
  let (res, rbuf) = block_on_real(driver.as_ref(), server.read(vec![0u8; 8]));
  let read = res.expect("read payload");
  assert_eq!(read, 1);
  assert_eq!(&rbuf[..read], b"z");

  let key2 = set
    .park_with(server, 10)
    .map_err(|(_, _, err)| err)
    .expect("park server again");
  drop(client);
  let cnt = block_on_real(driver.as_ref(), set.wait_ready(&mut out)).expect("wait hup");
  assert_eq!(cnt, 1);
  assert_eq!(out[0].key, key2);
  assert!(out[0].hup, "a closed peer must report a hang-up");
  assert_eq!(set.close(key2), Some(10));

  // Multi-connection selective wake: two parked sockets, only the second becomes ready.
  let (client_one, server_one) = open_std_pair(&core);
  let (mut client_two, server_two) = open_std_pair(&core);
  let k_one = set
    .park_with(server_one, 101)
    .map_err(|(_, _, err)| err)
    .expect("park first");
  let k_two = set
    .park_with(server_two, 102)
    .map_err(|(_, _, err)| err)
    .expect("park second");
  client_two.write_all(b"y").expect("write second");
  let cnt = block_on_real(driver.as_ref(), set.wait_ready(&mut out)).expect("wait second");
  assert_eq!(cnt, 1);
  assert_eq!(out[0].key, k_two);
  assert!(!out[0].hup);

  let (mut server_two, _) = set.unpark_with(k_two).expect("unpark second");
  let (res, rbuf) = block_on_real(driver.as_ref(), server_two.read(vec![0u8; 4]));
  assert_eq!(res.expect("read second"), 1);
  assert_eq!(rbuf[0], b'y');

  drop(client_one);
  let cnt = block_on_real(driver.as_ref(), set.wait_ready(&mut out)).expect("wait first hup");
  assert_eq!(cnt, 1);
  assert_eq!(out[0].key, k_one);
  assert!(out[0].hup);
  assert_eq!(set.close(k_one), Some(101));
  // One page is within the smoothed watermark, so a reclaim keeps it instead
  // of mapping it again on the next park.
  assert!(set.reclaim_idle() <= 1);
  assert!(set.page_cnt() <= 1);
}

/// Parks and unparks one IPv6 loopback connection on `driver`.
fn verify_ipv6_round_trip<D>(driver: &Rc<D>)
where
  D: IoDriver + TcpDriver + NetStdDriver + IdlePollDriver + 'static,
{
  let Ok(listener) = StdListener::bind((Ipv6Addr::LOCALHOST, 0)) else {
    return;
  };
  let core = NetCore::new(Rc::clone(driver));
  let addr = listener.local_addr().expect("listener address");
  let mut client = StdStream::connect(addr).expect("connect std client");
  let (server_std, _peer) = listener.accept().expect("accept std server");

  let server = TcpStream::from_std(core.clone(), server_std).expect("adopt server");
  assert!(
    server.local_addr().expect("local address").is_ipv6(),
    "the adopted handle keeps its family"
  );
  let mut set = IdleTcpSet::new(core).expect("idle set");
  client.write_all(b"6").expect("write payload");
  let key = set
    .park(server)
    .map_err(|(_, err)| err)
    .expect("park server");

  let mut out = [ZERO_EVENT; 4];
  let cnt = block_on_real(driver.as_ref(), set.wait_ready(&mut out)).expect("wait ready");
  assert_eq!(cnt, 1);
  assert_eq!(out[0].key, key);

  let mut server = set.unpark(key).expect("unpark server");
  assert!(
    server.local_addr().expect("local address").is_ipv6(),
    "unpark restores the stored family without a syscall"
  );
  let (res, buf) = block_on_real(driver.as_ref(), server.read(vec![0u8; 4]));
  let read = res.expect("read payload");
  assert_eq!(read, 1);
  assert_eq!(&buf[..read], b"6");
}

#[cfg(target_os = "linux")]
mod linux {
  use hio_linux::{LinuxBackend, LinuxDriver};
  use hio_trait::AsyncReadManaged;

  use super::*;

  fn run_backend(backend: LinuxBackend) {
    let Ok((driver, _wake)) = LinuxDriver::with_backend(&DriverCfg::new(), backend) else {
      return;
    };
    verify_driver_idle(&driver);
    verify_ipv6_round_trip(&driver);
  }

  #[test]
  fn io_uring_idle_suite() {
    run_backend(LinuxBackend::IoUring);

    let Ok((driver, _wake)) = LinuxDriver::with_backend(&DriverCfg::new(), LinuxBackend::IoUring)
    else {
      return;
    };
    let core = NetCore::new(Rc::clone(&driver));
    let (mut client, server) = open_std_pair(&core);
    let mut set = IdleTcpSet::new(core).expect("idle set");
    // Poll `readable()` once then drop it while still Pending, leaving an in-flight
    // kernel poll cancel / ref_cnt > 1; `park_settled_with` must settle deterministically.
    {
      let mut fut = pin!(server.readable());
      let mut cx = Context::from_waker(Waker::noop());
      assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Pending));
    }
    let key = block_on_real(driver.as_ref(), set.park_settled_with(server, 77u32))
      .map_err(|(_, _, e)| e)
      .expect("park_settled after dropped readable");
    assert_eq!(set.get(key), Some(&77u32));

    client.write_all(b"z").expect("write");
    let mut out = [ZERO_EVENT; 4];
    let cnt = block_on_real(driver.as_ref(), set.wait_ready(&mut out)).expect("wait");
    assert_eq!(cnt, 1);
    let (mut server, meta) = set.unpark_with(key).expect("unpark");
    assert_eq!(meta, 77);
    let (res, buf) = block_on_real(driver.as_ref(), server.read(vec![0u8; 4]));
    let n = res.expect("read");
    assert_eq!(&buf[..n], b"z");
  }

  /// A quiet stream settles out of an armed managed receive, parks, wakes on
  /// later bytes and returns them intact after unpark.
  ///
  /// The detach cancels the live multishot receive and waits for its
  /// completion before the descriptor leaves the loop, so parking must not
  /// hang and no byte may be consumed by the retired entry.
  #[test]
  fn uring_settled_park_after_an_armed_managed_read() {
    let Ok((driver, _wake)) = LinuxDriver::with_backend(&DriverCfg::new(), LinuxBackend::IoUring)
    else {
      return;
    };
    let core = NetCore::new(Rc::clone(&driver));
    let (mut client, mut server) = open_std_pair(&core);
    let mut set = IdleTcpSet::new(core).expect("idle set");
    // One poll opens the multishot receive entry and parks on an empty
    // stream; the caller then leaves it armed.
    {
      let mut fut = pin!(server.fill_buf());
      let mut cx = Context::from_waker(Waker::noop());
      assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Pending));
    }
    for _ in 0..8 {
      let _ = driver.submit_wait(Some(Duration::from_millis(1)));
    }
    let key = block_on_real(driver.as_ref(), set.park_settled_with(server, 11u32))
      .map_err(|(_, _, e)| e)
      .expect("the quiet stream settles into the idle set");
    client.write_all(b"after").expect("write");
    let mut out = [ZERO_EVENT; 4];
    let cnt = block_on_real(driver.as_ref(), set.wait_ready(&mut out)).expect("wait ready");
    assert_eq!(cnt, 1);
    assert_eq!(out[0].key, key);
    assert!(!out[0].hup);
    let (mut server, meta) = set.unpark_with(key).expect("unpark");
    assert_eq!(meta, 11);
    let (res, buf) = block_on_real(driver.as_ref(), server.read(vec![0u8; 8]));
    let n = res.expect("read");
    assert_eq!(&buf[..n], b"after", "the parked stream kept every byte");
  }

  /// A peer FIN that lands while the receive entry is armed stays an end of
  /// stream after the stream is settled into the idle set and taken back.
  #[test]
  fn uring_settled_park_preserves_end_of_stream() {
    let Ok((driver, _wake)) = LinuxDriver::with_backend(&DriverCfg::new(), LinuxBackend::IoUring)
    else {
      return;
    };
    let core = NetCore::new(Rc::clone(&driver));
    let (client, mut server) = open_std_pair(&core);
    let mut set = IdleTcpSet::new(core).expect("idle set");
    {
      let mut fut = pin!(server.fill_buf());
      let mut cx = Context::from_waker(Waker::noop());
      assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Pending));
    }
    for _ in 0..8 {
      let _ = driver.submit_wait(Some(Duration::from_millis(1)));
    }
    client.shutdown(Shutdown::Write).expect("shutdown client");
    let key = block_on_real(driver.as_ref(), set.park_settled_with(server, 13u32))
      .map_err(|(_, _, e)| e)
      .expect("the ended stream settles into the idle set");
    let mut out = [ZERO_EVENT; 4];
    let cnt = block_on_real(driver.as_ref(), set.wait_ready(&mut out)).expect("wait ready");
    assert_eq!(cnt, 1);
    assert_eq!(out[0].key, key);
    let (mut server, meta) = set.unpark_with(key).expect("unpark");
    assert_eq!(meta, 13);
    let (res, _buf) = block_on_real(driver.as_ref(), server.read(vec![0u8; 8]));
    assert_eq!(res.expect("read after end"), 0, "the end of stream is kept");
  }

  #[test]
  fn epoll_idle_suite() {
    run_backend(LinuxBackend::Epoll);
  }
}

#[cfg(target_os = "macos")]
#[test]
fn mac_idle_suite() {
  let (driver, _wake) = hio_mac::MacDriver::new(&DriverCfg::new()).expect("mac driver");
  verify_driver_idle(&driver);
  verify_ipv6_round_trip(&driver);

  // Parking must not leak staged changes or leave knotes on the main kqueue,
  // both before and after `submit_wait` has committed filters to the kernel.
  let core = NetCore::new(Rc::clone(&driver));
  let (_client, server) = open_std_pair(&core);
  let mut set = IdleTcpSet::new(core.clone()).expect("idle set");
  let key = set
    .park(server)
    .map_err(|(_, err)| err)
    .expect("park server");
  let _ = driver.submit_wait(Some(Duration::from_millis(1)));
  assert_eq!(driver.pending_change_cnt(), 0);
  set.close(key);

  let (mut client_committed, server_committed) = open_std_pair(&core);
  let _ = driver.submit_wait(Some(Duration::from_millis(1)));
  assert_eq!(driver.pending_change_cnt(), 0);

  let key_committed = set
    .park(server_committed)
    .map_err(|(_, err)| err)
    .expect("park server after commit");
  client_committed.write_all(b"m").expect("write payload");
  let mut out = [ZERO_EVENT; 4];
  let cnt = block_on_real(driver.as_ref(), set.wait_ready(&mut out)).expect("wait committed");
  assert_eq!(cnt, 1);
  assert_eq!(out[0].key, key_committed);
  assert_eq!(driver.pending_change_cnt(), 0);

  let mut server_committed = set.unpark(key_committed).expect("unpark committed");
  let (res, buf) = block_on_real(driver.as_ref(), server_committed.read(vec![0u8; 4]));
  assert_eq!(res.expect("read committed"), 1);
  assert_eq!(buf[0], b'm');
}

#[cfg(target_os = "windows")]
#[test]
fn win_idle_suite() {
  let leak_cnt_before = hio_win::teardown_leak_cnt();
  {
    let (driver, _wake) = hio_win::WinDriver::new(&DriverCfg::new()).expect("win driver");
    verify_driver_idle(&driver);
    verify_ipv6_round_trip(&driver);

    // Cancel pending zero-byte WSARecv via unpark and via set drop before ready.
    let core = NetCore::new(Rc::clone(&driver));
    let (mut client1, server1) = open_std_pair(&core);
    let (_client2, server2) = open_std_pair(&core);
    let mut set = IdleTcpSet::new(core.clone()).expect("idle set");
    let key1 = set.park(server1).map_err(|(_, err)| err).expect("park one");
    let _key2 = set.park(server2).map_err(|(_, err)| err).expect("park two");

    let mut server1 = set.unpark(key1).expect("unpark before ready");
    client1.write_all(b"k").expect("write after unpark");
    let (res, buf) = block_on_real(driver.as_ref(), server1.read(vec![0u8; 4]));
    assert_eq!(res.expect("read after unpark"), 1);
    assert_eq!(buf[0], b'k');

    drop(set);

    // Dropping external `driver` ref while `set3` owns parked probes keeps IOCP alive
    // until `set3` drops its probes and then drops `core`.
    let (_client3, server3) = open_std_pair(&core);
    let mut set3 = IdleTcpSet::new(core).expect("idle set 3");
    let _key3 = set3
      .park(server3)
      .map_err(|(_, err)| err)
      .expect("park three");
    drop(driver);
    drop(set3);
  }
  assert_eq!(hio_win::teardown_leak_cnt(), leak_cnt_before);
}
