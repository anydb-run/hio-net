//! DNSSEC (`FLAG_AD`, EDNS0 `DO`) and RFC 6698 `TLSA` wire/client integration tests.

use core::{cell::Cell, time::Duration};
use std::{
  net::{Ipv4Addr, SocketAddr},
  rc::Rc,
};

use dns_wire::{
  CLASS_IN, EDNS_UDP_MAX, FLAG_AD, Header, Message, QType, Question, RCode, RData, ResourceRecord,
};
#[cfg(feature = "tcp")]
use dns_wire::{decode_tcp_frame_len, encode_tcp_frame};
use hio_buf::LocalBufMut;
#[cfg(feature = "tcp")]
use hio_buf::{LocalBuf, ReadRentExt, WriteRentExt};
use hio_dns::{
  AddrQType, ClientQuery, DnsClient, DnsError, EDNS_FLAG_DO, MAX_PKT_LEN, QueryMode, TlsaRecord,
  decode_reply, decode_tlsa_li, decode_txt_li, encode_dnssec_query, encode_txt_query,
  tlsa_reply_from_msg,
};
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
#[cfg(feature = "tcp")]
use hio_tcp::TcpListener;
use hio_trait::DriverCfg;
use hio_udp::UdpSock;

type MockExec = Executor<MockDriver, Rc<MockDriver>>;

fn setup() -> (MockExec, NetCore<MockDriver>) {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let core = NetCore::new(Rc::clone(&driver));
  (exec, core)
}

fn has_edns_do(msg: &Message) -> bool {
  msg.additional_li.iter().any(|rr| {
    matches!(
      rr.rdata,
      RData::Opt {
        ext_rcode_flags, ..
      } if (ext_rcode_flags & EDNS_FLAG_DO) != 0
    )
  })
}

fn encode_tlsa_reply_pkt(
  id: u16,
  qname: &str,
  ad: bool,
  rcode: RCode,
  rdata_li: Vec<RData>,
) -> Vec<u8> {
  let mut header = Header {
    id,
    flags: 0,
    qdcount: 1,
    ancount: rdata_li.len() as u16,
    nscount: 0,
    arcount: 0,
  };
  header.set_response(true);
  header.set_rd(true);
  header.set_ra(true);
  header.set_ad(ad);
  header.set_rcode(rcode);
  let answer_li = rdata_li
    .into_iter()
    .map(|rdata| ResourceRecord {
      name: qname.to_owned(),
      rclass: CLASS_IN,
      ttl: 300,
      rdata,
    })
    .collect();
  Message {
    header,
    question_li: vec![Question {
      name: qname.to_owned(),
      qtype: QType::Tlsa.code(),
      qclass: CLASS_IN,
    }],
    answer_li,
    authority_li: Vec::new(),
    additional_li: Vec::new(),
  }
  .encode()
  .expect("encode tlsa reply")
}

#[test]
fn dnssec_query_wire_sets_ad_and_edns_do_while_plain_leaves_them_clear() {
  let mut dnssec_buf = LocalBufMut::with_cap(MAX_PKT_LEN);
  let n = encode_dnssec_query(&mut dnssec_buf, 0x1234, "_25._tcp.mx.example", QType::Tlsa)
    .expect("encode dnssec query");
  let dnssec_msg = Message::decode(&dnssec_buf.as_slice()[..n]).expect("decode dnssec query");
  assert_eq!(dnssec_msg.header.id, 0x1234);
  assert_ne!(dnssec_msg.header.flags & FLAG_AD, 0);
  assert!(dnssec_msg.header.is_ad());
  assert!(dnssec_msg.header.is_rd());
  assert!(has_edns_do(&dnssec_msg));
  assert_eq!(dnssec_msg.question_li[0].qtype, QType::Tlsa.code());

  let mut plain_buf = LocalBufMut::with_cap(MAX_PKT_LEN);
  let m = encode_txt_query(&mut plain_buf, 0x5678, "txt.example").expect("encode plain query");
  let plain_msg = Message::decode(&plain_buf.as_slice()[..m]).expect("decode plain query");
  assert!(!plain_msg.header.is_ad());
  assert!(!has_edns_do(&plain_msg));
}

