[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio-ৰ UDP স্তৰ। ই [hio_net](https://docs.rs/hio_net)-ৰ ছকেট ভেঁটি আৰু [hio_trait](https://docs.rs/hio_trait)-ৰ ডেটাগ্ৰাম ড্ৰাইভাৰ চুক্তিৰ ওপৰত পৰ্ট পুল বাইণ্ডিং, সংযুক্ত ছকেট, 64-পেকেট বেচ প্ৰেৰণ আৰু গ্ৰহণ, ছেগমেণ্টেশ্বন আৰু মিলন অফল'ড টিউনিং, তথা উত্তপ্ত বাৰ্ষ্টত কৰুটিন সলনি নকৰা নন-ব্লকিং দ্ৰুত পথ প্ৰদান কৰে।

ডেটাগ্ৰাম ষ্টেকৰ দুটা গতি আছে। অসিংক্ৰ'নাছ ইণ্টাৰফেচে টাস্ক স্থগিত ৰাখে, কাৰ্নেলৰ অগ্ৰগতি হ'লে পুনৰ জগায়; `try_` শ্ৰেণীয়ে মাত্ৰ এটা ছিষ্টেম কল কৰে, ছকেট খালী হ'লে লগে লগে `None` ঘূৰায়। একে হেণ্ডেলে দুয়োটা প্ৰদান কৰে, গতিকে ৰিয়েক্টৰে প্ৰথমে কেইবাটাও `try_` কল ক্ৰমান্বয়ে কৰি শাৰীখন খালী কৰিব পাৰে, আৰু কেৱল সঁচাকৈয়ে খালী হ'লেহে অসিংক্ৰ'নাছ অপেক্ষালৈ উভতি যায়।

## মূল বৈশিষ্ট্যসমূহ

- একেলীয় পৰ্ট পুল: `UdpSock::bind_pool`-য়ে `cnt` অনুসৰি একেলীয় পৰ্টবোৰ বন্ধন কৰে। পৰ্ট `P` উল্লেখ কৰিলে ক্ৰমান্বয়ে `P, P+1, …` বন্ধন কৰা হয়; পৰ্ট 0 হ'লে আগতে এটা আৰম্ভিক পৰ্ট বন্ধন কৰা হয়, তাৰপিছত কৰ্নেলে বাছি উলিওৱা পৰ্টে পাছৰ ছ'টবোৰত বন্ধন কৰা হয়, সেয়ে পুলৰ ভিতৰৰ পৰ্টবোৰ সদায় একেলীয় হৈ থাকে। পৰ্ট শেষ হ'লে বা যিকোনো ছ'টত ব্যৰ্থতা ঘটিলে, বন্ধন কৰা সকলো ছ'কেট সমময়ভাৱে মুক্ত কৰা হয়, কোনো ডাষ্টৰিপ্টৰ নাথাককৈ।
- হেণ্ডেল অধিগ্ৰহণ আৰু হ'ল পাঞ্চিং: `UdpSock::from_std`-এ ইতিমধ্যে বাইণ্ড কৰা মানক ছকেট পোনপটীয়াকৈ অধিগ্ৰহণ কৰে, ডেস্ক্ৰিপ্টৰ পুনৰ ন খোলে, আৰু হ'ল পাঞ্চিং পৰ্যায়ত নিৰ্বাচিত পৰ্ট আৰু কাৰ্নেল অৱস্থা অপৰিৱৰ্তিতভাৱে সংৰক্ষিত থাকে; `from_unbound`-এ এতিয়াও পঞ্জীয়ন নোহোৱা হেণ্ডেল অধিগ্ৰহণ কৰে। `connect`-এ ডিফল্ট পিয়ৰ স্থিৰ কৰে, `into_connected`-এ একে হেণ্ডেল ধৰি ৰখা `ConnectedUdp` প্ৰদান কৰে, যিয়ে পিয়ৰ ঠিকনা সংৰক্ষণ কৰে; পিছৰ প্ৰেৰণ-গ্ৰহণত আৰু ঠিকনা পাঠাব নালাগে।
- একক ছিষ্টেম কলৰ বেচিং: `UdpSendBatch`-এ `BATCH_CAP` (64) সীমালৈ পেল'ড আৰু গন্তব্য ঠিকনা যোৰা যোৰাকৈ সংৰক্ষণ কৰে, `UdpRecvBatch`-এ প্ৰতিটো স্লটৰ বাবে এটা লিখনযোগ্য বাফাৰ আৰু এটা মেটাডেটা ৰেকৰ্ড প্ৰস্তুত কৰে। দুয়োটাই ক্ৰমে `UdpBatch` আৰু `UdpBatchMut`-ৰ মালিকীৰ চুক্তি বাস্তৱায়িত কৰে, কাৰ্নেলে পেল'ড ধৰি ৰখা সময়ত বেচ কন্টেইনাৰ সুৰক্ষিতভাৱে উভতি আহিব পাৰে। উভতি অহা গণনা কাৰ্নেলে গ্ৰহণ কৰা পেকেটৰ সংখ্যা, যি শাৰীৰ দৈৰ্ঘ্যতকৈ কম হ'ব পাৰে; `drain_front`-এ প্ৰেৰিত এই উপসৰ্গ অংশ আঁতৰাই পেলোৱাৰ পিছত বাকী অংশ প্ৰেৰণ অব্যাহত ৰাখিব পাৰি, খালী শাৰীৰ বেচ প্ৰেৰণ `EmptyBatch`-এ প্ৰত্যাখ্যান কৰে আৰু ড্ৰাইভাৰলৈ নপঠিয়ায়।
- পুলকৃত গ্ৰহণ স্লট: `UdpRecvBatch::from_net_pool`-এ কৰৰ ভিতৰৰ `NetBufPool`-ৰ পৰা `SizeClass::K2` (2KB, এটা ইথাৰনেট ফ্ৰেম আৰু প্ৰ'ট'কল শিৰোনামা) শ্ৰেণীৰ ব্লক ধাৰ লয়, স্থিৰ বাৰ্ষ্টৰ অৱস্থাত কেৱল পুল ব্লক পুনৰ্চক্ৰিত কৰে, নতুন বৰদ্দ নকৰে। প্ৰতিটো স্লট ভৰ্তি কৰাৰ সময়ত এবাৰ শূণ্যকৃত হয়, গতিকে `try_recv_batch`-এ গোটেই ব্লকৰ ক্ষমতা নিৰাপদে কাৰ্নেলক দিব পাৰে।
- অফল'ড টিউনিং: `set_gro`-এ গ্ৰহণ মিলন চালু-বন্ধ কৰে, `gso_max_seg`-এ একক খণ্ডৰ সৰ্বাধিক পেল'ড জনায় (1 মানে সমৰ্থন নাই), `set_tos_ecn`-এ ECN বিট বহন কৰা ট্ৰেফিক ক্লাছ বাইট নিৰ্ধাৰণ কৰে। সমৰ্থন নকৰা প্লেটফৰ্মেও অনুৰোধ গ্ৰহণ কৰে আৰু পূৰ্বৰ আচৰণ বৰ্তাই ৰাখে, কলকৰ্তাই প্লেটফৰ্ম বিচাৰি চাব নালাগে।
- নন-ব্লকিং নিষ্কাশন: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso`-এ কঠোৰভাৱে কেৱল `WouldBlock` বা `EAGAIN` হ'লেহে `None` ঘূৰায়, বাকী সকলো ফলাফল (কঠিন ত্ৰুটিও অন্তৰ্ভুক্ত) `Some`-ৰ ভিতৰত আবদ্ধ থাকে, গতিকে ৰিয়েক্টৰে কঠিন ত্ৰুটিক “সাময়িকভাৱে তথ্য নাই” বুলি ভাবি পুনৰ চেষ্টা নকৰে। খণ্ডৰ দৈৰ্ঘ্য 0 হ'লে `send_gso` আৰু `try_send_gso`-এ `InvalidSegSize`ৰ সৈতে প্ৰত্যাখ্যান কৰে আৰু বাফাৰ ঘূৰাই দিয়ে; এবাৰ `try_send_gso`-এ সৰ্বাধিক `BATCH_CAP` খণ্ড লৈ কাম কৰে, তাতকৈ দীঘল বাফাৰ উভতি অহা বাইটৰ সংখ্যা অনুসৰি প্ৰেৰণ অব্যাহত ৰাখে।

## মডিউল গাঁথনি

- `src/lib.rs`: মডিউল ঘোষণা আৰু ক্ৰেট ৰুটত ফ্লাট ৰি-এক্সপ'ৰ্ট।
- `src/error.rs`: `UdpError`-ৰ ব্যৰ্থতাৰ শাখা `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, আৰু `std::io::Error`-লৈ ৰূপান্তৰ।
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` আৰু দুটা বেচ মালিকীৰ বাস্তৱায়ন।
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, বন্ধ গাৰ্ড আৰু সকলো প্ৰেৰণ-গ্ৰহণৰ পথ।
- `examples/udp_batch.rs`: 64-পেকেট বেচ প্ৰেৰণ, বেচ নিষ্কাশন আৰু খণ্ডিত প্ৰেৰণৰ সম্পূৰ্ণ প্ৰদৰ্শনী।

## ব্যৱহাৰৰ উদাহৰণ

তলৰ সম্পূৰ্ণ চলনযোগ্য উদাহৰণটো `examples/udp_batch.rs`-ৰ সৈতে মিলে:

```rust
//! Moves a burst of datagrams through one batched system call and drains the
//! replies through the non-blocking path.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, net::Ipv4Addr, rc::Rc};

use hio_buf::{PooledBuf, SizeClass};
use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{DriverCfg, IoBufMut};
use hio_udp::{BATCH_CAP, UdpRecvBatch, UdpSendBatch, UdpSock};

/// Datagrams one burst moves.
const PKT_CNT: usize = BATCH_CAP;

/// Payload length of one datagram.
const PKT_LEN: usize = 64;

/// Segment payload size of the coalesced send.
const SEG_LEN: u16 = 256;

/// Bytes the coalesced send carries, spread over several segments.
const GSO_LEN: usize = SEG_LEN as usize * 4;

/// Rents one 2 KB pool block holding `len` bytes of `seq`.
fn payload_block(core: &NetCore<MockDriver>, seq: u8, len: usize) -> PooledBuf {
  let mut buf = core.pool().alloc_class(SizeClass::K2);
  for slot in &mut buf.as_uninit()[..len] {
    slot.write(seq);
  }
  // SAFETY: the loop above initialized exactly the first `len` bytes, which never
  // exceeds the block capacity.
  unsafe { buf.set_len(len) };
  buf
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Both sockets bind an ephemeral loopback port.
  let sender = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let receiver = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let peer = receiver.local_addr()?;

  exec.block_on(async move {
    // One batch queues one datagram per block rented from the core pool, and the
    // whole queue goes out in a single system call.
    let mut batch = UdpSendBatch::new();
    for seq in 0..PKT_CNT {
      batch.push(payload_block(&core, seq as u8, PKT_LEN), peer)?;
    }
    let (res, _batch) = sender.send_batch(batch).await;
    assert_eq!(res?, PKT_CNT);

    // The receiver drains the burst with one batched receive, then reads the
    // metadata of every datagram it published.
    let mut burst = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP);
    let cnt = receiver
      .try_recv_batch(&mut burst)
      .expect("a queued burst never waits")
      .expect("batched receive");
    assert_eq!(cnt, PKT_CNT);
    for idx in 0..cnt {
      let (payload, meta) = burst.pkt(idx).expect("published datagram");
      assert_eq!(payload.len(), meta.len);
      assert_eq!(meta.addr, sender.local_addr()?);
    }

    // A coalesced send splits one buffer into fixed segments, and the receiver
    // reports one metadata entry per datagram the kernel delivered.
    let payload = payload_block(&core, 0xA5, GSO_LEN);
    let (res, _buf) = sender.send_gso(payload, peer, SEG_LEN).await;
    assert_eq!(res?, GSO_LEN);
    let mut got = 0;
    while got < GSO_LEN {
      match receiver.try_recv_batch(&mut burst) {
        Some(Ok(seg_cnt)) => {
          for idx in 0..seg_cnt {
            let (part, _meta) = burst.pkt(idx).expect("published datagram");
            got += part.len();
          }
        }
        Some(Err(err)) => return Err(err.into()),
        None => break,
      }
    }
    assert_eq!(got, GSO_LEN);

    sender.close().await?;
    receiver.close().await?;
    println!("moved {PKT_CNT} datagrams in one batch and drained {got} segmented bytes");
    Ok::<_, Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## নক্সাৰ পটভূমি

বহুপথ একত্ৰীকৰণৰ থ্ৰুপুট দুটা কথাৰ ওপৰত নিৰ্ভৰ কৰে: এবাৰ জাগৰণত কিমান ডেটাগ্ৰাম লৈ যাব পাৰি, আৰু এটা ছিষ্টেম কলত কিমান দাখিল কৰিব পাৰি। পেকেট-প্ৰতি অসিংক্ৰ'নাছ প্ৰেৰণ-গ্ৰহণে উত্তপ্ত বাৰ্ষ্টত প্ৰতিটো পেকেটৰ বাবে এবাৰ ষ্টেট মেচিন জাগৰণৰ মূল্য দিয়ে; বেচ ইণ্টাৰফেচে 64টা ডেটাগ্ৰাম এটা ছিষ্টেম কলত সুমুৱায়, আৰু হাৰ্ডৱেৰ ছেগমেণ্টেশ্বন (Linux-ৰ GSO, Windows-ৰ USO, macOS-ৰ `sendmsg_x`) আৰু গ্ৰহণ মিলন (GRO/URO/`recvmsg_x`)ৰ সৈতে মিলি প্ৰতি জাগৰণত স্থানান্তৰিত বাইটৰ পৰিমাণ বহুগুণ বৃদ্ধি কৰে।

বেচ কন্টেইনাৰ সেইবাবে নিৰ্দিষ্ট সৰ্বোচ্চ সীমাৰ ভিত্তিত নক্সা কৰা হৈছে। `BATCH_CAP` এটা সংকলনকালীন ধ্ৰুৱক, দুয়োটা কন্টেইনাৰৰ তালিকাৰ দৈৰ্ঘ্যও ইয়াতকৈ বেছি নহয়, আৰু বাৰ্ষ্টৰ আকাৰ কেৱল এঠাইতেই সীমাবদ্ধ। প্ৰেৰণ বেচে পেল'ড আৰু গন্তব্য ঠিকনা দুখন সমান্তৰাল তালিকাত ৰাখে, সূচকৰ জৰিয়তে ঠিকনা লয়, গাঁথনিবোৰৰ মাজত জপিয়াব নালাগে; গ্ৰহণ বেচে প্ৰতিটো স্লটৰ সৈতে এটা মেটাডেটা ৰেকৰ্ড যুক্ত কৰে, উৎস ঠিকনা, পেল'ডৰ দৈৰ্ঘ্য, অফল'ড খণ্ডৰ দৈৰ্ঘ্য আৰু ECN বিট এবাৰতে ঘূৰাই আনে।

গ্ৰহণ স্লটবোৰ পোনপটীয়াকৈ কৰৰ ভিতৰৰ পুলৰ 2KB শ্ৰেণীৰ পৰা আহে। 1500 বাইটৰ MTU আৰু প্ৰ'ট'কল শিৰোনামা ঠিক এটা ব্লকত সোমাই পৰে; বাৰ্ষ্টৰ মাজত পুল ব্লকবোৰ বাৰে বাৰে পুনৰ্চক্ৰিত হয়, স্থিৰ অৱস্থাত গ্ৰহণত কোনো হিপ বৰদ্দ নহয়। স্লটবোৰ ভৰ্তি কৰাৰ সময়ত শূণ্যকৃত হয়, গতিকে গোটেই ব্লকৰ ক্ষমতাই আৰম্ভণিকৃত বাইট; নন-ব্লকিং বেচ গ্ৰহণে কাৰ্নেলক কাঁচা স্লাইচ দিব পাৰে, আৰু কোনো অ-আৰম্ভণিকৃত পঢ়া নহয়।

নন-ব্লকিং আৰু অসিংক্ৰ'নাছে একে হেণ্ডেলবোৰ ভাগ বতৰা কৰে, পাৰ্থক্য কেৱল সিমাণ্টিকছত। `try_` শ্ৰেণীয়ে “কেৱল `WouldBlock`/`EAGAIN`-হে `None`” নীতি কঠোৰভাৱে মানি চলে, প্ৰকৃত ত্ৰুটির সন্মুখীন হ'লে ৰিয়েক্টৰক পুনৰ চেষ্টা কৰিবলৈ ভুলকৈ প্ৰেৰিত নকৰে; অসিংক্ৰ'নাছ ইণ্টাৰফেচে স্থগিত ৰখা আৰু জগোৱাৰ দায়িত্ব লৈ থাকে। কলকৰ্তাই প্ৰথমে শাৰী খালী কৰি তাৰ পিছত অপেক্ষা কৰিব পাৰে, আৰু জাগৰণৰ সংখ্যা বাৰ্ষ্টৰ সংখ্যাৰ সমান ক্ৰমলৈ কমাব পাৰে।

হেণ্ডেলবোৰ ৰেখীয়। `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` য়ে একমাত্ৰ মালিকতা প্ৰদান কৰে; `close` আৰু `into_connected` য়ে মান আৰ্হিত গ্ৰহণ কৰে। বিধন `sock_drop` জৰিয়তে কল কৰা থ্ৰেডত শূন্য বণ্টন সমময়ভাৱে মুক্ত কৰা হয়, স্পষ্ট `close().await` হ'লেহে ড্ৰাইভাৰৰ অপৰিয়ন্ত বন্ধ অপেক্ষা কৰি ত্ৰুটি ঘূৰাই আনে; দুবছাহি ৰাস্তাহতেই কোনো ডাষ্টৰিপ্টৰ নিৰ্গত নহয়।
