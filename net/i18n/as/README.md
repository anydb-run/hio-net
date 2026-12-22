# hio_net

hio নেটৱৰ্ক ষ্টাকৰ সাধাৰণ ভিত্তি। ইয়ে প্ৰতিটো ট্ৰেন্সপ'ৰ্ট বেণ্ডৰ সাধাৰণ অংশ একে পৰ্যায়ত ৰাখিছে: াদ্ৰেশ লিতাৰেলৰ ঠাইত পৰিভাষণ, কোৰ অনুসৰি লেজিউলি সৃষ্টি কৰা বাফাৰ প'ল, ছ'কেট অপচন বিল্ডাৰ, আৰু যিকোনো কোৰে নগ্ৰহণ কৰা ৰৈখিক ছ'কেট হেণ্ডল।

ইণ্টাৰফেছবোৰ সিংকেল-কেৰ্নেল ইভেণ্ট লুপৰ চাৰিওদুৱেৰে ডিজাইন কৰা হৈছে। `NetCore<D>`-এ এটা ড্ৰাইভাৰ আৰু এটা বাফাৰ পুুল ৰাখে, `Unbound<D>`-এ কনফিগাৰ কৰা কিন্তু ৰেজিছ্টাৰ নকৰা সকেট বুজায়, `ToSockAddr`-এ কেৱল সংখ্যাগত ঽাড্ৰেছ পাৰ্চ কৰে, ডমেইন নামৰ জৰীপ নকৰে।

## প্ৰেফৰ্মাঞ্চ পৰীক্ষা

${ ./bench.md }

## মূল বৈশিষ্ট্য