#[test]
fn tlsa_wire_parsing_propagates_ad_and_rejects_malformed_or_bogus() {
  let sha256_digest = vec![0xA5_u8; 32];
  let sha512_digest = vec![0x5A_u8; 64];

  let pkt_ad = encode_tlsa_reply_pkt(
    42,
    "_25._tcp.mx.example",
    true,
    RCode::NoError,
    vec![
      RData::Tlsa {
        usage: 3,
        selector: 1,
        matching_type: 1,
        data: sha256_digest.clone(),
      },
      RData::Tlsa {
        usage: 2,
        selector: 0,
        matching_type: 2,
        data: sha512_digest.clone(),
      },
    ],
  );
  let reply = decode_tlsa_li(&pkt_ad, 42, "_25._tcp.mx.example").expect("decode valid tlsa");
  assert!(reply.ad);
  assert!(!reply.truncated);
  assert_eq!(reply.min_ttl, 300);
  assert_eq!(reply.tlsa_li.len(), 2);
  assert_eq!(
    reply.tlsa_li[0],
    TlsaRecord {
      usage: 3,
      selector: 1,
      matching_type: 1,
      cert_data: sha256_digest,
    }
  );
  assert!(reply.tlsa_li[0].is_valid_digest_len());
  assert!(reply.tlsa_li[1].is_valid_digest_len());

  // AD=0 reply propagates ad=false cleanly without dropping records.
  let pkt_unauth = encode_tlsa_reply_pkt(
    43,
    "_25._tcp.mx.example",
    false,
    RCode::NoError,
    vec![RData::Tlsa {
      usage: 3,
      selector: 1,
      matching_type: 1,
      data: vec![0x11; 32],
    }],
  );
  let unauth = decode_tlsa_li(&pkt_unauth, 43, "_25._tcp.mx.example").expect("decode unauth");
  assert!(!unauth.ad);
  assert_eq!(unauth.tlsa_li.len(), 1);

  // Truncated TLSA RDATA (<4 bytes) must fail wire parsing.
  assert!(matches!(
    TlsaRecord::parse_wire(&[3, 1, 1]),
    Err(DnsError::MalformedPkt)
  ));
  let short_sha256 = TlsaRecord::parse_wire(&[3, 1, 1, 0xAB, 0xCD]).expect("4+ byte wire syntax");
  assert!(!short_sha256.is_valid_digest_len());
  let short_sha512 = TlsaRecord::parse_wire(&[2, 0, 2, 0xAB]).expect("4+ byte wire syntax");
  assert!(!short_sha512.is_valid_digest_len());

  // Empty TLSA association data in a DNS wire packet must be rejected.
  let pkt_empty_data = encode_tlsa_reply_pkt(
    44,
    "_25._tcp.mx.example",
    true,
    RCode::NoError,
    vec![RData::Tlsa {
      usage: 3,
      selector: 1,
      matching_type: 1,
      data: Vec::new(),
    }],
  );
  assert!(matches!(
    decode_tlsa_li(&pkt_empty_data, 44, "_25._tcp.mx.example"),
    Err(DnsError::MalformedPkt)
  ));

  // DNSSEC Bogus / SERVFAIL propagates ServerFail rather than empty NoError.
  let pkt_bogus = encode_tlsa_reply_pkt(
    45,
    "_25._tcp.mx.example",
    false,
    RCode::ServFail,
    Vec::new(),
  );
  assert!(matches!(
    decode_tlsa_li(&pkt_bogus, 45, "_25._tcp.mx.example"),
    Err(DnsError::ServerFail)
  ));
}

