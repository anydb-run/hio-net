use super::*;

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
