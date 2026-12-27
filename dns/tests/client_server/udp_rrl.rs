use core::{cell::Cell, future::pending, time::Duration};
use std::{
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  rc::Rc,
};

use dns_wire::{
  CLASS_IN, Header, Message, QType, Question, RCode, RData, ResourceRecord, hinfo_rfc8482,
};
use hio_buf::LocalBufMut;
use hio_dns::{
  DnsClient, DnsError, DnsQuery, DnsServer, DnsServerCfg, DnsZoneReply, DnsZoneSpi, MAX_PKT_LEN,
  QueryMode, RrlTable,
};
use hio_exec::{spawn_local, timeout, yield_now};
use hio_mock::MockDriver;
use hio_sync::AbortSource;
use hio_trait::NS_PER_SEC;
use hio_udp::UdpSock;

use super::{ALLOC_CNT, dkim_txt_bytes, setup, spawn_udp_zone};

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

#[test]
fn rrl_rate_limits_udp_and_resets_next_second() {
  let (driver, exec, core) = setup();
  let lookup_cnt = Rc::new(Cell::new(0));
  let any_called = Rc::new(Cell::new(false));
  let version = Rc::new(Cell::new(0));
  let cfg = DnsServerCfg {
    rrl_per_sec: 2,
    ..DnsServerCfg::default()
  };
  let (addr, abort, client) = exec.block_on(async {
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

    (addr, abort, client)
  });

  // Advance mock clock between `block_on` calls so the executor timer wheel stays synced.
  driver.advance_clock(Duration::from_secs(1));

  exec.block_on(async {
    // Next 1s window permits the query again.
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

#[test]
fn rrl_source_prefix_cap_prevents_random_subdomain_overwrite_bypass() {
  let mut table = RrlTable::with_slot_cnt(2, 1024);
  let attacker_v4 = IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7));
  let sibling_v4 = IpAddr::V4(Ipv4Addr::new(198, 51, 100, 200));
  let innocent_v4 = IpAddr::V4(Ipv4Addr::new(198, 51, 101, 7));

  let mut v4_allowed = 0usize;
  for i in 0..2048usize {
    let name = format!("rand-{i}.victim.example");
    let ip = if i % 2 == 0 { attacker_v4 } else { sibling_v4 };
    if table.allow(ip, &name, QType::A.code(), 0, 500) {
      v4_allowed += 1;
    }
  }
  assert!(
    v4_allowed <= 16,
    "random subdomain rotation inside /24 must stay bounded by prefix cap, allowed={v4_allowed}"
  );
  assert!(
    table.allow(innocent_v4, "ok.example", QType::A.code(), 0, 600),
    "unrelated /24 must not be blocked by attacker's /24 flood"
  );

  // Verify /56 IPv6 prefix enforcement as well.
  let attacker_v6 = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0x1, 0x100, 0, 0, 0, 1));
  let sibling_v6 = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0x1, 0x1aa, 0, 0, 0, 9));
  let mut v6_allowed = 0usize;
  for i in 0..2048usize {
    let name = format!("v6-{i}.victim.example");
    let ip = if i % 2 == 0 { attacker_v6 } else { sibling_v6 };
    if table.allow(ip, &name, QType::Aaaa.code(), 0, 700) {
      v6_allowed += 1;
    }
  }
  assert!(
    v6_allowed <= 16,
    "random subdomain rotation inside /56 must stay bounded, allowed={v6_allowed}"
  );
}

