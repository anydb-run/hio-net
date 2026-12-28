//! Behaviour of the TCP stream on the deterministic mock backend, plus one
//! loopback run on the real platform driver.
//!
//! Every future is driven by the tiny single-thread loop below, which alternates
//! one poll with one `tick` until the operation completes. No executor crate and
//! no atomic or shared map is needed, so the whole suite also runs unchanged
//! under Miri.

pub(crate) use std::{io::ErrorKind, mem::size_of, net::SocketAddr, ptr, rc::Rc, time::Duration};

pub(crate) use hio_buf::{ReadRentExt, WriteRentExt};
pub(crate) use hio_mock::{MockDriver, MockSock};
pub(crate) use hio_net::{NetCore, ReuniteError, Unbound};
pub(crate) use hio_tcp::TcpStream;
pub(crate) use hio_test_support::{any_addr, block_on_steps, join_steps3};

/// Payload size from which the crate selects the zero-copy send path.
pub(crate) const SEND_ZC_THRESHOLD: usize = 16 * 1024;
pub(crate) use hio_trait::{
  AsDriverSock, AsKtlsFd, AsyncReadManaged, AsyncReadRent, AsyncReadRentVec, AsyncWriteRent,
  AsyncWriteRentVec, BufResult, Domain, DriverCfg, IoBuf, IoBufMut, IoDriver, IoResult, IoVecBuf,
  IoVecBufMut, KtlsKey, NetDriver, RemoteWake, Shutdown, SockCfg, SockKeepAlive, SockType,
  TcpDriver,
};

/// Listener backlog used by every mock listener.
pub(crate) const BACKLOG: i32 = 128;

/// Frames moved by the full-duplex owned split; Miri keeps a short run.
#[cfg(not(miri))]
pub(crate) const FRAME_CNT: usize = 100_000;
#[cfg(miri)]
pub(crate) const FRAME_CNT: usize = 200;

/// Bytes in one frame of the full-duplex owned split.
pub(crate) const FRAME_LEN: usize = 8;

/// Payload of one managed window chunk.
pub(crate) const CHUNK_LEN: usize = 3000;

/// Opens a listening mock socket and returns it with its bound address.
pub(crate) fn open_listener(driver: &Rc<MockDriver>) -> (MockSock, SocketAddr) {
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

/// Accepts one connection on `listener` and adopts it on `core`.
pub(crate) fn accept(
  driver: &MockDriver,
  core: NetCore<MockDriver>,
  listener: &MockSock,
) -> TcpStream<MockDriver> {
  let (raw, _peer) = block_on_steps(driver.tcp_accept_unbound(listener), || {
    let _ = driver.tick();
  })
  .expect("accept connection");
  let unbound = Unbound::from_raw(raw);
  TcpStream::from_unbound(core, unbound).expect("adopt accepted handle")
}

/// Creates one connected client/server pair over the mock fabric.
pub(crate) fn open_pair(driver: &Rc<MockDriver>) -> (TcpStream<MockDriver>, TcpStream<MockDriver>) {
  let (listener, addr) = open_listener(driver);
  let core = NetCore::new(Rc::clone(driver));
  let client = block_on_steps(TcpStream::connect(core.clone(), addr), || {
    let _ = driver.tick();
  })
  .expect("connect client");
  let server = accept(driver, core, &listener);
  (client, server)
}

/// Frame payload carrying its own index.
pub(crate) fn frame(idx: usize) -> Vec<u8> {
  (idx as u64).to_le_bytes().to_vec()
}

#[test]
fn tcp_stream_stays_under_128_byte() {
  // One shared core pointer, the 16-byte mock handle and one empty window slot.
  const {
    assert!(
      size_of::<TcpStream<MockDriver>>() <= 40,
      "idle stream must stay far under 128 bytes"
    );
  }
}

#[test]
fn connect_exposes_addr_and_opt() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (client, server) = open_pair(&driver);

  let local = client.local_addr().expect("client local address");
  let peer = client.peer_addr().expect("client peer address");
  assert_eq!(peer, server.local_addr().expect("server local address"));
  assert_eq!(local, server.peer_addr().expect("server peer address"));
  assert_ne!(local.port(), 0);
  assert!(Rc::ptr_eq(client.net_core().driver_rc(), &driver));

  client.set_nodelay(true).expect("disable Nagle");
  client.set_nodelay(false).expect("restore Nagle");

  let _sock: &MockSock = AsDriverSock::driver_sock(&client);
  assert!(Rc::ptr_eq(
    AsDriverSock::<MockDriver>::driver(&client),
    &driver
  ));
  assert!(!ptr::eq(
    AsDriverSock::<MockDriver>::driver_sock(&client),
    AsDriverSock::<MockDriver>::driver_sock(&server)
  ));
}

