//! Cache, negative TTL, TCP fallback, and resolver lifecycle tests for `hio_dns`.

#[path = "../common/mod.rs"]
pub(crate) mod common;

pub(crate) use core::{
  pin::pin,
  task::{Context, Poll, Waker},
};
pub(crate) use std::{
  cell::Cell,
  io,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  num::NonZeroU8,
  rc::Rc,
  time::Duration,
};

pub(crate) use common::{
  QNAME, TEST_ADDR, TEST_TTL, addr_list, bind_udp, open_sock, push_question, reply_flag, reply_pkt,
  resolver_at, setup, spawn_udp_server,
};
pub(crate) use dns_wire::{
  CLASS_IN, Header, Message, QType, Question, RCode, RData, ResourceRecord,
};
pub(crate) use hio_buf::{LocalBuf, LocalBufMut};
pub(crate) use hio_dns::{
  AddrQType, DnsCache, DnsCfg, DnsError, EDNS_OPT_LEN, MAX_CACHE_TTL_SEC, MAX_PKT_LEN, QueryKey,
  Resolver, decode_reply, encode_query, parse_host_file,
};
pub(crate) use hio_exec::{sleep, spawn_local, yield_now};
pub(crate) use hio_mock::{MockDriver, MockSock};
pub(crate) use hio_net::NetCore;
#[cfg(feature = "tcp")]
pub(crate) use hio_trait::{IoError, IoResult, NetDriver, TcpDriver};
pub(crate) use hio_trait::{SockType, UdpDriver};

pub(crate) const NS_PER_MS: u64 = 1_000_000;

#[cfg(feature = "tcp")]
pub(crate) fn bind_tcp(core: &NetCore<MockDriver>, addr: SocketAddr) -> (MockSock, SocketAddr) {
  let sock = open_sock(core, SockType::Stream);
  core.driver().tcp_bind(&sock, addr).expect("bind stream");
  core.driver().tcp_listen(&sock, 16).expect("listen");
  let local = core.driver().tcp_local_addr(&sock).expect("listener");
  (sock, local)
}

pub(crate) async fn yield_until(cond: impl Fn() -> bool, what: &str) {
  const YIELD_MAX: usize = 10_000;
  for _ in 0..YIELD_MAX {
    if cond() {
      return;
    }
    yield_now().await;
  }
  panic!("the test timed out waiting for {what}");
}

#[cfg(feature = "tcp")]
pub(crate) async fn tcp_read_exact(
  driver: &MockDriver,
  sock: &MockSock,
  dst: &mut [u8],
) -> IoResult<()> {
  let mut off = 0usize;
  while off < dst.len() {
    let buf = LocalBufMut::with_cap(dst.len() - off);
    let (res, buf) = driver.tcp_recv(sock, buf).await;
    let n = res?;
    if n == 0 {
      return Err(IoError::from(io::Error::from(io::ErrorKind::UnexpectedEof)));
    }
    dst[off..off + n].copy_from_slice(&buf.as_slice()[..n]);
    off += n;
  }
  Ok(())
}

#[cfg(feature = "tcp")]
pub(crate) async fn tcp_write_all(
  driver: &MockDriver,
  sock: &MockSock,
  data: &[u8],
) -> IoResult<()> {
  let mut off = 0usize;
  while off < data.len() {
    let (res, _buf) = driver
      .tcp_send(sock, LocalBuf::copy_from_slice(&data[off..]))
      .await;
    let n = res?;
    if n == 0 {
      return Err(IoError::from(io::Error::from(io::ErrorKind::WriteZero)));
    }
    off += n;
  }
  Ok(())
}

#[test]
fn cache_keeps_a_and_aaaa_slot_apart() {
  let (driver, _exec, _core) = setup();
  let cache = DnsCache::with_clock(8, Rc::clone(&driver));
  let key_a = QueryKey::new("dual.example", AddrQType::A).expect("key");
  let key_aaaa = QueryKey::new("dual.example", AddrQType::Aaaa).expect("key");
  let v4 = IpAddr::V4(TEST_ADDR);
  let v6 = IpAddr::V6(Ipv6Addr::LOCALHOST);
  cache.insert(key_a.clone(), addr_list(&[v4]), TEST_TTL);
  cache.insert(key_aaaa.clone(), addr_list(&[v6]), TEST_TTL);
  assert_eq!(cache.len(), 2);
  assert_eq!(cache.get(&key_a).as_deref(), Some(&addr_list(&[v4])));
  assert_eq!(cache.get(&key_aaaa).as_deref(), Some(&addr_list(&[v6])));
  let missing = QueryKey::new("other.example", AddrQType::A).expect("key");
  assert!(cache.get(&missing).is_none());
}

