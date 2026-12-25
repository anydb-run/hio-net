//! Integration tests for `DnsClient`, `DnsServer` and `RrlTable`.

#![cfg(feature = "server")]

use core::{
  cell::{Cell, RefCell},
  future::Future,
  time::Duration,
};
use std::{
  alloc::{GlobalAlloc, Layout, System},
  collections::VecDeque,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  rc::Rc,
};

use dns_wire::{CLASS_IN, Header, Message, QType, RCode, RData, ResourceRecord, hinfo_rfc8482};
#[cfg(feature = "tcp")]
use dns_wire::{Question, decode_tcp_frame_len, encode_tcp_frame};
use hio_buf::LocalBufMut;
#[cfg(feature = "tcp")]
use hio_buf::{LocalBuf, ReadRentExt, WriteRentExt};
use hio_dns::{
  DnsClient, DnsError, DnsQuery, DnsServer, DnsServerCfg, DnsZoneReply, DnsZoneSpi, QueryMode,
  RrlTable,
};
use hio_exec::{Executor, sleep, spawn_local, yield_now};
#[cfg(feature = "tcp")]
use hio_exec::{now_ns, timeout};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_sync::AbortSource;
#[cfg(feature = "tcp")]
use hio_tcp::{TcpListener, TcpStream};
#[cfg(feature = "tcp")]
use hio_trait::TcpDriver;
use hio_trait::{
  BufResult, Cap, Domain, DriverCfg, ErrorKind, IoBuf, IoBufMut, IoDriver, IoError, IoResult,
  IoVecBuf, IoVecBufMut, NS_PER_SEC, NetDriver, Shutdown, SockCfg, SockType, UdpBatch, UdpBatchMut,
  UdpDriver, UdpPktMeta,
};
use hio_udp::UdpSock;

/// Thread-local allocation counter proving hot-path operations allocate zero heap memory.
struct CountingAlloc;

thread_local! {
  static ALLOC_CNT: Cell<usize> = const { Cell::new(0) };
}

// SAFETY: forwards every allocation directly to the system allocator after updating the
// calling thread's counter via `try_with` so thread teardown remains panic-free.
unsafe impl GlobalAlloc for CountingAlloc {
  unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
    let _ = ALLOC_CNT.try_with(|c| c.set(c.get() + 1));
    // SAFETY: caller upholds `GlobalAlloc::alloc` layout invariants.
    unsafe { System.alloc(layout) }
  }

  unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
    // SAFETY: caller upholds `GlobalAlloc::dealloc` pointer and layout invariants.
    unsafe { System.dealloc(ptr, layout) };
  }
}

#[global_allocator]
static GLOBAL_ALLOC: CountingAlloc = CountingAlloc;

/// Deterministic executor type over `MockDriver`.
type MockExec = Executor<MockDriver, Rc<MockDriver>>;

/// Creates an isolated mock driver, executor and network core.
fn setup() -> (Rc<MockDriver>, MockExec, NetCore<MockDriver>) {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let core = NetCore::new(Rc::clone(&driver));
  (driver, exec, core)
}

/// Fixed 400-byte DKIM-style TXT payload spanning two DNS character-strings.
fn dkim_txt_bytes() -> Vec<u8> {
  let mut payload = b"v=DKIM1; k=rsa; p=".to_vec();
  while payload.len() < 400 {
    payload.push(b'A' + ((payload.len() % 26) as u8));
  }
  payload.truncate(400);
  payload
}

/// In-memory test zone implementing the `!Send` RPITIT `DnsZoneSpi` contract.
struct TestZone {
  lookup_cnt: Rc<Cell<usize>>,
  any_called: Rc<Cell<bool>>,
  version: Rc<Cell<u8>>,
}

impl DnsZoneSpi for TestZone {
  type Err = &'static str;