#[test]
fn udp_error_reply_does_not_echo_multi_question_or_unknown_opcode() {
  let (_driver, exec, core) = setup();
  let lookup_cnt = Rc::new(Cell::new(0));
  let any_called = Rc::new(Cell::new(false));
  let version = Rc::new(Cell::new(0));

  exec.block_on(async {
    let (srv_addr, abort) = spawn_udp_zone(
      &core,
      DnsServerCfg::default(),
      lookup_cnt,
      any_called,
      version,
    );
    let cli_sock =
      UdpSock::bind(core.clone(), SocketAddr::from(([127, 0, 0, 1], 0))).expect("bind cli");

    // 1. Multi-question FormErr query (4 long questions) must not echo question_li.
    let multi_q = Message {
      header: Header {
        id: 0xAA01,
        flags: 0x0100,
        qdcount: 4,
        ..Header::default()
      },
      question_li: (0..4)
        .map(|i| Question {
          name: format!("long-amplification-label-{i}.example.com"),
          qtype: QType::Txt.code(),
          qclass: CLASS_IN,
        })
        .collect(),
      ..Message::default()
    }
    .encode()
    .expect("encode multi_q");
    let mut tx1 = LocalBufMut::with_cap(multi_q.len());
    tx1.put_slice(&multi_q);
    let (sres, _) = cli_sock.send_to(tx1.freeze(), srv_addr).await;
    sres.expect("send multi_q");
    let (rres, rx1) = cli_sock.recv_from(LocalBufMut::with_cap(MAX_PKT_LEN)).await;
    let (n1, _) = rres.expect("recv multi_q reply");
    let resp1 = Message::decode(&rx1.as_slice()[..n1]).expect("decode multi_q reply");
    assert_eq!(resp1.header.id, 0xAA01);
    assert_eq!(resp1.header.rcode(), Some(RCode::FormErr));
    assert!(resp1.question_li.is_empty());
    assert!(n1 < multi_q.len());

    // 2. Unknown opcode (opcode=5 -> NotImp) must not echo question_li.
    let mut bad_op_hdr = Header {
      id: 0xAA02,
      flags: 0,
      qdcount: 1,
      ..Header::default()
    };
    bad_op_hdr.set_opcode(5);
    let bad_op = Message {
      header: bad_op_hdr,
      question_li: vec![Question {
        name: "amplified-unknown-opcode-question.example.com".to_owned(),
        qtype: QType::Txt.code(),
        qclass: CLASS_IN,
      }],
      ..Message::default()
    }
    .encode()
    .expect("encode bad_op");
    let mut tx2 = LocalBufMut::with_cap(bad_op.len());
    tx2.put_slice(&bad_op);
    let (sres2, _) = cli_sock.send_to(tx2.freeze(), srv_addr).await;
    sres2.expect("send bad_op");
    let (rres2, rx2) = cli_sock.recv_from(LocalBufMut::with_cap(MAX_PKT_LEN)).await;
    let (n2, _) = rres2.expect("recv bad_op reply");
    let resp2 = Message::decode(&rx2.as_slice()[..n2]).expect("decode bad_op reply");
    assert_eq!(resp2.header.id, 0xAA02);
    assert_eq!(resp2.header.rcode(), Some(RCode::NotImp));
    assert!(resp2.question_li.is_empty());
    assert!(n2 < bad_op.len());

    abort.abort();
    yield_now().await;
  });
}

struct SelectiveUdpHangZone {
  entered_hang: Rc<Cell<bool>>,
}

impl DnsZoneSpi for SelectiveUdpHangZone {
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
        rdata: RData::A([192, 0, 2, 77]),
      }],
    ))
  }
}

#[test]
fn udp_server_hung_zone_times_out_servfail_and_exits_on_stop() {
  let (_driver, exec, core) = setup();
  exec.block_on(async {
    let sock =
      UdpSock::bind(core.clone(), SocketAddr::from(([127, 0, 0, 1], 0))).expect("bind udp");
    let addr = sock.local_addr().expect("addr");
    let abort = AbortSource::new();
    let token = abort.token();
    let entered_hang = Rc::new(Cell::new(false));
    let zone = SelectiveUdpHangZone {
      entered_hang: Rc::clone(&entered_hang),
    };
    let cfg = DnsServerCfg {
      lookup_timeout: Duration::from_millis(40),
      ..DnsServerCfg::default()
    };
    let srv_task = spawn_local(async move {
      DnsServer::<MockDriver, SelectiveUdpHangZone>::serve_udp(sock, &zone, cfg, &token).await
    });

    let client = DnsClient::new(core.clone(), Duration::from_millis(500));
    let fail_msg = client
      .query_udp_at(addr, "hang.example", QType::A, QueryMode::DirectNoCache)
      .await
      .expect("hung zone lookup must return SERVFAIL");
    assert_eq!(fail_msg.header.rcode(), Some(RCode::ServFail));

    // Subsequent normal query succeeds immediately without being blocked.
    let ok_msg = client
      .query_udp_at(addr, "ok.example", QType::A, QueryMode::DirectNoCache)
      .await
      .expect("normal query after timeout");
    assert_eq!(ok_msg.answer_li[0].rdata, RData::A([192, 0, 2, 77]));

    // Trigger stop while a lookup is actively stalled inside zone.lookup.
    entered_hang.set(false);
    let cli_sock =
      UdpSock::bind(core.clone(), SocketAddr::from(([127, 0, 0, 1], 0))).expect("bind cli");
    let q_wire = Message {
      header: Header {
        id: 0xBEEF,
        flags: 0x0100,
        qdcount: 1,
        ..Header::default()
      },
      question_li: vec![Question {
        name: "hang.example".to_owned(),
        qtype: QType::A.code(),
        qclass: CLASS_IN,
      }],
      ..Message::default()
    }
    .encode()
    .expect("encode");
    let mut tx = LocalBufMut::with_cap(q_wire.len());
    tx.put_slice(&q_wire);
    let (sres, _) = cli_sock.send_to(tx.freeze(), addr).await;
    sres.expect("send hang query");

    for _ in 0..32 {
      if entered_hang.get() {
        break;
      }
      yield_now().await;
    }
    assert!(entered_hang.get(), "zone.lookup must have started");

    abort.abort();
    timeout(Duration::from_millis(200), srv_task)
      .await
      .expect("serve_udp must exit promptly on abort even while zone.lookup is pending")
      .expect("serve_udp join")
      .expect("serve_udp exit ok");
  });
}
