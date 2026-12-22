[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio-এর UDP স্তর। এটি [hio_net](https://docs.rs/hio_net) এর সকেট ভিত্তি ও [hio_trait](https://docs.rs/hio_trait) এর ডেটাগ্রাম ড্রাইভার চুক্তির উপর ভিত্তি করে পোর্ট পুল বাইন্ডিং, সংযুক্ত সকেট, ৬৪ প্যাকেট ব্যাচ গ্রহণ-প্রেরণ, সেকমেন্টেশন ও মার্জিং অফলোড টিউনিং, এবং গরম বার্স্টে কোরাউটিন পরিবর্তন ছাড়াই নন-ব্লকিং ফাস্ট প্যাথ প্রদান করে।

ডেটাগ্রাম স্ট্যাকে দুই গতি আছে। অসিনক্রোনাস ইন্টারফেস টাস্ক স্থগিত রাখে, কেউলে অগ্রগতি পাওয়া পর্যন্ত জাগায় না; `try_` সিরিজ মাত্র একটি সিস্টেম কল করে, সকেট খালি হলে তাৎক্ষণিকভাবে `None` ফেরত দেয়। একই হ্যান্ডল দুটোই একসাথে প্রদান করে, রিঅ্যাক্টর প্রথমে কয়েক দশক `try_` পাঠিয়ে কিউ খালি করতে পারে, শুধু সত্যিই খালি হলে অসিনক্রোনাস অপেক্ষায় ফিরে যায়।

## মূল বৈশিষ্ট্য

- ক্রমিক পোর্ট পুল: `UdpSock::bind_pool` `cnt` অনুযায়ী ক্রমিক পোর্ট বাইন্ড করে। পোর্ট `P` নির্দিষ্ট হলে ক্রমশ `P, P+1, …` বাইন্ড করা হয়; পোর্ট 0 হলে প্রথমে একটি সাময়িক পোর্ট বাইন্ড করা হয়, এরপর কার্নেল দ্বারা নির্বাচিত পোর্ট দিয়ে পরবর্তী স্লটগুলোতে বাইন্ড করা হয়, ফলে পুলের পোর্টসমূহ সর্বদা ক্রমিক থাকে। পোর্ট শেষ হলে বা যেকোনো স্লটে ব্যর্থতা হলে, বাইন্ড করা সকল সকেট সিঙ্ক্রোনাসভাবে মুক্তি দেওয়া হয়, কোনো ডেসক্রিপ্টর অবশিষ্ট থাকে না।
- হ্যান্ডল হস্তান্তর ও হোল-পান্চিং: `UdpSock::from_std` ইতিমধ্যে বাইন্ড করা স্ট্যান্ডার্ড সকেট সরাসরি হস্তান্তর করে, ডেসক্রিপ্টর নতুন করে খোলে না, হোল-পান্চিং ধাপে নির্বাচিত পোর্ট ও কেউলের অবস্থা অপরিবর্তিত থাকে; `from_unbound` নিবন্ধিত না করা হ্যান্ডল হস্তান্তর করে। `connect` ডিফল্ট পার্টি নির্ধারণ করে, `into_connected` একই হ্যান্ডল ধারণকারী `ConnectedUdp` হস্তান্তর করে, যা পার্টির ঠিকানা সংরক্ষণ করে, পরবর্তী আই/ওতে ঠিকানা পাঠাতে হয় না।
- একক সিস্টেম কলের ব্যাচ প্রসেসিং: `UdpSendBatch` `BATCH_CAP` (৬৪) সর্বোচ্চের মধ্যে পেলোড ও গন্তব্য ঠিকানা জোড়া জোড়া করে সংরক্ষণ করে, `UdpRecvBatch` প্রতিটি স্লটে একটি লেখা-যোগ্য বাফার ও একটি মেটাডেটা প্রস্তুত রাখে। দুটোই যথাক্রমে `UdpBatch` ও `UdpBatchMut` মালিকানা চুক্তি পূরণ করে, কেউল পেলোড ধরে রাখলেও ব্যাচ কন্টেনার নিরাপদে ফেরত দিতে পারে। ফেরত দেওয়া গণটি কেউল গ্রহণ করা প্যাকেটের সংখ্যা, যা কিউয়ের দৈর্ঘ্যের চেয়ে কম হতে পারে; `drain_front` প্রেরিত পূর্বভাগ সরিয়ে বাকি অংশের প্রেরণ চালিয়ে যেতে পারে, খালি কিউর ব্যাচ প্রেরণ `EmptyBatch` দিয়ে অস্বীকৃত হয় এবং ড্রাইভারে নেমে না থামে।
- পুলকৃত গ্রহণ স্লট: `UdpRecvBatch::from_net_pool` কেউলের `NetBufPool` থেকে `SizeClass::K2` (২KB, একটি ইথারনেট ফ্রেমসহ প্রোটোকল হেডার) গ্রেডের ব্লক ধার নেয়, স্থিতিশীল বার্স্টে শুধু পুল ব্লক পুনরুদ্ধার হয়, নতুন অ্যালোকেশন হয় না। প্রতিটি স্লট ইনস্টল করার সময় একবার শূন্য করা হয়, তাই `try_recv_batch` পুরো ক্ষমতা নিরাপদে কেউলে হস্তান্তর করতে পারে।
- অফলোড টিউনিং: `set_gro` গ্রহণ মার্জিং অন/অফ করে, `gso_max_seg` একক সেকমেন্টের সর্বোচ্চ পেলোড রিপোর্ট করে (১ অর্থ অসমর্থিত), `set_tos_ecn` ECN বিট বহনকারী ট্রাফিক ক্লাস বাইট সেট করে। অসমর্থিত প্ল্যাটফর্ম অনুরোধ গ্রহণ করে ও আগের আচরণ বজায় রাখে, কলার প্ল্যাটফর্ম পরীক্ষার প্রয়োজন হয় না।
- নন-ব্লকিং ড্রেন: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` কঠোরভাবে শুধুমাত্র `WouldBlock` বা `EAGAIN`-এ `None` ফেরত দেয়, বাকি ফলাফল (কঠোর ত্রুটিসহ) সব `Some`-এ প্যাক করা থাকে, রিঅ্যাক্টর কঠোর ত্রুটিকে "আস্থায়ীভাবে ডেটা নেই" বলে পুনরায় চেষ্টা করে না। `send_gso` ও `try_send_gso` সেকমেন্ট দৈর্ঘ্য 0 হলে `InvalidSegSize` দিয়ে অস্বীকার করে এবং বাফার ফেরত দেয়; একটি `try_send_gso` সর্বোচ্চ `BATCH_CAP` সেকমেন্ট কভার করে, দীর্ঘ বাফার ফেরত দেওয়া বাইটের সংখ্যা অনুযায়ী পরবর্তী প্রেরণ করে।

## মডিউল গঠন

- `src/lib.rs`: মডিউল ঘোষণা ও ক্রেট রুটে চ্যাপ্টুন রিক্সপোর্ট।
- `src/error.rs`: `UdpError`-এর ব্যর্থতা শাখা `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, এবং `std::io::Error`-এ রূপান্তর।
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` এবং দুটি ব্যাচ মালিকানা বাস্তবায়ন।
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, বন্ধ গার্ড এবং সম্পূর্ণ গ্রহণ-প্রেরণ প্যাথ।
- `examples/udp_batch.rs`: ৬৪ প্যাকেট ব্যাচ প্রেরণ, ব্যাচ ড্রেন ও সেকমেন্টেড প্রেরণের সম্পূর্ণ ডেমো।

## ব্যবহারের উদাহরণ

নিম্নলিখিত সম্পূর্ণ চালনযোগ্য উদাহরণটি `examples/udp_batch.rs` এর সাথে মানসম্মত:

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

## নকশার প্রেক্ষাপট

মাল্টিপ্যাথ অ্যাগ্রিগেশনের থ্রুপুট দুটি বিষয়ের ওপর নির্ভর করে: একটি জাগাতে কত ডেটাগ্রাম নিয়ে যাওয়া যায়, এবং একটি সিস্টেম কলে কতটা জমা দেওয়া যায়। প্যাক-দর অসিনক্রোনাস গ্রহণ-প্রেরণ গরম বার্স্টে প্রতি প্যাকেটে একটি স্টেট মেশিন জাগার খরচ দেয়; ব্যাচ ইন্টারফেস ৬৪ ডেটাগ্রামকে একটি সিস্টেম কলে চাপে, হার্ডওয়্যার সেকমেন্টেশন (লিনাক্সের GSO, উইন্ডোজের USO, ম্যাকওএসের `sendmsg_x`) ও গ্রহণ মার্জিং (GRO/URO/`recvmsg_x`) এর সাথে মিলে প্রতি জাগায় পরিবহিত বাইটের সংখ্যা গুণাঙ্ক বাড়ে।

তাই ব্যাচ কন্টেনার নির্দিষ্ট সীমার ওপর নকশা করা। `BATCH_CAP` কম্পাইল-টাইম ধ্রুবক, দুটি কন্টেনারের টেবিল দৈর্ঘ্য এটি ছাড়িয়ে যায় না, বার্স্ট আকার এক জায়গায় সংযুক্ত থাকে। প্রেরণ ব্যাচ পেলোড ও গন্তব্য ঠিকানা দুটি সমান্তরাল টেবিলে রাখে, ইনডেক্স দিয়ে ঠিকানা নেওয়া হয়, স্ট্রাকচারের মধ্যে ঝাঁপ লাগে না; গ্রহণ ব্যাচ প্রতিটি স্লটে একটি মেটাডেটা দেয়, সোর্স ঠিকানা, পেলোড দৈর্ঘ্য, অফলোড সেকমেন্ট দৈর্ঘ্য ও ECN বিট একসাথে ফেরত আসে।

গ্রহণ স্লট সরাসরি কেউল পুলের ২KB গ্রেড থেকে আসে। ১৫০০ বাইটের MTU ও প্রোটোকল হেডার ঠিক একটি ব্লকে ফিট হয়, পুল ব্লক বার্স্টের মাঝে মাঝে পুনরায় পুনরুদ্ধার হয়, স্থিতিশীল অবস্থায় গ্রহণ কোনো হিপ অ্যালোকেশন তৈরি করে না। স্লট ইনস্টলের সময় শূন্য করা হয়, পুরো ক্ষমতা ইনিশিয়ালাইজড বাইট, নন-ব্লকিং ব্যাচ গ্রহণ কেউলে রু স্লাইস দিতে পারে অব-ইনিশিয়ালাইজড রিড ছাড়াই।

নন-ব্লকিং ও অসিনক্রোনাস একই ব্যাচ হ্যান্ডল ভাগ করে, পার্থক্য শুধু অর্থবিজ্ঞানে। `try_` সিরিজ কঠোরভাবে "শুধুমাত্র `WouldBlock`/`EAGAIN`-এই `None`" মেনে চলে, রিঅ্যাক্টর প্রকৃত ত্রুটিতে পুনরায় চেষ্টার বিভ্রান্তিতে পড়ে না; অসিনক্রোনাস ইন্টারফেস অব্যাহতভাবে স্থগিত ও জাগার সামলানো। কলার প্রথমে ড্রেন করে তারপর অপেক্ষা করতে পারে, জাগার সংখ্যাকে বার্স্ট সংখ্যার একই অর্ডারে নামাতে পারে।

হ্যান্ডেল রৈখিক। `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` একমাত্র মালিক হস্তান্তর করে, `close` ও `into_connected` মান গ্রহণ করে নিয়ে যায়; ডিসপজিশন `sock_drop`-এর মাধ্যমে কলিং থ্রেডে শূন্য-অ্যালোকেশনে সিঙ্ক্রোনাসভাবে মুক্তি দেয়, স্পষ্ট `close().await` ড্রাইভারের অ্যাসিঙ্ক্লোজ বন্ধ অপেক্ষা করে এবং ত্রুটি ফেরত দেয়, উভয় পথেই কোনো ডেসক্রিপ্টর লিক হয় না।