  async fn lookup(&self, req: &DnsQuery<'_>) -> Result<DnsZoneReply, Self::Err> {
    if req.qtype == QType::Any {
      self.any_called.set(true);
    }
    self.lookup_cnt.set(self.lookup_cnt.get() + 1);
    let name = req.name_norm.to_owned();
    let rr = |rdata: RData| ResourceRecord {
      name: name.clone(),
      rclass: CLASS_IN,
      ttl: 120,
      rdata,
    };
    let answer_li = match (req.name_norm, req.qtype) {
      ("all.example", QType::A) => {
        let last = if self.version.get() == 0 { 10 } else { 20 };
        vec![rr(RData::A([192, 0, 2, last]))]
      }
      ("all.example", QType::Aaaa) => {
        vec![rr(RData::Aaaa(
          Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1).octets(),
        ))]
      }
      ("all.example", QType::Cname) => vec![rr(RData::Cname("target.example".to_owned()))],
      ("all.example", QType::Txt) => vec![rr(RData::Txt(dkim_txt_bytes()))],
      ("all.example", QType::Mx) => vec![rr(RData::Mx {
        pref: 10,
        exchange: "mail.example".to_owned(),
      })],
      ("all.example", QType::Ns) => vec![rr(RData::Ns("ns1.example".to_owned()))],
      ("all.example", QType::Soa) => vec![rr(RData::Soa {
        mname: "ns1.example".to_owned(),
        rname: "hostmaster.example".to_owned(),
        serial: 2026122201,
        refresh: 3600,
        retry: 600,
        expire: 86400,
        minimum: 300,
      })],
      ("all.example", QType::Ptr) => vec![rr(RData::Ptr("host.example".to_owned()))],
      ("all.example", QType::Caa) => vec![rr(RData::Caa {
        flags: 0,
        tag: "issue".to_owned(),
        value: b"letsencrypt.org".to_vec(),
      })],
      ("all.example", QType::Tlsa) => vec![rr(RData::Tlsa {
        usage: 3,
        selector: 1,
        matching_type: 1,
        data: vec![0xDE, 0xAD, 0xBE, 0xEF],
      })],
      ("all.example", QType::Srv) => vec![rr(RData::Srv {
        prio: 5,
        weight: 20,
        port: 443,
        target: "svc.example".to_owned(),
      })],
      ("all.example", QType::Hinfo) => vec![rr(RData::Hinfo {
        cpu: b"ARM64".to_vec(),
        os: b"LINUX".to_vec(),
      })],
      ("big.example", QType::Txt) => (0..12)
        .map(|idx| {
          let mut chunk = format!("chunk-{idx:02}-").into_bytes();
          chunk.resize(140, b'x');
          rr(RData::Txt(chunk))
        })
        .collect(),
      _ => return Ok(DnsZoneReply::nxdomain(true)),
    };
    Ok(DnsZoneReply::noerror(true, answer_li))
  }
}

/// Spawns `DnsServer::serve_udp` bound on loopback and returns its address and abort source.
fn spawn_udp_zone(
  core: &NetCore<MockDriver>,
  cfg: DnsServerCfg,
  lookup_cnt: Rc<Cell<usize>>,
  any_called: Rc<Cell<bool>>,
  version: Rc<Cell<u8>>,
) -> (SocketAddr, AbortSource) {
  let sock = UdpSock::bind(core.clone(), SocketAddr::from(([127, 0, 0, 1], 0))).expect("bind udp");
  let addr = sock.local_addr().expect("udp local addr");
  let abort = AbortSource::new();
  let token = abort.token();
  let zone = TestZone {
    lookup_cnt,
    any_called,
    version,
  };
  let _task = spawn_local(async move {
    let _ = DnsServer::<MockDriver, TestZone>::serve_udp(sock, &zone, cfg, &token).await;
  });
  (addr, abort)
}

