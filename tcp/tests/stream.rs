//! Behaviour of the TCP stream on the deterministic mock backend, plus one
//! loopback run on the real platform driver.
//!
//! Every future is driven by the tiny single-thread loop below, which alternates
//! one poll with one `tick` until the operation completes. No executor crate and
//! no atomic or shared map is needed, so the whole suite also runs unchanged
//! under Miri.

use std::{io::ErrorKind, mem::size_of, net::SocketAddr, ptr, rc::Rc, time::Duration};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_mock::{MockDriver, MockSock};
use hio_net::{NetCore, ReuniteError, Unbound};
use hio_tcp::TcpStream;
use hio_test_support::{any_addr, block_on_steps, join_steps3};

/// Payload size from which the crate selects the zero-copy send path.
const SEND_ZC_THRESHOLD: usize = 16 * 1024;
use hio_trait::{
  AsDriverSock, AsKtlsFd, AsyncReadManaged, AsyncReadRent, AsyncReadRentVec, AsyncWriteRent,
  AsyncWriteRentVec, BufResult, Domain, DriverCfg, IoBuf, IoBufMut, IoDriver, IoResult, IoVecBuf,
  IoVecBufMut, KtlsKey, NetDriver, RemoteWake, Shutdown, SockCfg, SockKeepAlive, SockType,
  TcpDriver,
};

/// Listener backlog used by every mock listener.
const BACKLOG: i32 = 128;

/// Frames moved by the full-duplex owned split; Miri keeps a short run.
#[cfg(not(miri))]
const FRAME_CNT: usize = 100_000;
#[cfg(miri)]
const FRAME_CNT: usize = 200;

/// Bytes in one frame of the full-duplex owned split.
const FRAME_LEN: usize = 8;

/// Payload of one managed window chunk.
const CHUNK_LEN: usize = 3000;

/// Opens a listening mock socket and returns it with its bound address.
fn open_listener(driver: &Rc<MockDriver>) -> (MockSock, SocketAddr) {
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
fn accept(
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
fn open_pair(driver: &Rc<MockDriver>) -> (TcpStream<MockDriver>, TcpStream<MockDriver>) {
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
fn frame(idx: usize) -> Vec<u8> {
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

#[test]
fn managed_window_streams_chunk_li() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);

  let part_a = vec![b'a'; CHUNK_LEN];
  let part_b = vec![b'b'; CHUNK_LEN];
  let part_c = vec![b'c'; CHUNK_LEN];
  for part in [part_a.clone(), part_b.clone(), part_c.clone()] {
    let (res, _buf) = block_on_steps(client.write_all(part), || {
      let _ = driver.tick();
    });
    res.expect("client write");
  }
  // Closing the write side turns the final receive into end of input, which is
  // how the drain loop below learns that no more chunk is coming.
  block_on_steps(client.shutdown(Shutdown::Write), || {
    let _ = driver.tick();
  })
  .expect("client half close");

  let mut got = Vec::new();
  loop {
    let win = block_on_steps(server.fill_buf(), || {
      let _ = driver.tick();
    })
    .expect("fill window");
    if win.is_empty() {
      break;
    }
    let len = win.len();
    got.extend_from_slice(win);
    server.consume(len);
  }
  assert_eq!(got.len(), CHUNK_LEN * 3);
  assert!(got[..CHUNK_LEN].iter().all(|&byte| byte == b'a'));
  assert!(
    got[CHUNK_LEN..CHUNK_LEN * 2]
      .iter()
      .all(|&byte| byte == b'b')
  );
  assert!(got[CHUNK_LEN * 2..].iter().all(|&byte| byte == b'c'));
}

#[test]
fn recv_managed_rents_one_block() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, server) = open_pair(&driver);
  let payload = b"managed block".to_vec();

  let (res, _buf) = block_on_steps(client.write(payload.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write");
  let buf = block_on_steps(server.recv_managed(), || {
    let _ = driver.tick();
  })
  .expect("managed receive");
  assert_eq!(buf.buf_len(), payload.len());
  assert_eq!(&buf[..], payload);
}

#[test]
fn managed_window_mixes_with_borrowed_read() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);

  let payload = vec![b'm'; 100];
  let (res, _buf) = block_on_steps(client.write_all(payload.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write");

  let head_len = 40;
  {
    let win = block_on_steps(server.fill_buf(), || {
      let _ = driver.tick();
    })
    .expect("fill window");
    assert_eq!(win.len(), payload.len());
    assert_eq!(&win[..head_len], &payload[..head_len]);
  }
  server.consume(head_len);

  // The borrowed read now drains the rest of the pending window first.
  let (res, got) = block_on_steps(server.read(vec![0u8; 200]), || {
    let _ = driver.tick();
  });
  let cnt = res.expect("borrowed read");
  assert_eq!(cnt, payload.len() - head_len);
  assert_eq!(&got[..cnt], &payload[head_len..]);
}

#[test]
fn write_switches_on_payload_size() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);
  let base = driver.chaos_stat().zc_more_cnt;

  let small = vec![7u8; SEND_ZC_THRESHOLD - 1];
  let (res, _buf) = block_on_steps(client.write(small.clone()), || {
    let _ = driver.tick();
  });
  res.expect("small write");
  assert_eq!(driver.chaos_stat().zc_more_cnt, base);

  let large = vec![7u8; SEND_ZC_THRESHOLD];
  let (res, _buf) = block_on_steps(client.write(large.clone()), || {
    let _ = driver.tick();
  });
  res.expect("large write");
  assert_eq!(driver.chaos_stat().zc_more_cnt, base + 1);

  let total = small.len() + large.len();
  let (res, got) = block_on_steps(server.read_exact(vec![0u8; total]), || {
    let _ = driver.tick();
  });
  res.expect("server read");
  assert_eq!(&got[..small.len()], &small[..]);
  assert_eq!(&got[small.len()..], &large[..]);
}

