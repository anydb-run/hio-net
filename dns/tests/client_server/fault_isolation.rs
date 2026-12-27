use core::{
  cell::{Cell, RefCell},
  future::Future,
  time::Duration,
};
use std::{collections::VecDeque, net::SocketAddr, rc::Rc};

#[cfg(feature = "tcp")]
use dns_wire::{CLASS_IN, Header, Message, Question, decode_tcp_frame_len, encode_tcp_frame};
use dns_wire::{QType, RData};
#[cfg(feature = "tcp")]
use hio_buf::{LocalBuf, LocalBufMut, ReadRentExt, WriteRentExt};
#[cfg(feature = "tcp")]
use hio_dns::DnsError;
use hio_dns::{DnsClient, DnsServer, DnsServerCfg, QueryMode};
use hio_exec::{Executor, spawn_local};
#[cfg(feature = "tcp")]
use hio_exec::{now_ns, timeout};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_sync::AbortSource;
#[cfg(feature = "tcp")]
use hio_sync::Notify;
#[cfg(feature = "tcp")]
use hio_tcp::{TcpListener, TcpStream};
use hio_trait::{
  BufResult, Cap, Domain, DriverCfg, ErrorKind, IoBuf, IoBufMut, IoDriver, IoError, IoResult,
  NetDriver, SockCfg, SockType, UdpBatch, UdpBatchMut, UdpDriver, UdpPktMeta,
};
#[cfg(feature = "tcp")]
use hio_trait::{IoVecBuf, IoVecBufMut, Shutdown, TcpDriver};
use hio_udp::UdpSock;

use super::TestZone;

struct FaultSock {
  inner: <MockDriver as NetDriver>::Sock,
  #[cfg(feature = "tcp")]
  recv_err: Cell<Option<IoError>>,
  #[cfg(feature = "tcp")]
  send_err: Cell<Option<IoError>>,
}

struct FaultUnbound {
  inner: <MockDriver as NetDriver>::UnboundSock,
  #[cfg(feature = "tcp")]
  recv_err: Option<IoError>,
  #[cfg(feature = "tcp")]
  send_err: Option<IoError>,
}

#[cfg(feature = "tcp")]
struct ConnFault {
  recv_err: Option<IoError>,
  send_err: Option<IoError>,
}

struct FaultDnsDriver {
  inner: Rc<MockDriver>,
  #[cfg(feature = "tcp")]
  accept_err_li: RefCell<VecDeque<IoError>>,
  #[cfg(feature = "tcp")]
  conn_fault_li: RefCell<VecDeque<ConnFault>>,
  #[cfg(feature = "tcp")]
  fault_done: Rc<Notify>,
  udp_send_err_li: RefCell<VecDeque<IoError>>,
}

impl FaultDnsDriver {
  fn new(inner: Rc<MockDriver>) -> Rc<Self> {
    Rc::new(Self {
      inner,
      #[cfg(feature = "tcp")]
      accept_err_li: RefCell::new(VecDeque::new()),
      #[cfg(feature = "tcp")]
      conn_fault_li: RefCell::new(VecDeque::new()),
      #[cfg(feature = "tcp")]
      fault_done: Rc::new(Notify::new()),
      udp_send_err_li: RefCell::new(VecDeque::new()),
    })
  }
}

impl IoDriver for FaultDnsDriver {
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

impl NetDriver for FaultDnsDriver {
  type UnboundSock = FaultUnbound;
  type Sock = FaultSock;
  type BufPool = <MockDriver as NetDriver>::BufPool;
  type ManagedBuf = <MockDriver as NetDriver>::ManagedBuf;

  fn sock_open(&self, domain: Domain, ty: SockType, cfg: &SockCfg) -> IoResult<Self::UnboundSock> {
    Ok(FaultUnbound {
      inner: self.inner.sock_open(domain, ty, cfg)?,
      #[cfg(feature = "tcp")]
      recv_err: None,
      #[cfg(feature = "tcp")]
      send_err: None,
    })
  }