#[test]
fn cache_expires_a_and_aaaa_slot_independently() {
  let (driver, _exec, _core) = setup();
  let cache = DnsCache::with_clock(8, Rc::clone(&driver));
  let key_a = QueryKey::new("ttl.example", AddrQType::A).expect("key");
  let key_aaaa = QueryKey::new("ttl.example", AddrQType::Aaaa).expect("key");
  let v6 = IpAddr::V6(Ipv6Addr::LOCALHOST);
  cache.insert(key_a.clone(), addr_list(&[IpAddr::V4(TEST_ADDR)]), 1);
  cache.insert(key_aaaa.clone(), addr_list(&[v6]), TEST_TTL);
  driver.advance_clock(Duration::from_secs(2));
  assert!(cache.get(&key_a).is_none());
  assert_eq!(cache.get(&key_aaaa).as_deref(), Some(&addr_list(&[v6])));
  assert_eq!(cache.len(), 1);
}

#[test]
fn evict_expired_drop_only_the_stale_slot() {
  let (driver, _exec, _core) = setup();
  let cache = DnsCache::with_clock(8, Rc::clone(&driver));
  let key_a = QueryKey::new("reclaim.example", AddrQType::A).expect("key");
  let key_aaaa = QueryKey::new("reclaim.example", AddrQType::Aaaa).expect("key");
  let v6 = IpAddr::V6(Ipv6Addr::LOCALHOST);
  cache.insert(key_a.clone(), addr_list(&[IpAddr::V4(TEST_ADDR)]), 1);
  cache.insert(key_aaaa.clone(), addr_list(&[v6]), TEST_TTL);
  driver.advance_clock(Duration::from_secs(2));
  assert_eq!(cache.evict_expired(), 1);
  assert_eq!(cache.len(), 1);
  assert!(cache.get(&key_a).is_none());
  assert_eq!(cache.get(&key_aaaa).as_deref(), Some(&addr_list(&[v6])));
}

#[test]
fn cache_evict_one_slot_and_keep_the_other() {
  let (driver, _exec, _core) = setup();
  let cache = DnsCache::with_clock(2, Rc::clone(&driver));
  let key_a = QueryKey::new("lru.example", AddrQType::A).expect("key");
  let key_aaaa = QueryKey::new("lru.example", AddrQType::Aaaa).expect("key");
  let key_other = QueryKey::new("other.example", AddrQType::A).expect("key");
  let v4 = IpAddr::V4(TEST_ADDR);
  let v6 = IpAddr::V6(Ipv6Addr::LOCALHOST);
  cache.insert(key_a.clone(), addr_list(&[v4]), TEST_TTL);
  cache.insert(key_aaaa.clone(), addr_list(&[v6]), TEST_TTL);
  // Refreshing AAAA leaves A as the least recently used slot.
  assert_eq!(cache.get(&key_aaaa).as_deref(), Some(&addr_list(&[v6])));
  cache.insert(key_other, addr_list(&[v4]), TEST_TTL);
  assert_eq!(cache.len(), 2);
  assert!(cache.get(&key_a).is_none());
  assert_eq!(cache.get(&key_aaaa).as_deref(), Some(&addr_list(&[v6])));
}