#[test]
fn write_uses_zero_copy_for_large_payload() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let payload = vec![0x5a; SEND_ZC_THRESHOLD * 2];
  let read_back = |server: &mut TcpStream<MockDriver>| {
    let (res, got) = block_on_steps(server.read_exact(vec![0u8; payload.len()]), || {
      let _ = driver.tick();
    });
    res.expect("server read");
    assert_eq!(got, payload);
  };

  {
    let (mut client, mut server) = open_pair(&driver);
    let base = driver.chaos_stat().zc_more_cnt;
    let (res, _buf) = block_on_steps(client.write(payload.clone()), || {
      let _ = driver.tick();
    });
    assert_eq!(res.expect("stream write"), payload.len());
    assert_eq!(driver.chaos_stat().zc_more_cnt, base + 1);
    read_back(&mut server);
  }

  {
    let (mut client, mut server) = open_pair(&driver);
    let (_rd, mut wr) = client.split();
    let base = driver.chaos_stat().zc_more_cnt;
    let (res, _buf) = block_on_steps(wr.write(payload.clone()), || {
      let _ = driver.tick();
    });
    assert_eq!(res.expect("borrowed write half write"), payload.len());
    assert_eq!(driver.chaos_stat().zc_more_cnt, base + 1);
    read_back(&mut server);
  }

  {
    let (client, mut server) = open_pair(&driver);
    let (_rd, mut wr) = client.into_split();
    let base = driver.chaos_stat().zc_more_cnt;
    let (res, _buf) = block_on_steps(wr.write(payload.clone()), || {
      let _ = driver.tick();
    });
    assert_eq!(res.expect("owned write half write"), payload.len());
    assert_eq!(driver.chaos_stat().zc_more_cnt, base + 1);
    read_back(&mut server);
  }

  {
    let (client, mut server) = open_pair(&driver);
    let (_rd, wr) = client.into_split();
    let base = driver.chaos_stat().zc_more_cnt;
    // A `&OwnedWriteHalf` receiver selects the shared impl, not the owned one.
    let mut shared = &wr;
    let (res, _buf) = block_on_steps(shared.write(payload.clone()), || {
      let _ = driver.tick();
    });
    assert_eq!(res.expect("shared owned write half write"), payload.len());
    assert_eq!(driver.chaos_stat().zc_more_cnt, base + 1);
    read_back(&mut server);
  }
}

