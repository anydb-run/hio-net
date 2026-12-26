//! Regression tests for `RV43_05` monomorphized `DnsServer::serve_tcp` loop.

#![cfg(all(feature = "server", feature = "tcp"))]

use core::{
  cell::Cell,
  future::{Future, pending, poll_fn},
  net::{IpAddr, Ipv4Addr, SocketAddr},
  pin::{Pin, pin},
  task::{Context, Poll},
  time::Duration,
};
use std::{rc::Rc, thread};

use dns_wire::{CLASS_IN, Message, QType, RCode, RData, ResourceRecord};
use hio_buf::{LocalBufMut, ReadRentExt, WriteRentExt};
use hio_dns::{
  AddrQType, DnsQuery, DnsServer, DnsServerCfg, DnsZoneReply, DnsZoneSpi, decode_reply,
  encode_query,
};
use hio_exec::{Executor, sleep, spawn_blocking, spawn_local, timeout, yield_now};
use hio_mock::{MockDriver, MockSock, MockUnboundSock};
use hio_net::NetCore;
use hio_sync::AbortSource;
use hio_tcp::{TcpListener, TcpStream};
use hio_trait::{
  BufResult, Cap, Domain, DriverCfg, IoBuf, IoBufMut, IoDriver, IoResult, IoVecBuf, IoVecBufMut,
  NetDriver, Shutdown, SockCfg, SockType, TcpDriver,
};

type MockExec = Executor<MockDriver, Rc<MockDriver>>;

fn setup() -> (MockExec, NetCore<MockDriver>) {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let core = NetCore::new(driver);
  (exec, core)
}

struct MultiHostZone;

impl DnsZoneSpi for MultiHostZone {
  type Err = &'static str;

  async fn lookup(&self, req: &DnsQuery<'_>) -> Result<DnsZoneReply, Self::Err> {
    let ip = match (req.name_norm, req.qtype) {
      ("a.example", QType::A) => [10, 0, 0, 1],
      ("b.example", QType::A) => [10, 0, 0, 2],
      ("c.example", QType::A) => [10, 0, 0, 3],
      _ => return Ok(DnsZoneReply::nxdomain(true)),
    };
    Ok(DnsZoneReply::noerror(
      true,
      vec![ResourceRecord {
        name: req.name_norm.to_owned(),
        rclass: CLASS_IN,
        ttl: 60,
        rdata: RData::A(ip),
      }],
    ))
  }
}

async fn send_tcp_dns_query(stream: &mut TcpStream<MockDriver>, id: u16, name: &str) -> Vec<u8> {
  let mut wire = LocalBufMut::with_cap(128);
  let wire_len = encode_query(&mut wire, id, name, AddrQType::A).expect("encode query");
  let len = u16::try_from(wire_len).expect("frame length fits u16");
  let mut out = LocalBufMut::with_cap(2 + wire_len);
  out.put_slice(&len.to_be_bytes());
  out.put_slice(wire.as_slice());
  let (res, _) = stream.write_all(out.freeze()).await;
  res.expect("write tcp dns query");

  let (len_res, len_buf) = stream.read_exact(LocalBufMut::with_cap(2)).await;
  len_res.expect("read frame length");
  let resp_len = usize::from(u16::from_be_bytes([
    len_buf.as_slice()[0],
    len_buf.as_slice()[1],
  ]));
  let (body_res, body_buf) = stream.read_exact(LocalBufMut::with_cap(resp_len)).await;
  body_res.expect("read frame body");
  body_buf.as_slice()[..resp_len].to_vec()
}

