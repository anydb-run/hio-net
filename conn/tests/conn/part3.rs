use super::*;

struct EnotsockCoreDriver {
  inner: Rc<MockDriver>,
  accept_err: Cell<Option<IoError>>,
}

impl EnotsockCoreDriver {
  fn new(inner: Rc<MockDriver>, os_code: i32) -> Rc<Self> {
    Rc::new(Self {
      inner,
      accept_err: Cell::new(Some(IoError::from_os(ErrorKind::Other, os_code))),
    })
  }
}

impl IoDriver for EnotsockCoreDriver {
  type Wake = <MockDriver as IoDriver>::Wake;

  const CAP: Cap = <MockDriver as IoDriver>::CAP;

  fn cap(&self) -> Cap {
    self.inner.cap()
  }

  fn local_wake(&self) -> Self::Wake {
    self.inner.local_wake()
  }

  fn flush_submit(&self) -> IoResult<usize> {
    self.inner.flush_submit()
  }

  fn submit_wait(&self, timeout: Option<Duration>) -> IoResult<usize> {
    self.inner.submit_wait(timeout)
  }

  fn reclaim_idle(&self) {
    self.inner.reclaim_idle();
  }

  fn has_dirty_reclaim(&self) -> bool {
    self.inner.has_dirty_reclaim()
  }
}

impl NetDriver for EnotsockCoreDriver {
  type UnboundSock = <MockDriver as NetDriver>::UnboundSock;
  type Sock = <MockDriver as NetDriver>::Sock;
  type BufPool = <MockDriver as NetDriver>::BufPool;
  type ManagedBuf = <MockDriver as NetDriver>::ManagedBuf;

  fn sock_open(&self, domain: Domain, ty: SockType, cfg: &SockCfg) -> IoResult<Self::UnboundSock> {
    self.inner.sock_open(domain, ty, cfg)
  }

  fn sock_adopt(&self, unbound: Self::UnboundSock) -> IoResult<Self::Sock> {
    self.inner.sock_adopt(unbound)
  }

  fn buf_pool_new(&self, buf_cap: u16, buf_len: u32) -> IoResult<Self::BufPool> {
    self.inner.buf_pool_new(buf_cap, buf_len)
  }

  fn buf_acquire(&self, pool: &Self::BufPool) -> IoResult<Self::ManagedBuf> {
    self.inner.buf_acquire(pool)
  }

  fn sock_close<'a>(&'a self, sock: Self::Sock) -> impl Future<Output = IoResult<()>> + use<'a> {
    self.inner.sock_close(sock)
  }

  fn sock_drop(&self, sock: Self::Sock) {
    self.inner.sock_drop(sock);
  }
}

impl NetExtDriver for EnotsockCoreDriver {
  fn sock_keepalive(&self, sock: &Self::Sock) -> IoResult<SockKeepAlive> {
    self.inner.sock_keepalive(sock)
  }

  fn set_keepalive(&self, sock: &Self::Sock, cfg: SockKeepAlive) -> IoResult<()> {
    self.inner.set_keepalive(sock, cfg)
  }

  fn sock_linger(&self, sock: &Self::Sock) -> IoResult<Option<Duration>> {
    self.inner.sock_linger(sock)
  }

  fn set_linger(&self, sock: &Self::Sock, dur: Option<Duration>) -> IoResult<()> {
    self.inner.set_linger(sock, dur)
  }

  fn sock_broadcast(&self, sock: &Self::Sock) -> IoResult<bool> {
    self.inner.sock_broadcast(sock)
  }

  fn set_broadcast(&self, sock: &Self::Sock, enabled: bool) -> IoResult<()> {
    self.inner.set_broadcast(sock, enabled)
  }

  fn sock_ip_ttl(&self, sock: &Self::Sock) -> IoResult<u32> {
    self.inner.sock_ip_ttl(sock)
  }

  fn set_ip_ttl(&self, sock: &Self::Sock, ttl: u32) -> IoResult<()> {
    self.inner.set_ip_ttl(sock, ttl)
  }