  fn sock_adopt(&self, unbound: Self::UnboundSock) -> IoResult<Self::Sock> {
    Ok(FaultSock {
      inner: self.inner.sock_adopt(unbound.inner)?,
      #[cfg(feature = "tcp")]
      recv_err: Cell::new(unbound.recv_err),
      #[cfg(feature = "tcp")]
      send_err: Cell::new(unbound.send_err),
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

impl UdpDriver for FaultDnsDriver {
  fn udp_bind(&self, sock: &Self::Sock, addr: SocketAddr) -> IoResult<()> {
    self.inner.udp_bind(&sock.inner, addr)
  }

  fn udp_connect(&self, sock: &Self::Sock, addr: SocketAddr) -> IoResult<()> {
    self.inner.udp_connect(&sock.inner, addr)
  }

  fn udp_local_addr(&self, sock: &Self::Sock) -> IoResult<SocketAddr> {
    self.inner.udp_local_addr(&sock.inner)
  }

  fn set_gro(&self, sock: &Self::Sock, enabled: bool) -> IoResult<()> {
    self.inner.set_gro(&sock.inner, enabled)
  }

  fn gso_max_seg(&self, sock: &Self::Sock) -> u16 {
    self.inner.gso_max_seg(&sock.inner)
  }

  fn set_tos_ecn(&self, sock: &Self::Sock, tos: u8) -> IoResult<()> {
    self.inner.set_tos_ecn(&sock.inner, tos)
  }

  fn udp_recv_from<'a, B: IoBufMut>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<(usize, SocketAddr), B>> + use<'a, B> {
    self.inner.udp_recv_from(&sock.inner, buf)
  }

  fn udp_recv_connected<'a, B: IoBufMut>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.udp_recv_connected(&sock.inner, buf)
  }

  fn udp_send_to<'a, B: IoBuf>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
    addr: SocketAddr,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    let injected = self.udp_send_err_li.borrow_mut().pop_front();
    async move {
      if let Some(err) = injected {
        return (Err(err), buf);
      }
      self.inner.udp_send_to(&sock.inner, buf, addr).await
    }
  }

  fn udp_recv_batch<'a, B: UdpBatchMut>(
    &'a self,
    sock: &'a Self::Sock,
    batch: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.udp_recv_batch(&sock.inner, batch)
  }

  fn udp_send_batch<'a, B: UdpBatch>(
    &'a self,
    sock: &'a Self::Sock,
    batch: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.udp_send_batch(&sock.inner, batch)
  }

  fn udp_send_gso<'a, B: IoBuf>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
    addr: SocketAddr,
    seg_size: u16,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.udp_send_gso(&sock.inner, buf, addr, seg_size)
  }

  fn try_recv_from(
    &self,
    sock: &Self::Sock,
    buf: &mut [u8],
  ) -> Option<IoResult<(usize, SocketAddr)>> {
    self.inner.try_recv_from(&sock.inner, buf)
  }

  fn try_recv_connected(&self, sock: &Self::Sock, buf: &mut [u8]) -> Option<IoResult<usize>> {
    self.inner.try_recv_connected(&sock.inner, buf)
  }

  fn try_send_to(
    &self,
    sock: &Self::Sock,
    buf: &[u8],
    addr: SocketAddr,
  ) -> Option<IoResult<usize>> {
    if let Some(err) = self.udp_send_err_li.borrow_mut().pop_front() {
      return Some(Err(err));
    }
    self.inner.try_send_to(&sock.inner, buf, addr)
  }

  fn try_recv_batch(
    &self,
    sock: &Self::Sock,
    buf_li: &mut [&mut [u8]],
    meta_li: &mut [UdpPktMeta],
  ) -> Option<IoResult<usize>> {
    self.inner.try_recv_batch(&sock.inner, buf_li, meta_li)
  }

