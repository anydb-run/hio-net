use core::{cell::Cell, time::Duration};
use std::{
  net::{IpAddr, Ipv4Addr, SocketAddr},
  rc::Rc,
};

use dns_wire::{CLASS_IN, Header, Message, QType, Question, RData, ResourceRecord};
#[cfg(feature = "tcp")]
use dns_wire::{decode_tcp_frame_len, encode_tcp_frame};
use fastrand::Rng;
use hio_buf::LocalBufMut;
#[cfg(feature = "tcp")]
use hio_buf::{LocalBuf, ReadRentExt, WriteRentExt};
#[cfg(feature = "tcp")]
use hio_dns::EDNS_FLAG_DO;
use hio_dns::{ClientQuery, DnsClient, DnsError, MAX_CACHE_TTL_SEC, MAX_PKT_LEN, QueryMode};
use hio_exec::{spawn_local, yield_now};
use hio_mock::MockDriver;
use hio_sync::Notify;
#[cfg(feature = "tcp")]
use hio_tcp::TcpListener;
use hio_udp::UdpSock;

use super::setup;

#[test]
fn forged_txid_reply_is_rejected() {
  let (_driver, exec, core) = setup();
  let sock = UdpSock::bind(core.clone(), SocketAddr::from(([127, 0, 0, 1], 0))).expect("bind");
  let addr = sock.local_addr().expect("local addr");
  let _spoof = exec.block_on(async {
    let _server = spawn_local(async move {
      let (res, buf) = sock.recv_from(LocalBufMut::with_cap(1500)).await;
      let (n, peer) = res.expect("recv query");
      let req = Message::decode(&buf.as_slice()[..n]).expect("decode req");
      let mut spoof_hdr = Header {
        id: req.header.id.wrapping_add(1),
        flags: 0,
        qdcount: 1,
        ancount: 1,
        ..Header::default()
      };
      spoof_hdr.set_response(true);
      let spoof = Message {
        header: spoof_hdr,
        question_li: req.question_li,
        answer_li: vec![ResourceRecord {
          name: "all.example".to_owned(),
          rclass: CLASS_IN,
          ttl: 60,
          rdata: RData::A(Ipv4Addr::new(198, 51, 100, 9).octets()),
        }],
        authority_li: Vec::new(),
        additional_li: Vec::new(),
      };
      let wire = spoof.encode().expect("encode spoof");
      let mut tx = LocalBufMut::with_cap(wire.len());
      tx.put_slice(&wire);
      let _ = sock.send_to(tx.freeze(), peer).await;
    });

    let client = DnsClient::new(core.clone(), Duration::from_millis(200));
    let err = client
      .query_udp_at(addr, "all.example", QType::A, QueryMode::DirectNoCache)
      .await
      .expect_err("forged txid must be ignored");
    assert!(matches!(err, DnsError::Timeout));
    IpAddr::V4(Ipv4Addr::LOCALHOST)
  });
}

