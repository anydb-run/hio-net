//! Codec, configuration, and singleflight tests for `hio_dns`.

mod common;

use std::{
  cell::Cell,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  num::NonZeroU8,
  rc::Rc,
  time::Duration,
};

use common::{
  QNAME, TEST_ADDR, TEST_TTL, addr_list, bind_udp, push_question, reply_flag, reply_pkt,
  resolver_at, setup, spawn_udp_server,
};
use hio_buf::{LocalBuf, LocalBufMut};
use hio_dns::{
  AddrQType, DnsCache, DnsCfg, DnsError, EDNS_OPT_LEN, HostName, HostSlot, MAX_PKT_LEN, QueryKey,
  Resolver, decode_reply, encode_query, parse_host_file, parse_resolv_conf,
};
use hio_exec::sleep;
use hio_trait::UdpDriver;

const CALLER_CNT: usize = 1000;
const ANSWER_BODY_START: usize = 12 + 13 + 4;

fn answer_pkt(id: u16, body: &[u8]) -> Vec<u8> {
  let mut pkt = Vec::with_capacity(ANSWER_BODY_START + body.len());
  pkt.extend_from_slice(&id.to_be_bytes());
  pkt.extend_from_slice(&reply_flag(false, 0).to_be_bytes());
  pkt.extend_from_slice(&1u16.to_be_bytes());
  pkt.extend_from_slice(&1u16.to_be_bytes());
  pkt.extend_from_slice(&0u16.to_be_bytes());
  pkt.extend_from_slice(&0u16.to_be_bytes());
  push_question(&mut pkt, QNAME, AddrQType::A);
  pkt.extend_from_slice(body);
  pkt
}

fn headless_pkt(id: u16) -> Vec<u8> {
  let mut pkt = Vec::with_capacity(12);
  pkt.extend_from_slice(&id.to_be_bytes());
  pkt.extend_from_slice(&reply_flag(false, 0).to_be_bytes());
  pkt.extend_from_slice(&[0u8; 8]);
  pkt
}

fn negative_pkt(query: &[u8], rcode: u8, ttl: u32, minimum: u32) -> Vec<u8> {
  let question = &query[..query.len() - EDNS_OPT_LEN];
  let mut out = question.to_vec();
  out[2..4].copy_from_slice(&reply_flag(false, rcode).to_be_bytes());
  out[6..8].copy_from_slice(&0u16.to_be_bytes());
  out[8..10].copy_from_slice(&1u16.to_be_bytes());
  out[10..12].fill(0);
  out.extend_from_slice(&[0xC0, 0x0C]);
  out.extend_from_slice(&6u16.to_be_bytes());
  out.extend_from_slice(&1u16.to_be_bytes());
  out.extend_from_slice(&ttl.to_be_bytes());
  out.extend_from_slice(&22u16.to_be_bytes());
  out.extend_from_slice(&[0, 0]);
  for val in [1u32, 2, 3, 4, minimum] {
    out.extend_from_slice(&val.to_be_bytes());
  }
  out
}

#[test]
fn encode_writes_one_question() {
  let mut pkt = LocalBufMut::with_cap(MAX_PKT_LEN);
  let len = encode_query(&mut pkt, 0x1234, "example.com", AddrQType::A).expect("encode");
  let pkt = pkt.as_slice();
  assert_eq!(len, 12 + 13 + 4 + EDNS_OPT_LEN);
  assert_eq!(&pkt[..2], &0x1234u16.to_be_bytes());
  assert_eq!(pkt[4..6], 1u16.to_be_bytes());
  assert_eq!(pkt[12], 7);
  assert_eq!(&pkt[13..20], b"example");
  assert_eq!(pkt[20], 3);
  assert_eq!(&pkt[21..24], b"com");
  assert_eq!(pkt[24], 0);
  assert_eq!(pkt[25..27], 1u16.to_be_bytes());
  assert_eq!(pkt[27..29], 1u16.to_be_bytes());
  // One additional record: the EDNS0 OPT pseudo-RR advertising 1232 bytes.
  assert_eq!(pkt[10..12], 1u16.to_be_bytes());
  assert_eq!(pkt[29], 0);
  assert_eq!(pkt[30..32], 41u16.to_be_bytes());
  assert_eq!(pkt[32..34], 1232u16.to_be_bytes());
}