#[test]
fn loopback_all_record_types_and_any_rfc8482() {
  let (_driver, exec, core) = setup();
  let lookup_cnt = Rc::new(Cell::new(0));
  let any_called = Rc::new(Cell::new(false));
  let version = Rc::new(Cell::new(0));
  exec.block_on(async {
    let (addr, abort) = spawn_udp_zone(
      &core,
      DnsServerCfg::default(),
      Rc::clone(&lookup_cnt),
      Rc::clone(&any_called),
      Rc::clone(&version),
    );
    let client = DnsClient::new(core.clone(), Duration::from_secs(1));
    let expected_txt = dkim_txt_bytes();

    let check_li = [
      (QType::A, RData::A([192, 0, 2, 10])),
      (
        QType::Aaaa,
        RData::Aaaa(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1).octets()),
      ),
      (QType::Cname, RData::Cname("target.example".to_owned())),
      (QType::Txt, RData::Txt(expected_txt)),
      (
        QType::Mx,
        RData::Mx {
          pref: 10,
          exchange: "mail.example".to_owned(),
        },
      ),
      (QType::Ns, RData::Ns("ns1.example".to_owned())),
      (
        QType::Soa,
        RData::Soa {
          mname: "ns1.example".to_owned(),
          rname: "hostmaster.example".to_owned(),
          serial: 2026122201,
          refresh: 3600,
          retry: 600,
          expire: 86400,
          minimum: 300,
        },
      ),
      (QType::Ptr, RData::Ptr("host.example".to_owned())),
      (
        QType::Caa,
        RData::Caa {
          flags: 0,
          tag: "issue".to_owned(),
          value: b"letsencrypt.org".to_vec(),
        },
      ),
      (
        QType::Tlsa,
        RData::Tlsa {
          usage: 3,
          selector: 1,
          matching_type: 1,
          data: vec![0xDE, 0xAD, 0xBE, 0xEF],
        },
      ),
      (
        QType::Srv,
        RData::Srv {
          prio: 5,
          weight: 20,
          port: 443,
          target: "svc.example".to_owned(),
        },
      ),
      (
        QType::Hinfo,
        RData::Hinfo {
          cpu: b"ARM64".to_vec(),
          os: b"LINUX".to_vec(),
        },
      ),
    ];

    for (qtype, expected_rdata) in check_li {
      let msg = client
        .query_udp_at(addr, "all.example", qtype, QueryMode::Cached)
        .await
        .expect("query record");
      assert_eq!(msg.header.rcode(), Some(RCode::NoError));
      assert!(msg.header.is_aa());
      assert_eq!(msg.answer_li.len(), 1, "qtype={qtype:?}");
      assert_eq!(msg.answer_li[0].rdata, expected_rdata, "qtype={qtype:?}");
    }

    // RFC 8482 ANY query must be synthesized without calling the zone SPI.
    let any_msg = client
      .query_udp_at(addr, "all.example", QType::Any, QueryMode::DirectNoCache)
      .await
      .expect("query ANY");
    assert!(!any_called.get(), "ANY must not invoke zone lookup");
    assert_eq!(any_msg.answer_li.len(), 1);
    assert_eq!(any_msg.answer_li[0].rdata, hinfo_rfc8482());

    // DirectNoCache bypasses both cache reads and writes.
    let before = lookup_cnt.get();
    version.set(1);
    let direct_msg = client
      .query_udp_at(addr, "all.example", QType::A, QueryMode::DirectNoCache)
      .await
      .expect("direct query");
    assert_eq!(lookup_cnt.get(), before + 1);
    assert_eq!(direct_msg.answer_li[0].rdata, RData::A([192, 0, 2, 20]));

    // Previously cached value remains untouched because DirectNoCache did not write it.
    let cached_msg = client
      .query_udp_at(addr, "all.example", QType::A, QueryMode::Cached)
      .await
      .expect("cached query");
    assert_eq!(lookup_cnt.get(), before + 1);
    assert_eq!(cached_msg.answer_li[0].rdata, RData::A([192, 0, 2, 10]));

    abort.abort();
    yield_now().await;
  });
}

