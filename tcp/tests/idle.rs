//! Batch idle-connection watch tests across mock, Linux, macOS and Windows.

#![cfg(feature = "idle")]

use std::rc::Rc;

use hio_net::NetCore;
use hio_tcp::{TcpStream, idle::IdleTcpSet};
use hio_trait::{DriverCfg, IdleEvent, IdleKey, TcpDriver};
#[cfg(not(miri))]
use hio_trait::{IdlePollDriver, IoDriver};

/// Sentinel key used to prefill event slices.
const ZERO_EVENT: IdleEvent = IdleEvent {
  key: IdleKey::from_u64(0),
  hup: false,
};

mod mock_suite {
  use std::{net::SocketAddr, time::Duration};

  use hio_exec::{Executor, spawn_local, yield_now};
  use hio_mock::MockDriver;
  use hio_net::Unbound;
  use hio_test_support::{any_addr, block_on_steps};
  use hio_trait::{
    AsyncReadManaged, AsyncReadRent, AsyncWriteRent, Domain, ErrorKind, IoError, NetDriver,
    SockCfg, SockType,
  };

  use super::*;

  /// Listener backlog used by every mock test listener.
  const BACKLOG: i32 = 128;

  /// Connections of the burst test; Miri keeps a shorter count.
  #[cfg(not(miri))]
  const CONN_CNT: usize = 1000;
  #[cfg(miri)]
  const CONN_CNT: usize = 32;

  /// Opens one listener on the mock fabric.
  fn open_listener(driver: &Rc<MockDriver>) -> (hio_mock::MockSock, SocketAddr) {
    let unbound = driver
      .sock_open(Domain::V4, SockType::Stream, &SockCfg::new())
      .expect("open listener handle");
    let listener = driver.sock_adopt(unbound).expect("adopt listener");
    driver
      .tcp_bind(&listener, any_addr())
      .expect("bind listener");
    driver.tcp_listen(&listener, BACKLOG).expect("listen");
    let addr = driver.tcp_local_addr(&listener).expect("listener address");
    (listener, addr)
  }

  /// Creates one connected client/server pair over the mock fabric.
  fn open_pair(driver: &Rc<MockDriver>) -> (TcpStream<MockDriver>, TcpStream<MockDriver>) {
    let (listener, addr) = open_listener(driver);
    let core = NetCore::new(Rc::clone(driver));
    let client = block_on_steps(TcpStream::connect(core.clone(), addr), || {
      let _ = driver.tick();
    })
    .expect("connect client");
    let (raw, _peer) = block_on_steps(driver.tcp_accept_unbound(&listener), || {
      let _ = driver.tick();
    })
    .expect("accept connection");
    let server = TcpStream::from_unbound(core, Unbound::from_raw(raw)).expect("adopt server");
    (client, server)
  }

  #[test]
  fn mock_park_rejects_a_stream_from_another_driver() {
    let (a, _wake_a) = MockDriver::new(&DriverCfg::new()).expect("driver A");
    let (b, _wake_b) = MockDriver::new(&DriverCfg::new()).expect("driver B");
    // Identical allocation order gives both servers the same endpoint number.
    let (client_a, server_a) = open_pair(&a);
    let (client_b, server_b) = open_pair(&b);
    let mut set = IdleTcpSet::new(NetCore::new(Rc::clone(&b))).expect("idle set");
    let (server_a, meta, err) = set.park_with(server_a, 7).expect_err("foreign park");
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    assert_eq!(meta, 7);
    assert!(set.is_empty());
    let (server_a, meta, err) = block_on_steps(set.park_settled_with(server_a, meta), || {
      let _ = b.tick();
    })
    .expect_err("foreign settled park");
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    assert_eq!(meta, 7);
    assert!(set.is_empty());

    for (driver, mut client, mut server, msg) in [
      (a, client_a, server_a, b"AA"),
      (b, client_b, server_b, b"BB"),
    ] {
      let (res, _) = block_on_steps(client.write(msg.as_slice()), || {
        let _ = driver.tick();
      });
      assert_eq!(res.expect("client write"), msg.len());
      let (res, buf) = block_on_steps(server.read(vec![0; msg.len()]), || {
        let _ = driver.tick();
      });
      assert_eq!(res.expect("server read"), msg.len());
      assert_eq!(buf, msg);
    }
  }