#[test]
fn encode_rejects_bad_name() {
  let mut pkt = LocalBufMut::with_cap(MAX_PKT_LEN);
  assert!(matches!(
    encode_query(&mut pkt, 1, "", AddrQType::A),
    Err(DnsError::InvalidName)
  ));
  // Label and total wire-form limits are enforced by `encode_query` itself, so
  // a raw caller cannot silently truncate a length octet or overflow the
  // advertised datagram.
  for bad in [
    "a".repeat(64),
    format!("{}.com", "a".repeat(64)),
    format!("{}.com", "a".repeat(256)),
    "a..b".to_owned(),
  ] {
    assert!(
      matches!(
        encode_query(&mut pkt, 1, &bad, AddrQType::A),
        Err(DnsError::InvalidName)
      ),
      "must reject {bad:?}"
    );
  }
  // Four maximal labels exceed `MAX_NAME_LEN` without any single label failing.
  let long_name = vec!["a".repeat(63); 4].join(".");
  assert!(HostName::new(&long_name).is_none());
  assert!(matches!(
    encode_query(&mut pkt, 1, &long_name, AddrQType::A),
    Err(DnsError::InvalidName)
  ));
  let long_label = format!("{}.example", "a".repeat(64));
  assert!(HostName::new(&long_label).is_none());
  assert!(HostName::new("a..b").is_none());
}

#[test]
fn encode_accepts_maximal_label_and_trailing_dot() {
  let mut plain = LocalBufMut::with_cap(MAX_PKT_LEN);
  let plain_len = encode_query(&mut plain, 3, "example.com", AddrQType::A).expect("encode");
  let mut dotted = LocalBufMut::with_cap(MAX_PKT_LEN);
  let dotted_len = encode_query(&mut dotted, 3, "example.com.", AddrQType::A).expect("encode");
  assert_eq!(plain.as_slice(), dotted.as_slice());
  assert_eq!(plain_len, dotted_len);

  let mut pkt = LocalBufMut::with_cap(MAX_PKT_LEN);
  let label = "a".repeat(63);
  let len = encode_query(&mut pkt, 2, &label, AddrQType::A).expect("63-byte label");
  assert_eq!(pkt.as_slice()[12], 63);
  assert_eq!(len, 12 + 64 + 1 + 4 + EDNS_OPT_LEN);
  let joined = format!("{label}.com");
  encode_query(&mut pkt, 2, &joined, AddrQType::A).expect("63-byte label plus tld");
}

#[test]
fn decode_extracts_address_and_ttl() {
  let mut query = LocalBufMut::with_cap(MAX_PKT_LEN);
  encode_query(&mut query, 7, "example.com", AddrQType::A).expect("encode");
  let pkt = reply_pkt(query.as_slice(), IpAddr::V4(TEST_ADDR), TEST_TTL, false, 0);
  let reply = decode_reply(&pkt, 7, QNAME, AddrQType::A).expect("decode");
  assert!(!reply.truncated);
  assert_eq!(reply.min_ttl, TEST_TTL);
  assert_eq!(reply.addr_li, addr_list(&[IpAddr::V4(TEST_ADDR)]));
}

#[test]
fn decode_rejects_cyclic_pointer() {
  // The name points at its own first octet, which is a forward jump.
  let body = [
    0xC0,
    ANSWER_BODY_START as u8,
    0x00,
    0x01,
    0x00,
    0x01,
    0,
    0,
    0,
    0,
    0x00,
    0x04,
    1,
    2,
    3,
    4,
  ];
  let pkt = answer_pkt(0x2222, &body);
  assert!(matches!(
    decode_reply(&pkt, 0x2222, QNAME, AddrQType::A),
    Err(DnsError::MalformedPkt)
  ));
}