#[test]
fn tcp_server_out_of_order_swap_remove_and_clean_stop_drain() {
  let (exec, core) = setup();
  exec.block_on(async {
    let listener = TcpListener::bind(core.clone(), SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
      .expect("bind listener");
    let addr = listener.local_addr().expect("listener addr");
    let stop = AbortSource::new();
    let srv_stop = stop.token();
    let done = Rc::new(Cell::new(false));
    let done_srv = Rc::clone(&done);
    let srv_task = spawn_local(async move {
      let res = DnsServer::serve_tcp(
        listener,
        &MultiHostZone,
        DnsServerCfg {
          tcp_idle_timeout: Duration::from_secs(30),
          max_tcp_conns: 8,
          ..DnsServerCfg::default()
        },
        &srv_stop,
      )
      .await;
      res.expect("serve_tcp must exit cleanly on abort");
      done_srv.set(true);
    });

    // Connection #1 stays open idle first so connections #2/#3 test out-of-order swap_remove.
    let mut idle_conn = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect idle");
    let mut conn2 = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect conn2");
    let mut conn3 = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect conn3");

    let resp2 = send_tcp_dns_query(&mut conn2, 0x2001, "b.example").await;
    let parsed2 =
      decode_reply(&resp2, 0x2001, "b.example", AddrQType::A).expect("decode b.example");
    assert_eq!(
      parsed2.addr_li.as_slice(),
      &[IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2))]
    );
    drop(conn2);
    yield_now().await;

    // Pipelined multi-query on conn3 after conn2 was swap-removed.
    let mut wire_a = LocalBufMut::with_cap(128);
    let len_a = encode_query(&mut wire_a, 0x3001, "a.example", AddrQType::A).expect("encode a");
    let mut wire_c = LocalBufMut::with_cap(128);
    let len_c = encode_query(&mut wire_c, 0x3002, "c.example", AddrQType::A).expect("encode c");
    let mut pipeline = LocalBufMut::with_cap(4 + len_a + len_c);
    pipeline.put_slice(&(len_a as u16).to_be_bytes());
    pipeline.put_slice(wire_a.as_slice());
    pipeline.put_slice(&(len_c as u16).to_be_bytes());
    pipeline.put_slice(wire_c.as_slice());
    let (res, _) = conn3.write_all(pipeline.freeze()).await;
    res.expect("write pipelined frames");

    for (expected_id, expected_host, expected_octet) in
      [(0x3001, "a.example", 1), (0x3002, "c.example", 3)]
    {
      let (lr, lb) = conn3.read_exact(LocalBufMut::with_cap(2)).await;
      lr.expect("read pipeline len");
      let n = usize::from(u16::from_be_bytes([lb.as_slice()[0], lb.as_slice()[1]]));
      let (br, bb) = conn3.read_exact(LocalBufMut::with_cap(n)).await;
      br.expect("read pipeline body");
      let msg = Message::decode(&bb.as_slice()[..n]).expect("decode pipeline msg");
      assert_eq!(msg.header.id, expected_id);
      let reply = decode_reply(
        &bb.as_slice()[..n],
        expected_id,
        expected_host,
        AddrQType::A,
      )
      .expect("reply");
      assert_eq!(
        reply.addr_li.as_slice(),
        &[IpAddr::V4(Ipv4Addr::new(10, 0, 0, expected_octet))]
      );
    }

    // Also query through the previously idle connection #1.
    let resp1 = send_tcp_dns_query(&mut idle_conn, 0x1001, "a.example").await;
    let parsed1 =
      decode_reply(&resp1, 0x1001, "a.example", AddrQType::A).expect("decode a.example");
    assert_eq!(
      parsed1.addr_li.as_slice(),
      &[IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1))]
    );

    // Keep both conn3 and idle_conn open while firing AbortSource; serve_tcp must drain
    // immediately rather than waiting for the 30s tcp_idle_timeout.
    stop.abort();
    timeout(Duration::from_secs(1), srv_task)
      .await
      .expect("serve_tcp must cancel active idle connections promptly on abort")
      .expect("serve_tcp task must join without panic");
    assert!(done.get());
    drop((conn3, idle_conn));
  });
}

struct CountingUnbound {
  inner: MockUnboundSock,
  conn_id: Option<usize>,
}

struct CountingSock {
  inner: MockSock,
  conn_id: Option<usize>,
}