#[test]
fn owned_write_half_zc_matches_borrowed_half() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let payload = vec![0x3c; SEND_ZC_THRESHOLD * 2];
  let base = driver.chaos_stat().zc_more_cnt;

  {
    let (client, mut server) = open_pair(&driver);
    let (_rd, mut wr) = client.into_split();
    let (res, _buf) = block_on_steps(wr.write(payload.clone()), || {
      let _ = driver.tick();
    });
    assert_eq!(res.expect("owned write half zero-copy"), payload.len());
    assert_eq!(driver.chaos_stat().zc_more_cnt, base + 1);
    let (res, got) = block_on_steps(server.read_exact(vec![0u8; payload.len()]), || {
      let _ = driver.tick();
    });
    res.expect("server read");
    assert_eq!(got, payload);
  }

  {
    let (mut client, mut server) = open_pair(&driver);
    let (_rd, mut wr) = client.split();
    let (res, _buf) = block_on_steps(wr.write(payload.clone()), || {
      let _ = driver.tick();
    });
    assert_eq!(res.expect("borrowed write half zero-copy"), payload.len());
    assert_eq!(driver.chaos_stat().zc_more_cnt, base + 2);
    let (res, got) = block_on_steps(server.read_exact(vec![0u8; payload.len()]), || {
      let _ = driver.tick();
    });
    res.expect("server read");
    assert_eq!(got, payload);
  }
}

#[cfg(not(miri))]
#[test]
fn from_std_is_rejected_by_the_mock_backend() {
  use std::net::{TcpListener, TcpStream as StdTcpStream};

  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let core = NetCore::new(Rc::clone(&driver));
  let listener = TcpListener::bind("127.0.0.1:0").expect("bind std listener");
  let std_sock =
    StdTcpStream::connect(listener.local_addr().expect("listener address")).expect("connect std");

  let err = TcpStream::from_std(core, std_sock)
    .err()
    .expect("mock cannot adopt a std stream");
  assert_eq!(err.kind(), ErrorKind::Unsupported);
}

#[test]
fn read_vec_rejects_a_pending_window_without_losing_it() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);
  let payload = vec![b'v'; 24];
  let (res, _buf) = block_on_steps(client.write_all(payload.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write");

  {
    let win = block_on_steps(server.fill_buf(), || {
      let _ = driver.tick();
    })
    .expect("fill window");
    assert_eq!(win.len(), payload.len());
  }

  let chunk_li = vec![vec![0u8; 8]; 3];
  let (res, _back) = block_on_steps(server.read_vec(chunk_li), || {
    let _ = driver.tick();
  });
  let err = res.expect_err("vector read refuses a pending window");
  assert_eq!(err.kind(), ErrorKind::InvalidInput);

  // The window survived, so a plain read still receives every byte.
  let (res, got) = block_on_steps(server.read(vec![0u8; payload.len()]), || {
    let _ = driver.tick();
  });
  let cnt = res.expect("borrowed read");
  assert_eq!(cnt, payload.len());
  assert_eq!(&got[..cnt], &payload[..]);
}

#[test]
fn vector_read_and_write_carry_payload_li() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);

  let part_li = vec![b"vector".to_vec(), b"-payload".to_vec()];
  let total = 14;
  let (res, _back) = block_on_steps(client.write_vec(part_li), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("vector write"), total);

  let buf_li = vec![vec![0u8; 6], vec![0u8; 8]];
  let (res, back) = block_on_steps(server.read_vec(buf_li), || {
    let _ = driver.tick();
  });
  let cnt = res.expect("vector read");
  assert_eq!(cnt, total);
  let mut got = Vec::new();
  for part in &back {
    got.extend_from_slice(part);
  }
  assert_eq!(&got[..cnt], b"vector-payload");
}