#[test]
fn decode_rejects_forward_and_out_of_bounds_pointer() {
  // Aim two bytes into the answer body, so the pointer still jumps forward
  // instead of naming bytes that precede it.
  let target = ANSWER_BODY_START + 2;
  let forward = [
    0xC0 | (target >> 8) as u8,
    target as u8,
    0x00,
    0x01,
    0x00,
    0x01,
    0,
    0,
    0,
    0,
    0x00,
    0x04,
    1,
    2,
    3,
    4,
  ];
  let pkt = answer_pkt(0x3333, &forward);
  assert!(matches!(
    decode_reply(&pkt, 0x3333, QNAME, AddrQType::A),
    Err(DnsError::MalformedPkt)
  ));
  let outside = [
    0xC0, 0xFF, 0x00, 0x01, 0x00, 0x01, 0, 0, 0, 0, 0x00, 0x04, 1, 2, 3, 4,
  ];
  let pkt = answer_pkt(0x3334, &outside);
  assert!(matches!(
    decode_reply(&pkt, 0x3334, QNAME, AddrQType::A),
    Err(DnsError::MalformedPkt)
  ));
}

#[test]
fn decode_rejects_malformed_body() {
  let short = answer_pkt(0x4444, &[0x00, 0x00, 0x01]);
  assert!(matches!(
    decode_reply(&short, 0x4444, QNAME, AddrQType::A),
    Err(DnsError::MalformedPkt)
  ));
  let overrun = [
    0x00, 0x00, 0x01, 0x00, 0x01, 0, 0, 0, 0, 0x00, 0x0A, 1, 2, 3, 4,
  ];
  let pkt = answer_pkt(0x4445, &overrun);
  assert!(matches!(
    decode_reply(&pkt, 0x4445, QNAME, AddrQType::A),
    Err(DnsError::MalformedPkt)
  ));
}

#[test]
fn decode_rejects_reserved_label_and_overrun() {
  let reserved = answer_pkt(
    0x5555,
    &[
      0x40, 0x00, 0x01, 0x00, 0x01, 0, 0, 0, 0, 0x00, 0x04, 1, 2, 3, 4,
    ],
  );
  assert!(matches!(
    decode_reply(&reserved, 0x5555, QNAME, AddrQType::A),
    Err(DnsError::MalformedPkt)
  ));
  let overrun = answer_pkt(0x5556, &[0x3F, 0, 0]);
  assert!(matches!(
    decode_reply(&overrun, 0x5556, QNAME, AddrQType::A),
    Err(DnsError::MalformedPkt)
  ));
}

#[test]
fn decode_rejects_question_type_mismatch() {
  let mut query = LocalBufMut::with_cap(MAX_PKT_LEN);
  let len = encode_query(&mut query, 0x6666, "example.com", AddrQType::A).expect("encode");
  let mut pkt = reply_pkt(query.as_slice(), IpAddr::V4(TEST_ADDR), TEST_TTL, false, 0);
  let qtype_off = len - 4 - EDNS_OPT_LEN;
  pkt[qtype_off..qtype_off + 2].copy_from_slice(&AddrQType::Aaaa.code().to_be_bytes());
  assert!(matches!(
    decode_reply(&pkt, 0x6666, QNAME, AddrQType::A),
    Err(DnsError::MalformedPkt)
  ));
}

#[test]
fn decode_rejects_question_class_mismatch() {
  let mut query = LocalBufMut::with_cap(MAX_PKT_LEN);
  let len = encode_query(&mut query, 0x6667, "example.com", AddrQType::A).expect("encode");
  let mut pkt = reply_pkt(query.as_slice(), IpAddr::V4(TEST_ADDR), TEST_TTL, false, 0);
  let qclass_off = len - 2 - EDNS_OPT_LEN;
  // Class CH (3) echoes the right name and type but is not the IN class the
  // query asked for, so the forged or stale reply must be rejected.
  pkt[qclass_off..qclass_off + 2].copy_from_slice(&3u16.to_be_bytes());
  assert!(matches!(
    decode_reply(&pkt, 0x6667, QNAME, AddrQType::A),
    Err(DnsError::MalformedPkt)
  ));
}

#[test]
fn decode_rejects_mismatched_question_name() {
  let mut query = LocalBufMut::with_cap(MAX_PKT_LEN);
  encode_query(&mut query, 0x6767, "stale.example", AddrQType::A).expect("encode");
  let pkt = reply_pkt(query.as_slice(), IpAddr::V4(TEST_ADDR), TEST_TTL, false, 0);
  // Same transaction id and record type as the live query, but the answer
  // belongs to the previous question and must not reach its cache entry.
  assert!(matches!(
    decode_reply(&pkt, 0x6767, QNAME, AddrQType::A),
    Err(DnsError::MalformedPkt)
  ));
}