#[test]
fn connect_falls_back_to_the_next_address() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (listener, addr) = open_listener(&driver);
  let core = NetCore::new(Rc::clone(&driver));
  let unreachable = "127.0.0.1:1".parse().expect("address literal");

  let client = block_on_steps(
    TcpStream::connect(core.clone(), [unreachable, addr]),
    || {
      let _ = driver.tick();
    },
  )
  .expect("second address is reachable");
  assert_eq!(client.peer_addr().expect("peer address"), addr);
  let _server = accept(&driver, core.clone(), &listener);

  let empty: [SocketAddr; 0] = [];
  let err = block_on_steps(TcpStream::connect(core.clone(), empty), || {
    let _ = driver.tick();
  })
  .err()
  .expect("empty source");
  assert_eq!(err.kind(), ErrorKind::InvalidInput);

  let err = block_on_steps(TcpStream::connect(core, "not an address"), || {
    let _ = driver.tick();
  })
  .err()
  .expect("text is not an address");
  assert_eq!(err.kind(), ErrorKind::InvalidInput);
}

#[test]
fn connect_with_carries_the_first_payload() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (listener, addr) = open_listener(&driver);
  let core = NetCore::new(Rc::clone(&driver));
  let payload = b"first payload".to_vec();

  let (res, back) = block_on_steps(
    TcpStream::connect_with(core.clone(), addr, payload.clone()),
    || {
      let _ = driver.tick();
    },
  );
  let (client, cnt) = res.expect("connect with payload");
  assert_eq!(cnt, payload.len());
  assert_eq!(back, payload);

  let mut server = accept(&driver, core, &listener);
  let (res, got) = block_on_steps(server.read_exact(vec![0u8; payload.len()]), || {
    let _ = driver.tick();
  });
  res.expect("server read");
  assert_eq!(got, payload);
  assert_eq!(client.peer_addr().expect("peer address"), addr);
}

#[test]
fn connect_with_falls_back_and_returns_the_buffer() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (listener, addr) = open_listener(&driver);
  let core = NetCore::new(Rc::clone(&driver));
  let unreachable = "127.0.0.1:1".parse().expect("address literal");
  let payload = b"first payload".to_vec();

  let (res, back) = block_on_steps(
    TcpStream::connect_with(core.clone(), [unreachable, addr], payload.clone()),
    || {
      let _ = driver.tick();
    },
  );
  let (client, cnt) = res.expect("second address is reachable");
  assert_eq!(cnt, payload.len());
  assert_eq!(back, payload);
  assert_eq!(client.peer_addr().expect("peer address"), addr);

  let mut server = accept(&driver, core, &listener);
  let (res, got) = block_on_steps(server.read_exact(vec![0u8; payload.len()]), || {
    let _ = driver.tick();
  });
  res.expect("server read");
  assert_eq!(got, payload);
}

#[test]
fn shutdown_and_close_release_the_connection() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);

  block_on_steps(server.shutdown(Shutdown::Read), || {
    let _ = driver.tick();
  })
  .expect("half close");
  let (res, _buf) = block_on_steps(server.read(vec![0u8; 4]), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("read after half close"), 0);

  let (res, _buf) = block_on_steps(client.write(b"x".to_vec()), || {
    let _ = driver.tick();
  });
  assert_eq!(
    res.expect_err("peer read side is closed").kind(),
    ErrorKind::BrokenPipe
  );

  let (client, mut server) = open_pair(&driver);
  block_on_steps(client.close(), || {
    let _ = driver.tick();
  })
  .expect("close client");
  let (res, _buf) = block_on_steps(server.read(vec![0u8; 4]), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("peer sees end of input"), 0);
}