struct PollCountingFut<F> {
  inner: F,
  cnt: Rc<Cell<usize>>,
  track: bool,
}

impl<F: Future> Future for PollCountingFut<F> {
  type Output = F::Output;

  fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
    // SAFETY: `inner` is structurally pinned inside `PollCountingFut`.
    let this = unsafe { self.get_unchecked_mut() };
    if this.track {
      this.cnt.set(this.cnt.get() + 1);
    }
    // SAFETY: `inner` stays pinned at the same location for its lifetime.
    unsafe { Pin::new_unchecked(&mut this.inner) }.poll(cx)
  }
}

struct CountingTcpDriver {
  inner: Rc<MockDriver>,
  next_conn_id: Cell<usize>,
  idle_limit: usize,
  idle_recv_polls: Rc<Cell<usize>>,
}

impl CountingTcpDriver {
  fn new(inner: Rc<MockDriver>, idle_limit: usize) -> Rc<Self> {
    Rc::new(Self {
      inner,
      next_conn_id: Cell::new(0),
      idle_limit,
      idle_recv_polls: Rc::new(Cell::new(0)),
    })
  }
}

impl IoDriver for CountingTcpDriver {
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

impl NetDriver for CountingTcpDriver {
  type UnboundSock = CountingUnbound;
  type Sock = CountingSock;
  type BufPool = <MockDriver as NetDriver>::BufPool;
  type ManagedBuf = <MockDriver as NetDriver>::ManagedBuf;

  fn sock_open(&self, domain: Domain, ty: SockType, cfg: &SockCfg) -> IoResult<Self::UnboundSock> {
    Ok(CountingUnbound {
      inner: self.inner.sock_open(domain, ty, cfg)?,
      conn_id: None,
    })
  }

  fn sock_adopt(&self, unbound: Self::UnboundSock) -> IoResult<Self::Sock> {
    Ok(CountingSock {
      inner: self.inner.sock_adopt(unbound.inner)?,
      conn_id: unbound.conn_id,
    })
  }

  fn buf_pool_new(&self, buf_cap: u16, buf_len: u32) -> IoResult<Self::BufPool> {
    self.inner.buf_pool_new(buf_cap, buf_len)
  }

  fn buf_acquire(&self, pool: &Self::BufPool) -> IoResult<Self::ManagedBuf> {
    self.inner.buf_acquire(pool)
  }

  fn sock_close<'a>(&'a self, sock: Self::Sock) -> impl Future<Output = IoResult<()>> + use<'a> {
    self.inner.sock_close(sock.inner)
  }

  fn sock_drop(&self, sock: Self::Sock) {
    self.inner.sock_drop(sock.inner);
  }
}

impl TcpDriver for CountingTcpDriver {
  fn tcp_bind(&self, sock: &Self::Sock, addr: SocketAddr) -> IoResult<()> {
    self.inner.tcp_bind(&sock.inner, addr)
  }

  fn tcp_listen(&self, sock: &Self::Sock, backlog: i32) -> IoResult<()> {
    self.inner.tcp_listen(&sock.inner, backlog)
  }

  fn tcp_local_addr(&self, sock: &Self::Sock) -> IoResult<SocketAddr> {
    self.inner.tcp_local_addr(&sock.inner)
  }

  fn tcp_peer_addr(&self, sock: &Self::Sock) -> IoResult<SocketAddr> {
    self.inner.tcp_peer_addr(&sock.inner)
  }

  fn tcp_set_nodelay(&self, sock: &Self::Sock, nodelay: bool) -> IoResult<()> {
    self.inner.tcp_set_nodelay(&sock.inner, nodelay)
  }

  async fn tcp_accept_unbound(
    &self,
    listener: &Self::Sock,
  ) -> IoResult<(Self::UnboundSock, SocketAddr)> {
    let (inner, peer) = self.inner.tcp_accept_unbound(&listener.inner).await?;
    let id = self.next_conn_id.get();
    self.next_conn_id.set(id + 1);
    Ok((
      CountingUnbound {
        inner,
        conn_id: Some(id),
      },
      peer,
    ))
  }