#[test]
fn partial_window_read_and_consume_drains() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);
  let payload = vec![b'p'; 100];
  let (res, _buf) = block_on_steps(client.write_all(payload.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write");

  let win_len = {
    let win = block_on_steps(server.fill_buf(), || {
      let _ = driver.tick();
    })
    .expect("fill window");
    win.len()
  };
  assert_eq!(win_len, payload.len());

  // The window is larger than each borrowed read, so two of them drain it.
  let (res, head) = block_on_steps(server.read(vec![0u8; 30]), || {
    let _ = driver.tick();
  });
  let cnt = res.expect("first partial read");
  assert_eq!(cnt, 30);
  assert_eq!(&head[..cnt], &payload[..30]);

  let (res, tail) = block_on_steps(server.read(vec![0u8; 30]), || {
    let _ = driver.tick();
  });
  let cnt = res.expect("second partial read");
  assert_eq!(cnt, 30);
  assert_eq!(&tail[..cnt], &payload[30..60]);

  // Retiring the remaining window releases the block, so the next fill starts
  // from a fresh managed receive.
  server.consume(payload.len() - 60);

  let extra = vec![b'q'; 5];
  let (res, _buf) = block_on_steps(client.write_all(extra.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write");
  let win = block_on_steps(server.fill_buf(), || {
    let _ = driver.tick();
  })
  .expect("fill window");
  assert_eq!(win, &extra[..]);
}

#[test]
fn borrowed_read_half_exposes_managed_recv_and_vec_guard() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);
  let payload = vec![b'b'; 32];
  let (res, _buf) = block_on_steps(client.write_all(payload.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write");
  let (mut rd, _wr) = server.split();

  let win_len = {
    let win = block_on_steps(rd.fill_buf(), || {
      let _ = driver.tick();
    })
    .expect("fill window");
    assert_eq!(win, &payload[..]);
    win.len()
  };

  let (res, _back) = block_on_steps(rd.read_vec(vec![vec![0u8; 8]; 2]), || {
    let _ = driver.tick();
  });
  assert_eq!(
    res
      .expect_err("vector read refuses a pending window")
      .kind(),
    ErrorKind::InvalidInput
  );

  rd.consume(win_len);

  let extra = b"next".to_vec();
  let (res, _buf) = block_on_steps(client.write_all(extra.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write extra");
  let buf = block_on_steps(rd.recv_managed(), || {
    let _ = driver.tick();
  })
  .expect("managed receive");
  assert_eq!(&buf[..], &extra[..]);
}

#[test]
fn borrowed_write_half_switches_zc_and_shutdown() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);
  let small = vec![7u8; SEND_ZC_THRESHOLD - 1];
  let large = vec![9u8; SEND_ZC_THRESHOLD];
  let tail = b"tail".to_vec();
  let total = small.len() + large.len() + tail.len();

  {
    let (_rd, mut wr) = client.split();
    let base = driver.chaos_stat().zc_more_cnt;

    let (res, _buf) = block_on_steps(wr.write(small.clone()), || {
      let _ = driver.tick();
    });
    res.expect("small write");
    assert_eq!(driver.chaos_stat().zc_more_cnt, base);

    let (res, _buf) = block_on_steps(wr.write(large.clone()), || {
      let _ = driver.tick();
    });
    res.expect("large write");
    assert_eq!(driver.chaos_stat().zc_more_cnt, base + 1);

    let (res, _back) = block_on_steps(wr.write_vec(vec![tail.clone()]), || {
      let _ = driver.tick();
    });
    assert_eq!(res.expect("vector write"), tail.len());
    block_on_steps(wr.shutdown(Shutdown::Write), || {
      let _ = driver.tick();
    })
    .expect("half close");
  }

  let (res, got) = block_on_steps(server.read_exact(vec![0u8; total]), || {
    let _ = driver.tick();
  });
  res.expect("server read");
  assert_eq!(&got[..small.len()], &small[..]);
  assert_eq!(&got[small.len()..small.len() + large.len()], &large[..]);
  assert_eq!(&got[small.len() + large.len()..], &tail[..]);

  let (res, _buf) = block_on_steps(server.read(vec![0u8; 1]), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("peer sees end of input"), 0);
}

#[test]
fn zero_capacity_read_keeps_pending_window() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);
  let payload = vec![b'z'; 12];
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

  let (res, buf) = block_on_steps(server.read(Vec::new()), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("zero capacity read"), 0);
  assert!(buf.is_empty());

  let win = block_on_steps(server.fill_buf(), || {
    let _ = driver.tick();
  })
  .expect("fill window again");
  assert_eq!(win, &payload[..]);
  let len = win.len();
  server.consume(len);
}

/// Loopback run on the real platform backend.
#[cfg(all(
  not(miri),
  any(target_os = "macos", target_os = "linux", target_os = "windows")
))]
mod platform {
  use std::{
    future::Future,
    net::TcpListener,
    pin::pin,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
  };