#[test]
fn borrowed_split_is_full_duplex() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);
  let (mut rd, mut wr) = client.split();

  assert!(Rc::ptr_eq(
    AsDriverSock::<MockDriver>::driver(&rd),
    AsDriverSock::<MockDriver>::driver(&wr)
  ));
  assert_eq!(
    rd.peer_addr().expect("read half peer"),
    server.local_addr().expect("server local address")
  );
  assert_eq!(
    wr.local_addr().expect("write half local"),
    server.peer_addr().expect("server peer address")
  );

  let out = b"borrowed split".to_vec();
  let (res, sent) = block_on_steps(wr.write_all(out.clone()), || {
    let _ = driver.tick();
  });
  res.expect("write through the write half");
  assert_eq!(sent, out);

  let (res, got) = block_on_steps(server.read_exact(vec![0u8; out.len()]), || {
    let _ = driver.tick();
  });
  res.expect("server read");
  assert_eq!(got, out);

  let (res, echoed) = block_on_steps(server.write_all(got.clone()), || {
    let _ = driver.tick();
  });
  res.expect("server echo");

  let (res, back) = block_on_steps(rd.read_exact(vec![0u8; out.len()]), || {
    let _ = driver.tick();
  });
  res.expect("read through the read half");
  assert_eq!(back, out);
  assert_eq!(echoed, out);
}

#[test]
fn into_split_runs_task_pair_without_conflict() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (client, server) = open_pair(&driver);
  let (crd, wr) = client.into_split();
  let (rd, swr) = server.into_split();

  // Task one writes every frame from the client write half.
  let write_task = async {
    let mut wr = &wr;
    for idx in 0..FRAME_CNT {
      let (res, _buf) = wr.write_all(frame(idx)).await;
      res.expect("frame write");
    }
    AsyncWriteRent::shutdown(&mut wr).await.expect("half close");
  };
  // Task two reads each frame on the server read half and echoes it back.
  let echo_task = async {
    let mut rd = &rd;
    let mut wr = &swr;
    for idx in 0..FRAME_CNT {
      let (res, buf) = rd.read_exact(vec![0u8; FRAME_LEN]).await;
      res.expect("server frame read");
      let mut word = [0u8; FRAME_LEN];
      word.copy_from_slice(&buf);
      assert_eq!(u64::from_le_bytes(word), idx as u64);
      let (res, _buf) = wr.write_all(buf).await;
      res.expect("echo write");
    }
    AsyncWriteRent::shutdown(&mut wr).await.expect("echo close");
  };
  // Task three reads the echoes on the client read half.
  let read_task = async {
    let mut rd = &crd;
    for idx in 0..FRAME_CNT {
      let (res, buf) = rd.read_exact(vec![0u8; FRAME_LEN]).await;
      res.expect("client frame read");
      let mut word = [0u8; FRAME_LEN];
      word.copy_from_slice(&buf);
      assert_eq!(u64::from_le_bytes(word), idx as u64);
    }
    let (res, _buf) = rd.read(vec![0u8; FRAME_LEN]).await;
    assert_eq!(res.expect("end of input"), 0);
  };

  join_steps3(write_task, echo_task, read_task, || {
    let _ = driver.tick();
  });

  // Both halves of one stream still report the same local endpoint.
  assert_eq!(
    crd.local_addr().expect("client read half"),
    wr.local_addr().expect("client write half")
  );
  assert_eq!(
    rd.local_addr().expect("server read half"),
    swr.local_addr().expect("server write half")
  );
}

#[test]
fn reunite_rebuilds_the_stream() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (client, mut server) = open_pair(&driver);
  let (rd, wr) = client.into_split();

  let mut stream = rd.reunite(wr).expect("same stream");
  let out = b"reunited".to_vec();
  let (res, _buf) = block_on_steps(stream.write(out.clone()), || {
    let _ = driver.tick();
  });
  res.expect("write after reunite");

  let (res, got) = block_on_steps(server.read_exact(vec![0u8; out.len()]), || {
    let _ = driver.tick();
  });
  res.expect("server read");
  assert_eq!(got, out);
}

