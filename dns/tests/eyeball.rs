//! Happy Eyeballs v2 behaviour on the deterministic backend.
//!
//! The IPv6 attempt parks on a long simulated sleep, which models a routing
//! black hole without opening a host socket. The IPv4 listener answers at once,
//! so the race must leave the IPv6 task after the 250 ms stagger and drop it
//! cleanly while the IPv4 connection completes.

use std::{
  cell::Cell,
  io,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  num::NonZeroU8,
  pin::pin,
  rc::Rc,
  task::{Context, Poll, Waker},
  time::Duration,
};

use hio_buf::{LocalBuf, LocalBufMut};
use hio_dns::{
  AAAA_HEAD_START, AddrList, DnsCache, DnsCfg, DnsError, EDNS_OPT_LEN, MAX_PKT_LEN, Resolver,
  interleave_addr_li, race_connect, race_resolve,
};
#[cfg(feature = "tcp")]
use hio_dns::{connect_happy, connect_happy_with};
use hio_exec::{Executor, JoinHandle, sleep, spawn_local};
use hio_mock::{MockDriver, MockSock};
use hio_net::NetCore;
use hio_trait::{Domain, DriverCfg, IoError, SockCfg, SockType, TcpDriver, UdpDriver};
#[cfg(feature = "tcp")]
use hio_trait::{IoResult, NetDriver};

/// Executor type of the deterministic backend.
type MockExec = Executor<MockDriver, Rc<MockDriver>>;

/// One simulated millisecond in nanoseconds.
const NS_PER_MS: u64 = 1_000_000;
/// Stagger between two connection attempts.
const STAGGER_MS: u64 = 250;
/// IPv6 record type code.
const TYPE_AAAA: u16 = 28;
/// Reply code of a name that does not exist.
const RCODE_NXDOMAIN: u8 = 3;
/// Delay of an answer sent without waiting.
const NO_DELAY: u64 = 0;
/// TTL of every test answer.
const TEST_TTL: u32 = 60;

/// Builds an answer list from a literal array.
#[inline]
fn addr_list(addr_li: &[IpAddr]) -> AddrList {
  addr_li.iter().copied().collect()
}

/// Loopback address of the mock fabric at `port`.
fn v4_addr(port: u16) -> SocketAddr {
  SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}

/// Opens and adopts one unbound stream socket.
fn open_stream(core: &NetCore<MockDriver>) -> MockSock {
  let unbound = core
    .open_unbound(Domain::V4, SockType::Stream, &SockCfg::new())
    .expect("open stream");
  unbound.adopt(core.driver()).expect("adopt stream")
}

/// Binds one datagram socket on an ephemeral loopback port.
fn bind_udp(core: &NetCore<MockDriver>) -> (MockSock, SocketAddr) {
  let unbound = core
    .open_unbound(Domain::V4, SockType::Dgram, &SockCfg::new())
    .expect("open datagram");
  let sock = unbound.adopt(core.driver()).expect("adopt datagram");
  core
    .driver()
    .udp_bind(&sock, v4_addr(0))
    .expect("bind datagram");
  let local = core.driver().udp_local_addr(&sock).expect("local address");
  (sock, local)
}

/// Driver, executor, core, bound server socket and its local address.
type Setup = (
  Rc<MockDriver>,
  MockExec,
  NetCore<MockDriver>,
  MockSock,
  SocketAddr,
);

/// Creates a driver, an executor, a core and one bound name server socket.
fn setup() -> Setup {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let core = NetCore::new(Rc::clone(&driver));
  let (sock, nameserver) = bind_udp(&core);
  (driver, exec, core, sock, nameserver)
}

/// Builds a resolver that reaches `nameserver` within `timeout`.
fn make_resolver(
  core: &NetCore<MockDriver>,
  driver: &Rc<MockDriver>,
  nameserver: SocketAddr,
  timeout: Duration,
) -> Resolver<MockDriver, MockDriver> {
  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_timeout(timeout)
    .with_attempt_cnt(NonZeroU8::new(1).unwrap());
  Resolver::with_cache(
    core.clone(),
    cfg,
    DnsCache::with_clock(8, Rc::clone(driver)),
  )
}