#[test]
fn cache_drop_host_key_after_last_slot_left() {
  let (driver, _exec, _core) = setup();
  let cache = DnsCache::with_clock(2, Rc::clone(&driver));
  let key_a = QueryKey::new("gone.example", AddrQType::A).expect("key");
  let key_aaaa = QueryKey::new("gone.example", AddrQType::Aaaa).expect("key");
  let v4 = IpAddr::V4(TEST_ADDR);
  let v6 = IpAddr::V6(Ipv6Addr::LOCALHOST);
  cache.insert(key_a.clone(), addr_list(&[v4]), 1);
  cache.insert(key_aaaa.clone(), addr_list(&[v6]), 1);
  driver.advance_clock(Duration::from_secs(2));
  assert!(cache.get(&key_a).is_none());
  assert!(cache.get(&key_aaaa).is_none());
  assert_eq!(cache.len(), 0);
  assert!(cache.is_empty());
  // The host entry must be reusable after both record types left.
  cache.insert(key_a.clone(), addr_list(&[v4]), TEST_TTL);
  cache.insert(key_aaaa.clone(), addr_list(&[v6]), TEST_TTL);
  assert_eq!(cache.len(), 2);
  assert_eq!(cache.get(&key_a).as_deref(), Some(&addr_list(&[v4])));
  assert_eq!(cache.get(&key_aaaa).as_deref(), Some(&addr_list(&[v6])));
}

#[test]
fn ip_literal_answer_without_network() {
  let (driver, exec, core) = setup();
  let (sock, nameserver) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let cnt = Rc::new(Cell::new(0));
  let _server = spawn_udp_server(&exec, Rc::clone(&driver), sock, Rc::clone(&cnt), |query| {
    Some(reply_pkt(query, IpAddr::V4(TEST_ADDR), TEST_TTL, false, 0))
  });
  let resolver = resolver_at(&core, &driver, nameserver, 8);
  let (v4, loop_v6, link_v6, doc_v6, mismatch) = exec
    .block_on(async {
      let v4 = resolver.resolve("127.0.0.1", AddrQType::A).await?;
      let loop_v6 = resolver.resolve("::1", AddrQType::Aaaa).await?;
      let link_v6 = resolver.resolve("fe80::1", AddrQType::Aaaa).await?;
      let doc_v6 = resolver.resolve("2001:db8::1", AddrQType::Aaaa).await?;
      let mismatch = resolver.resolve("::1", AddrQType::A).await;
      Ok::<_, DnsError>((v4, loop_v6, link_v6, doc_v6, mismatch))
    })
    .expect("literal lookups");
  assert_eq!(v4, addr_list(&[IpAddr::V4(Ipv4Addr::LOCALHOST)]));
  assert_eq!(loop_v6, addr_list(&[IpAddr::V6(Ipv6Addr::LOCALHOST)]));
  assert_eq!(
    link_v6,
    addr_list(&["fe80::1".parse::<IpAddr>().expect("link literal")])
  );
  assert_eq!(
    doc_v6,
    addr_list(&["2001:db8::1".parse::<IpAddr>().expect("doc literal")])
  );
  assert!(matches!(mismatch, Err(DnsError::NoRecord)));
  assert_eq!(cnt.get(), 0);
}

#[cfg(feature = "tcp")]
pub(crate) fn assert_tcp_fallback<F>(udp_answer: F)
where
  F: Fn(&[u8]) -> Vec<u8> + 'static,
{
  let (driver, exec, core) = setup();
  let (udp_sock, nameserver) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let (listener, _tcp_addr) = bind_tcp(&core, nameserver);
  let udp_cnt = Rc::new(Cell::new(0));
  let tcp_cnt = Rc::new(Cell::new(0));
  let udp_cnt_server = Rc::clone(&udp_cnt);
  let _udp_server = spawn_udp_server(
    &exec,
    Rc::clone(&driver),
    udp_sock,
    udp_cnt_server,
    move |query| Some(udp_answer(query)),
  );
  let tcp_cnt_server = Rc::clone(&tcp_cnt);
  let tcp_driver = Rc::clone(&driver);
  let _tcp_server = exec.spawn(async move {
    loop {
      let (unbound, _peer) = match tcp_driver.tcp_accept_unbound(&listener).await {
        Ok(pair) => pair,
        Err(_) => continue,
      };
      let conn = match tcp_driver.sock_adopt(unbound) {
        Ok(conn) => conn,
        Err(_) => continue,
      };
      let mut size = [0u8; 2];
      if tcp_read_exact(&tcp_driver, &conn, &mut size).await.is_err() {
        continue;
      }
      let mut query = vec![0u8; usize::from(u16::from_be_bytes(size))];
      if tcp_read_exact(&tcp_driver, &conn, &mut query)
        .await
        .is_err()
      {
        continue;
      }
      tcp_cnt_server.set(tcp_cnt_server.get() + 1);
      let reply = reply_pkt(&query, IpAddr::V4(TEST_ADDR), TEST_TTL, false, 0);
      let mut frame = Vec::with_capacity(reply.len() + 2);
      frame.extend_from_slice(&(reply.len() as u16).to_be_bytes());
      frame.extend_from_slice(&reply);
      // Split the length prefix so the client must loop over partial reads.
      let _ = tcp_write_all(&tcp_driver, &conn, &frame[..1]).await;
      sleep(Duration::from_millis(1)).await;
      let _ = tcp_write_all(&tcp_driver, &conn, &frame[1..]).await;
    }
  });
  let resolver = resolver_at(&core, &driver, nameserver, 8);
  let addr_li = exec
    .block_on(async { resolver.resolve_auto("example.com", AddrQType::A).await })
    .expect("fallback lookup");
  assert_eq!(addr_li, addr_list(&[IpAddr::V4(TEST_ADDR)]));
  assert_eq!(udp_cnt.get(), 1);
  assert_eq!(tcp_cnt.get(), 1);
  let cached = exec
    .block_on(async { resolver.resolve_auto("example.com", AddrQType::A).await })
    .expect("cached lookup");
  assert_eq!(cached, addr_li);
  assert_eq!(udp_cnt.get(), 1);
  assert_eq!(tcp_cnt.get(), 1);
}