  #[cfg(target_os = "linux")]
  use hio_linux::LinuxDriver as OsDriver;
  #[cfg(target_os = "macos")]
  use hio_mac::MacDriver as OsDriver;
  use hio_trait::{AsKtlsFd, IoDriver, KtlsCipher, KtlsKey, KtlsVersion};
  #[cfg(target_os = "windows")]
  use hio_win::WinDriver as OsDriver;

  use super::*;

  /// Wall-clock bound of one real loopback step.
  const OS_TIMEOUT: Duration = Duration::from_secs(10);

  /// Maximum time one loop wait may park.
  const WAIT_SLICE: Duration = Duration::from_millis(100);

  /// Payload echoed through the real loopback connection.
  const ECHO_LEN: usize = 8 * 1024;

  /// Drives `fut` on the platform loop until it is ready.
  fn os_block_on<F: Future>(driver: &OsDriver, fut: F) -> F::Output {
    let mut fut = pin!(fut);
    let mut cx = Context::from_waker(Waker::noop());
    let deadline = Instant::now() + OS_TIMEOUT;
    loop {
      if let Poll::Ready(out) = fut.as_mut().poll(&mut cx) {
        return out;
      }
      assert!(Instant::now() < deadline, "platform stream timed out");
      driver.flush_submit().expect("submit queued operations");
      driver
        .submit_wait(Some(WAIT_SLICE))
        .expect("wait for a completion");
    }
  }

  /// kTLS key material filled with a fixed test pattern.
  fn ktls_key(seq: u64) -> KtlsKey {
    KtlsKey {
      version: KtlsVersion::Tls13,
      cipher: KtlsCipher::Aes128Gcm,
      key: [1u8; 32],
      iv: [2u8; 12],
      salt: [3u8; 4],
      seq,
    }
  }