  fn sock_join_multicast_v4(
    &self,
    sock: &Self::Sock,
    group: Ipv4Addr,
    iface: Ipv4Addr,
  ) -> IoResult<()> {
    self.inner.sock_join_multicast_v4(sock, group, iface)
  }

  fn sock_leave_multicast_v4(
    &self,
    sock: &Self::Sock,
    group: Ipv4Addr,
    iface: Ipv4Addr,
  ) -> IoResult<()> {
    self.inner.sock_leave_multicast_v4(sock, group, iface)
  }

  fn sock_fionread(&self, sock: &Self::Sock) -> IoResult<usize> {
    self.inner.sock_fionread(sock)
  }

  fn sock_recv_peek<'a, B: IoBufMut>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.sock_recv_peek(sock, buf)
  }

  fn udp_recv_vec_from<'a, B: IoVecBufMut>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<(usize, SocketAddr), B>> + use<'a, B> {
    self.inner.udp_recv_vec_from(sock, buf)
  }

  fn udp_send_vec_to<'a, B: IoVecBuf>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
    addr: SocketAddr,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.udp_send_vec_to(sock, buf, addr)
  }
}

impl TcpDriver for EnotsockCoreDriver {
  fn tcp_bind(&self, sock: &Self::Sock, addr: SocketAddr) -> IoResult<()> {
    self.inner.tcp_bind(sock, addr)
  }

  fn tcp_listen(&self, sock: &Self::Sock, backlog: i32) -> IoResult<()> {
    self.inner.tcp_listen(sock, backlog)
  }

  fn tcp_local_addr(&self, sock: &Self::Sock) -> IoResult<SocketAddr> {
    self.inner.tcp_local_addr(sock)
  }

  fn tcp_peer_addr(&self, sock: &Self::Sock) -> IoResult<SocketAddr> {
    self.inner.tcp_peer_addr(sock)
  }

  fn tcp_set_nodelay(&self, sock: &Self::Sock, nodelay: bool) -> IoResult<()> {
    self.inner.tcp_set_nodelay(sock, nodelay)
  }

  fn tcp_accept_unbound<'a>(
    &'a self,
    listener: &'a Self::Sock,
  ) -> impl Future<Output = IoResult<(Self::UnboundSock, SocketAddr)>> + use<'a> {
    let err = self.accept_err.take();
    async move {
      if let Some(err) = err {
        return Err(err);
      }
      self.inner.tcp_accept_unbound(listener).await
    }
  }

  fn tcp_connect<'a>(
    &'a self,
    sock: &'a Self::Sock,
    addr: SocketAddr,
  ) -> impl Future<Output = IoResult<()>> + use<'a> {
    self.inner.tcp_connect(sock, addr)
  }

  fn tcp_connect_with<'a, B: IoBuf>(
    &'a self,
    sock: &'a Self::Sock,
    addr: SocketAddr,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_connect_with(sock, addr, buf)
  }

  fn tcp_recv<'a, B: IoBufMut>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_recv(sock, buf)
  }

  fn tcp_recv_managed<'a>(
    &'a self,
    sock: &'a Self::Sock,
    pool: &'a Self::BufPool,
  ) -> impl Future<Output = IoResult<Self::ManagedBuf>> + use<'a> {
    self.inner.tcp_recv_managed(sock, pool)
  }

  fn tcp_recv_vec<'a, B: IoVecBufMut>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_recv_vec(sock, buf)
  }

  fn tcp_send<'a, B: IoBuf>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_send(sock, buf)
  }

  fn tcp_send_vec<'a, B: IoVecBuf>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_send_vec(sock, buf)
  }

  fn tcp_send_zc<'a, B: IoBuf>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_send_zc(sock, buf)
  }

  fn tcp_shutdown<'a>(
    &'a self,
    sock: &'a Self::Sock,
    how: TraitShutdown,
  ) -> impl Future<Output = IoResult<()>> + use<'a> {
    self.inner.tcp_shutdown(sock, how)
  }
}

impl UdsDriver for EnotsockCoreDriver {
  fn uds_bind(&self, path: PathView<'_>) -> IoResult<Self::Sock> {
    self.inner.uds_bind(path)
  }