#[cfg(feature = "tcp")]
#[test]
fn udp_truncation_upgrades_to_tcp_and_pipelines() {
  let (_driver, exec, core) = setup();
  let lookup_cnt = Rc::new(Cell::new(0));
  let any_called = Rc::new(Cell::new(false));
  let version = Rc::new(Cell::new(0));
  exec.block_on(async {
    let addr = SocketAddr::from(([127, 0, 0, 1], 53053));
    let udp_sock = UdpSock::bind(core.clone(), addr).expect("bind udp");
    let tcp_listener = TcpListener::bind(core.clone(), addr).expect("bind tcp");
    let abort = AbortSource::new();
    let cfg = DnsServerCfg::default();
    let udp_zone = TestZone {
      lookup_cnt: Rc::clone(&lookup_cnt),
      any_called: Rc::clone(&any_called),
      version: Rc::clone(&version),
    };
    let tcp_zone = TestZone {
      lookup_cnt: Rc::clone(&lookup_cnt),
      any_called: Rc::clone(&any_called),
      version: Rc::clone(&version),
    };
    let udp_token = abort.token();
    let tcp_token = abort.token();
    let _udp_task = spawn_local(async move {
      let _ =
        DnsServer::<MockDriver, TestZone>::serve_udp(udp_sock, &udp_zone, cfg, &udp_token).await;
    });
    let _tcp_task = spawn_local(async move {
      let _ =
        DnsServer::<MockDriver, TestZone>::serve_tcp(tcp_listener, &tcp_zone, cfg, &tcp_token)
          .await;
    });

    let client = DnsClient::new(core.clone(), Duration::from_secs(1));
    let full = client
      .query_at(addr, "big.example", QType::Txt, QueryMode::DirectNoCache)
      .await
      .expect("auto tcp upgrade");
    assert!(!full.header.is_tc());
    assert_eq!(full.answer_li.len(), 12);
    // One lookup on UDP (truncated) and one retry lookup on TCP.
    assert_eq!(lookup_cnt.get(), 2);

    // Send two pipelined DNS-over-TCP queries on a single stream.
    let mut stream = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect tcp");
    let mut batch = Vec::new();
    for (id, qtype) in [(0x1111u16, QType::A), (0x2222u16, QType::Mx)] {
      let msg = Message {
        header: Header {
          id,
          flags: 0x0100,
          qdcount: 1,
          ..Header::default()
        },
        question_li: vec![Question {
          name: "all.example".to_owned(),
          qtype: qtype.code(),
          qclass: CLASS_IN,
        }],
        ..Message::default()
      };
      let wire = msg.encode().expect("encode query");
      batch.extend_from_slice(&encode_tcp_frame(&wire).expect("frame query"));
    }
    let mut tx = LocalBufMut::with_cap(batch.len());
    tx.put_slice(&batch);
    let (res, back) = stream.write_all(tx.freeze()).await;
    let _ = LocalBuf::try_into_mut(back);
    res.expect("write pipeline");

    let mut id_li = Vec::new();
    for _ in 0..2 {
      let (res, len_buf) = stream.read_exact(LocalBufMut::with_cap(2)).await;
      res.expect("read frame len");
      let frame_len = decode_tcp_frame_len(len_buf.as_slice()).expect("decode len");
      let (res, body_buf) = stream.read_exact(LocalBufMut::with_cap(frame_len)).await;
      res.expect("read frame body");
      let msg = Message::decode(&body_buf.as_slice()[..frame_len]).expect("decode reply");
      id_li.push(msg.header.id);
    }
    assert_eq!(id_li, vec![0x1111, 0x2222]);

    abort.abort();
    yield_now().await;
  });
}