#[test]
fn decode_rejects_headless_reply() {
  let pkt = headless_pkt(0x7777);
  assert!(matches!(
    decode_reply(&pkt, 0x7777, QNAME, AddrQType::A),
    Err(DnsError::MalformedPkt)
  ));
}

#[test]
fn decode_accepts_question_name_case_difference() {
  let mut query = LocalBufMut::with_cap(MAX_PKT_LEN);
  encode_query(&mut query, 0x6868, "Example.COM", AddrQType::A).expect("encode");
  let pkt = reply_pkt(query.as_slice(), IpAddr::V4(TEST_ADDR), TEST_TTL, false, 0);
  let reply = decode_reply(&pkt, 0x6868, QNAME, AddrQType::A).expect("decode");
  assert_eq!(reply.addr_li, addr_list(&[IpAddr::V4(TEST_ADDR)]));
}

#[test]
fn decode_accepts_answer_name_pointer_to_question() {
  let mut pkt = Vec::new();
  pkt.extend_from_slice(&0x6969u16.to_be_bytes());
  pkt.extend_from_slice(&reply_flag(false, 0).to_be_bytes());
  pkt.extend_from_slice(&1u16.to_be_bytes());
  pkt.extend_from_slice(&1u16.to_be_bytes());
  pkt.extend_from_slice(&[0u8; 4]);
  push_question(&mut pkt, QNAME, AddrQType::A);
  // Owner name: a compression pointer back to the question name at offset 12.
  pkt.extend_from_slice(&[0xC0, 0x0C]);
  pkt.extend_from_slice(&1u16.to_be_bytes());
  pkt.extend_from_slice(&1u16.to_be_bytes());
  pkt.extend_from_slice(&TEST_TTL.to_be_bytes());
  pkt.extend_from_slice(&4u16.to_be_bytes());
  pkt.extend_from_slice(&TEST_ADDR.octets());
  let reply = decode_reply(&pkt, 0x6969, QNAME, AddrQType::A).expect("decode");
  assert_eq!(reply.addr_li, addr_list(&[IpAddr::V4(TEST_ADDR)]));
}

#[test]
fn decode_maps_truncation_and_rcode() {
  let mut query = LocalBufMut::with_cap(MAX_PKT_LEN);
  encode_query(&mut query, 9, "example.com", AddrQType::A).expect("encode");
  let truncated = reply_pkt(query.as_slice(), IpAddr::V4(TEST_ADDR), 0, true, 0);
  let reply = decode_reply(&truncated, 9, QNAME, AddrQType::A).expect("decode");
  assert!(reply.truncated);
  assert!(reply.addr_li.is_empty());
  let nx = reply_pkt(query.as_slice(), IpAddr::V4(TEST_ADDR), 0, false, 3);
  let nx_reply = decode_reply(&nx, 9, QNAME, AddrQType::A).expect("decode nx");
  assert_eq!(nx_reply.rcode, 3);
  assert!(nx_reply.addr_li.is_empty());
  // A reply without an SOA has no negative TTL to cache.
  assert!(nx_reply.neg_ttl.is_none());
  let fail = reply_pkt(query.as_slice(), IpAddr::V4(TEST_ADDR), 0, false, 2);
  assert!(matches!(
    decode_reply(&fail, 9, QNAME, AddrQType::A),
    Err(DnsError::ServerFail)
  ));
}

#[test]
fn negative_answer_decodes_soa_ttl() {
  let mut query = LocalBufMut::with_cap(MAX_PKT_LEN);
  encode_query(&mut query, 0x1234, "missing.example", AddrQType::A).expect("encode");
  // MINIMUM is smaller than the record TTL, so RFC 2308 picks MINIMUM.
  let pkt = negative_pkt(query.as_slice(), 3, 60, 15);
  let reply = decode_reply(&pkt, 0x1234, "missing.example", AddrQType::A).expect("decode nx");
  assert_eq!(reply.neg_ttl, Some(15));
  assert_eq!(reply.rcode, 3);
  // NODATA carries the same authority section with a NOERROR code.
  let pkt = negative_pkt(query.as_slice(), 0, 60, 60);
  let reply = decode_reply(&pkt, 0x1234, "missing.example", AddrQType::A).expect("decode nodata");
  assert_eq!(reply.neg_ttl, Some(60));
  assert_eq!(reply.rcode, 0);
  assert!(reply.addr_li.is_empty());
}