#[test]
fn dns_client_sends_dnssec_flags_isolates_cache_and_propagates_ad() {
  let (exec, core) = setup();
  let sock = UdpSock::bind(core.clone(), SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).expect("bind");
  let addr = sock.local_addr().expect("addr");
  let seen_dnssec = Rc::new(Cell::new(0_u32));
  let seen_plain = Rc::new(Cell::new(0_u32));

  exec.block_on(async {
    let seen_dnssec_srv = Rc::clone(&seen_dnssec);
    let seen_plain_srv = Rc::clone(&seen_plain);
    let _srv = spawn_local(async move {
      for _ in 0..4 {
        let (res, buf) = sock
          .recv_from(LocalBufMut::with_cap(EDNS_UDP_MAX as usize))
          .await;
        let (n, peer) = res.expect("recv");
        let req = Message::decode(&buf.as_slice()[..n]).expect("decode req");
        let qname = req.question_li[0].name.as_str();
        let req_dnssec = req.header.is_ad() && has_edns_do(&req);
        let wire = if qname == "_25._tcp.bogus.example" {
          encode_tlsa_reply_pkt(req.header.id, qname, false, RCode::ServFail, Vec::new())
        } else if req_dnssec {
          seen_dnssec_srv.set(seen_dnssec_srv.get() + 1);
          encode_tlsa_reply_pkt(
            req.header.id,
            qname,
            true,
            RCode::NoError,
            vec![RData::Tlsa {
              usage: 3,
              selector: 1,
              matching_type: 1,
              data: vec![0xCA; 32],
            }],
          )
        } else {
          seen_plain_srv.set(seen_plain_srv.get() + 1);
          encode_tlsa_reply_pkt(
            req.header.id,
            qname,
            false,
            RCode::NoError,
            vec![RData::Tlsa {
              usage: 3,
              selector: 1,
              matching_type: 1,
              data: vec![0xFE; 32],
            }],
          )
        };
        let mut tx = LocalBufMut::with_cap(wire.len());
        tx.put_slice(&wire);
        let _ = sock.send_to(tx.freeze(), peer).await;
      }
    });

    let client = DnsClient::new(core.clone(), Duration::from_secs(1));

    // 1. Plain query first: must NOT set FLAG_AD or EDNS DO, returns AD=false.
    let plain = client
      .query_at(addr, "_25._tcp.mx.example", QType::Tlsa, QueryMode::Cached)
      .await
      .expect("plain query");
    assert!(!plain.header.is_ad());
    assert_eq!(seen_plain.get(), 1);
    assert_eq!(seen_dnssec.get(), 0);

    // 2. DNSSEC TLSA query for the exact same name must NOT hit the AD=0 cache entry.
    let tlsa = client
      .query_tlsa_at(addr, "_25._tcp.mx.example", QueryMode::Cached)
      .await
      .expect("dnssec tlsa query");
    assert!(tlsa.ad);
    assert_eq!(seen_dnssec.get(), 1);
    assert_eq!(tlsa.tlsa_li.len(), 1);
    assert_eq!(tlsa.tlsa_li[0].cert_data, vec![0xCA; 32]);

    // 3. Repeated DNSSEC query hits the DNSSEC cache bucket without hitting the wire.
    let cached = client
      .query(
        &ClientQuery::new(addr, "_25._tcp.mx.example", QType::Tlsa, QueryMode::Cached)
          .with_dnssec(true),
      )
      .await
      .expect("cached dnssec query");
    assert!(cached.header.is_ad());
    assert_eq!(seen_dnssec.get(), 1);

    // 4. ServFail / DNSSEC Bogus response returns RCode::ServFail on Message or ServerFail on query_tlsa_at.
    let bogus = client
      .query_tlsa_at(addr, "_25._tcp.bogus.example", QueryMode::Cached)
      .await
      .expect_err("servfail must not succeed as tlsa reply");
    assert!(matches!(bogus, DnsError::ServerFail));
  });
}

