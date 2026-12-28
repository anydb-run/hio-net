use std::{net::SocketAddr, time::Duration};

use hio_exec::{Executor, spawn_local, yield_now};
use hio_mock::MockDriver;
use hio_net::Unbound;
use hio_test_support::{any_addr, block_on_steps};
use hio_trait::{
  AsyncReadManaged, AsyncReadRent, AsyncWriteRent, Domain, ErrorKind, IoError, NetDriver, SockCfg,
  SockType,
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