#[test]
fn dns_client_cache_lru_eviction_and_u32_max_ttl_cap() {
  let (driver, exec, core) = setup();
  let sock = UdpSock::bind(core.clone(), SocketAddr::from(([127, 0, 0, 1], 0))).expect("bind");
  let addr = sock.local_addr().expect("addr");
  let req_cnt = Rc::new(Cell::new(0usize));

  let client = exec.block_on(async {
    let req_cnt_srv = Rc::clone(&req_cnt);
    let _srv = spawn_local(async move {
      loop {
        let (res, buf) = sock.recv_from(LocalBufMut::with_cap(MAX_PKT_LEN)).await;
        let Ok((n, peer)) = res else {
          break;
        };
        let req = Message::decode(&buf.as_slice()[..n]).expect("decode req");
        req_cnt_srv.set(req_cnt_srv.get() + 1);
        let q = req.question_li[0].clone();
        let mut hdr = Header {
          id: req.header.id,
          qdcount: 1,
          ..Header::default()
        };
        hdr.set_response(true);
        hdr.set_rd(true);
        let wire = Message {
          header: hdr,
          question_li: vec![q.clone()],
          answer_li: vec![ResourceRecord {
            name: q.name,
            rclass: CLASS_IN,
            ttl: u32::MAX,
            rdata: RData::A([192, 0, 2, req_cnt_srv.get() as u8]),
          }],
          ..Message::default()
        }
        .encode()
        .expect("encode reply");
        let mut tx = LocalBufMut::with_cap(wire.len());
        tx.put_slice(&wire);
        let _ = sock.send_to(tx.freeze(), peer).await;
      }
    });

    let client = DnsClient::new(core.clone(), Duration::from_secs(1)).with_cache_cap(2);
    // Insert A then B, touch A so B becomes LRU, then insert C -> B is evicted, A stays.
    let _ = client
      .query_udp_at(addr, "a.example", QType::A, QueryMode::Cached)
      .await
      .expect("a1");
    let _ = client
      .query_udp_at(addr, "b.example", QType::A, QueryMode::Cached)
      .await
      .expect("b1");
    let _ = client
      .query_udp_at(addr, "a.example", QType::A, QueryMode::Cached)
      .await
      .expect("a hit");
    assert_eq!(req_cnt.get(), 2);

    let _ = client
      .query_udp_at(addr, "c.example", QType::A, QueryMode::Cached)
      .await
      .expect("c1");
    assert_eq!(req_cnt.get(), 3);

    // A must still hit cache; B must miss because it was evicted as LRU.
    let _ = client
      .query_udp_at(addr, "a.example", QType::A, QueryMode::Cached)
      .await
      .expect("a still cached");
    assert_eq!(req_cnt.get(), 3);
    let _ = client
      .query_udp_at(addr, "b.example", QType::A, QueryMode::Cached)
      .await
      .expect("b evicted");
    assert_eq!(req_cnt.get(), 4);

    // Populate a fresh entry with TTL=u32::MAX to verify MAX_CACHE_TTL_SEC cap.
    let _ = client
      .query_udp_at(addr, "ttl.example", QType::A, QueryMode::Cached)
      .await
      .expect("ttl seed");
    assert_eq!(req_cnt.get(), 5);
    client
  });

  // Advance mock clock between `block_on` calls so the executor timer wheel stays synced.
  driver.advance_clock(Duration::from_secs(u64::from(MAX_CACHE_TTL_SEC) - 2));
  exec.block_on(async {
    let _ = client
      .query_udp_at(addr, "ttl.example", QType::A, QueryMode::Cached)
      .await
      .expect("ttl still valid before cap");
    assert_eq!(req_cnt.get(), 5);
  });

  driver.advance_clock(Duration::from_secs(3));
  exec.block_on(async {
    let _ = client
      .query_udp_at(addr, "ttl.example", QType::A, QueryMode::Cached)
      .await
      .expect("ttl expired after MAX_CACHE_TTL_SEC");
    assert_eq!(req_cnt.get(), 6);
  });
}