#[cfg(feature = "tcp")]
#[test]
fn dnssec_tlsa_truncation_upgrades_to_tcp_preserving_ad_and_do() {
  let (exec, core) = setup();
  let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 53064));
  let udp_sock = UdpSock::bind(core.clone(), addr).expect("bind udp");
  let tcp_listener = TcpListener::bind(core.clone(), addr).expect("bind tcp");

  exec.block_on(async {
    let _udp = spawn_local(async move {
      let (res, buf) = udp_sock
        .recv_from(LocalBufMut::with_cap(EDNS_UDP_MAX as usize))
        .await;
      let (n, peer) = res.expect("udp recv");
      let req = Message::decode(&buf.as_slice()[..n]).expect("udp decode");
      assert!(req.header.is_ad());
      assert!(has_edns_do(&req));
      let mut hdr = Header {
        id: req.header.id,
        flags: 0,
        qdcount: 1,
        ..Header::default()
      };
      hdr.set_response(true);
      hdr.set_rd(true);
      hdr.set_tc(true);
      hdr.set_ad(true);
      let wire = Message {
        header: hdr,
        question_li: req.question_li,
        answer_li: Vec::new(),
        authority_li: Vec::new(),
        additional_li: Vec::new(),
      }
      .encode()
      .expect("encode tc");
      let mut tx = LocalBufMut::with_cap(wire.len());
      tx.put_slice(&wire);
      let _ = udp_sock.send_to(tx.freeze(), peer).await;
    });

    let _tcp = spawn_local(async move {
      let (mut stream, _) = tcp_listener.accept().await.expect("tcp accept");
      let (res, len_buf) = stream.read_exact(LocalBufMut::with_cap(2)).await;
      res.expect("tcp len");
      let frame_len = decode_tcp_frame_len(len_buf.as_slice()).expect("frame len");
      let (res, body_buf) = stream.read_exact(LocalBufMut::with_cap(frame_len)).await;
      res.expect("tcp body");
      let req = Message::decode(&body_buf.as_slice()[..frame_len]).expect("tcp req");
      assert!(req.header.is_ad());
      assert!(has_edns_do(&req));

      let reply = encode_tlsa_reply_pkt(
        req.header.id,
        &req.question_li[0].name,
        true,
        RCode::NoError,
        vec![RData::Tlsa {
          usage: 3,
          selector: 1,
          matching_type: 1,
          data: vec![0x7E; 32],
        }],
      );
      let framed = encode_tcp_frame(&reply).expect("frame reply");
      let mut tx = LocalBufMut::with_cap(framed.len());
      tx.put_slice(&framed);
      let (wres, back) = stream.write_all(tx.freeze()).await;
      let _ = LocalBuf::try_into_mut(back);
      wres.expect("tcp write");
    });

    let client = DnsClient::new(core.clone(), Duration::from_secs(1));
    let tlsa = client
      .query_tlsa_at(addr, "_25._tcp.tc.example", QueryMode::DirectNoCache)
      .await
      .expect("tcp fallback tlsa");
    assert!(tlsa.ad);
    assert!(!tlsa.truncated);
    assert_eq!(tlsa.tlsa_li.len(), 1);
    assert_eq!(tlsa.tlsa_li[0].cert_data, vec![0x7E; 32]);
  });
}

fn build_msg(
  id: u16,
  qname: &str,
  qtype: QType,
  rcode: RCode,
  additional_li: Vec<ResourceRecord>,
) -> Message {
  let mut header = Header {
    id,
    flags: 0,
    qdcount: 1,
    ancount: 0,
    nscount: 0,
    arcount: additional_li.len() as u16,
  };
  header.set_response(true);
  header.set_rd(true);
  header.set_ra(true);
  header.set_rcode(rcode);
  Message {
    header,
    question_li: vec![Question {
      name: qname.to_owned(),
      qtype: qtype.code(),
      qclass: CLASS_IN,
    }],
    answer_li: Vec::new(),
    authority_li: Vec::new(),
    additional_li,
  }
}

fn tlsa_rr(qname: &str, data: Vec<u8>) -> ResourceRecord {
  ResourceRecord {
    name: qname.to_owned(),
    rclass: CLASS_IN,
    ttl: 300,
    rdata: RData::Tlsa {
      usage: 3,
      selector: 1,
      matching_type: 1,
      data,
    },
  }
}

fn sample_soa(zone: &str) -> ResourceRecord {
  ResourceRecord {
    name: zone.to_owned(),
    rclass: CLASS_IN,
    ttl: 300,
    rdata: RData::Soa {
      mname: format!("ns1.{zone}"),
      rname: format!("hostmaster.{zone}"),
      serial: 1,
      refresh: 3600,
      retry: 600,
      expire: 86400,
      minimum: 300,
    },
  }
}