  fn try_send_batch(
    &self,
    sock: &Self::Sock,
    pkt_li: &[&[u8]],
    addr_li: &[SocketAddr],
  ) -> Option<IoResult<usize>> {
    self.inner.try_send_batch(&sock.inner, pkt_li, addr_li)
  }

  fn try_send_gso(
    &self,
    sock: &Self::Sock,
    seg_li: &[&[u8]],
    addr: SocketAddr,
    seg_size: u16,
  ) -> Option<IoResult<usize>> {
    self.inner.try_send_gso(&sock.inner, seg_li, addr, seg_size)
  }
}

#[cfg(feature = "tcp")]
impl TcpDriver for FaultDnsDriver {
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

  fn tcp_accept_unbound<'a>(
    &'a self,
    listener: &'a Self::Sock,
  ) -> impl Future<Output = IoResult<(Self::UnboundSock, SocketAddr)>> + use<'a> {
    let accept_err = self.accept_err_li.borrow_mut().pop_front();
    async move {
      if let Some(err) = accept_err {
        return Err(err);
      }
      let (inner, peer) = self.inner.tcp_accept_unbound(&listener.inner).await?;
      let ConnFault { recv_err, send_err } =
        self
          .conn_fault_li
          .borrow_mut()
          .pop_front()
          .unwrap_or(ConnFault {
            recv_err: None,
            send_err: None,
          });
      Ok((
        FaultUnbound {
          inner,
          recv_err,
          send_err,
        },
        peer,
      ))
    }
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
    let injected = sock.recv_err.take();
    async move {
      if let Some(err) = injected {
        self.fault_done.notify_one();
        return (Err(err), buf);
      }
      self.inner.tcp_recv(&sock.inner, buf).await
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
    let injected = sock.send_err.take();
    async move {
      if let Some(err) = injected {
        self.fault_done.notify_one();
        return (Err(err), buf);
      }
      self.inner.tcp_send(&sock.inner, buf).await
    }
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

#[cfg(feature = "tcp")]
async fn tcp_query_with_driver<D: TcpDriver>(
  stream: &mut TcpStream<D>,
  id: u16,
  qname: &str,
  qtype: QType,
) -> Message {
  let mut hdr = Header {
    id,
    flags: 0,
    qdcount: 1,
    ancount: 0,
    nscount: 0,
    arcount: 0,
  };
  hdr.set_rd(true);
  let msg = Message {
    header: hdr,
    question_li: vec![Question {
      name: qname.to_owned(),
      qtype: qtype.code(),
      qclass: CLASS_IN,
    }],
    answer_li: Vec::new(),
    authority_li: Vec::new(),
    additional_li: Vec::new(),
  };
  let wire = msg.encode().expect("encode tcp query");
  let frame: LocalBuf = encode_tcp_frame(&wire).expect("encode tcp frame").into();
  let (wres, back) = stream.write_all(frame).await;
  let _ = LocalBuf::try_into_mut(back);
  wres.expect("write tcp frame");

  let (rlen, len_buf) = stream.read_exact(LocalBufMut::with_cap(2)).await;
  rlen.expect("read tcp reply len");
  let body_len = decode_tcp_frame_len(len_buf.as_slice()).expect("decode reply len");
  let (rbody, body_buf) = stream.read_exact(LocalBufMut::with_cap(body_len)).await;
  rbody.expect("read tcp reply body");
  Message::decode(body_buf.as_slice()).expect("decode tcp reply")
}

#[cfg(feature = "tcp")]
#[test]
fn hp3_01_tcp_server_isolates_arbitrary_single_connection_io_errors() {
  let (mock, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&mock));
  exec.block_on(async {
    let fault = FaultDnsDriver::new(Rc::clone(&mock));
    let srv_core = NetCore::new(Rc::clone(&fault));
    let cli_core = NetCore::new(Rc::clone(&mock));

    let addr = SocketAddr::from(([127, 0, 0, 1], 53061));
    let listener = TcpListener::bind(srv_core.clone(), addr).expect("bind tcp");
    let abort = AbortSource::new();
    let zone = TestZone {
      lookup_cnt: Rc::new(Cell::new(0)),
      any_called: Rc::new(Cell::new(false)),
      version: Rc::new(Cell::new(0)),
    };
    let token = abort.token();
    let srv_task = spawn_local(async move {
      DnsServer::<FaultDnsDriver, TestZone>::serve_tcp(
        listener,
        &zone,
        DnsServerCfg::default(),
        &token,
      )
      .await
    });

    // Connection #1 stays open and healthy throughout every faulted peer connection.
    let mut healthy = TcpStream::connect(cli_core.clone(), addr)
      .await
      .expect("healthy connect");
    let r1 = tcp_query_with_driver(&mut healthy, 0x6101, "all.example", QType::A).await;
    assert_eq!(r1.header.id, 0x6101);

    // Inject non-allowlisted single-connection read & write errors on subsequent connections.
    for (recv_err, send_err) in [
      (Some(IoError::new(ErrorKind::NotConnected)), None),
      (Some(IoError::new(ErrorKind::ConnectionRefused)), None),
      (None, Some(IoError::new(ErrorKind::HostUnreachable))),
      (Some(IoError::from_os(ErrorKind::Other, 71)), None),
    ] {
      fault
        .conn_fault_li
        .borrow_mut()
        .push_back(ConnFault { recv_err, send_err });
      let mut bad = TcpStream::connect(cli_core.clone(), addr)
        .await
        .expect("faulted client connect");
      if send_err.is_some() {
        let _ = bad
          .write_all(
            encode_tcp_frame(
              &Message {
                header: Header {
                  id: 0x6199,
                  flags: 0x0100,
                  qdcount: 1,
                  ancount: 0,
                  nscount: 0,
                  arcount: 0,
                },
                question_li: vec![Question {
                  name: "all.example".to_owned(),
                  qtype: QType::A.code(),
                  qclass: CLASS_IN,
                }],
                answer_li: Vec::new(),
                authority_li: Vec::new(),
                additional_li: Vec::new(),
              }
              .encode()
              .expect("encode"),
            )
            .expect("frame"),
          )
          .await;
        let (rres, _) = bad.read_exact(LocalBufMut::with_cap(2)).await;
        assert!(rres.is_err());
      }
      fault.fault_done.notified().await;
    }

    // Existing healthy connection AND a brand-new connection both still work!
    let r1_after = timeout(
      Duration::from_millis(200),
      tcp_query_with_driver(&mut healthy, 0x6102, "all.example", QType::A),
    )
    .await
    .expect("healthy connection must remain alive");
    assert_eq!(r1_after.header.id, 0x6102);

    let mut fresh = TcpStream::connect(cli_core, addr)
      .await
      .expect("fresh connect after faulted connections");
    let r_fresh = timeout(
      Duration::from_millis(200),
      tcp_query_with_driver(&mut fresh, 0x6103, "all.example", QType::A),
    )
    .await
    .expect("fresh connection must succeed");
    assert_eq!(r_fresh.header.id, 0x6103);

    abort.abort();
    srv_task
      .await
      .expect("join serve_tcp")
      .expect("clean shutdown");
  });
}