- শূন্য-অলাকেচন ঽাড্ৰেছ পাৰ্চিং: `ToSockAddr`-ৰ `to_sock_addr` আৰু `first_sock_addr` টেক্স্টক ইন-প্লেচ `SocketAddr` হিচাপে পাৰ্চ কৰে, ডমেইন ৰিজেল'উচন নকৰে। `SingleAddrIter`-এ ফলাফলটো ষ্টেক-ৰত `Option<SocketAddr>`-ত ৰাখে, `size_hint`, `count` আৰু `ExactSizeIterator::len` তিনিওটা একেই ক্ষেত্ৰৰ পৰা নিৰ্ণিত হয়। ইতিমধ্যে `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` আৰু `&T` বাস্তৱীকৰণ কৰা হৈছে; অবৈধ টেক্স্টৰ বাবে `NetError::InvalidAddr` আৰু শূন্য উৎসৰ বাবে `NetError::EmptyAddr` পুনৰ্গত কৰা হয়।
- লেজী বাফাৰ পুুল: `NetBufPool<D>`-এ দুটা `OnceCell` ব্যৱহাৰ কৰি ড্ৰাইভাৰ-মেনেজড পুুল আৰু ল'কেল এৰিনা পুুল পৃথকে ৰাখে। `NetBufPool::new` আৰু `NetCore::new` কেৱল খালী ছ্লট সৃষ্টি কৰে, বাফাৰ অলাকেচন নকৰে; `driver_pool` প্ৰথম কলতহে `NetDriver::buf_pool_new`-ৰ পৰা পোৱা পৰিষ্পৰ্শ কৰে, বিফল হ'লে কেশ নকৰে, পৰৱৰ্তী কলত পুনৰ প্ৰচেষ্টা কৰে; `local_pool` প্ৰথম কলতহে `BufPool::with_cfg`-ৰে পুুল সৃষ্টি কৰে। `alloc(size)`-এ `size` ধৰিব পৰা সৰ্বনিম্ন `SizeClass` বাছি লয়, `alloc_class(class)`-এ প্ৰত্যক্ষকৈ নিৰ্দিষ্ট সাইজ-ক্লাছ লয়।
- 1 Hz পুনৰুদ্ধাৰ হুক: স্থানীয় প'ল সৃষ্টি কৰোঁতে যদি ইতিমধ্যে `hio_exec::CoreContext` ত প্ৰৱেশ কৰা হৈছে, তেন্তে `hio_exec::try_register_reclaim` ৰ মাধ্যমেৰে ইয়াক `ReclaimHook` হিচাপে নিবন্ধন কৰা হয়, এক্সিকিউটাৰৰ প্ৰতি-ছেকেণ্ড পুনৰুদ্ধাৰ টিকই তাৰ পিছত `on_reclaim` কল কৰি মুক্ত অ'ৰেনা মুক্ত কৰে। `is_reclaim_registered`-এ নিবন্ধন ফলাফল প্ৰকাশ কৰে; সংকল্পত প্ৰৱেশ নকৰিলে প'ল অ-নিবন্ধিত অৱস্থাত থাকে, আৰু ষ্টাৰ্টুপ লুপৰ আগতে প'ল সৃষ্টি কৰিব পাৰি। `trim_idle_rss(now_ns)`-এ প'ল আছে যেতিয়া একে পুনৰুদ্ধাৰ প্ৰক্ৰিয়া মন্তৱেই উলিওৱা, সৃষ্টি নকৰা প'ল ইয়াৰ বাবে সৃষ্টি নহয়; `NetBufPool` ডাষ্টেক্টৰত হুক বি-নিবন্ধন কৰা হয়।
- ৰৈখিক ছ'কেট হেণ্ডল: `Unbound<D>`-এ `NetDriver::UnboundSock` লপেৰাই ধৰি, মান অনুসৰি প্ৰে-থ্ৰেড স্থানান্তৰ কৰে; `adopt`-এ হেণ্ডল খপিয়ে আৰু লক্ষ্য কোৰত `NetDriver::sock_adopt` কল কৰে, গতিকে একে ডেস্কৰiptৰ দুবাৰ নিবন্ধন কৰিব নোৱাৰি। `OwnedSock<D>` হ'ল নিবন্ধিত হেণ্ডলৰ মালিক, হেণ্ডল `ManuallyDrop`-ত ৰাখে, ডাষ্টেক্টৰত সংযুক্তভাৱে মুক্ত কৰে, `close` আৰু `into_parts`-এ মান অনুসৰি হেণ্ডল ড্ৰাইভাৰৰ সম্পূৰ্ণতা কলবেক বা আন এটা ৱ্ৰেপাৰলৈ হস্তাৰ্পণ কৰে। `SockOpt` হ'ল `SockCfg` ৰ পুনৰ্বিলনযোগ্য বিল্ডাৰ, `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` আৰু `with_v6_only` প্ৰদান কৰে; ইয়াৰে দুটা বাচ-চিট ছেটিং মেথডই পোনপটীয়াকৈ `SockCfg` ৰ বাস্তৱকৰণ পুনৰ্বিলন কৰে। `NetCore<D>`-এ দুটা `Rc` ৰ জৰিয়তে ড্ৰাইভাৰ আৰু প'ল শেয়াৰ কৰে, `clone`-এ কেৱল ৰিফাৰেন্স গণনা বৃদ্ধি কৰে।
- কম কুপলিং আৰু প্ৰে-থ্ৰেড সিংকৰনেশ্যন নাই: ক্ৰেট-এ `thiserror` ৰ বাধাৰে কেৱল `hio_trait`, `hio_buf` আৰু `hio_exec` ত নিৰ্ভৰশীল, `hio_sync`, `hio_dns` বা প্ৰ'ট'ক'ল ক্ৰেটত নহয়। `NetBufPool`-এ `PhantomData<*mut ()>` ৰ জৰিয়তে `!Send + !Sync` বজাই ৰাখে, `NetCore<D>` ইয়াৰ ভিতৰৰ `Rc<NetBufPool<D>>` ৰ জৰিয়তে একে সীমাবদ্ধতা উত্তৰাধিকাৰী হয়; প্ৰে-থ্ৰেডত কেৱল `Unbound<D>` ৰ মালিকতা স্থানান্তৰ কৰা হয়। প'লৰ অৱস্থা `Rc`, `Cell` আৰু `RefCell` ৰে গঠিত, কোনো এটমিক ইষ্ট্ৰাকচন বা ল'ক নাই।