#[test]
fn nxdomain_is_cached_for_the_soa_ttl() {
  let (driver, exec, core) = setup();
  let (sock, nameserver) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let cnt = Rc::new(Cell::new(0));
  let _server = spawn_udp_server(&exec, Rc::clone(&driver), sock, Rc::clone(&cnt), |query| {
    Some(negative_pkt(query, 3, 60, 10))
  });
  let resolver = resolver_at(&core, &driver, nameserver, 8);
  exec
    .block_on(async {
      for _ in 0..2 {
        assert!(matches!(
          resolver.resolve("missing.example", AddrQType::A).await,
          Err(DnsError::NxDomain)
        ));
      }
      Ok::<_, DnsError>(())
    })
    .expect("negative lookups");
  assert_eq!(
    cnt.get(),
    1,
    "the second lookup must hit the negative cache"
  );
  driver.advance_clock(Duration::from_secs(11));
  exec
    .block_on(async {
      assert!(matches!(
        resolver.resolve("missing.example", AddrQType::A).await,
        Err(DnsError::NxDomain)
      ));
      Ok::<_, DnsError>(())
    })
    .expect("expired negative lookup");
  assert_eq!(cnt.get(), 2, "the SOA TTL must bound the negative cache");
}

#[test]
fn nodata_is_cached_but_soa_less_nxdomain_is_not() {
  let (driver, exec, core) = setup();
  let (sock, nameserver) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let cnt = Rc::new(Cell::new(0));
  let _server = spawn_udp_server(&exec, Rc::clone(&driver), sock, Rc::clone(&cnt), |query| {
    // The qtype decides the negative kind: A asks for a name that only has no
    // A record (NODATA with an SOA), AAAA asks for one with no SOA at all.
    let qtype_off = query.len() - EDNS_OPT_LEN - 4;
    if u16::from_be_bytes([query[qtype_off], query[qtype_off + 1]]) == AddrQType::A.code() {
      Some(negative_pkt(query, 0, 60, 60))
    } else {
      Some(reply_pkt(query, IpAddr::V4(TEST_ADDR), 0, false, 3))
    }
  });
  let resolver = resolver_at(&core, &driver, nameserver, 8);
  exec
    .block_on(async {
      for _ in 0..2 {
        assert!(matches!(
          resolver.resolve("empty.example", AddrQType::A).await,
          Err(DnsError::NoRecord)
        ));
      }
      for _ in 0..2 {
        assert!(matches!(
          resolver.resolve("missing.example", AddrQType::Aaaa).await,
          Err(DnsError::NxDomain)
        ));
      }
      Ok::<_, DnsError>(())
    })
    .expect("negative lookups");
  assert_eq!(cnt.get(), 3, "only the SOA-less NXDOMAIN is queried twice");
}

#[test]
fn resolv_conf_parsing() {
  let text = "\
# primary
nameserver 1.1.1.1
nameserver 8.8.8.8 # fallback
nameserver ::1
nameserver not-an-address
options ndots:2
; secondary
nameserver 9.9.9.9
";
  let addr_li = parse_resolv_conf(text);
  assert_eq!(
    addr_li,
    vec![
      SocketAddr::from(([1, 1, 1, 1], 53)),
      SocketAddr::from(([8, 8, 8, 8], 53)),
      SocketAddr::from((Ipv6Addr::LOCALHOST, 53)),
      SocketAddr::from(([9, 9, 9, 9], 53)),
    ]
  );
}

