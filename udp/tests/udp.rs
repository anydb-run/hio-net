//! Behaviour of the datagram socket on the deterministic mock backend, plus
//! loopback runs on the real platform driver.
//!
//! Every future is driven by the tiny single-thread loop below, which alternates
//! one poll with one `tick` until the operation completes. No executor crate and
//! no atomic or shared map is needed, so the mock half of the suite also runs
//! unchanged under Miri.
//!
//! The suite pins the observable contracts: a port pool binds consecutive ports
//! and rejects an empty or overflowing request, tuning reaches the driver, a
//! 64-datagram batch built from the core pool round-trips payloads and metadata,
//! the non-blocking paths drain a queued burst and report an empty socket as
//! `None`, a connected socket keeps its peer, and closing or dropping a socket
//! releases it without leaking.

#[cfg(not(miri))]
use std::net::UdpSocket;
use std::{
  io::{self, ErrorKind},
  net::SocketAddr,
  num::NonZeroUsize,
  pin::pin,
  rc::Rc,
  task::{Context, Waker},
};

use hio_buf::{PooledBuf, SizeClass};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_test_support::{any_addr, block_on_steps};
use hio_trait::{
  AsDriverSock, Domain, DriverCfg, ErrorKind as IoErrorKind, IoBuf, IoBufMut, IoError,
  IoSliceMutRaw, SockCfg, SockType, UdpBatchMut, UdpDriver,
};
use hio_udp::{BATCH_CAP, SegSize, UdpError, UdpRecvBatch, UdpSendBatch, UdpSock};

/// Port of the first socket of the explicit-port pool.
const POOL_PORT: u16 = 33001;

/// Port whose successor pool would run past the last port.
const TOP_PORT: u16 = 65534;

/// Payload of one batched datagram.
const PKT_LEN: usize = 32;

/// Creates one driver and the core that owns it.
fn new_core() -> (Rc<MockDriver>, NetCore<MockDriver>) {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("create the mock driver");
  let core = NetCore::new(Rc::clone(&driver));
  (driver, core)
}

/// Loopback address at `port`.
fn addr_at(port: u16) -> SocketAddr {
  SocketAddr::from(([127, 0, 0, 1], port))
}

/// Binds one datagram socket on an ephemeral loopback port.
fn bind_one(core: &NetCore<MockDriver>) -> UdpSock<MockDriver> {
  UdpSock::bind(core.clone(), any_addr()).expect("bind a datagram socket")
}

/// Rents one 2 KB pool block holding `payload`.
fn pooled(core: &NetCore<MockDriver>, payload: &[u8]) -> PooledBuf {
  let mut buf = core.pool().alloc_class(SizeClass::K2);
  // SAFETY: the loop initializes exactly the first `payload.len()` bytes, which
  // `set_len` publishes.
  for (slot, byte) in unsafe { buf.as_uninit() }.iter_mut().zip(payload) {
    slot.write(*byte);
  }
  // SAFETY: the loop above initialized exactly the first `payload.len()` bytes,
  // which never exceeds the block capacity, and `PooledBuf::set_len` clamps.
  unsafe { buf.set_len(payload.len()) };
  buf
}

/// Payload of datagram `idx` of a batch.
fn pkt_payload(idx: usize) -> Vec<u8> {
  vec![idx as u8; PKT_LEN]
}

/// Non-zero pool size used by the pool tests.
fn nz(cnt: usize) -> NonZeroUsize {
  NonZeroUsize::new(cnt).expect("test pool size is non-zero")
}

/// Non-zero segment size used by the coalesced-send tests.
fn seg(size: u16) -> SegSize {
  SegSize::new(size).expect("test segment size is non-zero")
}

#[test]
fn bind_pool_explicit_port() {
  let (_driver, core) = new_core();
  let sock_li = UdpSock::bind_pool(core, addr_at(POOL_PORT), nz(4)).expect("bind the port pool");
  assert_eq!(sock_li.len(), 4);
  for (slot, sock) in sock_li.iter().enumerate() {
    let local = sock.local_addr().expect("local address");
    assert_eq!(local.port(), POOL_PORT + slot as u16);
    assert_eq!(local.ip(), addr_at(POOL_PORT).ip());
  }
}

#[test]
fn bind_pool_ephemeral_port() {
  let (_driver, core) = new_core();
  let sock_li = UdpSock::bind_pool(core, any_addr(), nz(8)).expect("bind the port pool");
  let first = sock_li[0].local_addr().expect("local address").port();
  assert_ne!(first, 0, "the kernel must pick a real port");
  for (slot, sock) in sock_li.iter().enumerate() {
    assert_eq!(
      sock.local_addr().expect("local address").port(),
      first + slot as u16,
      "the pool must stay contiguous"
    );
  }
}

#[test]
fn bind_pool_rejects_overflow() {
  let (_driver, core) = new_core();
  let err = UdpSock::bind_pool(core, addr_at(TOP_PORT), nz(4)).expect_err("port overflow");
  assert!(matches!(err, UdpError::PortOverflow));
}

#[test]
fn bind_pool_rejects_more_socket_than_the_port_space() {
  let (_driver, core) = new_core();
  let err = UdpSock::bind_pool(core, any_addr(), nz(usize::from(u16::MAX) + 2))
    .expect_err("more sockets than ports");
  assert!(matches!(err, UdpError::PortOverflow));
}

#[test]
fn bind_pool_releases_the_partial_pool_after_failure() {
  let (_driver, core) = new_core();
  // Occupy the second port of the pool, so the pool binds its base slot and
  // then fails on the next one.
  let blocker =
    UdpSock::bind(core.clone(), addr_at(POOL_PORT + 1)).expect("occupy the second port");
  let err = UdpSock::bind_pool(core.clone(), addr_at(POOL_PORT), nz(3))
    .expect_err("the second port is taken");
  assert!(matches!(err, UdpError::Io(err) if err.kind() == ErrorKind::AddrInUse));

  // The base slot bound before the failure was dropped with the partial pool,
  // so the port is free again.
  let rebound = UdpSock::bind(core, addr_at(POOL_PORT)).expect("rebind the released base port");
  drop(blocker);
  drop(rebound);
}

/// The mock hands ephemeral datagram ports out in order from a fixed base, so
/// advancing it to the top of the port space takes a long native loop. Miri
/// skips the run because the same check is covered by the explicit-port case.
#[cfg(not(miri))]
#[test]
fn bind_pool_rejects_an_ephemeral_base_near_the_top() {
  let (_driver, core) = new_core();
  // Hold the last port but one; the next allocation is the last port, which
  // leaves no room for a second slot.
  let mut probe = bind_one(&core);
  while probe.local_addr().expect("local address").port() != u16::MAX - 1 {
    probe = bind_one(&core);
  }
  let err = UdpSock::bind_pool(core.clone(), any_addr(), nz(2))
    .expect_err("the kernel picked the last port");
  assert!(matches!(err, UdpError::PortOverflow));

  // The base slot bound before the rejection was released with the partial
  // pool, so the last port is free again.
  let rebound = UdpSock::bind(core, addr_at(u16::MAX)).expect("rebind the released last port");
  drop(probe);
  drop(rebound);
}