#[test]
fn dns_client_singleflight_64_concurrent_queries_coalesce() {
  const CONCURRENT_CNT: usize = 64;
  let (_driver, exec, core) = setup();
  let sock = UdpSock::bind(core.clone(), SocketAddr::from(([127, 0, 0, 1], 0))).expect("bind");
  let addr = sock.local_addr().expect("addr");
  let req_cnt = Rc::new(Cell::new(0usize));

  exec.block_on(async {
    let req_cnt_srv = Rc::clone(&req_cnt);
    let gate = Rc::new(Notify::new());
    let gate_srv = Rc::clone(&gate);
    let _srv = spawn_local(async move {
      loop {
        let (res, buf) = sock.recv_from(LocalBufMut::with_cap(MAX_PKT_LEN)).await;
        let Ok((n, peer)) = res else {
          break;
        };
        let seq = req_cnt_srv.get() + 1;
        req_cnt_srv.set(seq);
        if seq == 1 {
          gate_srv.notified().await;
        }
        let req = Message::decode(&buf.as_slice()[..n]).expect("decode req");
        let q = req.question_li[0].clone();
        let mut hdr = Header {
          id: req.header.id,
          qdcount: 1,
          ..Header::default()
        };
        hdr.set_response(true);
        hdr.set_rd(true);
        let wire = Message {
          header: hdr,
          question_li: vec![q.clone()],
          answer_li: vec![ResourceRecord {
            name: q.name,
            rclass: CLASS_IN,
            ttl: 60,
            rdata: RData::A([203, 0, 113, 64]),
          }],
          ..Message::default()
        }
        .encode()
        .expect("encode reply");
        let mut tx = LocalBufMut::with_cap(wire.len());
        tx.put_slice(&wire);
        let _ = sock.send_to(tx.freeze(), peer).await;
      }
    });

    let entered = Rc::new(Cell::new(0usize));
    let client = Rc::new(DnsClient::new(core.clone(), Duration::from_secs(1)));
    let mut task_li = Vec::with_capacity(CONCURRENT_CNT);
    for _ in 0..CONCURRENT_CNT {
      let c = Rc::clone(&client);
      let entered_task = Rc::clone(&entered);
      let req =
        ClientQuery::new(addr, "coalesce.example", QType::A, QueryMode::Cached).with_dnssec(true);
      task_li.push(spawn_local(async move {
        entered_task.set(entered_task.get() + 1);
        c.query(&req).await
      }));
    }
    while entered.get() < CONCURRENT_CNT || req_cnt.get() == 0 {
      yield_now().await;
    }
    gate.notify_one();
    for task in task_li {
      let msg = task.await.expect("join").expect("query ok");
      assert_eq!(msg.answer_li[0].rdata, RData::A([203, 0, 113, 64]));
    }
    assert_eq!(
      req_cnt.get(),
      1,
      "64 concurrent identical Cached queries must emit exactly 1 upstream request"
    );
  });
}

#[cfg(feature = "tcp")]
#[test]
fn dns_client_query_tcp_with_dnssec_and_cache_isolation() {
  let (_driver, exec, core) = setup();
  let listener =
    TcpListener::bind(core.clone(), SocketAddr::from(([127, 0, 0, 1], 0))).expect("bind tcp");
  let addr = listener.local_addr().expect("addr");
  let plain_hits = Rc::new(Cell::new(0usize));
  let dnssec_hits = Rc::new(Cell::new(0usize));

  exec.block_on(async {
    let plain_srv = Rc::clone(&plain_hits);
    let dnssec_srv = Rc::clone(&dnssec_hits);
    let _srv = spawn_local(async move {
      for _ in 0..2 {
        let (mut stream, _) = listener.accept().await.expect("accept");
        let (rlen, lbuf) = stream.read_exact(LocalBufMut::with_cap(2)).await;
        rlen.expect("read len");
        let flen = decode_tcp_frame_len(lbuf.as_slice()).expect("len");
        let (rbody, bbuf) = stream.read_exact(LocalBufMut::with_cap(flen)).await;
        rbody.expect("read body");
        let req = Message::decode(&bbuf.as_slice()[..flen]).expect("decode req");
        let has_do = req.additional_li.iter().any(|rr| {
          matches!(
            rr.rdata,
            RData::Opt {
              ext_rcode_flags, ..
            } if (ext_rcode_flags & EDNS_FLAG_DO) != 0
          )
        });
        let is_dnssec = req.header.is_ad() && has_do;
        if is_dnssec {
          dnssec_srv.set(dnssec_srv.get() + 1);
        } else {
          plain_srv.set(plain_srv.get() + 1);
        }
        let mut hdr = Header {
          id: req.header.id,
          qdcount: 1,
          ..Header::default()
        };
        hdr.set_response(true);
        hdr.set_rd(true);
        hdr.set_ad(is_dnssec);
        let wire = Message {
          header: hdr,
          question_li: req.question_li,
          answer_li: vec![ResourceRecord {
            name: "tcp.example".to_owned(),
            rclass: CLASS_IN,
            ttl: 60,
            rdata: RData::A([198, 51, 100, if is_dnssec { 2 } else { 1 }]),
          }],
          ..Message::default()
        }
        .encode()
        .expect("encode");
        let framed = encode_tcp_frame(&wire).expect("frame");
        let mut tx = LocalBufMut::with_cap(framed.len());
        tx.put_slice(&framed);
        let (wres, back) = stream.write_all(tx.freeze()).await;
        let _ = LocalBuf::try_into_mut(back);
        wres.expect("write");
      }
    });

    let client = DnsClient::new(core.clone(), Duration::from_secs(1));
    let plain = client
      .query_tcp_at(addr, "tcp.example", QType::A, QueryMode::Cached)
      .await
      .expect("plain tcp");
    assert!(!plain.header.is_ad());
    assert_eq!(plain.answer_li[0].rdata, RData::A([198, 51, 100, 1]));

    let dnssec = client
      .query_tcp_with(addr, "tcp.example", QType::A, QueryMode::Cached, true)
      .await
      .expect("dnssec tcp");
    assert!(dnssec.header.is_ad());
    assert_eq!(dnssec.answer_li[0].rdata, RData::A([198, 51, 100, 2]));
    assert_eq!(plain_hits.get(), 1);
    assert_eq!(dnssec_hits.get(), 1);
  });
}