  #[test]
  fn loopback_echo_from_std_and_into_split() {
    let (driver, _wake) = OsDriver::new(&DriverCfg::new()).expect("create the platform driver");
    // The 32-byte backend handle, one core pointer and one empty window slot
    // leave the idle stream well inside the 128-byte budget.
    const {
      assert!(
        size_of::<TcpStream<OsDriver>>() <= 64,
        "idle platform stream must stay far under 128 bytes"
      );
    }
    let core = NetCore::new(Rc::clone(&driver));
    let std_listener = TcpListener::bind("127.0.0.1:0").expect("bind std listener");
    let addr = std_listener.local_addr().expect("listener address");

    // One side connects through the async stack, the other is adopted from a
    // plain standard stream.
    let client = os_block_on(&driver, TcpStream::connect(core.clone(), addr)).expect("connect");
    let (std_server, _peer) = std_listener.accept().expect("accept std peer");
    let mut server = TcpStream::from_std(core, std_server).expect("adopt std stream");

    // A standalone `hio_tcp` build has no kTLS offload, but a workspace build
    // can unify `hio_linux/ktls` on Linux and expose a descriptor.
    let ktls_fd = client.ktls_raw_fd();
    #[cfg(not(target_os = "linux"))]
    assert!(ktls_fd.is_none());
    if ktls_fd.is_none() {
      let err = client
        .install_ktls(&ktls_key(0), &ktls_key(1))
        .expect_err("no kTLS offload in this build");
      assert_eq!(err.kind(), ErrorKind::Unsupported);
    }

    let (mut rd, wr) = client.into_split();
    // Both owning halves forward the kTLS descriptor view of the shared socket.
    assert_eq!(rd.ktls_raw_fd(), ktls_fd);
    assert_eq!(wr.ktls_raw_fd(), ktls_fd);
    let payload = vec![0x5a; ECHO_LEN];
    {
      let mut wr = &wr;
      let (res, _buf) = os_block_on(&driver, wr.write_all(payload.clone()));
      res.expect("client write");
    }

    let (res, got) = os_block_on(&driver, server.read_exact(vec![0u8; ECHO_LEN]));
    res.expect("server read");
    assert_eq!(got, payload);

    let (res, _buf) = os_block_on(&driver, server.write_all(got));
    res.expect("server echo");

    let (res, back) = os_block_on(&driver, rd.read_exact(vec![0u8; ECHO_LEN]));
    res.expect("client read");
    assert_eq!(back, payload);

    os_block_on(&driver, wr.shutdown(Shutdown::Write)).expect("half close");
    let (res, _buf) = os_block_on(&driver, server.read(vec![0u8; 1]));
    assert_eq!(res.expect("peer sees end of input"), 0);

    // Dropping the last half closes the descriptor without an explicit
    // shutdown, so the peer reads end of input as well.
    let (server_rd, server_wr) = server.into_split();
    drop(server_rd);
    drop(server_wr);
    let (res, _buf) = os_block_on(&driver, rd.read(vec![0u8; 1]));
    assert_eq!(res.expect("client sees the close"), 0);
  }
}

/// Socket handle whose offload view reports kernel TLS support.
struct KtlsSock;

impl AsKtlsFd for KtlsSock {
  #[inline]
  fn ktls_supported(&self) -> bool {
    true
  }

  #[inline]
  fn ktls_raw_fd(&self) -> Option<i32> {
    Some(0)
  }

  #[inline]
  fn install_ktls(&self, _tx: &KtlsKey, _rx: &KtlsKey) -> IoResult<()> {
    Ok(())
  }
}

/// Wake handle of the offload stub loop.
#[derive(Clone, Copy)]
struct KtlsWake;

impl RemoteWake for KtlsWake {
  #[inline]
  fn wake(&self) -> IoResult<()> {
    Ok(())
  }
}

/// Minimal driver whose only purpose is to hand out [`KtlsSock`].
struct KtlsDriver;

impl IoDriver for KtlsDriver {
  type Wake = KtlsWake;

  fn flush_submit(&self) -> IoResult<usize> {
    Ok(0)
  }

  fn submit_wait(&self, _timeout: Option<Duration>) -> IoResult<usize> {
    Ok(0)
  }

  fn local_wake(&self) -> Self::Wake {
    KtlsWake
  }
}

impl NetDriver for KtlsDriver {
  type UnboundSock = ();
  type Sock = KtlsSock;
  type BufPool = ();
  type ManagedBuf = Vec<u8>;