#[test]
fn edns0_extended_rcode_badvers_and_badmode_rejected_not_nodata() {
  let qname = "_25._tcp.badvers.example";
  let ext_badvers = 0x0100_0000_u32; // Extended RCODE = 1 -> 16 (BADVERS) when header RCODE = 0.

  // 1. Empty reply with header RCODE=0 + OPT extended RCODE=1 (BADVERS=16).
  let badvers_msg = build_msg(
    101,
    qname,
    QType::Tlsa,
    RCode::NoError,
    vec![ResourceRecord::opt(EDNS_UDP_MAX, ext_badvers, Vec::new())],
  );
  let badvers_wire = badvers_msg.encode().expect("encode badvers");
  assert!(matches!(
    decode_tlsa_li(&badvers_wire, 101, qname),
    Err(DnsError::ServerFail)
  ));
  assert!(matches!(
    tlsa_reply_from_msg(&badvers_msg),
    Err(DnsError::ServerFail)
  ));

  // Same BADVERS check for A and TXT decoders.
  let badvers_a_wire = build_msg(
    102,
    "a.example",
    QType::A,
    RCode::NoError,
    vec![ResourceRecord::opt(EDNS_UDP_MAX, ext_badvers, Vec::new())],
  )
  .encode()
  .expect("encode badvers A");
  assert!(matches!(
    decode_reply(&badvers_a_wire, 102, "a.example", AddrQType::A),
    Err(DnsError::ServerFail)
  ));
  let badvers_txt_wire = build_msg(
    103,
    "txt.example",
    QType::Txt,
    RCode::NoError,
    vec![ResourceRecord::opt(EDNS_UDP_MAX, ext_badvers, Vec::new())],
  )
  .encode()
  .expect("encode badvers TXT");
  assert!(matches!(
    decode_txt_li(&badvers_txt_wire, 103, "txt.example"),
    Err(DnsError::ServerFail)
  ));

  // 2. BADVERS carrying an authority SOA (and DO bit) must still fail closed, never NODATA.
  let mut badvers_soa_msg = build_msg(
    104,
    qname,
    QType::Tlsa,
    RCode::NoError,
    vec![ResourceRecord::opt(
      EDNS_UDP_MAX,
      ext_badvers | EDNS_FLAG_DO,
      Vec::new(),
    )],
  );
  badvers_soa_msg.authority_li = vec![sample_soa("badvers.example")];
  let badvers_soa_wire = badvers_soa_msg.encode().expect("encode badvers soa");
  assert!(matches!(
    decode_tlsa_li(&badvers_soa_wire, 104, qname),
    Err(DnsError::ServerFail)
  ));
  assert!(matches!(
    tlsa_reply_from_msg(&badvers_soa_msg),
    Err(DnsError::ServerFail)
  ));

  // 3. Extended RCODE=1 + low RCODE=3 (NXDOMAIN) yields full RCODE=19 (BADMODE), not NxDomain.
  let mut badmode_msg = build_msg(
    105,
    qname,
    QType::Tlsa,
    RCode::NxDomain,
    vec![ResourceRecord::opt(EDNS_UDP_MAX, ext_badvers, Vec::new())],
  );
  badmode_msg.authority_li = vec![sample_soa("badvers.example")];
  let badmode_wire = badmode_msg.encode().expect("encode badmode");
  assert!(matches!(
    decode_tlsa_li(&badmode_wire, 105, qname),
    Err(DnsError::ServerFail)
  ));
  assert!(matches!(
    tlsa_reply_from_msg(&badmode_msg),
    Err(DnsError::ServerFail)
  ));
  let badmode_txt_wire = build_msg(
    106,
    "txt.example",
    QType::Txt,
    RCode::NxDomain,
    vec![ResourceRecord::opt(EDNS_UDP_MAX, ext_badvers, Vec::new())],
  )
  .encode()
  .expect("encode badmode TXT");
  assert!(matches!(
    decode_txt_li(&badmode_txt_wire, 106, "txt.example"),
    Err(DnsError::ServerFail)
  ));

  // 4. Complete TC=1 packet carrying BADVERS must reject as ServerFail, not truncated.
  let mut tc_badvers_msg = build_msg(
    107,
    qname,
    QType::Tlsa,
    RCode::NoError,
    vec![ResourceRecord::opt(EDNS_UDP_MAX, ext_badvers, Vec::new())],
  );
  tc_badvers_msg.header.set_tc(true);
  let tc_badvers_wire = tc_badvers_msg.encode().expect("encode tc badvers");
  assert!(matches!(
    decode_tlsa_li(&tc_badvers_wire, 107, qname),
    Err(DnsError::ServerFail)
  ));
  assert!(matches!(
    tlsa_reply_from_msg(&tc_badvers_msg),
    Err(DnsError::ServerFail)
  ));

  // 5. High extended RCODE (0xFF -> 4080) fails; ext_rcode=0 with DO=1 succeeds.
  let max_ext_msg = build_msg(
    108,
    qname,
    QType::Tlsa,
    RCode::NoError,
    vec![ResourceRecord::opt(EDNS_UDP_MAX, 0xFF00_0000, Vec::new())],
  );
  assert!(matches!(
    tlsa_reply_from_msg(&max_ext_msg),
    Err(DnsError::ServerFail)
  ));

  let mut valid_opt_msg = build_msg(
    109,
    qname,
    QType::Tlsa,
    RCode::NoError,
    vec![ResourceRecord::opt(EDNS_UDP_MAX, EDNS_FLAG_DO, Vec::new())],
  );
  valid_opt_msg.header.set_ad(true);
  valid_opt_msg.answer_li = vec![tlsa_rr(qname, vec![0x33; 32])];
  let valid_opt_wire = valid_opt_msg.encode().expect("encode valid opt");
  let parsed = decode_tlsa_li(&valid_opt_wire, 109, qname).expect("valid ext_rcode=0 + DO");
  assert_eq!(parsed.rcode, 0);
  assert!(parsed.ad);
  assert_eq!(parsed.tlsa_li.len(), 1);
}