/// Record type carried by a query packet.
fn query_qtype(query: &[u8]) -> u16 {
  let off = query.len() - 4 - EDNS_OPT_LEN;
  u16::from_be_bytes([query[off], query[off + 1]])
}

/// Spawns a datagram name server; `answer` returns a reply and its delay in ms.
fn spawn_name_server<F>(
  exec: &MockExec,
  driver: Rc<MockDriver>,
  sock: MockSock,
  answer: F,
) -> JoinHandle<()>
where
  F: Fn(&[u8]) -> Option<(Vec<u8>, u64)> + 'static,
{
  let sock = Rc::new(sock);
  exec.spawn(async move {
    loop {
      let (res, buf) = driver
        .udp_recv_from(&sock, LocalBufMut::with_cap(MAX_PKT_LEN))
        .await;
      let Ok((n, src)) = res else {
        continue;
      };
      let Some((pkt, delay_ms)) = answer(&buf.as_slice()[..n]) else {
        continue;
      };
      if delay_ms == NO_DELAY {
        let _ = driver
          .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
          .await;
        continue;
      }
      let driver = Rc::clone(&driver);
      let sock = Rc::clone(&sock);
      spawn_local(async move {
        sleep(Duration::from_millis(delay_ms)).await;
        let _ = driver
          .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
          .await;
      });
    }
  })
}

/// Builds a reply flag word with no error and an optional truncation flag.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Builds a reply that carries `rcode` and no answer record.
fn error_pkt(query: &[u8], rcode: u8) -> Vec<u8> {
  let mut out = query.to_vec();
  out[2..4].copy_from_slice(&reply_flag(false, rcode).to_be_bytes());
  out[6..8].copy_from_slice(&0u16.to_be_bytes());
  out[8..12].fill(0);
  out
}

/// Builds a reply that carries the truncation flag and no answer record.
#[cfg(feature = "tcp")]
fn tc_pkt(query: &[u8]) -> Vec<u8> {
  let mut out = query.to_vec();
  out[2..4].copy_from_slice(&reply_flag(true, 0).to_be_bytes());
  out[6..8].copy_from_slice(&0u16.to_be_bytes());
  out[8..12].fill(0);
  out
}

/// Reads exactly `dst.len()` bytes from a mock stream.
#[cfg(feature = "tcp")]
async fn tcp_read_exact(driver: &MockDriver, sock: &MockSock, dst: &mut [u8]) -> IoResult<()> {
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

/// Writes every byte of `data` to a mock stream.
#[cfg(feature = "tcp")]
async fn tcp_write_all(driver: &MockDriver, sock: &MockSock, data: &[u8]) -> IoResult<()> {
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

/// Echoes the question of `query` with one loopback answer.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  reply_pkt_li(query, &[ip])
}

/// Builds a reply carrying one record per address, in list order.
fn reply_pkt_li(query: &[u8], ip_li: &[IpAddr]) -> Vec<u8> {
  // The trailing EDNS0 OPT of a query is not echoed into a reply.
  let question = &query[..query.len() - EDNS_OPT_LEN];
  let mut out = question.to_vec();
  out[2..4].copy_from_slice(&reply_flag(false, 0).to_be_bytes());
  out[6..8].copy_from_slice(
    &u16::try_from(ip_li.len())
      .expect("record count fits")
      .to_be_bytes(),
  );
  out[8..12].fill(0);
  let qtype_off = question.len() - 4;
  let qtype = u16::from_be_bytes([question[qtype_off], question[qtype_off + 1]]);
  for ip in ip_li {
    out.extend_from_slice(&[0xC0, 0x0C]);
    out.extend_from_slice(&qtype.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&TEST_TTL.to_be_bytes());
    match ip {
      IpAddr::V4(addr) => {
        out.extend_from_slice(&4u16.to_be_bytes());
        out.extend_from_slice(&addr.octets());
      }
      IpAddr::V6(addr) => {
        out.extend_from_slice(&16u16.to_be_bytes());
        out.extend_from_slice(&addr.octets());
      }
    }
  }
  out
}

#[test]
fn interleave_alternates_family() {
  let v6_li = [
    IpAddr::V6(Ipv6Addr::LOCALHOST),
    IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1)),
  ];
  let v4_li = [
    IpAddr::V4(Ipv4Addr::LOCALHOST),
    IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1)),
  ];
  let addr_li = interleave_addr_li(&v6_li, &v4_li, 443);
  assert_eq!(
    addr_li,
    vec![
      SocketAddr::new(v6_li[0], 443),
      SocketAddr::new(v4_li[0], 443),
      SocketAddr::new(v6_li[1], 443),
      SocketAddr::new(v4_li[1], 443),
    ]
  );
  let only_v4 = interleave_addr_li(&[], &v4_li, 53);
  assert_eq!(
    only_v4,
    vec![SocketAddr::new(v4_li[0], 53), SocketAddr::new(v4_li[1], 53)]
  );
}