## ফাইল বিন্যাস

- `src/lib.rs`: মডিউল ঘোষণা, ক্ৰেট-স্তৰৰ ড'কেমেণ্টেশ্যন, গ্ল'বেল লিণ্ট সীমাবদ্ধতা আৰু ক্ৰেট ৰুট ৰি-এক্সপ'ৰ্ট।
- `src/error.rs`: `NetError`-ৰ বিফল শাখা, `Result<T>` অলিয়াছ আৰু `std::io::Error`-লৈ ৰূপান্তৰ।
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` আৰু সকলো ঽাড্ৰেছ উৎসৰ বাস্তৱীকৰণ।
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` আৰু `DEFAULT_DRIVER_BUF_LEN`।
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` আৰু `NetCore<D>`।
- `src/split.rs`: `SockDropGuard<D>`, সাধাৰণ `ReuniteError<R, W>`, আৰু `forward_half!`, `split_io!` দুটা মাৰ'ক'স; TCP আৰু UDS ৰ ব'ৰ'ৰ/মালিকতা অৰ্ধাংশ আৰু পঢ়া-লিখা ট্ৰেট বাস্তৱকৰণ ইয়াৰে পুনৰ্বিলন কৰা হয়।
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` আৰু `DEFAULT_BACKLOG`, TCP আৰু UDS লাইচেনাৰ শেয়াৰ কৰে। ছাৰিয়েল লুপে কেৱল গ্ৰহণ ব্যৰ্থ হলে শেষ কৰে, প্ৰ'চেছৰ ব্যৰ্থতাই কেৱল নিজৰ সংযোগক প্ৰভাৱিত কৰে; `serve_with`-এ প্ৰতিটো প্ৰ'চেছৰ ব্যৰ্থতা কলবেকলৈ প্ৰেৰণ কৰে।
- `examples/net_base.rs`: ঽাড্ৰেছ পাৰ্চিং, লেজী বাফাৰ পুুল আৰু আনবাউণ্ড সকেটৰ সম্পূৰ্ণ প্ৰদৰ্শন।

## ব্যৱহাৰ আৰু ইণ্টাৰফেচ

তলত দিয়া সম্পূৰ্ণ চলনযোগ্য উদাহৰণটো `examples/net_base.rs`-ৰ সৈতে মিলে:

```rust
//! ঠাইত ছ'কেট াদ্ৰেশ পৰিভাষণ কৰে, লেজিউলি সৃষ্টি কৰা প'ল বাফাৰ ব'ৰ'ৰ কৰে, আৰু একক কোৰত ৰৈখিক নবাণ্ডেড ছ'কেট গ্ৰহণ কৰে।

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// পাঠ আৰু মান উৎস পৰিভাষণ কৰে, হিপত স্পৰ্শ নকৰে।
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // পাঠ লিতাৰেল ঠাইত পৰিভাষণ: DNS অনুসন্ধান নকৰে, নতুন ঙাংকও সৃষ্টি নকৰে। IPv4 আৰু IPv6
  // লিতাৰেলসমূহে একে প্ৰৱেশ পথ শেয়াৰ কৰে।
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // াদ্ৰেশ মান আৰু প'ৰ্ট ইতিমধ্যে মেমেৰিত আছে, টিউপল উৎসে ইয়াক কেৱল `SocketAddr` ত লপেৰাই ধৰে।
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// প্ৰথম ব্যৱহাৰত দুটা প'ল সৃষ্টি কৰে, আৰু এটা নবাণ্ডেড ছ'কেট গ্ৰহণ কৰে।
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new`-এ এটা অ-আৰম্ভণি প'ল লপেৰাই ধৰে: দুটা ফলবে'ক প'লকে ইয়াতকৈ অসৃষ্টিত, গতিকে কেনেল সৃষ্টিত
  // কোনো বাফাৰ ষ্ট'ৰেজ বণ্টন নহয়।
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // প্ৰথম স্থানীয় ব'ৰ'ৰত অ'ৰেনা প'ল সৃষ্টি কৰে। যেতিয়া ইতিমধ্যে প্ৰৱেশ কৰা কোৰ সংকল্পত আছে, প'লে ইয়াৰ
  // 1 Hz পুনৰুদ্ধাৰ হুক নিবন্ধন কৰে।
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc`-এ বিচৰা সাইজ ধৰিব পৰা সৰ্বনিম্ন সাইজ ক্লাছ বাছনি কৰে।
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // ড্ৰাইভাৰ-স্থিতিত পৰিৱহণ কৰা প্ৰাপ্তি প'ল পিছবেণ্ডে প্ৰথম ব'ৰ'ৰত সৃষ্টি কৰে, তাৰ পিছত কেশ কৰে; সৃষ্টি ব্যৰ্থৰ ফলাফল কেশ নকৰা হয়।
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // অপচন পুনৰ্বিলনযোগ্য বিল্ডাৰ, ট্ৰেট চুক্তিৰ `SockCfg` লপেৰাই ধৰে।
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` হ'ল ৰৈখিক হেণ্ডল: গ্ৰহণে ইয়াক খপিয়ে আৰু বৰ্তমান কোৰত নিবন্ধন কৰে, গতিকে একে ডেস্কৰiptৰ
  // দুবাৰ গ্ৰহণ কৰিব নোৱাৰি।
  let sock = unbound.adopt(core.driver())?;
  println!("adopted socket: {sock:?}");
  Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
  parse_demo()?;
  core_demo()?;
  Ok(())
}
```

## ডিজাইনৰ পটভূমি

ষ্টেণ্ডাৰ্ড লাইব্ৰেৰিৰ `ToSocketAddrs`-এ পাঠ ড'মেইন ৰিজলিউচনলৈ প্ৰেৰণ কৰে, অলাকেশ্যন কৰিব পাৰে, ব্ল'ক কৰিব পাৰে, আৰু সংখ্যিক পৰিভাষণ আৰু নাম ৰিজলিউচনক একে পথত বান্ধি ৰাখে। `hio_net`-এ কেৱল সংখ্যিক াদ্ৰেশ বোৰৰ দায়িত্ব লয়: পাঠ ঠাইত `SocketAddr::parse`-লৈ প্ৰেৰণ কৰে, ড'মেইন ঙাংকৰ ঠিকৰ পৰা ঊৰুৱাৰ `hio_dns`-ত পেলাই দিয়ে। `ToSockAddr`-এ ট্ৰেটৰে পাঠ, `SocketAddr`, াদ্ৰেশ-প'ৰ্ট টিউপল আৰু অৰে টিউ তৎসেৰা উৎস সমান কৰে, প্ৰ'ট'ক'ল কোডে কলৰত দিয়াটো কোনটো ধৰণৰ বোলাই ভেদ কৰিব নোৱাৰি; `SingleAddrIter`-এ একক ফলাফলও ইটাৰেটৰ ৰূপত প্ৰদান কৰে, বক্সিং বা `Vec` সৃষ্টি নকৰাকৈ।

বাফাৰ পুুলৰ বাছনি সংযোগে সঁচাকৈয়ে ড্ৰাইভাৰ-মেনেজড ৰিচেপশ্যন ব্যৱহাৰ কৰে নে নাই তাৰ ওপৰত নিৰ্ভৰশীল। সাধাৰণ সকেটহে প্ৰেৰণ-প্ৰাপ্ত কৰা প্ৰগ্ৰামে ড্ৰাইভাৰ পুুলৰ প্ৰয়োজন নাই, কেৱল অলপ প্ৰ'ট'ক'ল পাৰ্চিং কৰা প্ৰগ্ৰামেও ডাঙৰ এৰিনাৰ প্ৰয়োজন নাই। দুটা `OnceCell`-এ সৃষ্টিৰ সময় প্ৰথম ব'ৰ'উলৈ লণ্ভায়, `NetBufPool::new`-ই নিজে হীপ অলাকেচন নকৰে, `NetCore::new`-ই কেৱল শেযাৰেড হেণ্ডলৰ বাবে এটা `Rc` অলাকেচ কৰে; `driver_pool`-ৰ বিফল ফলাফল ছ্লটত লিখা নহয়, এটা স্পণ্টিউনেচাৰ ত্ৰুটে পুুলক স্থায়ীকৈ অস্বাভাৱিক কৰিব নদে। ড্ৰাইভাৰ পুুলে ব্যাকএণ্ডে নিৰ্দিষ্ট ব্লক সংখ্যাৰে অলাকেচ কৰে, ল'কেল পুুলে সাইজ-ক্লাছৰে এৰিনা মেপ কৰে, দুয়োৰে উপযোগ বেলেগ, সেয়েসে দুটা একে অৰ্থত নাট্ৰিগাৰে।

এৰিনা ট্ৰাফিক বৰ্স্টৰ সময়ত প্ৰসাৰিত হয়, বৰ্স্ট শেষ হ'লেও স্বচ্ছ ব্লকে মেপিং পেজ দখল কৰি থাকে। প্ৰতিটো কেৰ্নেলৰ ইতিমধ্যে এক্সিক'উটেৰৰ ৰিকলেইম টিক আছে, পুুলক কেৱল `ReclaimHook` হিচাপে ৰেজিছ্টাৰ কৰিব লাগে, নিজে টাইমাৰ বা ব্যাকগ্ৰাউণ্ড থ্ৰেড ধাৰণ কৰিব নালাগে; এ ছেকেণ্ডৰ গ্ৰেনুলেৰিটী স্বচ্ছ মেমৰী পুনৰুদ্ধাৰৰ বাবে যথেষ্ট, আৰু ৰিকলেইম নিজেই ভাৰ নাযোৱাক চায়। ৰিকলেইম এক্সিক'উটেৰত বাৰি ৰখা হয় পুুলত নহয়: স্বচ্ছ নিৰ্ণয়ৰ বাবে একীকৃত ক্ল'ক উৎস আছে, পুুল নিজে টাইমাৰ ধাৰণ কৰা নালাগে, তেওঁ এটা চলি থকা লুপত আছে বুলি ধৰিবোঁ নহয়।

সকেট ডেস্ক্ৰিপ্টৰে কেৱল এবাৰ ৰেজিছ্টাৰ হ'ব পাৰে, `Unbound`-এ কনচিউমিং `adopt`-ৰে এই সীমাবদ্ধতাক টাইপ চিষ্টেমত লিখি ধাৰে: হেণ্ডল ভেলু-বাই-ভেলুৰে পৰিৱাহিত হয়, গ্ৰহণৰ পিছত মূল মান আরো নাথাকে। পুুলৰ অৱস্থা সিংকেল-কেৰ্নেলৰ, `NetBufPool`-ৰ `!Send + !Sync`-ই থ্ৰেড-পাৰী শেযাৰিংক কম্পাইলাৰ-এৰাৰ কৰি থৈ দিয়ে; কেৰ্নেল-পাৰী কেৱল `Unbound` সৰুৱানি যায়, ইয়ে ধাৰণ কৰা মূল হেণ্ডল `Send`। এইদৰে এটমিক কাউণ্ট বা লকৰ প্ৰয়োজন নাই, শুদ্ধতা অধিকাৰৰে নিশ্চিত কৰা হয় সিংক্ৰোনাইজেশন প্ৰিমিটিভেৰে নহয়।

## প্ৰেফৰ্মাঞ্চ পৰীক্ষা বিৱৰণ

${ ./bench/detail.md }
