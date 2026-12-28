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
pub(crate) use std::net::UdpSocket;
pub(crate) use std::{
  io::{self, ErrorKind},
  net::SocketAddr,
  num::NonZeroUsize,
  pin::pin,
  rc::Rc,
  task::{Context, Waker},
};

pub(crate) use hio_buf::{PooledBuf, SizeClass};
pub(crate) use hio_mock::MockDriver;
pub(crate) use hio_net::NetCore;
pub(crate) use hio_test_support::{any_addr, block_on_steps};
pub(crate) use hio_trait::{
  AsDriverSock, Domain, DriverCfg, ErrorKind as IoErrorKind, IoBuf, IoBufMut, IoError,
  IoSliceMutRaw, SockCfg, SockType, UdpBatchMut, UdpDriver,
};
pub(crate) use hio_udp::{BATCH_CAP, SegSize, UdpError, UdpRecvBatch, UdpSendBatch, UdpSock};

/// Port of the first socket of the explicit-port pool.
pub(crate) const POOL_PORT: u16 = 33001;

/// Port whose successor pool would run past the last port.
pub(crate) const TOP_PORT: u16 = 65534;

/// Payload of one batched datagram.
pub(crate) const PKT_LEN: usize = 32;

/// Creates one driver and the core that owns it.
pub(crate) fn new_core() -> (Rc<MockDriver>, NetCore<MockDriver>) {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("create the mock driver");
  let core = NetCore::new(Rc::clone(&driver));
  (driver, core)
}

/// Loopback address at `port`.
pub(crate) fn addr_at(port: u16) -> SocketAddr {
  SocketAddr::from(([127, 0, 0, 1], port))
}

/// Binds one datagram socket on an ephemeral loopback port.
pub(crate) fn bind_one(core: &NetCore<MockDriver>) -> UdpSock<MockDriver> {
  UdpSock::bind(core.clone(), any_addr()).expect("bind a datagram socket")
}

/// Rents one 2 KB pool block holding `payload`.
pub(crate) fn pooled(core: &NetCore<MockDriver>, payload: &[u8]) -> PooledBuf {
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
pub(crate) fn pkt_payload(idx: usize) -> Vec<u8> {
  vec![idx as u8; PKT_LEN]
}

/// Non-zero pool size used by the pool tests.
pub(crate) fn nz(cnt: usize) -> NonZeroUsize {
  NonZeroUsize::new(cnt).expect("test pool size is non-zero")
}

/// Non-zero segment size used by the coalesced-send tests.
pub(crate) fn seg(size: u16) -> SegSize {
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

mod part2;

/// Loopback runs on the real platform driver.
#[cfg(all(
  not(miri),
  any(target_os = "macos", target_os = "linux", target_os = "windows")
))]
mod native;