  fn tcp_connect<'a>(
    &'a self,
    sock: &'a Self::Sock,
    addr: SocketAddr,
  ) -> impl Future<Output = IoResult<()>> + use<'a> {
    self.inner.tcp_connect(&sock.inner, addr)
  }

  fn tcp_connect_with<'a, B: IoBuf>(
    &'a self,
    sock: &'a Self::Sock,
    addr: SocketAddr,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_connect_with(&sock.inner, addr, buf)
  }

  fn tcp_recv<'a, B: IoBufMut>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    let track = sock.conn_id.is_some_and(|id| id < self.idle_limit);
    PollCountingFut {
      inner: self.inner.tcp_recv(&sock.inner, buf),
      cnt: Rc::clone(&self.idle_recv_polls),
      track,
    }
  }

  fn tcp_recv_managed<'a>(
    &'a self,
    sock: &'a Self::Sock,
    pool: &'a Self::BufPool,
  ) -> impl Future<Output = IoResult<Self::ManagedBuf>> + use<'a> {
    self.inner.tcp_recv_managed(&sock.inner, pool)
  }

  fn tcp_recv_vec<'a, B: IoVecBufMut>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_recv_vec(&sock.inner, buf)
  }

  fn tcp_send<'a, B: IoBuf>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_send(&sock.inner, buf)
  }

  fn tcp_send_zc<'a, B: IoBuf>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_send_zc(&sock.inner, buf)
  }

  fn tcp_send_vec<'a, B: IoVecBuf>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_send_vec(&sock.inner, buf)
  }

  fn tcp_shutdown<'a>(
    &'a self,
    sock: &'a Self::Sock,
    how: Shutdown,
  ) -> impl Future<Output = IoResult<()>> + use<'a> {
    self.inner.tcp_shutdown(&sock.inner, how)
  }

  fn tcp_readable<'a>(
    &'a self,
    sock: &'a Self::Sock,
  ) -> impl Future<Output = IoResult<()>> + use<'a> {
    self.inner.tcp_readable(&sock.inner)
  }
}

#[test]
fn tcp_server_1000_idle_connections_zero_redundant_polls_during_active_query() {
  const IDLE_CNT: usize = 1000;
  let (mock, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&mock));
  let srv_driver = CountingTcpDriver::new(Rc::clone(&mock), IDLE_CNT);
  let srv_core = NetCore::new(Rc::clone(&srv_driver));
  let cli_core = NetCore::new(Rc::clone(&mock));

  exec.block_on(async {
    let listener = TcpListener::bind(srv_core, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
      .expect("bind listener");
    let addr = listener.local_addr().expect("listener addr");
    let stop = AbortSource::new();
    let srv_stop = stop.token();
    let srv_task = spawn_local(async move {
      DnsServer::serve_tcp(
        listener,
        &MultiHostZone,
        DnsServerCfg {
          tcp_idle_timeout: Duration::from_secs(30),
          max_tcp_conns: IDLE_CNT + 16,
          ..DnsServerCfg::default()
        },
        &srv_stop,
      )
      .await
    });

    // Establish 1000 idle connections and wait until all are accepted and parked.
    let mut idle_li = Vec::with_capacity(IDLE_CNT);
    for _ in 0..IDLE_CNT {
      idle_li.push(
        TcpStream::connect(cli_core.clone(), addr)
          .await
          .expect("connect idle"),
      );
    }
    for _ in 0..16 {
      yield_now().await;
    }
    assert_eq!(srv_driver.next_conn_id.get(), IDLE_CNT);

    // Reset idle-poll counter, then connect a 1001st query client and run two queries.
    srv_driver.idle_recv_polls.set(0);
    let mut active = TcpStream::connect(cli_core.clone(), addr)
      .await
      .expect("connect active query client");
    for (qid, host, octet) in [(0x4001, "a.example", 1), (0x4002, "b.example", 2)] {
      let resp = send_tcp_dns_query(&mut active, qid, host).await;
      let parsed = decode_reply(&resp, qid, host, AddrQType::A).expect("decode reply");
      assert_eq!(
        parsed.addr_li.as_slice(),
        &[IpAddr::V4(Ipv4Addr::new(10, 0, 0, octet))]
      );
    }
    drop(active);
    for _ in 0..8 {
      yield_now().await;
    }
    assert_eq!(
      srv_driver.idle_recv_polls.get(),
      0,
      "1000 idle connections must receive zero redundant polls during active query"
    );

    stop.abort();
    timeout(Duration::from_secs(1), srv_task)
      .await
      .expect("serve_tcp must cancel 1000 idle connections promptly on abort")
      .expect("serve_tcp task must join without panic")
      .expect("serve_tcp exits cleanly on abort");
    drop(idle_li);
  });
}