#[test]
fn tune_reaches_the_driver() {
  let (_driver, core) = new_core();
  let sock = UdpSock::bind_with_cfg(
    core,
    any_addr(),
    &SockCfg::new()
      .with_reuse_addr_port()
      .with_buf_size(1 << 16, 1 << 16),
  )
  .expect("bind with options");
  sock.set_tos_ecn(0b11).expect("set the traffic-class byte");
  sock.set_gro(true).expect("enable coalescing");
  sock.set_gro(false).expect("disable coalescing");
  assert!(
    sock.gso_max_seg() > 1,
    "the mock advertises coalesced segments"
  );
}

#[test]
fn send_batch_roundtrip() {
  let (driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let sender_addr = sender.local_addr().expect("sender address");
  let receiver_addr = receiver.local_addr().expect("receiver address");

  sender
    .set_tos_ecn(0b01)
    .expect("set the traffic-class byte");
  let mut batch = UdpSendBatch::<PooledBuf>::new();
  assert_eq!(batch.cap(), BATCH_CAP);
  for idx in 0..BATCH_CAP {
    let buf = pooled(&core, &pkt_payload(idx));
    batch.push(buf, receiver_addr).expect("queue a datagram");
  }
  assert_eq!(batch.len(), BATCH_CAP);
  let (res, batch) = block_on_steps(sender.send_batch(batch), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("batched send"), BATCH_CAP);
  assert_eq!(batch.len(), BATCH_CAP, "the queue returns intact");

  let batch = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP, SizeClass::K2);
  assert_eq!(batch.len(), BATCH_CAP);
  assert_eq!(batch.recv_cnt(), 0);
  let (res, batch) = block_on_steps(receiver.recv_batch(batch), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("batched receive"), BATCH_CAP);
  assert_eq!(batch.recv_cnt(), BATCH_CAP);
  assert_eq!(batch.meta_li().len(), BATCH_CAP);
  for idx in 0..BATCH_CAP {
    let (payload, meta) = batch.pkt(idx).expect("published datagram");
    assert_eq!(payload, pkt_payload(idx).as_slice());
    assert_eq!(meta.len, PKT_LEN);
    assert_eq!(meta.addr, sender_addr);
    assert_eq!(meta.ecn, 0b01, "the traffic-class byte reaches the peer");
  }
  assert!(batch.pkt(BATCH_CAP).is_none(), "no slot past the batch");
}

#[test]
fn send_batch_rejects_empty_queue() {
  let (driver, core) = new_core();
  let sender = bind_one(&core);
  let (res, batch) = block_on_steps(sender.send_batch(UdpSendBatch::<PooledBuf>::new()), || {
    let _ = driver.tick();
  });
  assert!(matches!(
    res.expect_err("empty batch"),
    UdpError::EmptyBatch
  ));
  assert!(batch.is_empty());
}

#[test]
fn send_batch_capacity_is_bounded() {
  let (_driver, core) = new_core();
  let mut batch = UdpSendBatch::with_capacity(nz(BATCH_CAP * 2));
  assert_eq!(batch.cap(), BATCH_CAP, "capacity clamps to the batch cap");
  let addr = any_addr();
  for idx in 0..BATCH_CAP {
    batch
      .push(pooled(&core, &pkt_payload(idx)), addr)
      .expect("queue a datagram");
  }
  assert_eq!(
    batch
      .push(pooled(&core, &pkt_payload(0)), addr)
      .expect_err("the queue is full")
      .to_string(),
    "udp batch already holds the maximum datagram count"
  );
  batch.clear();
  assert!(batch.is_empty());
  assert_eq!(batch.len(), 0);
}

#[test]
fn try_send_batch_rejects_empty_queue() {
  let (_driver, core) = new_core();
  let sender = bind_one(&core);
  let batch = UdpSendBatch::<PooledBuf>::new();
  let err = sender
    .try_send_batch(&batch)
    .expect("an empty queue is not a wait")
    .expect_err("empty batch");
  assert!(matches!(err, UdpError::EmptyBatch));
}