  #[test]
  fn mock_idle_wait_wakes_under_the_executor() {
    let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
    let (mut client, server) = open_pair(&driver);
    let core = NetCore::new(Rc::clone(&driver));
    let mut set = IdleTcpSet::<MockDriver, u64>::new(core).expect("idle set");
    let key = set
      .park_with(server, 31)
      .map_err(|(_, _, err)| err)
      .expect("park server");

    let exec = Executor::with_driver_clock(Rc::clone(&driver));
    let (cnt, ev_key, meta, hup) = exec.block_on(async move {
      let waiter = spawn_local(async move {
        let mut out = [ZERO_EVENT; 4];
        let cnt = set.wait_ready(&mut out).await.expect("wait ready");
        let ev = out[0];
        let meta = *set.get(ev.key).expect("metadata");
        (cnt, ev.key, meta, ev.hup)
      });
      yield_now().await;
      let (res, _back) = client.write(b"x".to_vec()).await;
      res.expect("client write");
      waiter.await.expect("waiter joins")
    });
    assert_eq!(cnt, 1);
    assert_eq!(ev_key, key);
    assert_eq!(meta, 31);
    assert!(!hup);
  }

  #[test]
  fn mock_park_wait_unpark_and_rearm_echoes_payload() {
    let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
    let (mut client, server) = open_pair(&driver);
    let core = NetCore::new(Rc::clone(&driver));
    let mut set = IdleTcpSet::<MockDriver, u32>::new(core).expect("idle set");

    let key = set
      .park_with(server, 7)
      .map_err(|(_, _, err)| err)
      .expect("park server");
    assert_eq!(set.len(), 1);
    *set.get_mut(key).expect("meta mut") = 17;

    let (res, back) = block_on_steps(client.write(b"ping".to_vec()), || {
      let _ = driver.tick();
    });
    assert_eq!(res.expect("client write"), 4);
    assert_eq!(back, b"ping");

    let mut out = [ZERO_EVENT; 4];
    let cnt = block_on_steps(set.wait_ready(&mut out), || {
      let _ = driver.tick();
    })
    .expect("wait ready");
    assert_eq!(cnt, 1);
    assert_eq!(out[0].key, key);
    assert!(!out[0].hup);

    let (mut server, meta) = set.unpark_with(key).expect("unpark server");
    assert_eq!(meta, 17);
    assert!(set.is_empty());

    let (res, buf) = block_on_steps(server.read(vec![0u8; 8]), || {
      let _ = driver.tick();
    });
    let read = res.expect("read");
    assert_eq!(read, 4);
    assert_eq!(&buf[..read], b"ping");
  }

  #[test]
  fn mock_rearm_rewatches_after_a_fire() {
    let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
    let (mut client, server) = open_pair(&driver);
    let core = NetCore::new(Rc::clone(&driver));
    let mut set = IdleTcpSet::<MockDriver, u32>::new(core).expect("idle set");

    let key = set
      .park_with(server, 5)
      .map_err(|(_, _, err)| err)
      .expect("park server");
    let (res, back) = block_on_steps(client.write(b"a".to_vec()), || {
      let _ = driver.tick();
    });
    assert_eq!(res.expect("client write"), 1);
    assert_eq!(back, b"a");

    let mut out = [ZERO_EVENT; 4];
    let cnt = block_on_steps(set.wait_ready(&mut out), || {
      let _ = driver.tick();
    })
    .expect("first wait");
    assert_eq!(cnt, 1);
    assert_eq!(out[0].key, key);
    assert!(!out[0].hup);

    // Re-arm after the fire; the endpoint must stay registered with the mock
    // poller so readiness is reported again.
    set.rearm(key).expect("rearm");
    let (res, _) = block_on_steps(client.write(b"b".to_vec()), || {
      let _ = driver.tick();
    });
    res.expect("second client write");

    let cnt = block_on_steps(set.wait_ready(&mut out), || {
      let _ = driver.tick();
    })
    .expect("second wait");
    assert_eq!(cnt, 1);
    assert_eq!(out[0].key, key);
    assert!(!out[0].hup);

    set.rearm(key).expect("rearm before hang-up");
    drop(client);
    let cnt = block_on_steps(set.wait_ready(&mut out), || {
      let _ = driver.tick();
    })
    .expect("hang-up wait");
    assert_eq!(cnt, 1);
    assert_eq!(out[0].key, key);
    assert!(out[0].hup);
  }

