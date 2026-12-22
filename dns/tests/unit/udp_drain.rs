use std::{
  net::{Ipv4Addr, SocketAddr},
  rc::Rc,
};

use fastrand::Rng;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_test_support::block_on_steps;
use hio_trait::DriverCfg;
use hio_udp::UdpSock;

use super::{Resolver, UDP_DRAIN_MAX, UDP_PORT_ROTATE_SCALE, UdpSlot};
use crate::{cache::DnsCache, conf::DnsCfg};

/// A released socket drains through its own receive window and is parked
/// empty, so a stale datagram cannot leak into the next query.
#[test]
fn release_drains_stale_datagrams_through_the_pooled_window() {
  check_drain(0, true);
  check_drain(UDP_DRAIN_MAX - 1, true);
  check_drain(UDP_DRAIN_MAX, false);
  check_drain(UDP_DRAIN_MAX + 1, false);
}

fn check_drain(queued: usize, park: bool) {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let core = NetCore::new(Rc::clone(&driver));
  let client = UdpSock::bind(core.clone(), SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
    .expect("bind the client");
  let client_addr = client.local_addr().expect("client address");
  let sender = UdpSock::bind(core.clone(), SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
    .expect("bind the sender");
  for _ in 0..queued {
    let (res, _) = block_on_steps(sender.send_to(b"stale".as_slice(), client_addr), || {
      let _ = driver.tick();
    });
    res.expect("queue the stale datagram");
  }

  let resolver = Resolver::with_cache(
    core,
    DnsCfg::new(),
    DnsCache::with_clock(8, Rc::clone(&driver)),
  );
  // Seed the rotation draw so it keeps the socket instead of closing it.
  let keep_seed = (0u64..)
    .find(|&seed| {
      !Rng::with_seed(seed)
        .u8(..)
        .is_multiple_of(UDP_PORT_ROTATE_SCALE)
    })
    .expect("some seed keeps the socket");
  *resolver.inner.rng.borrow_mut() = Rng::with_seed(keep_seed);
  let mut slot = UdpSlot::new(client);
  // Stand in for the decoded reply the window held before its release.
  slot.rx.put_slice(&[0u8; 64]);
  resolver.release_udp(client_addr, slot);
  assert_eq!(
    resolver
      .inner
      .udp_idle
      .borrow()
      .get(&client_addr)
      .map(Vec::len),
    park.then_some(1),
    "queued {queued} datagrams"
  );
  if !park {
    return;
  }
  let slot = resolver
    .lease_udp(client_addr)
    .expect("lease the parked slot");
  assert!(
    slot.sock.try_recv_from(&mut [0u8; 8]).is_none(),
    "the stale datagram was drained"
  );
}
