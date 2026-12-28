use super::*;

#[test]
fn decode_extracts_aaaa_record() {
  let mut query = LocalBufMut::with_cap(MAX_PKT_LEN);
  encode_query(&mut query, 0x8888, "example.com", AddrQType::Aaaa).expect("encode");
  let pkt = reply_pkt(
    query.as_slice(),
    IpAddr::V6(Ipv6Addr::LOCALHOST),
    TEST_TTL,
    false,
    0,
  );
  let reply = decode_reply(&pkt, 0x8888, QNAME, AddrQType::Aaaa).expect("decode");
  assert!(!reply.truncated);
  assert_eq!(reply.addr_li, addr_list(&[IpAddr::V6(Ipv6Addr::LOCALHOST)]));
  assert_eq!(reply.min_ttl, TEST_TTL);
}

#[test]
fn decode_min_ttl_skips_opt_record() {
  let mut query = LocalBufMut::with_cap(MAX_PKT_LEN);
  encode_query(&mut query, 0x9999, "example.com", AddrQType::A).expect("encode");
  // Reuse the encoded header and question without the query's trailing OPT.
  let mut pkt = query.as_slice()[..query.len() - EDNS_OPT_LEN].to_vec();
  pkt[2..4].copy_from_slice(&reply_flag(false, 0).to_be_bytes());
  pkt[6..8].copy_from_slice(&3u16.to_be_bytes());
  pkt[10..12].copy_from_slice(&0u16.to_be_bytes());
  for (ttl, octet) in [(100u32, 1u8), (30u32, 2u8)] {
    pkt.extend_from_slice(&[0xC0, 0x0C]);
    pkt.extend_from_slice(&AddrQType::A.code().to_be_bytes());
    pkt.extend_from_slice(&1u16.to_be_bytes());
    pkt.extend_from_slice(&ttl.to_be_bytes());
    pkt.extend_from_slice(&4u16.to_be_bytes());
    pkt.extend_from_slice(&[192, 0, 2, octet]);
  }
  // EDNS0 pseudo-record (root owner per RFC 6891): its one-second TTL must not reach `min_ttl`.
  pkt.push(0x00);
  pkt.extend_from_slice(&41u16.to_be_bytes());
  pkt.extend_from_slice(&4096u16.to_be_bytes());
  pkt.extend_from_slice(&1u32.to_be_bytes());
  pkt.extend_from_slice(&0u16.to_be_bytes());
  let reply = decode_reply(&pkt, 0x9999, QNAME, AddrQType::A).expect("decode");
  assert_eq!(reply.min_ttl, 30);
  assert_eq!(
    reply.addr_li,
    addr_list(&[
      IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1)),
      IpAddr::V4(Ipv4Addr::new(192, 0, 2, 2)),
    ])
  );
}

#[test]
fn decode_rejects_long_pointer_chain() {
  let mut pkt = Vec::new();
  pkt.extend_from_slice(&0xAAAAu16.to_be_bytes());
  pkt.extend_from_slice(&reply_flag(false, 0).to_be_bytes());
  pkt.extend_from_slice(&1u16.to_be_bytes());
  pkt.extend_from_slice(&2u16.to_be_bytes());
  pkt.extend_from_slice(&0u16.to_be_bytes());
  pkt.extend_from_slice(&0u16.to_be_bytes());
  push_question(&mut pkt, QNAME, AddrQType::A);
  // First answer: root name and an OPT body that only advances the cursor.
  pkt.push(0);
  pkt.extend_from_slice(&41u16.to_be_bytes());
  pkt.extend_from_slice(&4096u16.to_be_bytes());
  pkt.extend_from_slice(&0u32.to_be_bytes());
  pkt.extend_from_slice(&60u16.to_be_bytes());
  let filler_start = pkt.len();
  pkt.extend_from_slice(&[0u8; 60]);
  // The second answer name is a pointer to the pair just before it, and every
  // following pair does the same, so each hop moves strictly backwards and the
  // hop budget runs out before the chain reaches the root.
  let start = pkt.len();
  pkt.extend_from_slice(&[0, 0]);
  let mut off = start;
  while off >= filler_start + 2 {
    pkt[off] = 0xC0;
    pkt[off + 1] = u8::try_from(off - 2).expect("link offset");
    off -= 2;
  }
  assert!(matches!(
    decode_reply(&pkt, 0xAAAA, QNAME, AddrQType::A),
    Err(DnsError::MalformedPkt)
  ));
}