#[test]
fn dns_client_outside_executor_produces_distinct_nonzero_seeded_txids() {
  let (_driver, exec, core) = setup();
  // Construct two clients outside any entered executor context.
  let c1 = DnsClient::new(core.clone(), Duration::from_millis(200));
  let c2 = DnsClient::new(core.clone(), Duration::from_millis(200));

  let sock1 = UdpSock::bind(core.clone(), SocketAddr::from(([127, 0, 0, 1], 0))).expect("bind 1");
  let addr1 = sock1.local_addr().expect("addr1");
  let sock2 = UdpSock::bind(core.clone(), SocketAddr::from(([127, 0, 0, 1], 0))).expect("bind 2");
  let addr2 = sock2.local_addr().expect("addr2");

  let (seq1, seq2) = exec.block_on(async move {
    let collect = |sock: UdpSock<MockDriver>| {
      spawn_local(async move {
        let mut ids = Vec::with_capacity(8);
        for _ in 0..8 {
          let (res, buf) = sock.recv_from(LocalBufMut::with_cap(MAX_PKT_LEN)).await;
          let (n, peer) = res.expect("recv");
          let req = Message::decode(&buf.as_slice()[..n]).expect("decode");
          ids.push(req.header.id);
          let mut hdr = Header {
            id: req.header.id,
            qdcount: 1,
            ..Header::default()
          };
          hdr.set_response(true);
          hdr.set_rd(true);
          let wire = Message {
            header: hdr,
            question_li: req.question_li,
            answer_li: vec![ResourceRecord {
              name: "id.example".to_owned(),
              rclass: CLASS_IN,
              ttl: 60,
              rdata: RData::A([192, 0, 2, 1]),
            }],
            ..Message::default()
          }
          .encode()
          .expect("encode");
          let mut tx = LocalBufMut::with_cap(wire.len());
          tx.put_slice(&wire);
          let _ = sock.send_to(tx.freeze(), peer).await;
        }
        ids
      })
    };

    let t1 = collect(sock1);
    let t2 = collect(sock2);
    for _ in 0..8 {
      let _ = c1
        .query_udp_at(addr1, "id.example", QType::A, QueryMode::DirectNoCache)
        .await
        .expect("c1 query");
      let _ = c2
        .query_udp_at(addr2, "id.example", QType::A, QueryMode::DirectNoCache)
        .await
        .expect("c2 query");
    }
    (t1.await.expect("t1"), t2.await.expect("t2"))
  });

  // Compute the legacy constant-0 SplitMix64 sequence to verify neither client matches it.
  let mut z = 0x9E37_79B9_7F4A_7C15_u64;
  z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
  z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
  let zero_seed = z ^ (z >> 31);
  let mut zero_rng = Rng::with_seed(zero_seed);
  let zero_seq: Vec<u16> = (1u16..=8).map(|s| zero_rng.u16(..) ^ s).collect();

  assert_ne!(
    seq1, seq2,
    "two clients built outside executor must not share TXID sequences"
  );
  assert_ne!(
    seq1, zero_seq,
    "client 1 must not degrade to constant-0 seed"
  );
  assert_ne!(
    seq2, zero_seq,
    "client 2 must not degrade to constant-0 seed"
  );
}