struct BlockingWakeZone;

impl DnsZoneSpi for BlockingWakeZone {
  type Err = &'static str;

  async fn lookup(&self, req: &DnsQuery<'_>) -> Result<DnsZoneReply, Self::Err> {
    let mut job = pin!(None);
    poll_fn(|cx| {
      if job.is_none() {
        let waker = cx.waker().clone();
        job.set(Some(spawn_blocking(move || {
          thread::sleep(Duration::from_millis(2));
          let cloned = waker.clone();
          cloned.wake_by_ref();
          drop(cloned);
          waker.wake();
        })));
      }
      if let Some(handle) = job.as_mut().as_pin_mut() {
        handle.poll(cx).map(|res| {
          let _ = res;
        })
      } else {
        Poll::Ready(())
      }
    })
    .await;
    Ok(DnsZoneReply::noerror(
      true,
      vec![ResourceRecord {
        name: req.name_norm.to_owned(),
        rclass: CLASS_IN,
        ttl: 60,
        rdata: RData::A([10, 0, 0, 99]),
      }],
    ))
  }
}

#[test]
fn tcp_server_cross_thread_blocking_zone_wakeup() {
  const CLIENT_CNT: usize = 4;
  let (exec, core) = setup();
  exec.block_on(async {
    let listener = TcpListener::bind(core.clone(), SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
      .expect("bind listener");
    let addr = listener.local_addr().expect("listener addr");
    let stop = AbortSource::new();
    let srv_stop = stop.token();
    let srv_task = spawn_local(async move {
      DnsServer::serve_tcp(
        listener,
        &BlockingWakeZone,
        DnsServerCfg {
          tcp_idle_timeout: Duration::from_secs(10),
          max_tcp_conns: 16,
          ..DnsServerCfg::default()
        },
        &srv_stop,
      )
      .await
    });

    let mut client_tasks = Vec::with_capacity(CLIENT_CNT);
    for idx in 0..CLIENT_CNT {
      let cli_core = core.clone();
      client_tasks.push(spawn_local(async move {
        let mut stream = TcpStream::connect(cli_core, addr)
          .await
          .expect("connect blocking zone client");
        for q in 0..2u16 {
          let id = 0x5000 + (idx as u16) * 16 + q;
          let resp = send_tcp_dns_query(&mut stream, id, "blocking.example").await;
          let parsed =
            decode_reply(&resp, id, "blocking.example", AddrQType::A).expect("decode reply");
          assert_eq!(
            parsed.addr_li.as_slice(),
            &[IpAddr::V4(Ipv4Addr::new(10, 0, 0, 99))]
          );
        }
      }));
    }

    for task in client_tasks {
      timeout(Duration::from_secs(5), task)
        .await
        .expect("cross-thread zone wakeup must finish promptly")
        .expect("client task must join cleanly");
    }

    stop.abort();
    timeout(Duration::from_secs(1), srv_task)
      .await
      .expect("serve_tcp must exit cleanly on abort")
      .expect("serve_tcp task must join without panic")
      .expect("serve_tcp exits cleanly");
  });
}

struct SelectiveHangZone {
  entered_hang: Rc<Cell<bool>>,
}

impl DnsZoneSpi for SelectiveHangZone {
  type Err = &'static str;

  async fn lookup(&self, req: &DnsQuery<'_>) -> Result<DnsZoneReply, Self::Err> {
    if req.name_norm == "hang.example" {
      self.entered_hang.set(true);
      pending::<()>().await;
    }
    Ok(DnsZoneReply::noerror(
      true,
      vec![ResourceRecord {
        name: req.name_norm.to_owned(),
        rclass: CLASS_IN,
        ttl: 60,
        rdata: RData::A([10, 0, 0, 42]),
      }],
    ))
  }
}

#[test]
fn tcp_server_hung_zone_times_out_servfail_and_exits_on_stop() {
  let (exec, core) = setup();
  exec.block_on(async {
    let listener = TcpListener::bind(core.clone(), SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
      .expect("bind listener");
    let addr = listener.local_addr().expect("listener addr");
    let stop = AbortSource::new();
    let srv_stop = stop.token();
    let entered_hang = Rc::new(Cell::new(false));
    let zone = SelectiveHangZone {
      entered_hang: Rc::clone(&entered_hang),
    };
    let srv_task = spawn_local(async move {
      DnsServer::serve_tcp(
        listener,
        &zone,
        DnsServerCfg {
          lookup_timeout: Duration::from_millis(40),
          tcp_idle_timeout: Duration::from_secs(30),
          max_tcp_conns: 8,
          ..DnsServerCfg::default()
        },
        &srv_stop,
      )
      .await
    });

    // 1. Stalled lookup times out with SERVFAIL and does not block subsequent normal queries.
    let mut stream = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect tcp");
    let fail_wire = timeout(
      Duration::from_millis(500),
      send_tcp_dns_query(&mut stream, 0x7101, "hang.example"),
    )
    .await
    .expect("hung zone lookup must time out instead of stalling");
    let fail_msg = Message::decode(&fail_wire).expect("decode servfail");
    assert_eq!(fail_msg.header.id, 0x7101);
    assert_eq!(fail_msg.header.rcode(), Some(RCode::ServFail));

    let ok_wire = timeout(
      Duration::from_millis(500),
      send_tcp_dns_query(&mut stream, 0x7102, "ok.example"),
    )
    .await
    .expect("subsequent normal query must succeed");
    let ok_reply = decode_reply(&ok_wire, 0x7102, "ok.example", AddrQType::A).expect("decode ok");
    assert_eq!(
      ok_reply.addr_li.as_slice(),
      &[IpAddr::V4(Ipv4Addr::new(10, 0, 0, 42))]
    );

    // 2. While another query is actively pending inside zone.lookup, aborting stop exits promptly.
    entered_hang.set(false);
    let mut hang_stream = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect hang_stream");
    let mut wire = LocalBufMut::with_cap(128);
    let wire_len = encode_query(&mut wire, 0x7103, "hang.example", AddrQType::A).expect("encode");
    let mut frame = LocalBufMut::with_cap(2 + wire_len);
    frame.put_slice(&(wire_len as u16).to_be_bytes());
    frame.put_slice(wire.as_slice());
    let (wres, _) = hang_stream.write_all(frame.freeze()).await;
    wres.expect("write hang query");

    for _ in 0..50 {
      if entered_hang.get() {
        break;
      }
      sleep(Duration::from_millis(1)).await;
    }
    assert!(entered_hang.get(), "zone.lookup must have started");

    stop.abort();
    timeout(Duration::from_millis(200), srv_task)
      .await
      .expect("serve_tcp must exit promptly on abort even with pending zone lookup")
      .expect("serve_tcp task must join without panic")
      .expect("serve_tcp exits cleanly");
    drop((stream, hang_stream));
  });
}