#[test]
fn multiple_opt_records_in_additional_rejected_as_malformed() {
  let qname = "_25._tcp.multiopt.example";
  let mut dup_opt_msg = build_msg(
    201,
    qname,
    QType::Tlsa,
    RCode::NoError,
    vec![
      ResourceRecord::opt(EDNS_UDP_MAX, EDNS_FLAG_DO, Vec::new()),
      ResourceRecord::opt(EDNS_UDP_MAX, 0, Vec::new()),
    ],
  );
  dup_opt_msg.header.set_ad(true);
  let dup_opt_wire = dup_opt_msg.encode().expect("encode dup opt");
  assert!(matches!(
    decode_tlsa_li(&dup_opt_wire, 201, qname),
    Err(DnsError::MalformedPkt)
  ));
  assert!(matches!(
    tlsa_reply_from_msg(&dup_opt_msg),
    Err(DnsError::MalformedPkt)
  ));
  let dup_opt_a_wire = build_msg(
    202,
    "multiopt.example",
    QType::A,
    RCode::NoError,
    vec![
      ResourceRecord::opt(EDNS_UDP_MAX, 0, Vec::new()),
      ResourceRecord::opt(EDNS_UDP_MAX, 0, Vec::new()),
    ],
  )
  .encode()
  .expect("encode dup opt A");
  assert!(matches!(
    decode_reply(&dup_opt_a_wire, 202, "multiopt.example", AddrQType::A),
    Err(DnsError::MalformedPkt)
  ));
}