#[test]
fn blackhole_v6_switches_to_v4() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let core = NetCore::new(Rc::clone(&driver));
  let listener = open_stream(&core);
  driver
    .tcp_bind(&listener, v4_addr(0))
    .expect("bind listener");
  driver.tcp_listen(&listener, 16).expect("listen");
  let reachable = driver.tcp_local_addr(&listener).expect("listener address");
  let blackhole = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), reachable.port());
  let dial_core = core.clone();
  let start = driver.now_ns();
  let out = exec.block_on(async move {
    race_connect(
      vec![blackhole, reachable],
      Duration::from_millis(STAGGER_MS),
      move |addr| {
        let core = dial_core.clone();
        async move {
          if addr.is_ipv6() {
            // Park far beyond the race so only the winning attempt stops it.
            sleep(Duration::from_secs(3600)).await;
            Err(IoError::from(io::Error::new(
              io::ErrorKind::TimedOut,
              "black hole",
            )))
          } else {
            let sock = open_stream(&core);
            core.driver().tcp_connect(&sock, addr).await?;
            Ok(sock)
          }
        }
      },
    )
    .await
  });
  let sock = out.expect("IPv4 connection");
  let elapsed = driver.now_ns().saturating_sub(start);
  assert!(
    elapsed >= STAGGER_MS * NS_PER_MS,
    "the race must wait for the stagger, got {elapsed} ns"
  );
  assert!(
    elapsed < 4 * STAGGER_MS * NS_PER_MS,
    "the IPv4 attempt must win quickly, got {elapsed} ns"
  );
  assert_eq!(
    driver.tcp_peer_addr(&sock).expect("peer address"),
    reachable
  );
  drop(sock);
  exec.ctx().drive_until_idle();
  assert!(!exec.ctx().has_active());
  assert_eq!(driver.live_slot_cnt(), 0);
}

#[test]
fn empty_address_list_fails() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let out = exec.block_on(async {
    race_connect(
      Vec::new(),
      Duration::from_millis(STAGGER_MS),
      |_addr| async {
        Err::<MockSock, _>(IoError::from(io::Error::from(
          io::ErrorKind::ConnectionRefused,
        )))
      },
    )
    .await
  });
  assert!(matches!(out, Err(DnsError::AllConnectFailed)));
}