  fn uds_listen(&self, sock: &Self::Sock, backlog: i32) -> IoResult<()> {
    self.inner.uds_listen(sock, backlog)
  }

  fn uds_accept_unbound<'a>(
    &'a self,
    listener: &'a Self::Sock,
  ) -> impl Future<Output = IoResult<Self::UnboundSock>> + use<'a> {
    self.inner.uds_accept_unbound(listener)
  }

  fn uds_connect<'a, 'b>(
    &'a self,
    path: PathView<'b>,
  ) -> impl Future<Output = IoResult<Self::Sock>> + use<'a, 'b> {
    self.inner.uds_connect(path)
  }

  fn uds_recv<'a, B: IoBufMut>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.uds_recv(sock, buf)
  }

  fn uds_send<'a, B: IoBuf>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.uds_send(sock, buf)
  }

  fn uds_shutdown<'a>(
    &'a self,
    sock: &'a Self::Sock,
    how: TraitShutdown,
  ) -> impl Future<Output = IoResult<()>> + use<'a> {
    self.inner.uds_shutdown(sock, how)
  }
}

impl IdlePollDriver for EnotsockCoreDriver {
  type IdleSet<T> = <MockDriver as IdlePollDriver>::IdleSet<T>;

  fn idle_set_new<T>(&self) -> IoResult<Self::IdleSet<T>> {
    self.inner.idle_set_new()
  }

  fn idle_len<T>(set: &Self::IdleSet<T>) -> usize {
    MockDriver::idle_len(set)
  }

  fn idle_page_cnt<T>(set: &Self::IdleSet<T>) -> usize {
    MockDriver::idle_page_cnt(set)
  }

  fn idle_park<T>(
    &self,
    set: &mut Self::IdleSet<T>,
    sock: Self::Sock,
    meta: T,
  ) -> IdleParkResult<(Self::Sock, T)> {
    self.inner.idle_park(set, sock, meta)
  }

  fn idle_get<T>(set: &Self::IdleSet<T>, key: IdleKey) -> Option<&T> {
    MockDriver::idle_get(set, key)
  }

  fn idle_get_mut<T>(set: &mut Self::IdleSet<T>, key: IdleKey) -> Option<&mut T> {
    MockDriver::idle_get_mut(set, key)
  }

  fn idle_try_recv<T>(
    &self,
    set: &mut Self::IdleSet<T>,
    key: IdleKey,
    buf: &mut [u8],
  ) -> IoResult<usize> {
    self.inner.idle_try_recv(set, key, buf)
  }

  fn idle_try_send<T>(
    &self,
    set: &mut Self::IdleSet<T>,
    key: IdleKey,
    buf: &[u8],
  ) -> IoResult<usize> {
    self.inner.idle_try_send(set, key, buf)
  }

  fn idle_rearm<T>(&self, set: &mut Self::IdleSet<T>, key: IdleKey) -> IoResult<()> {
    self.inner.idle_rearm(set, key)
  }

  fn idle_unpark<T>(&self, set: &mut Self::IdleSet<T>, key: IdleKey) -> IoResult<(Self::Sock, T)> {
    self.inner.idle_unpark(set, key)
  }

  fn idle_close<T>(&self, set: &mut Self::IdleSet<T>, key: IdleKey) -> Option<T> {
    self.inner.idle_close(set, key)
  }

  fn idle_reclaim<T>(&self, set: &mut Self::IdleSet<T>) -> usize {
    self.inner.idle_reclaim(set)
  }

  fn idle_has_reclaim<T>(set: &Self::IdleSet<T>) -> bool {
    MockDriver::idle_has_reclaim(set)
  }

  fn idle_rearm_batch<T>(&self, set: &mut Self::IdleSet<T>, key_li: &[IdleKey]) -> IoResult<()> {
    self.inner.idle_rearm_batch(set, key_li)
  }

  fn idle_close_batch<T>(
    &self,
    set: &mut Self::IdleSet<T>,
    key_li: &[IdleKey],
    on_meta: impl FnMut(T),
  ) -> usize {
    self.inner.idle_close_batch(set, key_li, on_meta)
  }