  fn sock_open(
    &self,
    _domain: Domain,
    _ty: SockType,
    _cfg: &SockCfg,
  ) -> IoResult<Self::UnboundSock> {
    Ok(())
  }

  fn sock_adopt(&self, _unbound: Self::UnboundSock) -> IoResult<Self::Sock> {
    Ok(KtlsSock)
  }

  fn buf_pool_new(&self, _buf_cap: u16, _buf_len: u32) -> IoResult<Self::BufPool> {
    Ok(())
  }

  async fn sock_close(&self, _sock: Self::Sock) -> IoResult<()> {
    Ok(())
  }
}

impl TcpDriver for KtlsDriver {
  fn tcp_bind(&self, _sock: &Self::Sock, _addr: SocketAddr) -> IoResult<()> {
    unimplemented!("the offload stub never binds")
  }

  fn tcp_listen(&self, _sock: &Self::Sock, _backlog: i32) -> IoResult<()> {
    unimplemented!("the offload stub never listens")
  }

  fn tcp_local_addr(&self, _sock: &Self::Sock) -> IoResult<SocketAddr> {
    unimplemented!("the offload stub has no local address")
  }

  fn tcp_peer_addr(&self, _sock: &Self::Sock) -> IoResult<SocketAddr> {
    unimplemented!("the offload stub has no peer address")
  }

  fn tcp_set_nodelay(&self, _sock: &Self::Sock, _nodelay: bool) -> IoResult<()> {
    unimplemented!("the offload stub never tunes Nagle")
  }

  async fn tcp_accept_unbound(
    &self,
    _listener: &Self::Sock,
  ) -> IoResult<(Self::UnboundSock, SocketAddr)> {
    unimplemented!("the offload stub never accepts")
  }

  async fn tcp_connect(&self, _sock: &Self::Sock, _addr: SocketAddr) -> IoResult<()> {
    unimplemented!("the offload stub never connects")
  }

  async fn tcp_connect_with<B: IoBuf>(
    &self,
    _sock: &Self::Sock,
    _addr: SocketAddr,
    _buf: B,
  ) -> BufResult<usize, B> {
    unimplemented!("the offload stub never connects")
  }

  async fn tcp_recv<B: IoBufMut>(&self, _sock: &Self::Sock, _buf: B) -> BufResult<usize, B> {
    unimplemented!("the offload stub never receives")
  }

  async fn tcp_recv_managed(
    &self,
    _sock: &Self::Sock,
    _pool: &Self::BufPool,
  ) -> IoResult<Self::ManagedBuf> {
    unimplemented!("the offload stub never receives")
  }

  async fn tcp_recv_vec<B: IoVecBufMut>(&self, _sock: &Self::Sock, _buf: B) -> BufResult<usize, B> {
    unimplemented!("the offload stub never receives")
  }

  async fn tcp_send<B: IoBuf>(&self, _sock: &Self::Sock, _buf: B) -> BufResult<usize, B> {
    unimplemented!("the offload stub never sends")
  }

  async fn tcp_send_zc<B: IoBuf>(&self, _sock: &Self::Sock, _buf: B) -> BufResult<usize, B> {
    unimplemented!("the offload stub never sends")
  }

  async fn tcp_send_vec<B: IoVecBuf>(&self, _sock: &Self::Sock, _buf: B) -> BufResult<usize, B> {
    unimplemented!("the offload stub never sends")
  }

  async fn tcp_shutdown(&self, _sock: &Self::Sock, _how: Shutdown) -> IoResult<()> {
    unimplemented!("the offload stub never shuts down")
  }
}

#[test]
fn tcp_stream_forwards_ktls_supported() {
  let driver = Rc::new(KtlsDriver);
  let core = NetCore::new(Rc::clone(&driver));
  let stream =
    TcpStream::from_unbound(core, Unbound::from_raw(())).expect("stub driver adopts the handle");
  assert!(AsKtlsFd::ktls_supported(&stream));
}

