use super::*;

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