#[test]
fn host_file_parsing() {
  let text = "\
# loopback
127.0.0.1 localhost LocalHost
::1 localhost
192.0.2.10 Example.COM www.example.com
not-an-ip ignored
";
  let map = parse_host_file(text);
  let localhost = map.get("localhost").expect("localhost entry");
  assert_eq!(
    localhost,
    &addr_list(&[
      IpAddr::V4(Ipv4Addr::LOCALHOST),
      IpAddr::V6(Ipv6Addr::LOCALHOST)
    ])
  );
  let example = map.get("example.com").expect("example entry");
  assert_eq!(example, &addr_list(&[IpAddr::V4(TEST_ADDR)]));
  assert_eq!(
    map.get("www.example.com").expect("alias entry"),
    &addr_list(&[IpAddr::V4(TEST_ADDR)])
  );
  assert!(!map.contains_key("ignored"));
}

#[test]
fn local_answer_skips_network() {
  let (driver, exec, core) = setup();
  let (sock, nameserver) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let cnt = Rc::new(Cell::new(0));
  let cnt_server = Rc::clone(&cnt);
  let _server = spawn_udp_server(&exec, Rc::clone(&driver), sock, cnt_server, |query| {
    Some(reply_pkt(query, IpAddr::V4(TEST_ADDR), TEST_TTL, false, 0))
  });
  let mut cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(NonZeroU8::new(1).unwrap());
  cfg.host_map = parse_host_file("127.0.0.9 cached.example\n")
    .into_iter()
    .map(|(host, addr_li)| (host, HostSlot::new(addr_li)))
    .collect();
  cfg
    .host_map
    .entry(HostName::new("example.com").expect("valid host"))
    .or_default()
    .push(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 5)));
  let resolver = Resolver::with_cache(
    core.clone(),
    cfg,
    DnsCache::with_clock(8, Rc::clone(&driver)),
  );
  let local = exec.block_on(async {
    let from_host = resolver.resolve("cached.example", AddrQType::A).await?;
    let from_table = resolver.resolve("example.com", AddrQType::A).await?;
    let literal = resolver.resolve("198.51.100.7", AddrQType::A).await?;
    Ok::<_, DnsError>((from_host, from_table, literal))
  });
  let (from_host, from_table, literal) = local.expect("local lookup");
  assert_eq!(
    from_host,
    addr_list(&[IpAddr::V4(Ipv4Addr::new(127, 0, 0, 9))])
  );
  assert_eq!(
    from_table,
    addr_list(&[IpAddr::V4(Ipv4Addr::new(203, 0, 113, 5))])
  );
  assert_eq!(
    literal,
    addr_list(&[IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7))])
  );
  assert_eq!(cnt.get(), 0);
}

#[test]
fn singleflight_1000_lookup() {
  let (driver, exec, core) = setup();
  let (sock, nameserver) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let cnt = Rc::new(Cell::new(0));
  let cnt_server = Rc::clone(&cnt);
  let server_driver = Rc::clone(&driver);
  let _server = exec.spawn(async move {
    loop {
      let (res, buf) = server_driver
        .udp_recv_from(&sock, LocalBufMut::with_cap(MAX_PKT_LEN))
        .await;
      let Ok((n, src)) = res else {
        continue;
      };
      cnt_server.set(cnt_server.get() + 1);
      // Keep the leader waiting while every caller joins the in-flight slot.
      sleep(Duration::from_millis(50)).await;
      let pkt = reply_pkt(
        &buf.as_slice()[..n],
        IpAddr::V4(TEST_ADDR),
        TEST_TTL,
        false,
        0,
      );
      let _ = server_driver
        .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
        .await;
    }
  });
  let resolver = resolver_at(&core, &driver, nameserver, 16);
  exec.block_on(async {
    let mut handle_li = Vec::with_capacity(CALLER_CNT);
    for _ in 0..CALLER_CNT {
      let resolver = resolver.clone();
      handle_li.push(hio_exec::spawn_local(async move {
        resolver.resolve("example.com", AddrQType::A).await
      }));
    }
    for handle in handle_li {
      let addr_li = handle.await.expect("task").expect("lookup");
      assert_eq!(addr_li, addr_list(&[IpAddr::V4(TEST_ADDR)]));
    }
  });
  assert_eq!(cnt.get(), 1);
}