#[test]
fn tcp_stream_sets_keepalive_via_driver_ext() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (client, _server) = open_pair(&driver);
  let cfg = SockKeepAlive {
    enabled: true,
    idle_sec: 10,
    interval_sec: 5,
    probe_cnt: Some(3),
  };
  client.set_keepalive(cfg).expect("set keepalive on mock");
}

#[test]
fn buffered_slice_peeks_shrinks_and_drains() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);
  assert!(server.buffered_slice().is_empty());
  assert!(!server.has_buffered_read());

  let payload = b"0123456789abcdef".to_vec();
  let (res, _buf) = block_on_steps(client.write_all(payload.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write");

  let win_len = {
    let win = block_on_steps(server.fill_buf(), || {
      let _ = driver.tick();
    })
    .expect("fill window");
    assert_eq!(win, payload.as_slice());
    win.len()
  };

  // Peeking via `buffered_slice` leaves the managed window live and intact.
  assert_eq!(server.buffered_slice(), payload.as_slice());
  assert_eq!(server.buffered_slice(), payload.as_slice());
  assert!(server.has_buffered_read());

  let head_len = 6;
  server.consume(head_len);
  assert_eq!(server.buffered_slice(), &payload[head_len..]);
  assert!(server.has_buffered_read());

  server.consume(win_len - head_len);
  assert!(server.buffered_slice().is_empty());
  assert!(!server.has_buffered_read());
}

#[test]
fn managed_fill_buf_then_read_preserves_stream_order() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);

  // Span multiple 4 KiB blocks so managed fill_buf, consume and plain read mix.
  let total = 12 * 1024 + 37;
  let payload: Vec<u8> = (0..total)
    .map(|i: usize| (i.wrapping_mul(31) & 0xff) as u8)
    .collect();
  let (res, _buf) = block_on_steps(client.write_all(payload.clone()), || {
    let _ = driver.tick();
  });
  res.expect("client write");

  let mut received = Vec::with_capacity(total);
  // First read goes through `fill_buf` + partial `consume`, entering managed mode.
  let first_len = {
    let win = block_on_steps(server.fill_buf(), || {
      let _ = driver.tick();
    })
    .expect("first fill_buf");
    let take = win.len().min(500);
    received.extend_from_slice(&win[..take]);
    take
  };
  server.consume(first_len);

  // Subsequent reads use `AsyncReadRent::read` across the rest of the stream.
  while received.len() < total {
    let want = (total - received.len()).min(1500);
    let (res, buf) = block_on_steps(server.read(vec![0u8; want]), || {
      let _ = driver.tick();
    });
    let n = res.expect("read after fill_buf");
    assert!(n > 0, "unexpected EOF at {}", received.len());
    received.extend_from_slice(&buf[..n]);
  }
  assert_eq!(received, payload);
}

#[test]
fn readable_after_fill_buf_preserves_bytes() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver starts");
  let (mut client, mut server) = open_pair(&driver);

  let first = b"first-chunk".to_vec();
  let second = b"second-chunk".to_vec();
  let (res, _buf) = block_on_steps(client.write_all(first.clone()), || {
    let _ = driver.tick();
  });
  res.expect("write first");

  let got_first = {
    let win = block_on_steps(server.fill_buf(), || {
      let _ = driver.tick();
    })
    .expect("fill_buf first");
    let len = win.len();
    assert_eq!(win, first.as_slice());
    len
  };
  server.consume(got_first);

  let (res, _buf) = block_on_steps(client.write_all(second.clone()), || {
    let _ = driver.tick();
  });
  res.expect("write second");

  block_on_steps(server.readable(), || {
    let _ = driver.tick();
  })
  .expect("readable after fill_buf");

  let (res, got_second) = block_on_steps(server.read_exact(vec![0u8; second.len()]), || {
    let _ = driver.tick();
  });
  res.expect("read second");
  assert_eq!(got_second, second);
}