#[test]
fn reunite_rejects_mismatched_half_pair() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (first, _first_peer) = open_pair(&driver);
  let (second, _second_peer) = open_pair(&driver);
  let (rd, _wr) = first.into_split();
  let (_other_rd, wr) = second.into_split();

  let err = rd.reunite(wr).err().expect("halves of different streams");
  let ReuniteError { rd, mut wr } = err;
  assert_ne!(
    rd.local_addr().expect("read half local"),
    wr.local_addr().expect("write half local")
  );
  // Both halves stay usable after the mismatch.
  let out = b"still usable".to_vec();
  let (res, _buf) = block_on_steps(wr.write(out.clone()), || {
    let _ = driver.tick();
  });
  res.expect("write half survives");
  drop(rd);
}

#[test]
fn dropping_one_half_keeps_the_other_working() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (client, mut server) = open_pair(&driver);
  let (rd, mut wr) = client.into_split();
  drop(rd);

  let payload = vec![0x9a; 64];
  let (res, _buf) = block_on_steps(wr.write_all(payload.clone()), || {
    let _ = driver.tick();
  });
  res.expect("write half survives the peer drop");

  block_on_steps(wr.shutdown(Shutdown::Write), || {
    let _ = driver.tick();
  })
  .expect("half close");
  drop(wr);

  let (res, got) = block_on_steps(server.read_exact(vec![0u8; payload.len()]), || {
    let _ = driver.tick();
  });
  res.expect("server read");
  assert_eq!(got, payload);
  let (res, _buf) = block_on_steps(server.read(vec![0u8; 4]), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("end of input"), 0);
}

#[test]
fn into_split_and_reunite_keep_pending_window() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);
  let payload = vec![b'r'; 40];
  let (res, _buf) = block_on_steps(client.write_all(payload.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write");

  {
    let win = block_on_steps(server.fill_buf(), || {
      let _ = driver.tick();
    })
    .expect("fill window");
    assert_eq!(win, &payload[..]);
  }
  let (rd, wr) = server.into_split();
  let mut stream = rd.reunite(wr).expect("same stream");
  let (res, got) = block_on_steps(stream.read(vec![0u8; payload.len()]), || {
    let _ = driver.tick();
  });
  let cnt = res.expect("read drained the window");
  assert_eq!(cnt, payload.len());
  assert_eq!(&got[..cnt], &payload[..]);
}

#[test]
fn owned_read_half_drains_pending_window() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);
  let payload = vec![b'o'; 24];
  let (res, _buf) = block_on_steps(client.write_all(payload.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write");

  {
    let win = block_on_steps(server.fill_buf(), || {
      let _ = driver.tick();
    })
    .expect("fill window");
    assert_eq!(win, &payload[..]);
  }
  let (mut rd, _wr) = server.into_split();
  let (res, got) = block_on_steps(rd.read(vec![0u8; payload.len()]), || {
    let _ = driver.tick();
  });
  let cnt = res.expect("read drained the window");
  assert_eq!(cnt, payload.len());
  assert_eq!(&got[..cnt], &payload[..]);
}

#[test]
fn drop_owned_write_half_keeps_read_half_until_eof() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (client, mut server) = open_pair(&driver);
  let (mut rd, wr) = client.into_split();
  drop(wr);

  let payload = vec![b'e'; 32];
  let (res, _buf) = block_on_steps(server.write_all(payload.clone()), || {
    let _ = driver.tick();
  });
  res.expect("server write");
  block_on_steps(server.shutdown(Shutdown::Write), || {
    let _ = driver.tick();
  })
  .expect("server half close");

  let (res, got) = block_on_steps(rd.read_exact(vec![0u8; payload.len()]), || {
    let _ = driver.tick();
  });
  res.expect("read half survives the peer drop");
  assert_eq!(got, payload);

  let (res, _buf) = block_on_steps(rd.read(vec![0u8; 4]), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("end of input"), 0);
}