#[cfg(feature = "tcp")]
#[test]
fn truncated_udp_falls_back_to_tcp() {
  assert_tcp_fallback(|query| reply_pkt(query, IpAddr::V4(TEST_ADDR), 0, true, 0));
}

#[cfg(feature = "tcp")]
#[test]
fn malformed_udp_falls_back_to_tcp() {
  // A datagram the kernel trimmed inside its answer record carries no `TC`
  // bit, so only the failed parse identifies it as a truncated reply.
  assert_tcp_fallback(|query| {
    let full = reply_pkt(query, IpAddr::V4(TEST_ADDR), TEST_TTL, false, 0);
    full[..full.len() - 6].to_vec()
  });
}

#[cfg(feature = "tcp")]
#[test]
fn malformed_udp_ends_the_server_rotation_before_the_stream_retry() {
  /// Trims the answer record so the reply no longer parses.
  fn trimmed(query: &[u8]) -> Option<Vec<u8>> {
    let full = reply_pkt(query, IpAddr::V4(TEST_ADDR), TEST_TTL, false, 0);
    Some(full[..full.len() - 6].to_vec())
  }

  let (driver, exec, core) = setup();
  let (first, first_addr) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let (second, second_addr) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let send_cnt = Rc::new(Cell::new(0));
  let _first_server = spawn_udp_server(
    &exec,
    Rc::clone(&driver),
    first,
    Rc::clone(&send_cnt),
    trimmed,
  );
  let _second_server = spawn_udp_server(
    &exec,
    Rc::clone(&driver),
    second,
    Rc::clone(&send_cnt),
    trimmed,
  );
  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![first_addr, second_addr])
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(NonZeroU8::new(2).unwrap());
  let resolver = Resolver::new(core.clone(), cfg);
  let err = exec
    .block_on(async { resolver.resolve_auto("example.com", AddrQType::A).await })
    .expect_err("every transport fails");
  assert_eq!(send_cnt.get(), 1, "an unusable datagram ends the rotation");
  assert!(
    !matches!(err, DnsError::MalformedPkt),
    "the stream retry must run instead of returning the datagram error"
  );
}

#[cfg(feature = "tcp")]
#[test]
fn forward_pointer_udp_falls_back_to_tcp() {
  // A compression pointer that jumps forward is unparsable exactly like a
  // short packet, so the stream transport must retry instead of giving up.
  assert_tcp_fallback(|query| {
    let mut full = reply_pkt(query, IpAddr::V4(TEST_ADDR), TEST_TTL, false, 0);
    let answer = 12 + 13 + 4;
    full[answer] = 0xC0;
    full[answer + 1] = u8::try_from(answer + 2).expect("pointer offset");
    full
  });
}

