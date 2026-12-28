use super::*;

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