#[test]
fn dns_client_badvers_with_soa_never_poisons_cache_and_rejects_dup_opt() {
  let (exec, core) = setup();
  let sock = UdpSock::bind(core.clone(), SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).expect("bind");
  let addr = sock.local_addr().expect("addr");
  let tlsa_hits = Rc::new(Cell::new(0_u32));
  let dup_hits = Rc::new(Cell::new(0_u32));

  exec.block_on(async {
    let tlsa_hits_srv = Rc::clone(&tlsa_hits);
    let dup_hits_srv = Rc::clone(&dup_hits);
    let _srv = spawn_local(async move {
      for _ in 0..4 {
        let (res, buf) = sock
          .recv_from(LocalBufMut::with_cap(EDNS_UDP_MAX as usize))
          .await;
        let (n, peer) = res.expect("recv");
        let req = Message::decode(&buf.as_slice()[..n]).expect("decode req");
        let qname = req.question_li[0].name.as_str();
        let reply = if qname == "_25._tcp.badvers.example" {
          let hit = tlsa_hits_srv.get() + 1;
          tlsa_hits_srv.set(hit);
          if hit == 1 {
            // First reply: BADVERS (header RCODE=0, OPT ext_rcode=1) + authority SOA.
            let mut msg = build_msg(
              req.header.id,
              qname,
              QType::Tlsa,
              RCode::NoError,
              vec![ResourceRecord::opt(
                EDNS_UDP_MAX,
                0x0100_0000 | EDNS_FLAG_DO,
                Vec::new(),
              )],
            );
            msg.authority_li = vec![sample_soa("badvers.example")];
            msg
          } else {
            // Second reply: valid DNSSEC-authenticated TLSA answer.
            let mut msg = build_msg(
              req.header.id,
              qname,
              QType::Tlsa,
              RCode::NoError,
              vec![ResourceRecord::opt(EDNS_UDP_MAX, EDNS_FLAG_DO, Vec::new())],
            );
            msg.header.set_ad(true);
            msg.answer_li = vec![tlsa_rr(qname, vec![0xAB; 32])];
            msg
          }
        } else {
          dup_hits_srv.set(dup_hits_srv.get() + 1);
          let mut msg = build_msg(
            req.header.id,
            qname,
            QType::A,
            RCode::NoError,
            vec![
              ResourceRecord::opt(EDNS_UDP_MAX, 0, Vec::new()),
              ResourceRecord::opt(EDNS_UDP_MAX, 0, Vec::new()),
            ],
          );
          msg.answer_li = vec![ResourceRecord {
            name: qname.to_owned(),
            rclass: CLASS_IN,
            ttl: 300,
            rdata: RData::A([192, 0, 2, 1]),
          }];
          msg
        };
        let wire = reply.encode().expect("encode reply");
        let mut tx = LocalBufMut::with_cap(wire.len());
        tx.put_slice(&wire);
        let _ = sock.send_to(tx.freeze(), peer).await;
      }
    });

    let client = DnsClient::new(core.clone(), Duration::from_secs(1));

    // 1. BADVERS + SOA fails with ServerFail and is NOT written to ClientCache.
    let err = client
      .query_tlsa_at(addr, "_25._tcp.badvers.example", QueryMode::Cached)
      .await
      .expect_err("badvers must fail");
    assert!(matches!(err, DnsError::ServerFail));
    assert_eq!(tlsa_hits.get(), 1);

    // 2. Second lookup must hit the wire again rather than a poisoned negative cache entry.
    let ok = client
      .query_tlsa_at(addr, "_25._tcp.badvers.example", QueryMode::Cached)
      .await
      .expect("second query succeeds after uncached badvers");
    assert!(ok.ad);
    assert_eq!(ok.tlsa_li.len(), 1);
    assert_eq!(ok.tlsa_li[0].cert_data, vec![0xAB; 32]);
    assert_eq!(tlsa_hits.get(), 2);

    // 3. Cached valid response does not hit the server a third time.
    let cached = client
      .query_tlsa_at(addr, "_25._tcp.badvers.example", QueryMode::Cached)
      .await
      .expect("cached valid tlsa");
    assert_eq!(cached.tlsa_li[0].cert_data, vec![0xAB; 32]);
    assert_eq!(tlsa_hits.get(), 2);

    // 4. Duplicate OPT records in wire reply are rejected as MalformedPkt and not cached.
    let dup_err = client
      .query_at(addr, "dupopt.example", QType::A, QueryMode::Cached)
      .await
      .expect_err("duplicate OPT must be rejected");
    assert!(matches!(dup_err, DnsError::MalformedPkt));
    assert_eq!(dup_hits.get(), 1);

    let dup_err2 = client
      .query_at(addr, "dupopt.example", QType::A, QueryMode::Cached)
      .await
      .expect_err("duplicate OPT must not be cached");
    assert!(matches!(dup_err2, DnsError::MalformedPkt));
    assert_eq!(dup_hits.get(), 2);
  });
}