#[test]
fn cancelled_leader_leaves_follower_to_query() {
  let (driver, exec, core) = setup();
  let (sock, nameserver) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let question_cnt = Rc::new(Cell::new(0));
  let seen = Rc::new(Cell::new(0));
  let seen_srv = Rc::clone(&seen);
  let _server = spawn_udp_server(
    &exec,
    Rc::clone(&driver),
    sock,
    Rc::clone(&question_cnt),
    move |query| {
      let nth = seen_srv.get();
      seen_srv.set(nth + 1);
      // The first question belongs to the leader cancelled below and is left
      // unanswered; the follower's retried question is answered.
      (nth > 0).then(|| reply_pkt(query, IpAddr::V4(TEST_ADDR), TEST_TTL, false, 0))
    },
  );
  let resolver = resolver_at(&core, &driver, nameserver, 8);
  let out = exec.block_on(async {
    let leader = {
      let resolver = resolver.clone();
      spawn_local(async move { resolver.resolve("example.com", AddrQType::A).await })
    };
    // The leader owns the in-flight slot only once its first question reached
    // the server, so wait for that receipt instead of guessing a delay.
    yield_until(
      || question_cnt.get() > 0,
      "the leader's first question to reach the server",
    )
    .await;
    let follower_started = Rc::new(Cell::new(false));
    let follower = {
      let resolver = resolver.clone();
      let started = Rc::clone(&follower_started);
      spawn_local(async move {
        // Set on the follower's first poll: the lookup below then joins the
        // leader's in-flight slot and parks before this task yields again.
        started.set(true);
        resolver.resolve("example.com", AddrQType::A).await
      })
    };
    yield_until(
      || follower_started.get(),
      "the follower to join the in-flight lookup",
    )
    .await;
    // Cancelling the leader is not a name-server failure: the follower joins the
    // key again, becomes the leader and receives the real answer.
    leader.abort();
    follower.await.expect("join follower")
  });
  assert_eq!(
    out.expect("retried lookup"),
    addr_list(&[IpAddr::V4(TEST_ADDR)])
  );
  // One question from the cancelled leader and one from the follower's retry.
  assert_eq!(question_cnt.get(), 2);
}

#[test]
fn query_udp_ignores_stray_reply_and_fails_over() {
  let (driver, exec, core) = setup();
  let (rogue, _rogue_addr) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let (first, first_ns) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let (second, second_ns) = bind_udp(&core, SocketAddr::from(([127, 0, 0, 1], 0)));
  let first_driver = Rc::clone(&driver);
  let _first = exec.spawn(async move {
    loop {
      let (res, buf) = first_driver
        .udp_recv_from(&first, LocalBufMut::with_cap(MAX_PKT_LEN))
        .await;
      let Ok((n, src)) = res else {
        continue;
      };
      let reply = reply_pkt(
        &buf.as_slice()[..n],
        IpAddr::V4(TEST_ADDR),
        TEST_TTL,
        false,
        0,
      );
      // Same transaction id sent from another socket: the source must be checked.
      let _ = first_driver
        .udp_send_to(&rogue, LocalBuf::copy_from_slice(&reply), src)
        .await;
      // Right socket, wrong transaction id: the id must be checked.
      let mut wrong_id = reply;
      wrong_id[0] ^= 0xFF;
      let _ = first_driver
        .udp_send_to(&first, LocalBuf::copy_from_slice(&wrong_id), src)
        .await;
    }
  });
  let cnt = Rc::new(Cell::new(0));
  let cnt_server = Rc::clone(&cnt);
  let _second = spawn_udp_server(&exec, Rc::clone(&driver), second, cnt_server, |query| {
    Some(reply_pkt(query, IpAddr::V4(TEST_ADDR), TEST_TTL, false, 0))
  });
  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![first_ns, second_ns])
    .with_timeout(Duration::from_millis(50))
    .with_attempt_cnt(NonZeroU8::new(1).unwrap());
  let resolver = Resolver::with_cache(
    core.clone(),
    cfg,
    DnsCache::with_clock(8, Rc::clone(&driver)),
  );
  let start = driver.now_ns();
  let addr_li = exec
    .block_on(async { resolver.resolve("example.com", AddrQType::A).await })
    .expect("failover lookup");
  let elapsed = driver.now_ns().saturating_sub(start);
  assert_eq!(addr_li, addr_list(&[IpAddr::V4(TEST_ADDR)]));
  assert!(
    elapsed >= 50 * NS_PER_MS,
    "the first name server must time out, got {elapsed} ns"
  );
  assert_eq!(cnt.get(), 1);
}

mod part2;