#[test]
fn race_resolve_returns_both_family() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let core = NetCore::new(Rc::clone(&driver));
  let (sock, nameserver) = bind_udp(&core);
  let sock = Rc::new(sock);
  let server_driver = Rc::clone(&driver);
  let server_sock = Rc::clone(&sock);
  let _server = exec.spawn(async move {
    loop {
      let (res, buf) = server_driver
        .udp_recv_from(&server_sock, LocalBufMut::with_cap(MAX_PKT_LEN))
        .await;
      let Ok((n, src)) = res else {
        continue;
      };
      let query = &buf.as_slice()[..n];
      let qtype_off = query.len() - 4 - EDNS_OPT_LEN;
      let qtype = u16::from_be_bytes([query[qtype_off], query[qtype_off + 1]]);
      let ip = if qtype == TYPE_AAAA {
        IpAddr::V6(Ipv6Addr::LOCALHOST)
      } else {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
      };
      let pkt = reply_pkt(query, ip);
      if qtype == TYPE_AAAA {
        // Delay only the preferred family so the test exercises the A-first
        // head start on purpose.
        let driver = Rc::clone(&server_driver);
        let sock = Rc::clone(&server_sock);
        spawn_local(async move {
          sleep(Duration::from_millis(20)).await;
          let _ = driver
            .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
            .await;
        });
      } else {
        let _ = server_driver
          .udp_send_to(&server_sock, LocalBuf::copy_from_slice(&pkt), src)
          .await;
      }
    }
  });
  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(NonZeroU8::new(1).unwrap());
  let resolver = Resolver::with_cache(
    core.clone(),
    cfg,
    DnsCache::with_clock(8, Rc::clone(&driver)),
  );
  let out = exec.block_on(async { race_resolve(&resolver, "example.com").await });
  let (v6_li, v4_li) = out.expect("dual-stack resolution");
  assert_eq!(v6_li, addr_list(&[IpAddr::V6(Ipv6Addr::LOCALHOST)]));
  assert_eq!(v4_li, addr_list(&[IpAddr::V4(Ipv4Addr::LOCALHOST)]));
}

#[test]
fn cancelled_race_leaves_no_task() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let _guard = exec.enter();
  {
    let mut fut = pin!(race_connect(
      vec![v4_addr(9)],
      Duration::from_millis(STAGGER_MS),
      |_addr| async {
        sleep(Duration::from_secs(3600)).await;
        Err::<MockSock, _>(IoError::from(io::Error::from(io::ErrorKind::TimedOut)))
      },
    ));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Pending));
    // Let the coordinator spawn the first racer before the race is dropped.
    exec.ctx().drive_until_idle();
    assert!(exec.ctx().has_active());
  }
  exec.ctx().drive_until_idle();
  assert!(!exec.ctx().has_active());
  assert_eq!(driver.live_slot_cnt(), 0);
}