#[test]
fn hp3_01_udp_server_drops_single_reply_send_error_and_continues() {
  let (mock, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&mock));
  exec.block_on(async {
    let fault = FaultDnsDriver::new(Rc::clone(&mock));
    let srv_core = NetCore::new(Rc::clone(&fault));
    let cli_core = NetCore::new(Rc::clone(&mock));

    let sock = UdpSock::bind(srv_core, SocketAddr::from(([127, 0, 0, 1], 53062))).expect("bind");
    let addr = sock.local_addr().expect("addr");
    let abort = AbortSource::new();
    let token = abort.token();
    let zone = TestZone {
      lookup_cnt: Rc::new(Cell::new(0)),
      any_called: Rc::new(Cell::new(false)),
      version: Rc::new(Cell::new(0)),
    };
    let srv_task = spawn_local(async move {
      DnsServer::<FaultDnsDriver, TestZone>::serve_udp(sock, &zone, DnsServerCfg::default(), &token)
        .await
    });

    // Inject non-allowlisted UDP send_to failures (PermissionDenied & ENOBUFS).
    fault
      .udp_send_err_li
      .borrow_mut()
      .push_back(IoError::new(ErrorKind::PermissionDenied));
    fault
      .udp_send_err_li
      .borrow_mut()
      .push_back(IoError::from_os(ErrorKind::Other, 105));

    let client = DnsClient::new(cli_core, Duration::from_millis(25));
    assert!(
      client
        .query_udp_at(addr, "all.example", QType::A, QueryMode::Cached)
        .await
        .is_err(),
      "1st query reply dropped by PermissionDenied"
    );
    assert!(
      client
        .query_udp_at(addr, "all.example", QType::A, QueryMode::Cached)
        .await
        .is_err(),
      "2nd query reply dropped by ENOBUFS"
    );

    // 3rd query succeeds, proving serve_udp did not terminate on send_to errors.
    let client_ok = DnsClient::new(NetCore::new(mock), Duration::from_millis(200));
    let reply = client_ok
      .query_udp_at(addr, "all.example", QType::A, QueryMode::Cached)
      .await
      .expect("serve_udp must keep serving after send_to failures");
    assert_eq!(reply.answer_li[0].rdata, RData::A([192, 0, 2, 10]));

    abort.abort();
    srv_task
      .await
      .expect("join serve_udp")
      .expect("clean shutdown");
  });
}

