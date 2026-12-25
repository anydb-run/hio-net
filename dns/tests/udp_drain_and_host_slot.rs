//! Integration tests for [`HostSlot`] merge invariants and UDP stale-datagram draining.

use core::time::Duration;
use std::{
  cell::Cell,
  net::{IpAddr, Ipv4Addr, SocketAddr},
  num::NonZeroU8,
  rc::Rc,
};

use hio_buf::{LocalBuf, LocalBufMut};
use hio_dns::{
  AddrQType, DnsCache, DnsCfg, EDNS_OPT_LEN, HostName, HostSlot, MAX_PKT_LEN, Resolver,
  parse_host_file,
};
use hio_exec::{Executor, sleep};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{Domain, DriverCfg, SockCfg, SockType, UdpDriver};

fn v4(a: u8, b: u8, c: u8, d: u8) -> IpAddr {
  IpAddr::V4(Ipv4Addr::new(a, b, c, d))
}

fn build_reply(query: &[u8], ip: Ipv4Addr) -> Vec<u8> {
  let question = &query[..query.len() - EDNS_OPT_LEN];
  let mut out = question.to_vec();
  let flag: u16 = 0x8000 | 0x0100 | 0x0080;
  out[2..4].copy_from_slice(&flag.to_be_bytes());
  out[6..8].copy_from_slice(&1u16.to_be_bytes());
  out[8..12].fill(0);
  let qtype_off = question.len() - 4;
  let qtype = u16::from_be_bytes([question[qtype_off], question[qtype_off + 1]]);
  out.extend_from_slice(&[0xC0, 0x0C]);
  out.extend_from_slice(&qtype.to_be_bytes());
  out.extend_from_slice(&1u16.to_be_bytes());
  out.extend_from_slice(&60u32.to_be_bytes());
  out.extend_from_slice(&4u16.to_be_bytes());
  out.extend_from_slice(&ip.octets());
  out
}

#[test]
fn host_slot_merge_keeps_caller_order_dedups_and_updates_single_probe() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let core = NetCore::new(Rc::clone(&driver));
  let mut cfg = DnsCfg::new().with_host_map([("custom.example", vec![v4(10, 0, 0, 1)])]);
  let merge = |cfg: &mut DnsCfg, text: &str| {
    for (host, addr_li) in parse_host_file(text) {
      let slot = cfg.host_map.entry(host).or_default();
      for addr in addr_li {
        slot.push(addr);
      }
    }
  };

  merge(
    &mut cfg,
    "10.0.0.1 custom.example\n127.0.0.2 other.example\n",
  );
  let custom = HostName::new("custom.example").expect("valid host");
  let other = HostName::new("other.example").expect("valid host");
  assert_eq!(
    cfg.host_map[&custom].addr_li().as_slice(),
    &[v4(10, 0, 0, 1)]
  );
  assert_eq!(
    cfg.host_map[&other].addr_li().as_slice(),
    &[v4(127, 0, 0, 2)]
  );

  let resolver_one = Resolver::with_cache(
    core.clone(),
    cfg.clone(),
    DnsCache::with_clock(8, Rc::clone(&driver)),
  );
  assert_eq!(
    resolver_one.resolve_one("custom.example", AddrQType::A),
    Some(v4(10, 0, 0, 1))
  );

  // Adding a second address preserves caller order and clears the single-address probe.
  merge(&mut cfg, "10.0.0.3 custom.example\n");
  merge(&mut cfg, "10.0.0.3 custom.example\n");
  assert_eq!(
    cfg.host_map[&custom].addr_li().as_slice(),
    &[v4(10, 0, 0, 1), v4(10, 0, 0, 3)]
  );
  let resolver_two = Resolver::with_cache(core, cfg, DnsCache::with_clock(8, Rc::clone(&driver)));
  assert_eq!(
    resolver_two.resolve_one("custom.example", AddrQType::A),
    None
  );
  let _ = HostSlot::new([v4(10, 0, 0, 1)]);
}

#[test]
fn resolver_drains_stale_datagrams_and_drops_flooded_pooled_sockets() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let core = NetCore::new(Rc::clone(&driver));

  let unbound = core
    .open_unbound(Domain::V4, SockType::Dgram, &SockCfg::new())
    .expect("open unbound");
  let sock = unbound.adopt(core.driver()).expect("adopt");
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
    .expect("bind");
  let ns_addr = core.driver().udp_local_addr(&sock).expect("local addr");

  let step = Rc::new(Cell::new(0usize));
  let step_srv = Rc::clone(&step);
  let srv_driver = Rc::clone(&driver);

  let _srv = exec.spawn(async move {
    loop {
      let (res, buf) = srv_driver
        .udp_recv_from(&sock, LocalBufMut::with_cap(MAX_PKT_LEN))
        .await;
      let Ok((n, src)) = res else {
        continue;
      };
      let q = &buf.as_slice()[..n];
      let idx = step_srv.get();
      step_srv.set(idx + 1);
      match idx {
        0 => {
          let pkt = build_reply(q, Ipv4Addr::new(192, 0, 2, 11));
          // Synchronously queue 1 real reply + 3 duplicates before resolver wakes
          // so release_udp must drain all 3 within UDP_DRAIN_MAX (8).
          for _ in 0..4 {
            let _ = srv_driver.try_send_to(&sock, &pkt, src);
          }
        }
        1 => {
          let pkt = build_reply(q, Ipv4Addr::new(192, 0, 2, 22));
          // Synchronously flood 12 copies (> 1 + UDP_DRAIN_MAX) so release_udp
          // exhausts its drain budget and drops the flooded socket.
          for _ in 0..12 {
            let _ = srv_driver.try_send_to(&sock, &pkt, src);
          }
        }
        _ => {
          // Yield briefly so any un-drained stale datagrams from earlier steps would surface first.
          sleep(Duration::from_millis(5)).await;
          let pkt = build_reply(q, Ipv4Addr::new(192, 0, 2, 33));
          let _ = srv_driver
            .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
            .await;
        }
      }
    }
  });

  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![ns_addr])
    .with_timeout(Duration::from_secs(2))
    .with_attempt_cnt(NonZeroU8::new(1).expect("non-zero"));
  let resolver = Resolver::with_cache(core, cfg, DnsCache::with_clock(8, Rc::clone(&driver)));

  exec.block_on(async {
    let r1 = resolver
      .resolve("first.example", AddrQType::A)
      .await
      .expect("first lookup");
    assert_eq!(r1.as_slice(), &[v4(192, 0, 2, 11)]);

    let ep_before_flood = driver.live_ep_cnt();
    let r2 = resolver
      .resolve("second.example", AddrQType::A)
      .await
      .expect("second lookup");
    assert_eq!(r2.as_slice(), &[v4(192, 0, 2, 22)]);
    assert_eq!(
      driver.live_ep_cnt(),
      1,
      "flooded socket exceeding UDP_DRAIN_MAX must be dropped (leaving only server endpoint), before={ep_before_flood}"
    );

    let r3 = resolver
      .resolve("third.example", AddrQType::A)
      .await
      .expect("third lookup");
    assert_eq!(r3.as_slice(), &[v4(192, 0, 2, 33)]);
  });
}