#[test]
fn rrl_rate_limits_udp_and_resets_next_second() {
  let (_driver, exec, core) = setup();
  let lookup_cnt = Rc::new(Cell::new(0));
  let any_called = Rc::new(Cell::new(false));
  let version = Rc::new(Cell::new(0));
  let cfg = DnsServerCfg {
    rrl_per_sec: 2,
    ..DnsServerCfg::default()
  };
  exec.block_on(async {
    let (addr, abort) = spawn_udp_zone(&core, cfg, lookup_cnt, any_called, version);
    let client = DnsClient::new(core.clone(), Duration::from_millis(200));

    for _ in 0..2 {
      let msg = client
        .query_udp_at(addr, "all.example", QType::A, QueryMode::DirectNoCache)
        .await
        .expect("allowed within rrl");
      assert_eq!(msg.answer_li.len(), 1);
    }

    // Third query within the same 1s window is dropped by RRL and times out.
    let err = client
      .query_udp_at(addr, "all.example", QType::A, QueryMode::DirectNoCache)
      .await
      .expect_err("expected rrl drop");
    assert!(matches!(err, DnsError::Timeout));

    // Next 1s window permits the query again.
    sleep(Duration::from_secs(1)).await;
    let msg = client
      .query_udp_at(addr, "all.example", QType::A, QueryMode::DirectNoCache)
      .await
      .expect("allowed in next second");
    assert_eq!(msg.answer_li.len(), 1);

    abort.abort();
    yield_now().await;
  });
}

#[test]
fn forged_txid_reply_is_rejected() {
  let (_driver, exec, core) = setup();
  let sock = UdpSock::bind(core.clone(), SocketAddr::from(([127, 0, 0, 1], 0))).expect("bind");
  let addr = sock.local_addr().expect("local addr");
  let _spoof = exec.block_on(async {
    let _server = spawn_local(async move {
      let (res, buf) = sock.recv_from(LocalBufMut::with_cap(1500)).await;
      let (n, peer) = res.expect("recv query");
      let req = Message::decode(&buf.as_slice()[..n]).expect("decode req");
      let mut spoof_hdr = Header {
        id: req.header.id.wrapping_add(1),
        flags: 0,
        qdcount: 1,
        ancount: 1,
        ..Header::default()
      };
      spoof_hdr.set_response(true);
      let spoof = Message {
        header: spoof_hdr,
        question_li: req.question_li,
        answer_li: vec![ResourceRecord {
          name: "all.example".to_owned(),
          rclass: CLASS_IN,
          ttl: 60,
          rdata: RData::A(Ipv4Addr::new(198, 51, 100, 9).octets()),
        }],
        authority_li: Vec::new(),
        additional_li: Vec::new(),
      };
      let wire = spoof.encode().expect("encode spoof");
      let mut tx = LocalBufMut::with_cap(wire.len());
      tx.put_slice(&wire);
      let _ = sock.send_to(tx.freeze(), peer).await;
    });

    let client = DnsClient::new(core.clone(), Duration::from_millis(200));
    let err = client
      .query_udp_at(addr, "all.example", QType::A, QueryMode::DirectNoCache)
      .await
      .expect_err("forged txid must be ignored");
    assert!(matches!(err, DnsError::Timeout));
    IpAddr::V4(Ipv4Addr::LOCALHOST)
  });
}

#[cfg(feature = "tcp")]
async fn tcp_query_once(
  stream: &mut TcpStream<MockDriver>,
  id: u16,
  name: &str,
  qtype: QType,
) -> Message {
  let msg = Message {
    header: Header {
      id,
      flags: 0x0100,
      qdcount: 1,
      ..Header::default()
    },
    question_li: vec![Question {
      name: name.to_owned(),
      qtype: qtype.code(),
      qclass: CLASS_IN,
    }],
    ..Message::default()
  };
  let wire = msg.encode().expect("encode query");
  let framed = encode_tcp_frame(&wire).expect("frame query");
  let mut tx = LocalBufMut::with_cap(framed.len());
  tx.put_slice(&framed);
  let (res, back) = stream.write_all(tx.freeze()).await;
  let _ = LocalBuf::try_into_mut(back);
  res.expect("write tcp query");

  let (res, len_buf) = stream.read_exact(LocalBufMut::with_cap(2)).await;
  res.expect("read reply len");
  let frame_len = decode_tcp_frame_len(len_buf.as_slice()).expect("decode reply len");
  let (res, body_buf) = stream.read_exact(LocalBufMut::with_cap(frame_len)).await;
  res.expect("read reply body");
  Message::decode(&body_buf.as_slice()[..frame_len]).expect("decode reply")
}