#[test]
fn reclaim_hook_evicts_expired_entry() {
  let (driver, exec, _core) = setup();
  let _guard = exec.enter();
  let cache = DnsCache::with_clock(8, Rc::clone(&driver));
  let key = QueryKey::new("example.com", AddrQType::A).expect("key");
  cache.insert(key.clone(), addr_list(&[IpAddr::V4(TEST_ADDR)]), 1);
  assert_eq!(cache.len(), 1);
  assert!(cache.get(&key).is_some());
  driver.advance_clock(Duration::from_secs(2));
  let stat = exec.ctx().advance_time(driver.now_ns());
  assert!(stat.reclaimed >= 1);
  assert_eq!(cache.len(), 0);
  assert!(cache.get(&key).is_none());
}

#[test]
fn reclaim_hook_holds_no_strong_cache() {
  let (driver, exec, _core) = setup();
  let _guard = exec.enter();
  let cache = DnsCache::with_clock(8, Rc::clone(&driver));
  // The executor stores a strong hook, so the hook itself must hold the cache
  // weakly or the last user handle would never drop.
  assert_eq!(Rc::strong_count(&cache), 1);
  cache.enable_reclaim();
  assert_eq!(Rc::strong_count(&cache), 1);
}

#[test]
fn cache_evicts_least_recently_used() {
  let (driver, _exec, _core) = setup();
  let cache = DnsCache::with_clock(2, Rc::clone(&driver));
  let key_a = QueryKey::new("a.example", AddrQType::A).expect("key");
  let key_b = QueryKey::new("b.example", AddrQType::A).expect("key");
  let key_c = QueryKey::new("c.example", AddrQType::A).expect("key");
  cache.insert(key_a.clone(), addr_list(&[IpAddr::V4(TEST_ADDR)]), 60);
  cache.insert(key_b.clone(), addr_list(&[IpAddr::V4(TEST_ADDR)]), 60);
  assert!(cache.get(&key_a).is_some());
  cache.insert(key_c, addr_list(&[IpAddr::V4(TEST_ADDR)]), 60);
  assert_eq!(cache.len(), 2);
  assert!(cache.get(&key_a).is_some());
  assert!(cache.get(&key_b).is_none());
}

#[test]
fn mixed_case_and_trailing_dot_hit_local_source() {
  let (driver, exec, core) = setup();
  let (sock, nameserver) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let cnt = Rc::new(Cell::new(0));
  let _server = spawn_udp_server(&exec, Rc::clone(&driver), sock, Rc::clone(&cnt), |query| {
    Some(reply_pkt(query, IpAddr::V4(TEST_ADDR), TEST_TTL, false, 0))
  });
  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_host_map(parse_host_file(
      "203.0.113.5 Local.Example\n203.0.113.6 3com.example\n203.0.113.7 [::1]\n",
    ))
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(NonZeroU8::new(1).unwrap());
  let resolver = Resolver::with_cache(
    core.clone(),
    cfg,
    DnsCache::with_clock(8, Rc::clone(&driver)),
  );
  resolver.cache().insert(
    QueryKey::new("Cached.Example.", AddrQType::A).expect("key"),
    addr_list(&[IpAddr::V4(TEST_ADDR)]),
    TEST_TTL,
  );
  let (local, digit, bracket, cached) = exec
    .block_on(async {
      let local = resolver.resolve("LOCAL.EXAMPLE.", AddrQType::A).await?;
      // A digit-leading name is not an IP literal and must still reach the table.
      let digit = resolver.resolve("3com.example", AddrQType::A).await?;
      // Brackets are not an IP literal either, so the table answers after a
      // failed parse, exactly as before the fast-path guard.
      let bracket = resolver.resolve("[::1]", AddrQType::A).await?;
      let cached = resolver.resolve("CACHED.EXAMPLE.", AddrQType::A).await?;
      Ok::<_, DnsError>((local, digit, bracket, cached))
    })
    .expect("local lookups");
  assert_eq!(
    local,
    addr_list(&[IpAddr::V4(Ipv4Addr::new(203, 0, 113, 5))])
  );
  assert_eq!(
    digit,
    addr_list(&[IpAddr::V4(Ipv4Addr::new(203, 0, 113, 6))])
  );
  assert_eq!(
    bracket,
    addr_list(&[IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7))])
  );
  assert_eq!(cached, addr_list(&[IpAddr::V4(TEST_ADDR)]));
  assert_eq!(cnt.get(), 0);
}