#[cfg(feature = "tcp")]
#[test]
fn hp3_02_tcp_server_exits_immediately_on_enotsock_accept_error() {
  let (mock, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&mock));
  exec.block_on(async {
    let fault = FaultDnsDriver::new(Rc::clone(&mock));
    let srv_core = NetCore::new(Rc::clone(&fault));
    let addr = SocketAddr::from(([127, 0, 0, 1], 53063));
    let listener = TcpListener::bind(srv_core, addr).expect("bind tcp");
    let abort = AbortSource::new();
    let token = abort.token();
    let zone = TestZone {
      lookup_cnt: Rc::new(Cell::new(0)),
      any_called: Rc::new(Cell::new(false)),
      version: Rc::new(Cell::new(0)),
    };

    #[cfg(any(target_os = "linux", target_os = "android"))]
    const ENOTSOCK_CODE: i32 = 88;
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    const ENOTSOCK_CODE: i32 = 38;

    fault
      .accept_err_li
      .borrow_mut()
      .push_back(IoError::from_os(ErrorKind::Other, ENOTSOCK_CODE));

    let t0 = now_ns();
    let err = DnsServer::<FaultDnsDriver, TestZone>::serve_tcp(
      listener,
      &zone,
      DnsServerCfg::default(),
      &token,
    )
    .await
    .expect_err("ENOTSOCK accept error must immediately exit serve_tcp");
    let elapsed_ns = now_ns().saturating_sub(t0);
    assert!(
      elapsed_ns < 10_000_000,
      "ENOTSOCK slept or looped instead of exiting immediately ({elapsed_ns}ns)"
    );
    match err {
      DnsError::Io(io_err) => {
        assert_eq!(io_err.kind(), ErrorKind::Other);
        assert_eq!(io_err.raw_os_error(), Some(ENOTSOCK_CODE));
      }
      other => panic!("expected DnsError::Io(ENOTSOCK), got {other:?}"),
    }
  });
}