#[cfg(feature = "tcp")]
#[test]
fn tcp_server_does_not_head_of_line_block_on_idle_client() {
  let (_driver, exec, core) = setup();
  let lookup_cnt = Rc::new(Cell::new(0));
  let any_called = Rc::new(Cell::new(false));
  let version = Rc::new(Cell::new(0));
  exec.block_on(async {
    let addr = SocketAddr::from(([127, 0, 0, 1], 53054));
    let tcp_listener = TcpListener::bind(core.clone(), addr).expect("bind tcp");
    let abort = AbortSource::new();
    let cfg = DnsServerCfg {
      tcp_idle_timeout: Duration::from_secs(10),
      ..DnsServerCfg::default()
    };
    let zone = TestZone {
      lookup_cnt: Rc::clone(&lookup_cnt),
      any_called,
      version,
    };
    let token = abort.token();
    let srv_task = spawn_local(async move {
      DnsServer::<MockDriver, TestZone>::serve_tcp(tcp_listener, &zone, cfg, &token)
        .await
        .expect("serve_tcp");
    });

    // Connection 1 connects and sits completely silent.
    let _idle_conn = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect idle");
    yield_now().await;

    // Connection 2 must be served immediately without waiting for connection 1's 10s idle timeout.
    let start_ns = now_ns();
    let mut active_conn = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect active");
    let reply = timeout(
      Duration::from_millis(200),
      tcp_query_once(&mut active_conn, 0x3333, "all.example", QType::A),
    )
    .await
    .expect("active tcp client must not wait for idle client");
    assert_eq!(reply.header.id, 0x3333);
    assert_eq!(reply.answer_li[0].rdata, RData::A([192, 0, 2, 10]));
    let elapsed_ns = now_ns().saturating_sub(start_ns);
    assert!(
      elapsed_ns < 100_000_000,
      "active tcp client stalled behind idle client (elapsed_ns={elapsed_ns})"
    );

    abort.abort();
    srv_task.await.expect("join serve_tcp");
  });
}