#[test]
fn shared_owned_read_half_drains_pending_window() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);
  let payload = vec![b's'; 24];
  let (res, _buf) = block_on_steps(client.write_all(payload.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write");

  {
    let win = block_on_steps(server.fill_buf(), || {
      let _ = driver.tick();
    })
    .expect("fill window");
    assert_eq!(win, &payload[..]);
  }
  let (rd, _wr) = server.into_split();
  let mut rf = &rd;
  let (res, got) = block_on_steps(rf.read(vec![0u8; payload.len()]), || {
    let _ = driver.tick();
  });
  let cnt = res.expect("shared read drained the window");
  assert_eq!(cnt, payload.len());
  assert_eq!(&got[..cnt], &payload[..]);
}

#[test]
fn shared_owned_read_half_guards_pending_window_vec() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);
  let head = b"abc".to_vec();
  let (res, _buf) = block_on_steps(client.write_all(head.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write");

  {
    let win = block_on_steps(server.fill_buf(), || {
      let _ = driver.tick();
    })
    .expect("fill window");
    assert_eq!(win, &head[..]);
  }
  let (rd, _wr) = server.into_split();
  let mut rf = &rd;

  let (res, _back) = block_on_steps(rf.read_vec(vec![vec![0u8; 4]; 2]), || {
    let _ = driver.tick();
  });
  assert_eq!(
    res
      .expect_err("shared vector read refuses a pending window")
      .kind(),
    ErrorKind::InvalidInput
  );

  let (res, got) = block_on_steps(rf.read(vec![0u8; head.len()]), || {
    let _ = driver.tick();
  });
  let cnt = res.expect("drain the pending window");
  assert_eq!(&got[..cnt], &head[..]);

  let tail = b"def".to_vec();
  let (res, _buf) = block_on_steps(client.write_all(tail.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write tail");

  let (res, back) = block_on_steps(rf.read_vec(vec![vec![0u8; 4]; 2]), || {
    let _ = driver.tick();
  });
  let cnt = res.expect("vector read without a window");
  let mut got = Vec::new();
  for part in &back {
    got.extend_from_slice(part);
  }
  assert_eq!(&got[..cnt], &tail[..]);
}

#[test]
fn owned_half_exposes_managed_recv_and_driver_sock() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, server) = open_pair(&driver);
  let payload = vec![b'h'; 64];
  let (res, _buf) = block_on_steps(client.write_all(payload.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write");

  let (mut rd, mut wr) = server.into_split();
  assert!(Rc::ptr_eq(AsDriverSock::<MockDriver>::driver(&rd), &driver));
  assert!(Rc::ptr_eq(AsDriverSock::<MockDriver>::driver(&wr), &driver));
  assert!(ptr::eq(
    AsDriverSock::<MockDriver>::driver_sock(&rd),
    AsDriverSock::<MockDriver>::driver_sock(&wr)
  ));

  let win_len = {
    let win = block_on_steps(rd.fill_buf(), || {
      let _ = driver.tick();
    })
    .expect("fill window");
    assert_eq!(win, &payload[..]);
    win.len()
  };
  rd.consume(win_len);

  let extra = b"managed".to_vec();
  let (res, _buf) = block_on_steps(client.write_all(extra.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write extra");
  let buf = block_on_steps(rd.recv_managed(), || {
    let _ = driver.tick();
  })
  .expect("managed receive");
  assert_eq!(&buf[..], &extra[..]);

  let tail = b"half-out".to_vec();
  let (res, _back) = block_on_steps(
    wr.write_vec(vec![b"half".to_vec(), b"-out".to_vec()]),
    || {
      let _ = driver.tick();
    },
  );
  assert_eq!(res.expect("write half vector write"), tail.len());
  let (res, got) = block_on_steps(client.read_exact(vec![0u8; tail.len()]), || {
    let _ = driver.tick();
  });
  res.expect("client read");
  assert_eq!(&got[..], &tail[..]);
}

mod ktls;
mod part2;

/// Loopback run on the real platform backend.
#[cfg(all(
  not(miri),
  any(target_os = "macos", target_os = "linux", target_os = "windows")
))]
mod platform;