#[test]
fn dns_client_udp_ignores_malformed_and_wrong_question_same_id_before_valid_reply() {
  let (_driver, exec, core) = setup();
  let sock = UdpSock::bind(core.clone(), SocketAddr::from(([127, 0, 0, 1], 0))).expect("bind");
  let addr = sock.local_addr().expect("addr");

  exec.block_on(async {
    let _srv = spawn_local(async move {
      let (res, buf) = sock.recv_from(LocalBufMut::with_cap(MAX_PKT_LEN)).await;
      let (n, peer) = res.expect("recv");
      let req = Message::decode(&buf.as_slice()[..n]).expect("decode req");
      let id = req.header.id;

      // 1. Same source + same TXID + QR=1, but truncated/malformed wire payload.
      let mut malformed = vec![0u8; 16];
      malformed[0..2].copy_from_slice(&id.to_be_bytes());
      malformed[2..4].copy_from_slice(&0x8180u16.to_be_bytes());
      malformed[4..6].copy_from_slice(&1u16.to_be_bytes());
      malformed[12] = 63; // Truncated label length exceeding remaining packet bytes.
      let mut tx_bad = LocalBufMut::with_cap(malformed.len());
      tx_bad.put_slice(&malformed);
      let _ = sock.send_to(tx_bad.freeze(), peer).await;

      // 2. Same source + same TXID + QR=1, valid DNS wire message but wrong question name.
      let mut wrong_hdr = Header {
        id,
        qdcount: 1,
        ..Header::default()
      };
      wrong_hdr.set_response(true);
      wrong_hdr.set_rd(true);
      let wrong_wire = Message {
        header: wrong_hdr,
        question_li: vec![Question {
          name: "spoof.example".to_owned(),
          qtype: QType::A.code(),
          qclass: CLASS_IN,
        }],
        answer_li: vec![ResourceRecord {
          name: "spoof.example".to_owned(),
          rclass: CLASS_IN,
          ttl: 60,
          rdata: RData::A([198, 51, 100, 99]),
        }],
        ..Message::default()
      }
      .encode()
      .expect("encode wrong");
      let mut tx_wrong = LocalBufMut::with_cap(wrong_wire.len());
      tx_wrong.put_slice(&wrong_wire);
      let _ = sock.send_to(tx_wrong.freeze(), peer).await;

      // 3. Valid reply arrives before timeout and must still succeed.
      yield_now().await;
      let mut ok_hdr = Header {
        id,
        qdcount: 1,
        ..Header::default()
      };
      ok_hdr.set_response(true);
      ok_hdr.set_rd(true);
      let ok_wire = Message {
        header: ok_hdr,
        question_li: req.question_li,
        answer_li: vec![ResourceRecord {
          name: "target.example".to_owned(),
          rclass: CLASS_IN,
          ttl: 60,
          rdata: RData::A([192, 0, 2, 88]),
        }],
        ..Message::default()
      }
      .encode()
      .expect("encode ok");
      let mut tx_ok = LocalBufMut::with_cap(ok_wire.len());
      tx_ok.put_slice(&ok_wire);
      let _ = sock.send_to(tx_ok.freeze(), peer).await;
    });

    let client = DnsClient::new(core.clone(), Duration::from_millis(500));
    let reply = client
      .query_udp_at(addr, "target.example", QType::A, QueryMode::DirectNoCache)
      .await
      .expect("valid reply after malformed and wrong-question packets must succeed");
    assert_eq!(reply.answer_li[0].rdata, RData::A([192, 0, 2, 88]));
  });
}