#[cfg(feature = "tcp")]
#[test]
fn tcp_server_enforces_max_tcp_conns_and_resumes_after_release() {
  let (_driver, exec, core) = setup();
  let lookup_cnt = Rc::new(Cell::new(0));
  let any_called = Rc::new(Cell::new(false));
  let version = Rc::new(Cell::new(0));
  exec.block_on(async {
    let addr = SocketAddr::from(([127, 0, 0, 1], 53055));
    let tcp_listener = TcpListener::bind(core.clone(), addr).expect("bind tcp");
    let abort = AbortSource::new();
    let cfg = DnsServerCfg {
      max_tcp_conns: 2,
      tcp_idle_timeout: Duration::from_secs(10),
      ..DnsServerCfg::default()
    };
    let zone = TestZone {
      lookup_cnt: Rc::clone(&lookup_cnt),
      any_called,
      version,
    };
    let token = abort.token();
    let srv_task = spawn_local(async move {
      DnsServer::<MockDriver, TestZone>::serve_tcp(tcp_listener, &zone, cfg, &token)
        .await
        .expect("serve_tcp");
    });

    // Occupy both permitted concurrent TCP slots and verify each is actively served.
    let mut c1 = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect c1");
    let r1 = tcp_query_once(&mut c1, 0x4001, "all.example", QType::A).await;
    assert_eq!(r1.header.id, 0x4001);

    let mut c2 = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect c2");
    let r2 = tcp_query_once(&mut c2, 0x4002, "all.example", QType::A).await;
    assert_eq!(r2.header.id, 0x4002);
    assert_eq!(lookup_cnt.get(), 2);

    // A third client exceeds max_tcp_conns=2 and must wait in backlog until a slot frees.
    let mut c3 = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect c3");
    let msg3 = Message {
      header: Header {
        id: 0x4003,
        flags: 0x0100,
        qdcount: 1,
        ..Header::default()
      },
      question_li: vec![Question {
        name: "all.example".to_owned(),
        qtype: QType::A.code(),
        qclass: CLASS_IN,
      }],
      ..Message::default()
    };
    let framed3 = encode_tcp_frame(&msg3.encode().expect("encode3")).expect("frame3");
    let mut tx3 = LocalBufMut::with_cap(framed3.len());
    tx3.put_slice(&framed3);
    let (wres, back) = c3.write_all(tx3.freeze()).await;
    let _ = LocalBuf::try_into_mut(back);
    wres.expect("write c3");

    sleep(Duration::from_millis(20)).await;
    assert_eq!(
      lookup_cnt.get(),
      2,
      "third connection must not be accepted while max_tcp_conns=2 slots are active"
    );

    // Releasing c1 frees a slot so c3 is accepted and served immediately.
    drop(c1);
    let (res, len_buf) = timeout(
      Duration::from_millis(200),
      c3.read_exact(LocalBufMut::with_cap(2)),
    )
    .await
    .expect("c3 must be accepted after c1 closes");
    res.expect("read c3 len");
    let frame_len = decode_tcp_frame_len(len_buf.as_slice()).expect("decode c3 len");
    let (res, body_buf) = c3.read_exact(LocalBufMut::with_cap(frame_len)).await;
    res.expect("read c3 body");
    let r3 = Message::decode(&body_buf.as_slice()[..frame_len]).expect("decode c3");
    assert_eq!(r3.header.id, 0x4003);
    assert_eq!(r3.answer_li[0].rdata, RData::A([192, 0, 2, 10]));
    assert_eq!(lookup_cnt.get(), 3);

    // Multi-frame reuse on c2 with varied response sizes and clean rejection of oversized frame.
    let r2_big = tcp_query_once(&mut c2, 0x4004, "big.example", QType::Txt).await;
    assert_eq!(r2_big.header.id, 0x4004);
    assert_eq!(r2_big.answer_li.len(), 12);
    let r2_small = tcp_query_once(&mut c2, 0x4005, "all.example", QType::Mx).await;
    assert_eq!(r2_small.header.id, 0x4005);

    let mut bad_tx = LocalBufMut::with_cap(2);
    bad_tx.put_slice(&5000u16.to_be_bytes());
    let (wres, back) = c2.write_all(bad_tx.freeze()).await;
    let _ = LocalBuf::try_into_mut(back);
    wres.expect("write oversized header");
    let (eof_res, _) = timeout(
      Duration::from_millis(200),
      c2.read_exact(LocalBufMut::with_cap(1)),
    )
    .await
    .expect("oversized frame must close connection");
    assert!(eof_res.is_err());

    abort.abort();
    srv_task.await.expect("join serve_tcp");
  });
}

#[cfg(feature = "tcp")]
#[test]
fn tcp_server_survives_transient_accept_errors_and_serves_subsequent_queries() {
  let (driver, exec, core) = setup();
  let lookup_cnt = Rc::new(Cell::new(0));
  let any_called = Rc::new(Cell::new(false));
  let version = Rc::new(Cell::new(0));
  exec.block_on(async {
    let addr = SocketAddr::from(([127, 0, 0, 1], 53056));
    let tcp_listener = TcpListener::bind(core.clone(), addr).expect("bind tcp");
    let abort = AbortSource::new();
    let zone = TestZone {
      lookup_cnt: Rc::clone(&lookup_cnt),
      any_called,
      version,
    };
    let token = abort.token();
    let srv_task = spawn_local(async move {
      DnsServer::<MockDriver, TestZone>::serve_tcp(
        tcp_listener,
        &zone,
        DnsServerCfg::default(),
        &token,
      )
      .await
    });

    // Inject transient accept failures covering immediate retry and OOM backoff.
    driver.inject_accept_err(ErrorKind::ConnectionAborted);
    driver.inject_accept_err(ErrorKind::Interrupted);
    driver.inject_accept_err(ErrorKind::OutOfMemory);
    sleep(Duration::from_millis(25)).await;

    let mut conn = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect after transient accept errors");
    let reply = timeout(
      Duration::from_millis(200),
      tcp_query_once(&mut conn, 0x5101, "all.example", QType::A),
    )
    .await
    .expect("serve_tcp must continue serving after transient accept failures");
    assert_eq!(reply.header.id, 0x5101);
    assert_eq!(reply.answer_li[0].rdata, RData::A([192, 0, 2, 10]));

    abort.abort();
    srv_task
      .await
      .expect("join serve_tcp")
      .expect("serve_tcp exits cleanly on abort");
  });
}