#[test]
fn race_resolve_v4_only_nxdomain() {
  let (driver, exec, core, sock, nameserver) = setup();
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, |query| {
    if query_qtype(query) == TYPE_AAAA {
      Some((error_pkt(query, RCODE_NXDOMAIN), NO_DELAY))
    } else {
      // Delay the usable family so the failing one really arrives first.
      Some((reply_pkt(query, IpAddr::V4(Ipv4Addr::LOCALHOST)), 10))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let (v6_li, v4_li) = exec
    .block_on(async { race_resolve(&resolver, "v4.example").await })
    .expect("IPv4-only name");
  assert!(v6_li.is_empty());
  assert_eq!(v4_li, addr_list(&[IpAddr::V4(Ipv4Addr::LOCALHOST)]));
}

#[test]
fn race_resolve_v4_only_no_record() {
  let (driver, exec, core, sock, nameserver) = setup();
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, |query| {
    if query_qtype(query) == TYPE_AAAA {
      // A successful reply with no answer record still yields `NoRecord`.
      Some((error_pkt(query, 0), NO_DELAY))
    } else {
      Some((reply_pkt(query, IpAddr::V4(Ipv4Addr::LOCALHOST)), 10))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let (v6_li, v4_li) = exec
    .block_on(async { race_resolve(&resolver, "v4.example").await })
    .expect("IPv4-only name");
  assert!(v6_li.is_empty());
  assert_eq!(v4_li, addr_list(&[IpAddr::V4(Ipv4Addr::LOCALHOST)]));
}

#[test]
fn race_resolve_keeps_slow_aaaa() {
  let (driver, exec, core, sock, nameserver) = setup();
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, |query| {
    if query_qtype(query) == TYPE_AAAA {
      Some((reply_pkt(query, IpAddr::V6(Ipv6Addr::LOCALHOST)), 80))
    } else {
      Some((error_pkt(query, RCODE_NXDOMAIN), NO_DELAY))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let start = driver.now_ns();
  let (v6_li, v4_li) = exec
    .block_on(async { race_resolve(&resolver, "v6.example").await })
    .expect("slow AAAA");
  let elapsed = driver.now_ns().saturating_sub(start);
  assert_eq!(v6_li, addr_list(&[IpAddr::V6(Ipv6Addr::LOCALHOST)]));
  assert!(v4_li.is_empty());
  assert!(
    elapsed >= 80 * NS_PER_MS,
    "a failed A must not cut AAAA at the head start, got {elapsed} ns"
  );
}

#[test]
fn race_resolve_aaaa_first_keeps_slow_a() {
  let (driver, exec, core, sock, nameserver) = setup();
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, |query| {
    if query_qtype(query) == TYPE_AAAA {
      Some((reply_pkt(query, IpAddr::V6(Ipv6Addr::LOCALHOST)), NO_DELAY))
    } else {
      // The IPv4 answer is late, but it is the only fallback once every IPv6
      // attempt fails, so an earlier AAAA answer must not cancel it.
      Some((reply_pkt(query, IpAddr::V4(Ipv4Addr::LOCALHOST)), 80))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let start = driver.now_ns();
  let (v6_li, v4_li) = exec
    .block_on(async { race_resolve(&resolver, "dual.example").await })
    .expect("AAAA-first dual stack");
  let elapsed = driver.now_ns().saturating_sub(start);
  assert_eq!(v6_li, addr_list(&[IpAddr::V6(Ipv6Addr::LOCALHOST)]));
  assert_eq!(v4_li, addr_list(&[IpAddr::V4(Ipv4Addr::LOCALHOST)]));
  assert!(
    elapsed >= 80 * NS_PER_MS,
    "the A query must survive an earlier AAAA answer, got {elapsed} ns"
  );
}

#[test]
fn race_resolve_a_first_ignores_slow_aaaa() {
  let (driver, exec, core, sock, nameserver) = setup();
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, |query| {
    if query_qtype(query) == TYPE_AAAA {
      Some((reply_pkt(query, IpAddr::V6(Ipv6Addr::LOCALHOST)), 200))
    } else {
      Some((reply_pkt(query, IpAddr::V4(Ipv4Addr::LOCALHOST)), NO_DELAY))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let start = driver.now_ns();
  let (v6_li, v4_li) = exec
    .block_on(async { race_resolve(&resolver, "v4.example").await })
    .expect("A-first name");
  let elapsed = driver.now_ns().saturating_sub(start);
  let head_ns = u64::try_from(AAAA_HEAD_START.as_nanos()).expect("head start");
  assert!(v6_li.is_empty());
  assert_eq!(v4_li, addr_list(&[IpAddr::V4(Ipv4Addr::LOCALHOST)]));
  assert!(
    elapsed >= head_ns,
    "the head start must elapse before AAAA is dropped, got {elapsed} ns"
  );
  assert!(
    elapsed < 150 * NS_PER_MS,
    "the caller must not wait for a slow AAAA, got {elapsed} ns"
  );
}

#[cfg(feature = "tcp")]
#[test]
fn connect_happy_retries_truncated_udp() {
  let (driver, exec, core, udp_sock, nameserver) = setup();
  let dns_listener = open_stream(&core);
  driver
    .tcp_bind(&dns_listener, nameserver)
    .expect("bind dns stream");
  driver
    .tcp_listen(&dns_listener, 16)
    .expect("listen dns stream");

  // Every datagram answer is truncated, so both families retry over TCP.
  let _udp_server = spawn_name_server(&exec, Rc::clone(&driver), udp_sock, |query| {
    Some((tc_pkt(query), NO_DELAY))
  });

  let dns_driver = Rc::clone(&driver);
  let _dns_server = exec.spawn(async move {
    loop {
      let Ok((unbound, _peer)) = dns_driver.tcp_accept_unbound(&dns_listener).await else {
        continue;
      };
      let Ok(conn) = dns_driver.sock_adopt(unbound) else {
        continue;
      };
      let mut size = [0u8; 2];
      if tcp_read_exact(&dns_driver, &conn, &mut size).await.is_err() {
        continue;
      }
      let mut query = vec![0u8; usize::from(u16::from_be_bytes(size))];
      if tcp_read_exact(&dns_driver, &conn, &mut query)
        .await
        .is_err()
      {
        continue;
      }
      let ip = if query_qtype(&query) == TYPE_AAAA {
        IpAddr::V6(Ipv6Addr::LOCALHOST)
      } else {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
      };
      let reply = reply_pkt(&query, ip);
      let mut frame = Vec::with_capacity(reply.len() + 2);
      frame.extend_from_slice(
        &u16::try_from(reply.len())
          .expect("frame length")
          .to_be_bytes(),
      );
      frame.extend_from_slice(&reply);
      let _ = tcp_write_all(&dns_driver, &conn, &frame).await;
    }
  });

  let listener = open_stream(&core);
  driver.tcp_bind(&listener, v4_addr(0)).expect("bind target");
  driver.tcp_listen(&listener, 16).expect("listen target");
  let reachable = driver.tcp_local_addr(&listener).expect("target address");

  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let (sock, peer) = exec
    .block_on(async { connect_happy(&resolver, "happy.example", reachable.port()).await })
    .expect("happy eyeballs");
  assert_eq!(peer, reachable);
  assert_eq!(
    driver.tcp_peer_addr(&sock).expect("peer address"),
    reachable
  );
}

#[cfg(feature = "tcp")]
#[test]
fn connect_happy_starts_before_slow_a() {
  let (driver, exec, core, sock, nameserver) = setup();
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, |query| {
    if query_qtype(query) == TYPE_AAAA {
      Some((reply_pkt(query, IpAddr::V6(Ipv6Addr::LOCALHOST)), NO_DELAY))
    } else {
      // The A answer arrives long after the AAAA attempt already won.
      Some((
        reply_pkt(query, IpAddr::V4(Ipv4Addr::LOCALHOST)),
        3 * STAGGER_MS,
      ))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let start = driver.now_ns();
  let out = exec.block_on(async move {
    connect_happy_with(&resolver, "early.example", 443, |addr| async move {
      if addr.is_ipv6() {
        return Ok(());
      }
      // An IPv4 attempt here would mean the race waited for the slow answer.
      sleep(Duration::from_secs(3600)).await;
      Ok(())
    })
    .await
  });
  let (_, peer) = out.expect("IPv6 connection");
  let elapsed = driver.now_ns().saturating_sub(start);
  assert!(peer.is_ipv6(), "the AAAA answer must win, got {peer}");
  assert!(
    elapsed < 3 * STAGGER_MS * NS_PER_MS,
    "the AAAA answer must be dialled before the A answer arrives, got {elapsed} ns"
  );
}

#[cfg(feature = "tcp")]
#[test]
fn connect_happy_falls_back_to_late_a() {
  let (driver, exec, core, sock, nameserver) = setup();
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, |query| {
    if query_qtype(query) == TYPE_AAAA {
      Some((reply_pkt(query, IpAddr::V6(Ipv6Addr::LOCALHOST)), NO_DELAY))
    } else {
      Some((
        reply_pkt(query, IpAddr::V4(Ipv4Addr::LOCALHOST)),
        2 * STAGGER_MS,
      ))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let first_dial = Rc::new(Cell::new(0u64));
  let dial_time = Rc::clone(&first_dial);
  let clock = Rc::clone(&driver);
  let start = driver.now_ns();
  let out = exec.block_on(async move {
    connect_happy_with(&resolver, "late.example", 443, move |addr| {
      let dial_time = Rc::clone(&dial_time);
      let clock = Rc::clone(&clock);
      async move {
        if addr.is_ipv4() {
          return Ok(());
        }
        dial_time.set(clock.now_ns());
        Err(IoError::from(io::Error::from(
          io::ErrorKind::ConnectionRefused,
        )))
      }
    })
    .await
  });
  let (_, peer) = out.expect("IPv4 fallback");
  let first = first_dial.get().saturating_sub(start);
  assert!(
    peer.is_ipv4(),
    "the late A answer must take over, got {peer}"
  );
  assert!(
    first < 2 * STAGGER_MS * NS_PER_MS,
    "the first dial must not wait for the A answer, got {first} ns"
  );
}

#[cfg(feature = "tcp")]
#[test]
fn failed_attempt_does_not_collapse_the_next_stagger() {
  let (driver, exec, core, sock, nameserver) = setup();
  let blackhole = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1));
  let v4_first = IpAddr::V4(Ipv4Addr::LOCALHOST);
  let v4_late = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 7));
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, move |query| {
    if query_qtype(query) == TYPE_AAAA {
      // Answers at once and fails only after the coordinator stopped staggering.
      Some((reply_pkt(query, blackhole), NO_DELAY))
    } else {
      // Two IPv4 addresses arrive after that failure already woke someone.
      Some((reply_pkt_li(query, &[v4_first, v4_late]), 300))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let late_dial = Rc::new(Cell::new(None::<u64>));
  let late = Rc::clone(&late_dial);
  let clock = Rc::clone(&driver);
  let start = driver.now_ns();
  let out = exec.block_on(async move {
    connect_happy_with(&resolver, "stagger.example", 443, move |addr| {
      let late = Rc::clone(&late);
      let clock = Rc::clone(&clock);
      async move {
        if addr.is_ipv6() {
          // Fails 260 ms in, while the coordinator still waits for the A answer.
          sleep(Duration::from_millis(260)).await;
          return Err(IoError::from(io::Error::from(
            io::ErrorKind::ConnectionRefused,
          )));
        }
        if addr.ip() == v4_late {
          late.set(Some(clock.now_ns()));
          return Ok(());
        }
        sleep(Duration::from_millis(50)).await;
        Ok(())
      }
    })
    .await
  });
  let (_, peer) = out.expect("IPv4 connection");
  assert_eq!(
    peer.ip(),
    v4_first,
    "the first IPv4 address must win, got {peer}"
  );
  assert!(
    late_dial.get().is_none(),
    "a stale failure wake collapsed the stagger and dialled the second address at {}",
    late_dial.get().unwrap_or_default()
  );
  let elapsed = driver.now_ns().saturating_sub(start);
  assert!(
    (300 * NS_PER_MS..550 * NS_PER_MS).contains(&elapsed),
    "the first IPv4 attempt must win at its own pace, got {elapsed} ns"
  );
}

#[test]
fn failed_attempt_starts_next_address() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let core = NetCore::new(Rc::clone(&driver));
  let listener = open_stream(&core);
  driver
    .tcp_bind(&listener, v4_addr(0))
    .expect("bind listener");
  driver.tcp_listen(&listener, 16).expect("listen");
  let reachable = driver.tcp_local_addr(&listener).expect("listener address");
  let dead = v4_addr(9);
  let dial_core = core.clone();
  let start = driver.now_ns();
  let out = exec.block_on(async move {
    race_connect(
      vec![dead, reachable],
      Duration::from_millis(STAGGER_MS),
      move |addr| {
        let core = dial_core.clone();
        async move {
          if addr == dead {
            return Err(IoError::from(io::Error::from(
              io::ErrorKind::ConnectionRefused,
            )));
          }
          let sock = open_stream(&core);
          core.driver().tcp_connect(&sock, addr).await?;
          Ok(sock)
        }
      },
    )
    .await
  });
  let sock = out.expect("reachable connection");
  let elapsed = driver.now_ns().saturating_sub(start);
  assert!(
    elapsed < STAGGER_MS * NS_PER_MS,
    "a failure with no sibling in flight must start the next address early, got {elapsed} ns"
  );
  assert_eq!(
    driver.tcp_peer_addr(&sock).expect("peer address"),
    reachable
  );
}