  fn idle_wait<'a, T>(
    &'a self,
    set: &'a mut Self::IdleSet<T>,
    out: &'a mut [IdleEvent],
  ) -> impl Future<Output = IoResult<usize>> + use<'a, T> {
    self.inner.idle_wait(set, out)
  }
}

impl ProtocolServer<EnotsockCoreDriver> for EchoProtocol {
  type Conn = TcpStream<EnotsockCoreDriver>;
  type Idle = EchoSession;

  async fn handshake(
    &self,
    raw: RawConn<EnotsockCoreDriver>,
    _abort: AbortToken,
  ) -> Result<HandshakeOutcome<Self::Conn>> {
    match raw {
      RawConn::Tcp(io, _) => Ok(HandshakeOutcome::Conn(io)),
      RawConn::Uds(_) => Err(Error::NotTcp),
    }
  }

  async fn run_active(
    &self,
    conn: Self::Conn,
    _abort: AbortToken,
    _idle_park_delay: Duration,
  ) -> RunOutcome<EnotsockCoreDriver, Self::Idle> {
    RunOutcome::Idle(Box::new(IdleParkReq {
      io: conn,
      tls: IdleTls::Plain,
      abort: AbortSource::new().token(),
      session: EchoSession { tag: 9 },
      idle_timeout_ms: 0,
      deep_delay_ms: 0,
      tenant_id: None,
      deadline_ms: None,
    }))
  }

  async fn resume(
    &self,
    mut idle: ResumedConn<EnotsockCoreDriver, Self::Idle>,
    _abort: AbortToken,
  ) -> Result<Self::Conn> {
    if !idle.rx_prefix.is_empty() {
      let (res, _) = idle.io.write_all(idle.rx_prefix).await;
      res?;
    }
    Ok(idle.io)
  }
}

impl CoreHook<EnotsockCoreDriver, EchoProtocol> for EchoHook {
  type Lease = ();

  fn conn_accept(&self, _id: u64) -> Result<Self::Lease> {
    Ok(())
  }

  fn conn_started(&self, _id: u64, _conn: &mut TcpStream<EnotsockCoreDriver>) {}

  async fn conn_closed(&self, _id: u64) {
    self.closed_cnt.set(self.closed_cnt.get() + 1);
  }
}

#[test]
fn core_server_exits_immediately_on_enotsock() {
  #[cfg(any(
    target_os = "macos",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd",
    target_os = "dragonfly"
  ))]
  const ENOTSOCK: i32 = 38;
  #[cfg(target_os = "windows")]
  const ENOTSOCK: i32 = 10038;
  #[cfg(not(any(
    target_os = "macos",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd",
    target_os = "dragonfly",
    target_os = "windows"
  )))]
  const ENOTSOCK: i32 = 88;

  let (mock, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&mock));
  exec.block_on(async move {
    let driver = EnotsockCoreDriver::new(Rc::clone(&mock), ENOTSOCK);
    let core = NetCore::new(driver);
    let listener =
      NetListener::bind_tcp(core, "127.0.0.1:0", ListenerCfg::default()).expect("bind");
    let stop = Shutdown::new();
    let proto = EchoProtocol {
      inline_cnt: Rc::new(Cell::new(0)),
      cancel_hit: Rc::new(Cell::new(0)),
    };
    let closed_cnt = Rc::new(Cell::new(0));
    let hook = EchoHook {
      closed_cnt: Rc::clone(&closed_cnt),
      shutdown_cnt: Rc::new(Cell::new(0)),
      idle_shutdown_li: Rc::new(RefCell::new(Vec::new())),
    };
    let srv = CoreServer::build(listener, proto, hook, CoreCfg::default(), stop).expect("build");

    let outcome = timeout(Duration::from_millis(50), srv.run())
      .await
      .expect("ENOTSOCK accept error must exit CoreServer immediately without 100ms retry");
    match outcome {
      Err(Error::Io(io_err)) => {
        assert_eq!(io_err.kind(), ErrorKind::Other);
        assert_eq!(io_err.raw_os_error(), Some(ENOTSOCK));
      }
      other => panic!("expected Err(Error::Io(ENOTSOCK)), got {other:?}"),
    }
    assert_eq!(closed_cnt.get(), 0);
  });
}