#[cfg(feature = "tcp")]
#[test]
fn tcp_server_propagates_fatal_accept_error() {
  let (driver, exec, core) = setup();
  let lookup_cnt = Rc::new(Cell::new(0));
  let any_called = Rc::new(Cell::new(false));
  let version = Rc::new(Cell::new(0));
  exec.block_on(async {
    let addr = SocketAddr::from(([127, 0, 0, 1], 53057));
    let tcp_listener = TcpListener::bind(core.clone(), addr).expect("bind tcp");
    let abort = AbortSource::new();
    let zone = TestZone {
      lookup_cnt,
      any_called,
      version,
    };
    let token = abort.token();
    driver.inject_accept_err(ErrorKind::InvalidInput);
    let err = DnsServer::<MockDriver, TestZone>::serve_tcp(
      tcp_listener,
      &zone,
      DnsServerCfg::default(),
      &token,
    )
    .await
    .expect_err("fatal accept error must terminate serve_tcp");
    assert!(
      matches!(err, DnsError::Io(ref io_err) if io_err.kind() == ErrorKind::InvalidInput),
      "unexpected error: {err:?}"
    );
  });
}

#[test]
fn rrl_allow_zero_heap_alloc_across_domain_lengths_and_prefix_isolation() {
  let mut table = RrlTable::with_slot_cnt(2, 1024);
  let max_name = "a".repeat(255);
  let v4_a = IpAddr::V4(Ipv4Addr::new(198, 51, 100, 1));
  let v4_a_sibling = IpAddr::V4(Ipv4Addr::new(198, 51, 100, 99));
  let v4_b = IpAddr::V4(Ipv4Addr::new(198, 51, 101, 1));
  let v6_a = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0x1, 0x100, 0, 0, 0, 1));
  let v6_a_sibling = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0x1, 0x1ff, 0, 0, 0, 2));

  let before = ALLOC_CNT.with(Cell::get);
  assert!(table.allow(v4_a, &max_name, QType::Txt.code(), 0, 100));
  assert!(table.allow(v4_a_sibling, &max_name, QType::Txt.code(), 0, 200));
  assert!(!table.allow(v4_a, &max_name, QType::Txt.code(), 0, 300));
  assert!(table.allow(v4_b, &max_name, QType::Txt.code(), 0, 400));
  assert!(table.allow(v4_a, "", QType::Ns.code(), 3, 500));
  assert!(table.allow(v6_a, "sub.example", QType::Aaaa.code(), 0, 600));
  assert!(table.allow(v6_a_sibling, "sub.example", QType::Aaaa.code(), 0, 700));
  assert!(!table.allow(v6_a, "sub.example", QType::Aaaa.code(), 0, 800));
  assert!(table.allow(v4_a, &max_name, QType::Txt.code(), 0, NS_PER_SEC + 100));
  let after = ALLOC_CNT.with(Cell::get);

  assert_eq!(
    before, after,
    "RrlTable::allow must not perform heap allocations on any domain length"
  );
}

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
      sleep(Duration::from_millis(5)).await;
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