#[test]
fn multi_dot_name_rejected() {
  assert!(matches!(
    QueryKey::new("example.com..", AddrQType::A),
    Err(DnsError::InvalidName)
  ));
  assert!(QueryKey::new("example.com.", AddrQType::A).is_ok());
}

#[test]
fn host_map_single_entry_hit_and_other_family_falls_through() {
  let (driver, exec, core) = setup();
  let (sock, nameserver) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let cnt = Rc::new(Cell::new(0));
  let _server = spawn_udp_server(&exec, Rc::clone(&driver), sock, Rc::clone(&cnt), |query| {
    Some(reply_pkt(
      query,
      IpAddr::V6(Ipv6Addr::LOCALHOST),
      TEST_TTL,
      false,
      0,
    ))
  });
  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_host_map(parse_host_file("203.0.113.5 v4.example\n"))
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(NonZeroU8::new(1).unwrap());
  let resolver = Resolver::with_cache(
    core.clone(),
    cfg,
    DnsCache::with_clock(8, Rc::clone(&driver)),
  );
  let (hit, other) = exec
    .block_on(async {
      let hit = resolver.resolve("v4.example", AddrQType::A).await?;
      assert_eq!(cnt.get(), 0, "a table hit must not reach the network");
      let other = resolver.resolve("v4.example", AddrQType::Aaaa).await?;
      Ok::<_, DnsError>((hit, other))
    })
    .expect("host table lookups");
  assert_eq!(hit, addr_list(&[IpAddr::V4(Ipv4Addr::new(203, 0, 113, 5))]));
  // A table entry of the other family must not answer `AAAA` with its IPv4
  // address; the network answer has to win instead.
  assert_eq!(other, addr_list(&[IpAddr::V6(Ipv6Addr::LOCALHOST)]));
  assert_eq!(cnt.get(), 1);
}

#[cfg(feature = "tcp")]
#[test]
fn resolve_auto_host_map_hit_skips_network() {
  let (driver, exec, core) = setup();
  let (sock, nameserver) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let cnt = Rc::new(Cell::new(0));
  let _server = spawn_udp_server(&exec, Rc::clone(&driver), sock, Rc::clone(&cnt), |query| {
    Some(reply_pkt(
      query,
      IpAddr::V6(Ipv6Addr::LOCALHOST),
      TEST_TTL,
      false,
      0,
    ))
  });
  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_host_map(parse_host_file("203.0.113.5 v4.example\n"))
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(NonZeroU8::new(1).unwrap());
  let resolver = Resolver::with_cache(
    core.clone(),
    cfg,
    DnsCache::with_clock(8, Rc::clone(&driver)),
  );
  let (hit, other) = exec
    .block_on(async {
      let hit = resolver.resolve_auto("v4.example", AddrQType::A).await?;
      assert_eq!(cnt.get(), 0, "a table hit must not reach the network");
      let other = resolver.resolve_auto("v4.example", AddrQType::Aaaa).await?;
      Ok::<_, DnsError>((hit, other))
    })
    .expect("resolve_auto lookups");
  assert_eq!(hit, addr_list(&[IpAddr::V4(Ipv4Addr::new(203, 0, 113, 5))]));
  assert_eq!(other, addr_list(&[IpAddr::V6(Ipv6Addr::LOCALHOST)]));
  assert_eq!(cnt.get(), 1);
}