#[test]
fn drain_front_keeps_the_unsent_tail() {
  let (_driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");

  let mut batch = UdpSendBatch::<PooledBuf>::new();
  for seq in 0..4 {
    batch
      .push(pooled(&core, &pkt_payload(seq)), receiver_addr)
      .expect("queue a datagram");
  }
  // A send the kernel accepted only partially leaves exactly its prefix to drop.
  batch.drain_front(3);
  assert_eq!(batch.len(), 1);
  assert_eq!(
    sender
      .try_send_batch(&batch)
      .expect("the socket takes the tail")
      .expect("batched send"),
    1
  );
  let mut scratch = [0u8; PKT_LEN];
  let (len, _from) = receiver
    .try_recv_from(&mut scratch)
    .expect("the datagram is queued")
    .expect("receive");
  assert_eq!(&scratch[..len], pkt_payload(3).as_slice());

  batch.drain_front(usize::MAX);
  assert!(batch.is_empty(), "the drop clamps to the queued length");
}

#[test]
fn send_batch_into_bufs_skips_drained_prefix_and_recovers_sent_bufs() {
  let (driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");

  let mut batch = UdpSendBatch::<PooledBuf>::new();
  for seq in 0..4 {
    batch
      .push(pooled(&core, &pkt_payload(seq)), receiver_addr)
      .expect("queue a datagram");
  }
  batch.drain_front(2);
  let tail: Vec<_> = batch.into_bufs().collect();
  assert_eq!(tail.len(), 2);
  assert_eq!(tail[0].as_slice(), pkt_payload(2).as_slice());
  assert_eq!(tail[1].as_slice(), pkt_payload(3).as_slice());

  let mut empty = UdpSendBatch::<PooledBuf>::new();
  for seq in 0..2 {
    empty
      .push(pooled(&core, &pkt_payload(seq)), receiver_addr)
      .expect("queue");
  }
  empty.drain_front(2);
  assert_eq!(empty.into_bufs().count(), 0);

  let mut send_back = UdpSendBatch::<PooledBuf>::new();
  for seq in 4..7 {
    send_back
      .push(pooled(&core, &pkt_payload(seq)), receiver_addr)
      .expect("queue");
  }
  let (res, returned) = block_on_steps(sender.send_batch(send_back), || {
    let _ = driver.tick();
  });
  let sent = res.expect("send_batch");
  assert_eq!(sent, 3);
  let recovered: Vec<_> = returned.into_bufs().collect();
  assert_eq!(recovered.len(), 3);
  for (idx, buf) in recovered.iter().enumerate() {
    assert_eq!(buf.as_slice(), pkt_payload(4 + idx).as_slice());
  }
}

#[test]
fn fast_path_drains_burst() {
  let (_driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let sender_addr = sender.local_addr().expect("sender address");
  let receiver_addr = receiver.local_addr().expect("receiver address");

  let mut scratch = [0u8; PKT_LEN];
  assert!(
    receiver.try_recv_from(&mut scratch).is_none(),
    "an empty socket reports nothing to read"
  );

  assert_eq!(
    sender
      .try_send_to(b"ping", receiver_addr)
      .expect("the socket takes the datagram")
      .expect("send"),
    4
  );
  let (len, from) = receiver
    .try_recv_from(&mut scratch)
    .expect("the datagram is queued")
    .expect("receive");
  assert_eq!((len, from), (4, sender_addr));
  assert_eq!(&scratch[..len], b"ping");
  assert!(
    receiver.try_recv_from(&mut scratch).is_none(),
    "the drain ends on an empty socket"
  );

  let mut batch = UdpSendBatch::<PooledBuf>::new();
  for idx in 0..BATCH_CAP {
    batch
      .push(pooled(&core, &pkt_payload(idx)), receiver_addr)
      .expect("queue a datagram");
  }
  assert_eq!(
    sender
      .try_send_batch(&batch)
      .expect("the socket takes the burst")
      .expect("batched send"),
    BATCH_CAP
  );

  let mut recv_batch = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP, SizeClass::K2);
  let cnt = receiver
    .try_recv_batch(&mut recv_batch)
    .expect("the burst is queued")
    .expect("batched receive");
  assert_eq!(cnt, BATCH_CAP);
  assert_eq!(recv_batch.recv_cnt(), cnt);
  for idx in 0..cnt {
    let (payload, meta) = recv_batch.pkt(idx).expect("published datagram");
    assert_eq!(payload, pkt_payload(idx).as_slice());
    assert_eq!(meta.addr, sender_addr);
  }
  assert!(
    receiver.try_recv_batch(&mut recv_batch).is_none(),
    "the burst drain ends on an empty socket"
  );
  assert_eq!(
    recv_batch.recv_cnt(),
    0,
    "an empty socket retires the previous result"
  );
  recv_batch.reset();
  assert_eq!(recv_batch.recv_cnt(), 0);
  assert!(recv_batch.meta_li().is_empty());
}

#[test]
fn fast_path_gso_splits_seg_li() {
  let (_driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");
  let payload = b"segment-payload".to_vec();

  assert_eq!(
    sender
      .try_send_gso(&payload, receiver_addr, seg(4))
      .expect("the socket takes the segments")
      .expect("coalesced send"),
    payload.len()
  );

  let mut recv_batch = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP, SizeClass::K2);
  let cnt = receiver
    .try_recv_batch(&mut recv_batch)
    .expect("the segments are queued")
    .expect("batched receive");
  assert_eq!(cnt, payload.len().div_ceil(4), "one datagram per segment");
  let mut joined = Vec::with_capacity(payload.len());
  for idx in 0..cnt {
    let (part, meta) = recv_batch.pkt(idx).expect("published datagram");
    assert!(meta.gso_seg == 4, "every segment keeps its payload size");
    joined.extend_from_slice(part);
  }
  assert_eq!(joined, payload);
}

#[test]
fn gso_send_delivers_the_payload() {
  let (driver, core) = new_core();
  let sender = bind_one(&core);
  let addr = any_addr();
  let (res, buf) = block_on_steps(sender.send_gso(b"payload".as_slice(), addr, seg(4)), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("coalesced send"), 7);
  assert_eq!(buf.buf_len(), 7);
}

#[test]
fn connected_socket_keeps_peer() {
  let (driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");

  let peer = sender
    .into_connected(receiver_addr)
    .expect("connect the socket");
  assert_eq!(peer.peer_addr(), receiver_addr);
  assert!(peer.local_addr().is_ok());

  let (res, buf) = block_on_steps(peer.send(b"hello".to_vec()), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("send"), 5);
  assert_eq!(&buf[..], b"hello");

  let (res, buf) = block_on_steps(receiver.recv_from(vec![0u8; PKT_LEN]), || {
    let _ = driver.tick();
  });
  let (len, from) = res.expect("receive");
  assert_eq!(&buf[..len], b"hello");
  assert_eq!(from, peer.local_addr().expect("local address"));

  assert_eq!(
    peer
      .try_send(b"again")
      .expect("the socket takes the datagram")
      .expect("send"),
    5
  );
  let mut scratch = [0u8; PKT_LEN];
  let (len, _from) = receiver
    .try_recv_from(&mut scratch)
    .expect("the datagram is queued")
    .expect("receive");
  assert_eq!(&scratch[..len], b"again");

  peer.set_tos_ecn(0b10).expect("set the traffic-class byte");
  peer.set_gro(false).expect("disable coalescing");
  assert!(peer.gso_max_seg() > 1);

  let sock = peer.into_sock();
  block_on_steps(sock.close(), || {
    let _ = driver.tick();
  })
  .expect("close the socket");
}

#[test]
fn connected_udp_covers_every_path() {
  let (driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");
  let peer = sender
    .into_connected(receiver_addr)
    .expect("connect the socket");
  let peer_addr = peer.local_addr().expect("peer local address");

  // Asynchronous receive: the peer reads a reply addressed to its local port.
  assert_eq!(
    receiver
      .try_send_to(b"reply", peer_addr)
      .expect("the socket takes the datagram")
      .expect("send"),
    5
  );
  let (res, buf) = block_on_steps(peer.recv(vec![0u8; PKT_LEN]), || {
    let _ = driver.tick();
  });
  let len = res.expect("receive");
  assert_eq!(&buf[..len], b"reply");

  // Non-blocking receive.
  assert_eq!(
    receiver
      .try_send_to(b"again", peer_addr)
      .expect("the socket takes the datagram")
      .expect("send"),
    5
  );
  let mut scratch = [0u8; PKT_LEN];
  let len = peer
    .try_recv(&mut scratch)
    .expect("the datagram is queued")
    .expect("receive");
  assert_eq!(&scratch[..len], b"again");

  // Asynchronous coalesced send: the receiver observes one datagram per
  // segment.
  let payload = [0x3Cu8; 10];
  let (res, buf) = block_on_steps(peer.send_gso(payload.to_vec(), seg(4)), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("coalesced send"), payload.len());
  assert_eq!(buf.buf_len(), payload.len());
  let mut batch = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP, SizeClass::K2);
  let cnt = receiver
    .try_recv_batch(&mut batch)
    .expect("the segments are queued")
    .expect("batched receive");
  assert_eq!(cnt, payload.len().div_ceil(4));
  let mut joined = Vec::with_capacity(payload.len());
  for idx in 0..cnt {
    joined.extend_from_slice(batch.pkt(idx).expect("published segment").0);
  }
  assert_eq!(joined, payload);

  // Non-blocking coalesced send.
  assert_eq!(
    peer
      .try_send_gso(&[0x11u8; 6], seg(3))
      .expect("the socket takes the segments")
      .expect("coalesced send"),
    6
  );
  assert_eq!(
    receiver
      .try_recv_batch(&mut batch)
      .expect("the segments are queued")
      .expect("batched receive"),
    2
  );

  // Asynchronous batch receive.
  for idx in 0..2 {
    assert_eq!(
      receiver
        .try_send_to(&pkt_payload(idx), peer_addr)
        .expect("the socket takes the datagram")
        .expect("send"),
      PKT_LEN
    );
  }
  let recv_batch = UdpRecvBatch::from_net_pool(core.pool(), 4, SizeClass::K2);
  let (res, recv_batch) = block_on_steps(peer.recv_batch(recv_batch), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("batched receive"), 2);
  assert_eq!(recv_batch.recv_cnt(), 2);
  assert_eq!(
    recv_batch.pkt(0).expect("published datagram").0,
    pkt_payload(0).as_slice()
  );

  // Non-blocking batch receive through the connected wrapper.
  assert_eq!(
    receiver
      .try_send_to(&pkt_payload(7), peer_addr)
      .expect("the socket takes the datagram")
      .expect("send"),
    PKT_LEN
  );
  let mut tail_batch = UdpRecvBatch::from_net_pool(core.pool(), 4, SizeClass::K2);
  assert_eq!(
    peer
      .try_recv_batch(&mut tail_batch)
      .expect("the datagram is queued")
      .expect("batched receive"),
    1
  );

  // The connected wrapper forwards the bridge to the socket it owns.
  let handle = AsDriverSock::driver_sock(&peer);
  assert_eq!(
    peer.driver().udp_local_addr(handle).expect("driver lookup"),
    peer_addr
  );
  assert!(Rc::ptr_eq(AsDriverSock::driver(&peer), &driver));

  block_on_steps(peer.close(), || {
    let _ = driver.tick();
  })
  .expect("close the connected socket");
}

#[test]
fn recv_managed_reports_payload_and_source() {
  let (driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");
  let sender_addr = sender.local_addr().expect("sender address");

  for payload in [b"first".as_slice(), b"second".as_slice()] {
    assert_eq!(
      sender
        .try_send_to(payload, receiver_addr)
        .expect("the socket takes the datagram")
        .expect("send"),
      payload.len()
    );
  }
  for payload in [b"first".as_slice(), b"second".as_slice()] {
    let (meta, buf) = block_on_steps(receiver.recv_managed(), || {
      let _ = driver.tick();
    })
    .expect("managed receive");
    assert_eq!(
      &buf[..meta.len],
      payload,
      "the pooled block holds the payload"
    );
    assert_eq!(meta.addr, sender_addr, "the metadata names the sender");
  }
}

#[test]
fn driver_bridge_exposes_handle() {
  let (_driver, core) = new_core();
  let sock = bind_one(&core);
  let handle = AsDriverSock::driver_sock(&sock);
  let reported = sock
    .driver()
    .udp_local_addr(handle)
    .expect("driver lookup through the bridge");
  assert_eq!(reported, sock.local_addr().expect("local address"));
}

#[test]
fn net_core_is_the_owning_core() {
  let (driver, core) = new_core();
  let sock = bind_one(&core);
  let owned = sock.net_core();
  assert!(Rc::ptr_eq(owned.driver_rc(), &driver));
  assert!(Rc::ptr_eq(owned.pool_rc(), core.pool_rc()));
  block_on_steps(sock.close(), || {
    let _ = driver.tick();
  })
  .expect("close the socket");
}

#[test]
fn from_unbound_adopts_a_handle_bound_on_first_send() {
  let (driver, core) = new_core();
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");
  let unbound = core
    .open_unbound(Domain::V4, SockType::Dgram, &SockCfg::new())
    .expect("open an unbound handle");
  let sock = UdpSock::from_unbound(core.clone(), unbound).expect("adopt the unbound handle");

  // The adopted handle was never bound, so the first send picks its source
  // port before the datagram leaves.
  assert_eq!(
    sock
      .try_send_to(b"raw", receiver_addr)
      .expect("the socket takes the datagram")
      .expect("send"),
    3
  );
  assert_ne!(
    sock.local_addr().expect("the send binds the source").port(),
    0
  );
  let mut scratch = [0u8; PKT_LEN];
  let (len, from) = receiver
    .try_recv_from(&mut scratch)
    .expect("the datagram is queued")
    .expect("receive");
  assert_eq!(&scratch[..len], b"raw");
  assert_eq!(from, sock.local_addr().expect("source address"));
  block_on_steps(sock.close(), || {
    let _ = driver.tick();
  })
  .expect("close the socket");
}

#[test]
fn connect_fixes_the_peer_in_place() {
  let (driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");

  sender.connect(receiver_addr).expect("connect in place");
  // The call only fixes the peer: the handle stays owned by the socket and
  // remains usable for an explicit send.
  assert!(sender.local_addr().is_ok());
  let (res, buf) = block_on_steps(sender.send_to(b"hello".to_vec(), receiver_addr), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("send"), 5);
  assert_eq!(&buf[..], b"hello");

  let (res, buf) = block_on_steps(receiver.recv_from(vec![0u8; PKT_LEN]), || {
    let _ = driver.tick();
  });
  let (len, from) = res.expect("receive");
  assert_eq!(&buf[..len], b"hello");
  assert_eq!(from, sender.local_addr().expect("sender address"));
}

#[test]
fn close_and_drop_release_the_socket() {
  let (driver, core) = new_core();
  let first = bind_one(&core);
  block_on_steps(first.close(), || {
    let _ = driver.tick();
  })
  .expect("close the socket");

  let second = bind_one(&core);
  let second_addr = second.local_addr().expect("local address");
  drop(second);
  // A fresh socket still binds, so releasing one handle does not disturb the
  // pool the core shares.
  let third = UdpSock::bind(core, second_addr).expect("bind the released port");
  block_on_steps(third.close(), || {
    let _ = driver.tick();
  })
  .expect("close the socket");
}

#[test]
fn error_conversion_keeps_the_kind() {
  for err in [
    UdpError::EmptyBatch,
    UdpError::BatchFull,
    UdpError::PortOverflow,
  ] {
    assert_eq!(
      IoError::from(io::Error::from(err)).kind(),
      ErrorKind::InvalidInput
    );
  }
}

#[test]
fn recv_batch_reports_metadata_of_each_datagram() {
  let (driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let sender_addr = sender.local_addr().expect("sender address");
  let receiver_addr = receiver.local_addr().expect("receiver address");

  sender
    .set_tos_ecn(0b11)
    .expect("set the traffic-class byte");
  for idx in 0..3 {
    let (res, _buf) = block_on_steps(
      sender.send_to(pooled(&core, &pkt_payload(idx)), receiver_addr),
      || {
        let _ = driver.tick();
      },
    );
    assert_eq!(res.expect("send"), PKT_LEN);
  }

  let mut batch = UdpRecvBatch::from_net_pool(core.pool(), 8, SizeClass::K2);
  let cnt = receiver
    .try_recv_batch(&mut batch)
    .expect("the datagrams are queued")
    .expect("batched receive");
  assert_eq!(cnt, 3);
  let meta_li = batch.meta_li();
  assert_eq!(meta_li.len(), 3);
  for (idx, meta) in meta_li.iter().enumerate() {
    assert_eq!(meta.len, PKT_LEN);
    assert_eq!(meta.addr, sender_addr);
    assert_eq!(meta.ecn, 0b11);
    let (payload, _) = batch.pkt(idx).expect("published datagram");
    assert_eq!(payload, pkt_payload(idx).as_slice());
  }
  assert!(
    batch.pkt(3).is_none(),
    "only the three received datagrams publish"
  );
}

#[test]
fn try_recv_batch_on_empty_socket_publishes_nothing() {
  let (_driver, core) = new_core();
  let receiver = bind_one(&core);
  let mut batch = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP, SizeClass::K2);
  assert!(receiver.try_recv_batch(&mut batch).is_none());
  assert_eq!(batch.recv_cnt(), 0);
  assert!(
    batch.meta_li().is_empty(),
    "an empty socket publishes nothing"
  );
  assert!(batch.pkt(0).is_none());
}

#[test]
fn with_buf_li_slot_accepts_a_receive() {
  let (driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");

  // A slot whose visible prefix is empty still offers its whole capacity.
  let mut batch = UdpRecvBatch::with_buf_li(vec![Vec::<u8>::with_capacity(PKT_LEN)]);
  assert!(receiver.try_recv_batch(&mut batch).is_none());

  let (res, _buf) = block_on_steps(
    sender.send_to(pooled(&core, &pkt_payload(7)), receiver_addr),
    || {
      let _ = driver.tick();
    },
  );
  assert_eq!(res.expect("send"), PKT_LEN);
  let cnt = receiver
    .try_recv_batch(&mut batch)
    .expect("the datagram is queued")
    .expect("batched receive");
  assert_eq!(cnt, 1);
  let (payload, _meta) = batch.pkt(0).expect("published datagram");
  assert_eq!(payload, pkt_payload(7).as_slice());
}

#[test]
fn try_send_gso_covers_one_seg_batch() {
  let (_driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");
  let payload = [0x5Au8; BATCH_CAP + 1];
  assert_eq!(
    sender
      .try_send_gso(&payload, receiver_addr, seg(1))
      .expect("the socket takes the segments")
      .expect("coalesced send"),
    BATCH_CAP,
    "one call covers at most BATCH_CAP segments"
  );
}

#[test]
fn try_send_gso_vec_rejects_wide_table() {
  let (_driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");
  let payload = [0x5Au8; BATCH_CAP + 1];
  let seg_li = vec![&payload[..1]; BATCH_CAP + 1];
  let err = match sender.try_send_gso_vec(&seg_li, receiver_addr, seg(1)) {
    Some(Err(UdpError::Io(err))) => err,
    other => panic!("a wide table must be refused, got {other:?}"),
  };
  assert_eq!(
    err.kind(),
    IoErrorKind::InvalidInput,
    "the driver rejects a table wider than one call"
  );
  let mut scratch = [0u8; 1];
  assert!(
    receiver.try_recv_from(&mut scratch).is_none(),
    "no prefix of a rejected table may reach the peer"
  );
}

#[test]
fn recv_batch_len_stays_after_publish() {
  let (_driver, core) = new_core();
  let batch = UdpRecvBatch::from_net_pool(core.pool(), 4, SizeClass::K2);
  assert_eq!(batch.len(), 4);
  let buf_li = batch.into_buf_li();
  assert_eq!(buf_li.len(), 4);
  assert!(UdpRecvBatch::with_buf_li(buf_li).pkt(0).is_none());
  assert!(UdpRecvBatch::<PooledBuf>::with_buf_li(Vec::new()).is_empty());
}

#[test]
fn async_recv_batch_parks_until_a_datagram_arrives() {
  let (driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");

  let batch = UdpRecvBatch::from_net_pool(core.pool(), 4, SizeClass::K2);
  let mut fut = pin!(receiver.recv_batch(batch));
  let mut cx = Context::from_waker(Waker::noop());
  assert!(
    fut.as_mut().poll(&mut cx).is_pending(),
    "an empty socket parks the receive"
  );

  // Queue the datagram without stepping the loop, so the receive already in
  // flight observes it on its next completion.
  assert_eq!(
    sender
      .try_send_to(&pkt_payload(5), receiver_addr)
      .expect("the socket takes the datagram")
      .expect("send"),
    PKT_LEN
  );
  let (res, batch) = block_on_steps(fut.as_mut(), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("batched receive"), 1);
  assert_eq!(batch.recv_cnt(), 1);
  assert_eq!(
    batch.pkt(0).expect("published datagram").0,
    pkt_payload(5).as_slice()
  );
}

#[test]
fn recv_batch_failure_keeps_the_previous_publish() {
  let (_driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");

  for idx in 0..3 {
    assert_eq!(
      sender
        .try_send_to(&pkt_payload(idx), receiver_addr)
        .expect("the socket takes the datagram")
        .expect("send"),
      PKT_LEN
    );
  }
  let mut batch = UdpRecvBatch::from_net_pool(core.pool(), 4, SizeClass::K2);
  assert_eq!(
    receiver
      .try_recv_batch(&mut batch)
      .expect("the datagrams are queued")
      .expect("batched receive"),
    3
  );
  assert_eq!(batch.recv_cnt(), 3);

  // A failed driver round trip hands the batch back through
  // `from_raw_mut_batch` without calling `set_batch_len`. Replay exactly that
  // hand-off, which is the state a transport error leaves behind.
  let mut slice_li = [IoSliceMutRaw::EMPTY; 4];
  let (raw, wrote) = batch.into_raw_mut_batch(&mut slice_li);
  assert_eq!(wrote, 4);
  // SAFETY: the token came from the decomposition just above and this is its
  // only restore.
  let batch = unsafe { <UdpRecvBatch<PooledBuf> as UdpBatchMut>::from_raw_mut_batch(raw) };
  assert_eq!(batch.recv_cnt(), 3, "the previous count survives");
  assert_eq!(batch.meta_li().len(), 3, "the previous metadata survives");
  for idx in 0..3 {
    let (payload, meta) = batch.pkt(idx).expect("previous datagram survives");
    assert_eq!(payload, pkt_payload(idx).as_slice());
    assert_eq!(meta.len, PKT_LEN);
  }
}

#[test]
fn recv_batch_zeroes_the_slot_past_the_last_datagram() {
  let (_driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");

  for idx in 0..4 {
    assert_eq!(
      sender
        .try_send_to(&pkt_payload(idx), receiver_addr)
        .expect("the socket takes the datagram")
        .expect("send"),
      PKT_LEN
    );
  }
  let mut batch = UdpRecvBatch::from_net_pool(core.pool(), 8, SizeClass::K2);
  assert_eq!(
    receiver
      .try_recv_batch(&mut batch)
      .expect("the datagrams are queued")
      .expect("batched receive"),
    4
  );
  // A second receive publishes one datagram and hides the other seven slots.
  assert_eq!(
    sender
      .try_send_to(&pkt_payload(9), receiver_addr)
      .expect("the socket takes the datagram")
      .expect("send"),
    PKT_LEN
  );
  assert_eq!(
    receiver
      .try_recv_batch(&mut batch)
      .expect("the datagram is queued")
      .expect("batched receive"),
    1
  );
  assert_eq!(
    batch.pkt(0).expect("published datagram").0,
    pkt_payload(9).as_slice()
  );
  assert!(
    batch.pkt(1).is_none(),
    "the slots past the datagram are hidden"
  );
  let buf_li = batch.into_buf_li();
  assert_eq!(buf_li[0].buf_len(), PKT_LEN);
  for buf in &buf_li[1..] {
    assert_eq!(buf.buf_len(), 0, "an unused slot reports no visible byte");
  }
}

#[test]
fn with_buf_li_truncates_to_the_batch_cap() {
  let buf_li: Vec<Vec<u8>> = (0..BATCH_CAP + 4).map(|_| vec![0u8; PKT_LEN]).collect();
  let batch = UdpRecvBatch::with_buf_li(buf_li);
  assert_eq!(batch.len(), BATCH_CAP);
  assert_eq!(batch.into_buf_li().len(), BATCH_CAP);
}

#[test]
fn boxed_slot_publishes_the_exact_payload_len() {
  let (_driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");

  // A boxed slice cannot shorten its visible length, so the batch must bound
  // the published payload by the reported datagram length.
  let slot = vec![0u8; PKT_LEN * 2].into_boxed_slice();
  let mut batch = UdpRecvBatch::with_buf_li(vec![slot]);
  assert_eq!(
    sender
      .try_send_to(&pkt_payload(4), receiver_addr)
      .expect("the socket takes the datagram")
      .expect("send"),
    PKT_LEN
  );
  assert_eq!(
    receiver
      .try_recv_batch(&mut batch)
      .expect("the datagram is queued")
      .expect("batched receive"),
    1
  );
  let (payload, meta) = batch.pkt(0).expect("published datagram");
  assert_eq!(meta.len, PKT_LEN);
  assert_eq!(payload.len(), PKT_LEN, "the zeroed tail stays hidden");
  assert_eq!(payload, pkt_payload(4).as_slice());
}

#[test]
fn send_gso_delivers_the_segmented_payload() {
  let (driver, core) = new_core();
  let sender = bind_one(&core);
  let receiver = bind_one(&core);
  let receiver_addr = receiver.local_addr().expect("receiver address");

  let payload = b"segmented-payload".to_vec();
  let (res, buf) = block_on_steps(
    sender.send_gso(payload.clone(), receiver_addr, seg(3)),
    || {
      let _ = driver.tick();
    },
  );
  assert_eq!(res.expect("coalesced send"), payload.len());
  assert_eq!(buf.buf_len(), payload.len());

  let mut batch = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP, SizeClass::K2);
  let cnt = receiver
    .try_recv_batch(&mut batch)
    .expect("the segments are queued")
    .expect("batched receive");
  assert_eq!(cnt, payload.len().div_ceil(3));
  let mut joined = Vec::with_capacity(payload.len());
  for idx in 0..cnt {
    let (part, meta) = batch.pkt(idx).expect("published segment");
    assert_eq!(meta.gso_seg, 3, "every segment keeps its payload size");
    joined.extend_from_slice(part);
  }
  assert_eq!(joined, payload);
}

#[cfg(not(miri))]
#[test]
fn from_std_reports_an_unsupported_backend() {
  let (_driver, core) = new_core();
  let std_sock = UdpSocket::bind(any_addr()).expect("bind the standard socket");
  let err = UdpSock::from_std(core, std_sock).expect_err("the mock cannot adopt a descriptor");
  assert_eq!(err.kind(), ErrorKind::Unsupported);
}

/// Loopback runs on the real platform driver.
#[cfg(all(
  not(miri),
  any(target_os = "macos", target_os = "linux", target_os = "windows")
))]
mod native {
  use std::{
    env,
    future::Future,
    net::{SocketAddr, UdpSocket},
    pin::pin,
    rc::Rc,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
  };

  use hio_buf::{PooledBuf, SizeClass};
  use hio_net::NetCore;
  use hio_test_support::any_addr;
  use hio_trait::{DriverCfg, IoBufMut, IoDriver, SockCfg};
  use hio_udp::{BATCH_CAP, SegSize, UdpRecvBatch, UdpSendBatch, UdpSock};

  /// Driver of the platform this test binary runs on.
  #[cfg(target_os = "macos")]
  type NativeDriver = hio_mac::MacDriver;
  /// Wake handle of the platform this test binary runs on.
  #[cfg(target_os = "macos")]
  type NativeWake = hio_mac::MacWake;
  /// Driver of the platform this test binary runs on.
  #[cfg(target_os = "linux")]
  type NativeDriver = hio_linux::LinuxDriver;
  /// Wake handle of the platform this test binary runs on.
  #[cfg(target_os = "linux")]
  type NativeWake = hio_linux::LinuxWake;
  /// Driver of the platform this test binary runs on.
  #[cfg(target_os = "windows")]
  type NativeDriver = hio_win::WinDriver;
  /// Wake handle of the platform this test binary runs on.
  #[cfg(target_os = "windows")]
  type NativeWake = hio_win::WinWake;

  /// Wall-clock bound of one asynchronous step.
  const TEST_TIMEOUT: Duration = Duration::from_secs(10);

  /// Payload of one batched datagram.
  const PKT_LEN: usize = 96;

  /// Datagrams moved by one batch.
  const PKT_CNT: usize = BATCH_CAP;

  /// Datagrams of one managed-receive burst; the default stays below the
  /// driver pool depth, where the kernel's multishot request keeps its blocks.
  const BURST_CNT: usize = 32;

  /// Rounds of one burst run: the second round re-arms a drained entry.
  const BURST_ROUND_CNT: usize = 3;

  /// Payload size of one coalesced segment.
  const SEG_LEN: u16 = 256;

  /// Creates one driver and its wake handle.
  fn new_driver() -> (Rc<NativeDriver>, NativeWake) {
    NativeDriver::new(&DriverCfg::new()).expect("create the platform driver")
  }

  /// Runs `future` to completion on the calling thread.
  fn block_on<F: Future>(driver: &NativeDriver, future: F) -> F::Output {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    let deadline = Instant::now() + TEST_TIMEOUT;
    loop {
      if let Poll::Ready(out) = future.as_mut().poll(&mut cx) {
        return out;
      }
      let remain = deadline.saturating_duration_since(Instant::now());
      assert!(!remain.is_zero(), "a datagram future exceeded its deadline");
      driver.submit_wait(Some(remain)).expect("drive the loop");
    }
  }

  /// Payload of datagram `idx` of a batch.
  fn pkt_payload(idx: usize) -> Vec<u8> {
    vec![idx as u8; PKT_LEN]
  }

  /// Rents one 2 KB pool block holding `payload`.
  fn pooled(core: &NetCore<NativeDriver>, payload: &[u8]) -> PooledBuf {
    let mut buf = core.pool().alloc_class(SizeClass::K2);
    // SAFETY: the loop initializes exactly the first `payload.len()` bytes,
    // which `set_len` publishes.
    for (slot, byte) in unsafe { buf.as_uninit() }.iter_mut().zip(payload) {
      slot.write(*byte);
    }
    // SAFETY: the loop above initialized exactly the first `payload.len()` bytes,
    // which never exceeds the block capacity.
    unsafe { buf.set_len(payload.len()) };
    buf
  }

  /// Reads batch after batch until `want` payload bytes arrived.
  fn drain_batch(
    core: &NetCore<NativeDriver>,
    driver: &NativeDriver,
    sock: &UdpSock<NativeDriver>,
    want: usize,
  ) -> Vec<u8> {
    let deadline = Instant::now() + TEST_TIMEOUT;
    let mut batch = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP, SizeClass::K2);
    let mut out = Vec::with_capacity(want);
    while out.len() < want {
      match sock.try_recv_batch(&mut batch) {
        Some(Ok(cnt)) => {
          assert!(cnt > 0, "batch receive made no progress");
          for idx in 0..cnt {
            let (payload, _meta) = batch.pkt(idx).expect("published datagram");
            out.extend_from_slice(payload);
          }
        }
        Some(Err(err)) => panic!("batch receive failed: {err}"),
        None => {
          assert!(Instant::now() < deadline, "datagrams never arrived");
          driver
            .submit_wait(Some(Duration::from_millis(5)))
            .expect("wait for readiness");
        }
      }
    }
    out
  }

  #[test]
  fn native_from_std_roundtrip() {
    let (driver, _wake) = new_driver();
    let core = NetCore::new(Rc::clone(&driver));

    let std_sock = UdpSocket::bind(any_addr()).expect("bind the standard socket");
    let adopted_addr = std_sock.local_addr().expect("standard local address");
    let adopted = UdpSock::from_std(core.clone(), std_sock).expect("adopt the descriptor");
    let client: UdpSock<NativeDriver> =
      UdpSock::bind(core, any_addr()).expect("bind the client socket");

    let (res, _buf) = block_on(&driver, client.send_to(b"hello".to_vec(), adopted_addr));
    assert_eq!(res.expect("send"), 5);
    let (res, buf) = block_on(&driver, adopted.recv_from(vec![0u8; PKT_LEN]));
    let (len, from) = res.expect("receive");
    assert_eq!(&buf[..len], b"hello");
    assert_eq!(from, client.local_addr().expect("client address"));

    block_on(&driver, adopted.close()).expect("close the adopted socket");
    block_on(&driver, client.close()).expect("close the client socket");
  }

  #[test]
  fn native_managed_receive_reports_payload_and_source() {
    let (driver, _wake) = new_driver();
    let core = NetCore::new(Rc::clone(&driver));
    let sender = UdpSock::bind(core.clone(), any_addr()).expect("bind the sender");
    let receiver = UdpSock::bind(core.clone(), any_addr()).expect("bind the receiver");
    let receiver_addr = receiver.local_addr().expect("receiver address");
    let sender_addr = sender.local_addr().expect("sender address");

    for payload in [b"first".as_slice(), b"second".as_slice()] {
      let (res, _buf) = block_on(&driver, sender.send_to(payload.to_vec(), receiver_addr));
      assert_eq!(res.expect("send"), payload.len());
    }
    // Two managed receives hand back the queued datagrams in order, each in its
    // own pooled block with the peer address the kernel reported.
    for payload in [b"first".as_slice(), b"second".as_slice()] {
      let (meta, buf) = block_on(&driver, receiver.recv_managed()).expect("managed receive");
      assert_eq!(
        &buf[..meta.len],
        payload,
        "the pooled block holds the payload"
      );
      assert_eq!(meta.addr, sender_addr, "the metadata names the sender");
    }

    block_on(&driver, sender.close()).expect("close the sender");
    block_on(&driver, receiver.close()).expect("close the receiver");
  }

  #[test]
  fn native_managed_burst_drains_in_order() {
    // Issue 198: a burst whose size meets the entry's ready-queue bound must
    // drain without losing the wake edge. The count is env-tunable so the
    // bisection can shrink a hang to its smallest burst.
    let cnt: usize = env::var("HIO_BURST")
      .ok()
      .and_then(|raw| raw.parse().ok())
      .unwrap_or(BURST_CNT);
    // Repeated rounds re-arm the entry after a fully drained queue, which is
    // where a lost wake edge would surface (issue 198).
    let rounds: usize = env::var("HIO_ROUNDS")
      .ok()
      .and_then(|raw| raw.parse().ok())
      .unwrap_or(BURST_ROUND_CNT);
    let (driver, _wake) = new_driver();
    let core = NetCore::new(Rc::clone(&driver));
    let sender = UdpSock::bind(core.clone(), any_addr()).expect("bind the sender");
    let receiver = UdpSock::bind(core.clone(), any_addr()).expect("bind the receiver");
    let receiver_addr = receiver.local_addr().expect("receiver address");
    let sender_addr = sender.local_addr().expect("sender address");

    let payload_of = |idx: usize| {
      let mut payload = vec![0_u8; PKT_LEN];
      payload[0] = idx as u8;
      payload[1] = (idx >> 8) as u8;
      payload
    };
    for round in 0..rounds {
      for idx in 0..cnt {
        let (res, _buf) = block_on(&driver, sender.send_to(payload_of(idx), receiver_addr));
        assert_eq!(res.expect("send"), PKT_LEN);
      }
      for idx in 0..cnt {
        let (meta, buf) = block_on(
          &driver,
          // The future is rebuilt per datagram exactly like the bench loop does.
          receiver.recv_managed(),
        )
        .unwrap_or_else(|err| panic!("managed receive of round {round} datagram {idx}: {err:?}"));
        assert_eq!(
          meta.len, PKT_LEN,
          "payload length of round {round} datagram {idx}"
        );
        assert_eq!(
          &buf[..meta.len],
          payload_of(idx),
          "order of round {round} datagram {idx}"
        );
        assert_eq!(
          meta.addr, sender_addr,
          "source of round {round} datagram {idx}"
        );
        drop(buf);
      }
    }

    block_on(&driver, sender.close()).expect("close the sender");
    block_on(&driver, receiver.close()).expect("close the receiver");
  }

  #[test]
  fn native_batch_roundtrip() {
    let (driver, _wake) = new_driver();
    let core = NetCore::new(Rc::clone(&driver));
    let sender = UdpSock::bind(core.clone(), any_addr()).expect("bind the sender");
    let receiver = UdpSock::bind(core.clone(), any_addr()).expect("bind the receiver");
    let receiver_addr = receiver.local_addr().expect("receiver address");

    let mut batch = UdpSendBatch::<PooledBuf>::new();
    for idx in 0..PKT_CNT {
      batch
        .push(pooled(&core, &pkt_payload(idx)), receiver_addr)
        .expect("queue a datagram");
    }
    let (res, _batch) = block_on(&driver, sender.send_batch(batch));
    assert_eq!(res.expect("batched send"), PKT_CNT);

    let mut want = Vec::with_capacity(PKT_CNT * PKT_LEN);
    for idx in 0..PKT_CNT {
      want.extend_from_slice(&pkt_payload(idx));
    }
    let got = drain_batch(&core, &driver, &receiver, want.len());
    assert_eq!(got, want);

    block_on(&driver, sender.close()).expect("close the sender");
    block_on(&driver, receiver.close()).expect("close the receiver");
  }

  #[test]
  fn native_gso_gro_ecn() {
    let (driver, _wake) = new_driver();
    let core = NetCore::new(Rc::clone(&driver));
    let sender = UdpSock::bind(core.clone(), any_addr()).expect("bind the sender");
    let receiver = UdpSock::bind(core.clone(), any_addr()).expect("bind the receiver");
    let receiver_addr = receiver.local_addr().expect("receiver address");

    receiver.set_gro(true).expect("enable coalescing");
    assert!(receiver.gso_max_seg() >= 1);
    sender.set_tos_ecn(0b10).expect("set the ECN bits");

    let payload: Vec<u8> = (0..(SEG_LEN as usize * 4)).map(|idx| idx as u8).collect();
    let (res, _buf) = block_on(
      &driver,
      sender.send_gso(
        payload.clone(),
        receiver_addr,
        SegSize::new(SEG_LEN).expect("non-zero segment size"),
      ),
    );
    assert_eq!(res.expect("coalesced send"), payload.len());

    let got = drain_batch(&core, &driver, &receiver, payload.len());
    assert_eq!(got, payload);

    block_on(&driver, sender.close()).expect("close the sender");
    block_on(&driver, receiver.close()).expect("close the receiver");
  }

  #[test]
  fn from_std_with_cfg_and_set_ttl() {
    let (driver, _wake) = new_driver();
    let core = NetCore::new(Rc::clone(&driver));
    let std_sock = UdpSocket::bind(any_addr()).expect("bind std udp");
    let local = std_sock.local_addr().expect("std local addr");
    let cfg = SockCfg::new()
      .with_reuse_addr(true)
      .with_dont_frag(true)
      .with_snd_buf(Some(256 * 1024))
      .with_rcv_buf(Some(256 * 1024));
    let sock = UdpSock::from_std_with_cfg(core, std_sock, &cfg).expect("adopt std udp with cfg");
    assert_eq!(sock.local_addr().expect("adopted local addr"), local);
    sock.set_ttl(16).expect("set ttl 16");
    sock.set_ttl(64).expect("set ttl 64");
    assert!(sock.set_ttl(0).is_err());
    block_on(&driver, sock.close()).expect("close adopted socket");
  }

  #[test]
  fn dont_frag_ok_reports_kernel_state() {
    let (driver, _wake) = new_driver();
    let core = NetCore::new(Rc::clone(&driver));
    let v4_plain = UdpSock::bind(core.clone(), any_addr()).expect("bind plain v4");
    assert!(!v4_plain.dont_frag_ok());
    let df_cfg = SockCfg::new().with_dont_frag(true);
    let v4_df = UdpSock::bind_with_cfg(core.clone(), any_addr(), &df_cfg).expect("bind df v4");
    assert!(v4_df.dont_frag_ok());
    block_on(&driver, v4_plain.close()).expect("close plain v4");
    block_on(&driver, v4_df.close()).expect("close df v4");

    let v6_any: SocketAddr = "[::1]:0".parse().expect("loopback v6 address");
    if let Ok(v6_plain) = UdpSock::bind(core.clone(), v6_any) {
      assert!(!v6_plain.dont_frag_ok());
      block_on(&driver, v6_plain.close()).expect("close plain v6");
      let v6_df = UdpSock::bind_with_cfg(core, v6_any, &df_cfg).expect("bind df v6");
      assert!(v6_df.dont_frag_ok());
      block_on(&driver, v6_df.close()).expect("close df v6");
    }
  }

  #[test]
  fn recv_meta_from_masks_dscp_keeps_ecn_and_caches_gso() {
    let (driver, _wake) = new_driver();
    let core = NetCore::new(Rc::clone(&driver));
    let sender = UdpSock::bind(core.clone(), any_addr()).expect("bind sender");
    let receiver = UdpSock::bind(core.clone(), any_addr()).expect("bind receiver");
    let dst = receiver.local_addr().expect("receiver addr");

    // Repeated probes must stay consistent when GSO state is cached per socket.
    let seg_first = sender.gso_max_seg();
    let seg_second = sender.gso_max_seg();
    assert_eq!(seg_first, seg_second);
    assert!(seg_first >= 1);

    // Non-zero DSCP (0x28) + ECT(0) (0b10) => 0x2A; receiver must mask to 0b10.
    sender.set_tos_ecn(0x2A).expect("set tos with dscp and ecn");
    let msg = b"ecn-meta-check".to_vec();
    let (res, _) = block_on(&driver, sender.send_to(msg.clone(), dst));
    assert_eq!(res.expect("send_to"), msg.len());

    let (meta_res, recv_buf) = block_on(&driver, receiver.recv_meta_from(vec![0u8; 128]));
    let meta = meta_res.expect("recv_meta_from");
    assert_eq!(meta.len, msg.len());
    assert_eq!(&recv_buf[..meta.len], msg.as_slice());
    assert!(meta.ecn <= 0b11, "ECN bits must be masked: {}", meta.ecn);
    #[cfg(target_os = "linux")]
    assert_eq!(meta.ecn, 0b10);

    block_on(&driver, sender.close()).expect("close sender");
    block_on(&driver, receiver.close()).expect("close receiver");
  }
}
