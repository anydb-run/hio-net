//! DNSSEC (`FLAG_AD`, EDNS0 `DO`) and RFC 6698 `TLSA` wire/client integration tests.

pub(crate) use core::{cell::Cell, time::Duration};
pub(crate) use std::{
  net::{Ipv4Addr, SocketAddr},
  rc::Rc,
};

pub(crate) use dns_wire::{
  CLASS_IN, EDNS_UDP_MAX, FLAG_AD, Header, Message, QType, Question, RCode, RData, ResourceRecord,
};
#[cfg(feature = "tcp")]
pub(crate) use dns_wire::{decode_tcp_frame_len, encode_tcp_frame};
pub(crate) use hio_buf::LocalBufMut;
#[cfg(feature = "tcp")]
pub(crate) use hio_buf::{LocalBuf, ReadRentExt, WriteRentExt};
pub(crate) use hio_dns::{
  AddrQType, ClientQuery, DnsClient, DnsError, EDNS_FLAG_DO, MAX_PKT_LEN, QueryMode, TlsaRecord,
  decode_reply, decode_tlsa_li, decode_txt_li, encode_dnssec_query, encode_txt_query,
  tlsa_reply_from_msg,
};
pub(crate) use hio_exec::{Executor, spawn_local};
pub(crate) use hio_mock::MockDriver;
pub(crate) use hio_net::NetCore;
#[cfg(feature = "tcp")]
pub(crate) use hio_tcp::TcpListener;
pub(crate) use hio_trait::DriverCfg;
pub(crate) use hio_udp::UdpSock;

pub(crate) type MockExec = Executor<MockDriver, Rc<MockDriver>>;

pub(crate) fn setup() -> (MockExec, NetCore<MockDriver>) {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let core = NetCore::new(Rc::clone(&driver));
  (exec, core)
}

pub(crate) fn has_edns_do(msg: &Message) -> bool {
  msg.additional_li.iter().any(|rr| {
    matches!(
      rr.rdata,
      RData::Opt {
        ext_rcode_flags, ..
      } if (ext_rcode_flags & EDNS_FLAG_DO) != 0
    )
  })
}

pub(crate) fn encode_tlsa_reply_pkt(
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

mod part2;