#[test]
fn host_map_drops_literal_key_and_keeps_the_rest() {
  let (driver, exec, core) = setup();
  let cfg = DnsCfg::new().with_host_map([
    (
      "198.51.100.7",
      addr_list(&[IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9))]),
    ),
    (
      "good.example",
      addr_list(&[IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10))]),
    ),
  ]);
  // A literal key cannot enter the table, so it never shadows the literal
  // parser and every other entry keeps its single-address fast path.
  assert!(!cfg.host_map.contains_key("198.51.100.7"));
  assert!(cfg.host_map.contains_key("good.example"));
  let resolver = Resolver::with_cache(
    core.clone(),
    cfg,
    DnsCache::with_clock(8, Rc::clone(&driver)),
  );
  let (literal, good) = exec
    .block_on(async {
      let literal = resolver.resolve("198.51.100.7", AddrQType::A).await?;
      let good = resolver.resolve("good.example", AddrQType::A).await?;
      Ok::<_, DnsError>((literal, good))
    })
    .expect("literal lookups");
  assert_eq!(
    literal,
    addr_list(&[IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7))])
  );
  assert_eq!(
    good,
    addr_list(&[IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10))])
  );
}

#[test]
fn host_map_normalizes_key_at_construction() {
  let (driver, exec, core) = setup();
  let cfg = DnsCfg::new().with_host_map([
    (
      "Bad.Key.",
      addr_list(&[IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9))]),
    ),
    (
      "good.example",
      addr_list(&[IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10))]),
    ),
  ]);
  // The key is normalized on the way in, so the table stores one canonical
  // key and a lookup of either spelling reaches it.
  assert!(cfg.host_map.contains_key("bad.key"));
  assert_eq!(cfg.host_map.len(), 2);
  let resolver = Resolver::with_cache(
    core.clone(),
    cfg,
    DnsCache::with_clock(8, Rc::clone(&driver)),
  );
  exec
    .block_on(async {
      let folded = resolver.resolve("Bad.Key.", AddrQType::A).await?;
      assert_eq!(
        folded,
        addr_list(&[IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9))])
      );
      let hit = resolver.resolve("good.example", AddrQType::A).await?;
      assert_eq!(
        hit,
        addr_list(&[IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10))])
      );
      assert!(matches!(
        resolver.resolve("", AddrQType::A).await,
        Err(DnsError::InvalidName)
      ));
      assert!(matches!(
        resolver.resolve("a..b", AddrQType::A).await,
        Err(DnsError::InvalidName)
      ));
      Ok::<_, DnsError>(())
    })
    .expect("table lookups");
}

#[test]
fn multi_address_host_entry_keeps_every_address() {
  let (driver, exec, core) = setup();
  let addr_li = addr_list(&[
    IpAddr::V4(Ipv4Addr::new(203, 0, 113, 1)),
    IpAddr::V4(Ipv4Addr::new(203, 0, 113, 2)),
    IpAddr::V4(Ipv4Addr::new(203, 0, 113, 3)),
  ]);
  let cfg = DnsCfg::new().with_host_map([("multi.example", addr_li.clone())]);
  let resolver = Resolver::with_cache(
    core.clone(),
    cfg,
    DnsCache::with_clock(8, Rc::clone(&driver)),
  );
  // A third address must not leave a stale single-address probe behind.
  assert_eq!(resolver.resolve_one("multi.example", AddrQType::A), None);
  let out = exec
    .block_on(resolver.resolve("multi.example", AddrQType::A))
    .expect("table lookup");
  assert_eq!(out, addr_li);
}

#[test]
fn ready_one_future_rejects_second_poll_without_panicking() {
  let (driver, _exec, core) = setup();
  let cfg = DnsCfg::new().with_host_map(parse_host_file("127.0.0.9 late.example\n"));
  let resolver = Resolver::with_cache(
    core.clone(),
    cfg,
    DnsCache::with_clock(8, Rc::clone(&driver)),
  );
  let mut fut = pin!(resolver.resolve("late.example", AddrQType::A));
  let mut cx = Context::from_waker(Waker::noop());
  assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Ready(Ok(_))));
  assert!(matches!(
    fut.as_mut().poll(&mut cx),
    Poll::Ready(Err(DnsError::Io(_)))
  ));
}

#[test]
fn dns_error_preserves_message_in_std_io() {
  let err = io::Error::from(DnsError::Timeout);
  assert_eq!(err.kind(), io::ErrorKind::TimedOut);
  assert!(err.to_string().contains("DNS query timed out"), "{err}");
}