  #[test]
  fn mock_peer_close_reports_a_hang_up() {
    let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
    let (client, server) = open_pair(&driver);
    let core = NetCore::new(Rc::clone(&driver));
    let mut set = IdleTcpSet::<MockDriver, u64>::new(core).expect("idle set");

    let key = set
      .park_with(server, 3)
      .map_err(|(_, _, err)| err)
      .expect("park server");
    drop(client);

    let mut out = [ZERO_EVENT; 4];
    let cnt = block_on_steps(set.wait_ready(&mut out), || {
      let _ = driver.tick();
    })
    .expect("wait ready");
    assert_eq!(cnt, 1);
    assert_eq!(out[0].key, key);
    assert!(out[0].hup, "a closed peer must report a hang-up");
    assert_eq!(set.close(key), Some(3));
    assert_eq!(set.close(key), None, "stale key returns None");
  }

  #[test]
  fn mock_park_refuses_a_pending_managed_window() {
    let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
    let (mut client, mut server) = open_pair(&driver);
    let (res, _back) = block_on_steps(client.write(b"abc".to_vec()), || {
      let _ = driver.tick();
    });
    res.expect("client write");

    {
      let pending = block_on_steps(server.fill_buf(), || {
        let _ = driver.tick();
      })
      .expect("fill window");
      assert!(!pending.is_empty(), "the window holds the queued bytes");
    }

    let core = NetCore::new(Rc::clone(&driver));
    let mut set = IdleTcpSet::new(core).expect("idle set");
    match set.park(server) {
      Ok(_) => panic!("a buffered window must not be parked"),
      Err((stream, err)) => {
        assert_eq!(err.kind(), ErrorKind::WouldBlock);
        assert!(stream.has_buffered_read());
      }
    }
  }

  #[test]
  fn mock_close_and_reclaim_release_endpoints_and_pages() {
    let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
    let core = NetCore::new(Rc::clone(&driver));
    let mut set = IdleTcpSet::new(core).expect("idle set");
    let mut client_li = Vec::with_capacity(CONN_CNT);
    let mut key_li = Vec::with_capacity(CONN_CNT);

    for idx in 0..CONN_CNT {
      let (mut client, server) = open_pair(&driver);
      let (res, _back) = block_on_steps(client.write(vec![1u8]), || {
        let _ = driver.tick();
      });
      res.expect("client write");
      let key = set
        .park(server)
        .map_err(|(_, err)| err)
        .expect("park server");
      client_li.push(client);
      key_li.push((key, idx));
    }
    assert!(set.page_cnt() >= 1);

    let mut out = vec![ZERO_EVENT; CONN_CNT];
    let cnt = block_on_steps(set.wait_ready(&mut out), || {
      let _ = driver.tick();
    })
    .expect("wait ready");
    assert_eq!(cnt, CONN_CNT);

    for (key, _) in key_li {
      set.close(key);
    }
    assert!(set.is_empty());
    // The first pass retains pages up to the smoothed watermark so a burst does
    // not thrash the allocator; each later second halves the estimate until the
    // remaining pages return.
    let mut freed = set.reclaim_idle();
    for _ in 0..16 {
      if set.page_cnt() == 0 {
        break;
      }
      driver.advance_clock(Duration::from_secs(1));
      freed += set.reclaim_idle();
    }
    assert!(freed >= 1);
    assert_eq!(set.page_cnt(), 0);

    drop(set);
    drop(client_li);
    assert_eq!(driver.live_ep_cnt(), 0, "every endpoint was released");
  }

