use super::*;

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