#[test]
fn dns_client_udp_tc_plus_badvers_returns_server_fail_not_truncated() {
  let (exec, core) = setup();
  let sock = UdpSock::bind(core.clone(), SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).expect("bind");
  let addr = sock.local_addr().expect("addr");

  exec.block_on(async {
    let _srv = spawn_local(async move {
      for idx in 0..2 {
        let (res, buf) = sock
          .recv_from(LocalBufMut::with_cap(EDNS_UDP_MAX as usize))
          .await;
        let (n, peer) = res.expect("recv");
        let req = Message::decode(&buf.as_slice()[..n]).expect("decode req");
        let ext = if idx == 0 { 0x0100_0000_u32 } else { 0_u32 };
        let mut msg = build_msg(
          req.header.id,
          &req.question_li[0].name,
          QType::A,
          RCode::NoError,
          vec![ResourceRecord::opt(EDNS_UDP_MAX, ext, Vec::new())],
        );
        msg.header.set_tc(true);
        let wire = msg.encode().expect("encode reply");
        let mut tx = LocalBufMut::with_cap(wire.len());
        tx.put_slice(&wire);
        let _ = sock.send_to(tx.freeze(), peer).await;
      }
    });

    let client = DnsClient::new(core.clone(), Duration::from_secs(1));
    let err = client
      .query_udp_at(
        addr,
        "tc-badvers.example",
        QType::A,
        QueryMode::DirectNoCache,
      )
      .await
      .expect_err("TC + BADVERS must return ServerFail");
    assert!(matches!(err, DnsError::ServerFail));

    let tc_err = client
      .query_udp_at(addr, "tc-plain.example", QType::A, QueryMode::DirectNoCache)
      .await
      .expect_err("TC + NoError must still return Truncated");
    assert!(matches!(tc_err, DnsError::Truncated));
  });
}

#[cfg(feature = "tcp")]
#[test]
fn dns_client_tc_plus_badvers_rejects_without_tcp_upgrade() {
  let (exec, core) = setup();
  let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 53065));
  let udp_sock = UdpSock::bind(core.clone(), addr).expect("bind udp");
  let tcp_listener = TcpListener::bind(core.clone(), addr).expect("bind tcp");
  let tcp_accepts = Rc::new(Cell::new(0_u32));

  exec.block_on(async {
    let tcp_accepts_srv = Rc::clone(&tcp_accepts);
    let _tcp_srv = spawn_local(async move {
      while let Ok((_stream, _)) = tcp_listener.accept().await {
        tcp_accepts_srv.set(tcp_accepts_srv.get() + 1);
      }
    });

    let _udp_srv = spawn_local(async move {
      for _ in 0..3 {
        let (res, buf) = udp_sock
          .recv_from(LocalBufMut::with_cap(EDNS_UDP_MAX as usize))
          .await;
        let (n, peer) = res.expect("udp recv");
        let req = Message::decode(&buf.as_slice()[..n]).expect("decode req");
        let qtype = QType::from_code(req.question_li[0].qtype).unwrap_or(QType::A);
        let mut msg = build_msg(
          req.header.id,
          &req.question_li[0].name,
          qtype,
          RCode::NoError,
          vec![ResourceRecord::opt(
            EDNS_UDP_MAX,
            0x0100_0000 | EDNS_FLAG_DO,
            Vec::new(),
          )],
        );
        msg.header.set_tc(true);
        let wire = msg.encode().expect("encode reply");
        let mut tx = LocalBufMut::with_cap(wire.len());
        tx.put_slice(&wire);
        let _ = udp_sock.send_to(tx.freeze(), peer).await;
      }
    });

    let client = DnsClient::new(core.clone(), Duration::from_secs(1));

    let err_query = client
      .query(
        &ClientQuery::new(
          addr,
          "_25._tcp.tc-badvers.example",
          QType::Tlsa,
          QueryMode::Cached,
        )
        .with_dnssec(true),
      )
      .await
      .expect_err("query must fail on TC + BADVERS");
    assert!(matches!(err_query, DnsError::ServerFail));

    let err_at = client
      .query_at(addr, "tc-badvers.example", QType::A, QueryMode::Cached)
      .await
      .expect_err("query_at must fail on TC + BADVERS");
    assert!(matches!(err_at, DnsError::ServerFail));

    let err_tlsa = client
      .query_tlsa_at(addr, "_25._tcp.tc-badvers.example", QueryMode::Cached)
      .await
      .expect_err("query_tlsa_at must fail on TC + BADVERS");
    assert!(matches!(err_tlsa, DnsError::ServerFail));

    assert_eq!(
      tcp_accepts.get(),
      0,
      "TC + BADVERS must never initiate a TCP fallback connection"
    );
  });
}
