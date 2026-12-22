//! Integration tests for `DnsClient`, `DnsServer` and `RrlTable`.

#![cfg(feature = "server")]

use core::{cell::Cell, time::Duration};
use std::{
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  rc::Rc,
};

use dns_wire::{
  CLASS_IN, Header, Message, QType, Question, RCode, RData, ResourceRecord, hinfo_rfc8482,
};
#[cfg(feature = "tcp")]
use dns_wire::{decode_tcp_frame_len, encode_tcp_frame};
use hio_buf::LocalBufMut;
#[cfg(feature = "tcp")]
use hio_buf::{LocalBuf, ReadRentExt, WriteRentExt};
use hio_dns::{
  DnsClient, DnsError, DnsQuery, DnsServer, DnsServerCfg, DnsZoneReply, DnsZoneSpi, QueryMode,
};
use hio_exec::{Executor, sleep, spawn_local, yield_now};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_sync::AbortSource;
#[cfg(feature = "tcp")]
use hio_tcp::{TcpListener, TcpStream};
use hio_trait::DriverCfg;
use hio_udp::UdpSock;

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
