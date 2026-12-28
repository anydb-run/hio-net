//! Happy Eyeballs v2 behaviour on the deterministic backend.
//!
//! The IPv6 attempt parks on a long simulated sleep, which models a routing
//! black hole without opening a host socket. The IPv4 listener answers at once,
//! so the race must leave the IPv6 task after the 250 ms stagger and drop it
//! cleanly while the IPv4 connection completes.

pub(crate) use std::{
  cell::Cell,
  io,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  num::NonZeroU8,
  pin::pin,
  rc::Rc,
  task::{Context, Poll, Waker},
  time::Duration,
};

pub(crate) use hio_buf::{LocalBuf, LocalBufMut};
pub(crate) use hio_dns::{
  AAAA_HEAD_START, AddrList, DnsCache, DnsCfg, DnsError, EDNS_OPT_LEN, MAX_PKT_LEN, Resolver,
  interleave_addr_li, race_connect, race_resolve,
};
#[cfg(feature = "tcp")]
pub(crate) use hio_dns::{connect_happy, connect_happy_with};
pub(crate) use hio_exec::{Executor, JoinHandle, sleep, spawn_local};
pub(crate) use hio_mock::{MockDriver, MockSock};
pub(crate) use hio_net::NetCore;
pub(crate) use hio_trait::{Domain, DriverCfg, IoError, SockCfg, SockType, TcpDriver, UdpDriver};
#[cfg(feature = "tcp")]
pub(crate) use hio_trait::{IoResult, NetDriver};

/// Executor type of the deterministic backend.
pub(crate) type MockExec = Executor<MockDriver, Rc<MockDriver>>;

/// One simulated millisecond in nanoseconds.
pub(crate) const NS_PER_MS: u64 = 1_000_000;
/// Stagger between two connection attempts.
pub(crate) const STAGGER_MS: u64 = 250;
/// IPv6 record type code.
pub(crate) const TYPE_AAAA: u16 = 28;
/// Reply code of a name that does not exist.
pub(crate) const RCODE_NXDOMAIN: u8 = 3;
/// Delay of an answer sent without waiting.
pub(crate) const NO_DELAY: u64 = 0;
/// TTL of every test answer.
pub(crate) const TEST_TTL: u32 = 60;

/// Builds an answer list from a literal array.
#[inline]
pub(crate) fn addr_list(addr_li: &[IpAddr]) -> AddrList {
  addr_li.iter().copied().collect()
}

/// Loopback address of the mock fabric at `port`.
pub(crate) fn v4_addr(port: u16) -> SocketAddr {
  SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}

/// Opens and adopts one unbound stream socket.
pub(crate) fn open_stream(core: &NetCore<MockDriver>) -> MockSock {
  let unbound = core
    .open_unbound(Domain::V4, SockType::Stream, &SockCfg::new())
    .expect("open stream");
  unbound.adopt(core.driver()).expect("adopt stream")
}

/// Binds one datagram socket on an ephemeral loopback port.
pub(crate) fn bind_udp(core: &NetCore<MockDriver>) -> (MockSock, SocketAddr) {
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
pub(crate) type Setup = (
  Rc<MockDriver>,
  MockExec,
  NetCore<MockDriver>,
  MockSock,
  SocketAddr,
);

/// Creates a driver, an executor, a core and one bound name server socket.
pub(crate) fn setup() -> Setup {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let core = NetCore::new(Rc::clone(&driver));
  let (sock, nameserver) = bind_udp(&core);
  (driver, exec, core, sock, nameserver)
}

/// Builds a resolver that reaches `nameserver` within `timeout`.
pub(crate) fn make_resolver(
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
pub(crate) fn query_qtype(query: &[u8]) -> u16 {
  let off = query.len() - 4 - EDNS_OPT_LEN;
  u16::from_be_bytes([query[off], query[off + 1]])
}

/// Spawns a datagram name server; `answer` returns a reply and its delay in ms.
pub(crate) fn spawn_name_server<F>(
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
pub(crate) fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Builds a reply that carries `rcode` and no answer record.
pub(crate) fn error_pkt(query: &[u8], rcode: u8) -> Vec<u8> {
  let mut out = query.to_vec();
  out[2..4].copy_from_slice(&reply_flag(false, rcode).to_be_bytes());
  out[6..8].copy_from_slice(&0u16.to_be_bytes());
  out[8..12].fill(0);
  out
}

/// Builds a reply that carries the truncation flag and no answer record.
#[cfg(feature = "tcp")]
pub(crate) fn tc_pkt(query: &[u8]) -> Vec<u8> {
  let mut out = query.to_vec();
  out[2..4].copy_from_slice(&reply_flag(true, 0).to_be_bytes());
  out[6..8].copy_from_slice(&0u16.to_be_bytes());
  out[8..12].fill(0);
  out
}

/// Reads exactly `dst.len()` bytes from a mock stream.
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

/// Writes every byte of `data` to a mock stream.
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

/// Echoes the question of `query` with one loopback answer.
pub(crate) fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  reply_pkt_li(query, &[ip])
}

/// Builds a reply carrying one record per address, in list order.
pub(crate) fn reply_pkt_li(query: &[u8], ip_li: &[IpAddr]) -> Vec<u8> {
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

mod part2;
