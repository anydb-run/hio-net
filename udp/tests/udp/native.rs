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