  #[test]
  fn mock_empty_output_slice_yields_zero_and_rejects_unconnected() {
    let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
    let core = NetCore::new(Rc::clone(&driver));
    let mut set = IdleTcpSet::new(core.clone()).expect("idle set");

    let unbound = driver
      .sock_open(Domain::V4, SockType::Stream, &SockCfg::new())
      .expect("open unconnected");
    let stray = TcpStream::from_unbound(core, Unbound::from_raw(unbound)).expect("adopt");
    let err = set
      .park(stray)
      .expect_err("unconnected stream cannot park")
      .1;
    assert_eq!(err.kind(), IoError::closed().kind());

    let (mut c1, s1) = open_pair(&driver);
    let (mut c2, s2) = open_pair(&driver);
    let k1 = set.park(s1).map_err(|(_, err)| err).expect("park one");
    let k2 = set.park(s2).map_err(|(_, err)| err).expect("park two");

    assert_eq!(
      block_on_steps(set.wait_ready(&mut []), || {
        let _ = driver.tick();
      })
      .expect("empty out yields zero"),
      0
    );

    let (r1, _) = block_on_steps(c1.write(b"1".to_vec()), || {
      let _ = driver.tick();
    });
    r1.expect("write one");
    let (r2, _) = block_on_steps(c2.write(b"2".to_vec()), || {
      let _ = driver.tick();
    });
    r2.expect("write two");

    let mut one = [ZERO_EVENT; 1];
    assert_eq!(
      block_on_steps(set.wait_ready(&mut one), || {
        let _ = driver.tick();
      })
      .expect("first single wait"),
      1
    );
    let first = one[0].key;
    assert_eq!(
      block_on_steps(set.wait_ready(&mut one), || {
        let _ = driver.tick();
      })
      .expect("second single wait"),
      1
    );
    let second = one[0].key;
    assert_ne!(first, second);
    assert!([first, second].contains(&k1) && [first, second].contains(&k2));
  }

  #[test]
  fn mock_batch_rearm_and_close_process_full_slice_with_errors() {
    let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
    let core = NetCore::new(Rc::clone(&driver));
    let mut set = IdleTcpSet::new(core).expect("idle set");
    assert!(!set.has_reclaimable());

    let (mut c1, s1) = open_pair(&driver);
    let (mut c2, s2) = open_pair(&driver);
    let k1 = set
      .park_with(s1, 101u32)
      .map_err(|(_, _, e)| e)
      .expect("p1");
    let k2 = set
      .park_with(s2, 202u32)
      .map_err(|(_, _, e)| e)
      .expect("p2");

    // Stale key mixed with valid keys: rearm_batch returns Err(Closed) AFTER still re-arming k1 and k2.
    let stale = IdleKey::from_u64(u64::MAX);
    let err = set
      .rearm_batch(&[stale, k1, k2])
      .expect_err("stale key reports error");
    assert_eq!(err.kind(), IoError::closed().kind());

    for (c, msg) in [(&mut c1, b"a".to_vec()), (&mut c2, b"b".to_vec())] {
      let (res, _) = block_on_steps(c.write(msg), || {
        let _ = driver.tick();
      });
      res.expect("write");
    }
    let mut out = [ZERO_EVENT; 4];
    let cnt = block_on_steps(set.wait_ready(&mut out), || {
      let _ = driver.tick();
    })
    .expect("wait");
    assert_eq!(cnt, 2);

    // Valid batch rearm succeeds.
    set.rearm_batch(&[k1, k2]).expect("batch rearm valid");

    let mut metas = Vec::new();
    let closed = set.close_batch_with(&[stale, k1, k2], |m| metas.push(m));
    assert_eq!(closed, 2);
    assert_eq!(metas, [101, 202]);
    assert!(set.is_empty());
  }
}

#[cfg(all(
  not(miri),
  any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
mod real_loop {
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
}