#[test]
fn resolver_ttl_capped_at_max_cache_ttl_sec() {
  let (driver, exec, core) = setup();
  let (sock, nameserver) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let cnt = Rc::new(Cell::new(0));
  let _server = spawn_udp_server(&exec, Rc::clone(&driver), sock, Rc::clone(&cnt), |raw| {
    let req = Message::decode(raw).ok()?;
    let q = req.question_li.first()?.clone();
    let mut header = Header {
      id: req.header.id,
      qdcount: 1,
      ..Header::default()
    };
    header.set_response(true);
    header.set_rd(true);
    let mut msg = Message {
      header,
      question_li: vec![q.clone()],
      ..Message::default()
    };
    if q.name.eq_ignore_ascii_case("neg.example") {
      msg.header.set_rcode(RCode::NxDomain);
      msg.authority_li = vec![ResourceRecord {
        name: "example".to_owned(),
        rclass: CLASS_IN,
        ttl: u32::MAX,
        rdata: RData::Soa {
          mname: "ns1.example".to_owned(),
          rname: "hostmaster.example".to_owned(),
          serial: 1,
          refresh: 3600,
          retry: 600,
          expire: 86400,
          minimum: u32::MAX,
        },
      }];
    } else {
      msg.answer_li = vec![ResourceRecord {
        name: q.name,
        rclass: CLASS_IN,
        ttl: u32::MAX,
        rdata: RData::A(TEST_ADDR.octets()),
      }];
    }
    msg.encode().ok()
  });

  let resolver = resolver_at(&core, &driver, nameserver, 8);
  exec.block_on(async {
    let out = resolver
      .resolve("pos.example", AddrQType::A)
      .await
      .expect("positive lookup");
    assert_eq!(out, addr_list(&[IpAddr::V4(TEST_ADDR)]));
    assert!(matches!(
      resolver.resolve("neg.example", AddrQType::A).await,
      Err(DnsError::NxDomain)
    ));
    assert_eq!(cnt.get(), 2);
  });

  // Within MAX_CACHE_TTL_SEC both positive and negative entries stay cached.
  driver.advance_clock(Duration::from_secs(u64::from(MAX_CACHE_TTL_SEC) - 2));
  exec.block_on(async {
    assert_eq!(
      resolver
        .resolve("pos.example", AddrQType::A)
        .await
        .expect("cached positive"),
      addr_list(&[IpAddr::V4(TEST_ADDR)])
    );
    assert!(matches!(
      resolver.resolve("neg.example", AddrQType::A).await,
      Err(DnsError::NxDomain)
    ));
    assert_eq!(cnt.get(), 2);
  });

  // Advancing past MAX_CACHE_TTL_SEC expires both even though wire TTL was u32::MAX.
  driver.advance_clock(Duration::from_secs(3));
  exec.block_on(async {
    assert_eq!(
      resolver
        .resolve("pos.example", AddrQType::A)
        .await
        .expect("re-queried positive"),
      addr_list(&[IpAddr::V4(TEST_ADDR)])
    );
    assert!(matches!(
      resolver.resolve("neg.example", AddrQType::A).await,
      Err(DnsError::NxDomain)
    ));
    assert_eq!(cnt.get(), 4);
  });

  // Also verify decode_reply exposes capped min_ttl / neg_ttl directly.
  let mut req = Message {
    header: Header {
      id: 0x4242,
      qdcount: 1,
      ..Header::default()
    },
    question_li: vec![Question {
      name: "cap.example".to_owned(),
      qtype: QType::A.code(),
      qclass: CLASS_IN,
    }],
    ..Message::default()
  };
  req.header.set_response(true);
  req.answer_li = vec![ResourceRecord {
    name: "cap.example".to_owned(),
    rclass: CLASS_IN,
    ttl: u32::MAX,
    rdata: RData::A(TEST_ADDR.octets()),
  }];
  let wire = req.encode().expect("encode");
  let decoded = decode_reply(&wire, 0x4242, "cap.example", AddrQType::A).expect("decode");
  assert_eq!(decoded.min_ttl, MAX_CACHE_TTL_SEC);
}
