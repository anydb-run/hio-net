# hio_net

hio নেটওয়ার্ক স্ট্যাকের সাধারণ ভিত্তি। এটি বিভিন্ন ট্রান্সপোর্ট ব্যাকএন্ডের সাধারণ অংশ একই স্তরে রাখে: ঠিকানা লিটারালের ইন-প্লেস পার্সিং, প্রতি-কোর লেজিলি তৈরি বাফার পুল, সকেট অপশন বিল্ডার, এবং যেকোনো কোরের দ্বারা গৃহীত নয় এমন লিনিয়ার সকেট হ্যান্ডল।

ইন্টারফেসগুলো একটি সিঙ্গেল-কোর ইভেন্ট লুপের চারপাশে ডিজাইন করা। `NetCore<D>` একটি ড্রাইভার এবং একটি বাফার পুল ধারণ করে, `Unbound<D>` কনফিগার করা কিন্তু নিবন্ধন-বিহীন সকেট বোঝায়, `ToSockAddr` শুধুমাত্র সংখ্যাগত ঠিকানা পার্স করে, ডোমেইন নাম অনুসন্ধান করে না।

## পারফরম্যান্স মূল্যায়ন

${ ./bench.md }

## মূল বৈশিষ্ট্য

- শূন্য বরাদ্দ ঠিকানা পার্সিং: `ToSockAddr`-এর `to_sock_addr` ও `first_sock_addr` টেক্সটকে ইন-প্লেসে `SocketAddr`-এ পার্স করে, ডোমেইন নাম রেজোলিউশন করে না। `SingleAddrIter` ফলাফলটি স্ট্যাকে `Option<SocketAddr>`-এ সংরক্ষণ করে, `size_hint`, `count` ও `ExactSizeIterator::len`—এ তিনটিই এই একক ফিল্ড থেকে উৎপন্ন। `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` ও `&T`-এর জন্য ইমপ্লিমেন্টেশন রয়েছে; অবৈধ টেক্সটে `NetError::InvalidAddr` ফেরত দেয়, খালি উৎসে `NetError::EmptyAddr` ফেরত দেয়।
- লেজি বাফার পুল: `NetBufPool<D>` দুটি `OnceCell` দিয়ে আলাদাভাবে ড্রাইভার-হোস্টেড পুল ও লোকাল আরেনা পুল সংরক্ষণ করে। `NetBufPool::new` ও `NetCore::new` শুধুমাত্র খালি স্লট তৈরি করে, কোনো বাফার বরাদ্দ করে না; `driver_pool` প্রথমবার কলে `NetDriver::buf_pool_new`-এর কাছে আবেদন করে, ব্যর্থ হলে ক্যাশে করা হয় না, পরবর্তী কলে আবার চেষ্টা করে; `local_pool` প্রথমবার কলে `BufPool::with_cfg` দিয়ে পুল তৈরি করে। `alloc(size)` `size` ধারণ করতে পারে এমন ক্ষুদ্রতম `SizeClass` নির্বাচন করে, `alloc_class(class)` নির্দিষ্ট সাইজ ক্লাস সরাসরি নেয়।
- ১ Hz রিকলেম হুক: লোকাল পুল তৈরির সময় যদি ইতিমধ্যে `hio_exec::CoreContext`-এ প্রবেশ করা হয়ে থাকে, তবে `hio_exec::try_register_reclaim`-এর মাধ্যমে `ReclaimHook` হিসেবে নিবন্ধন হয়; এক্সিকিউটরের প্রতি-সেকেন্ড রিকলেম টিক পরে `on_reclaim` কল করে মুক্ত arena মুক্ত করে। `is_reclaim_registered` নিবন্ধনের ফল প্রতিবেদন করে; কনটেক্সটে প্রবেশ না করা হলে পুল অনিবন্ধিত থাকে, বুট লুপের আগেই পুল তৈরি করা যায়। `trim_idle_rss(now_ns)` পুল ইতিমধ্যে বিদ্যমান থাকলে একই রিকলেম প্রক্রিয়া ম্যানুয়ালি ট্রিগার করে; তৈরি না করা পুল এটির কারণে তৈরি হবে না; `NetBufPool`-এর ডিস্ট্রাক্টর হুকটি আননিবন্ধন করে।
- লিনিয়ার সকেট হ্যান্ডল: `Unbound<D>` `NetDriver::UnboundSock`-কে র্যাপ করে, ভ্যালু-বাই-ভ্যালু ক্রস-থ্রেড মুভ করে; `adopt` হ্যান্ডলটি খরচ করে এবং টার্গেট কোরে `NetDriver::sock_adopt` কল করে, ফলে একই ডেস্ক্রিপ্টর দুবার নিবন্ধন করা যায় না। `OwnedSock<D>` নিবন্ধিত হ্যান্ডলের মালিক, হ্যান্ডলটি `ManuallyDrop`-এ সংরক্ষণ করে, ডিস্ট্রাকশনে সিংক্রোনাস মুক্তি দেয়; `close` ও `into_parts` ভ্যালু-বাই-ভ্যালু হ্যান্ডলটি ড্রাইভের কমপ্লিশন কলব্যাক বা অন্য একটি র্যাপারে হস্তান্তর করে। `SockOpt` `SockCfg`-এর কপিযোগ্য বিল্ডার, যা `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` ও `with_v6_only` প্রদান করে; এর মধ্যে দুটি ব্যাল্ক-সেটিং মেথড সরাসরি `SockCfg`-এর ইমপ্লিমেন্টেশন পুনঃব্যবহার করে। `NetCore<D>` দুটি `Rc` দিয়ে ড্রাইভ ও পুল শেয়ার করে, `clone` শুধু রেফারেন্স কাউন্ট বাড়ায়।
- নিম্ন কুপলিং ও থ্রেড-সিঙ্কহীন: ক্রেটটি `thiserror` ছাড়া শুধুমাত্র `hio_trait`, `hio_buf` ও `hio_exec`-এর উপর নির্ভরশীল; `hio_sync`, `hio_dns` বা প্রোটোকল ক্রেটে নির্ভর করে না। `NetBufPool` `PhantomData<*mut ()>` দিয়ে `!Send + !Sync` রক্ষা করে, `NetCore<D>` এর মধ্যে `Rc<NetBufPool<D>>`-র মাধ্যমে একই সীমাবদ্ধতা উত্তরাধিকারসূত্রে পায়; ক্রস-থ্রেডে শুধুমাত্র `Unbound<D>`-এর মালিকানা মুভ হয়। পুলের অভ্যন্তরীণ অবস্থা `Rc`, `Cell` ও `RefCell` দিয়ে সাজানো, কোনো অ্যাটমিক ইনস্ট্রাকশন বা লক নেই।

## ফাইল লেআউট

- `src/lib.rs`: মডিউল ঘোষণা, ক্রেট-স্তরের ডকুমেন্টেশন, গ্লোবাল লিন্ট সীমাবদ্ধতা ও ক্রেট রুট রি-এক্সপোর্ট।
- `src/error.rs`: `NetError`-এর ব্যর্থতা শাখা, `Result<T>` আলিয়াস ও `std::io::Error`-এ রূপান্তর।
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` ও সমস্ত ঠিকানা উৎসের ইমপ্লিমেন্টেশন।
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` ও `DEFAULT_DRIVER_BUF_LEN`।
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` ও `NetCore<D>`।
- `src/split.rs`: `SockDropGuard<D>`, সাধারণ `ReuniteError<R, W>`, এবং `forward_half!`, `split_io!` এই দুটি ম্যাক্রো; TCP ও UDS-এর বোরো/মালিকানা অর্ধেক ও রিড/রাইট ট্রেট ইমপ্লিমেন্টেশন এগুলো থেকে পুনঃব্যবহৃত হয়।
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` ও `DEFAULT_BACKLOG`, TCP ও UDS লিস্টেনার উভয়েই শেয়ার করে। সিরিয়াল লুপ শুধু এক্সেপ্ট ব্যর্থতার সময় শেষ হয়, প্রসেসর ব্যর্থতা শুধু নিজের সেই কানেকশনকে প্রভাবিত করে; `serve_with` প্রতিটি প্রসেসর ব্যর্থতা কলব্যাকে হস্তান্তর করে।
- `examples/net_base.rs`: ঠিকানা পার্সিং, লেজি বাফার পুল ও আনবাউন্ডেড সকেটের সম্পূর্ণ প্রদর্শন।

## ব্যবহার ও ইন্টারফেস

নিচের সম্পূর্ণ চালনাযোগ্য উদাহরণটি `examples/net_base.rs`-এর সঙ্গে মিলে যায়:

```rust
//! ইন-প্লেসে সকেট ঠিকানা পার্স করা, লেজিলি তৈরি পুল বাফার বোরো করা, এবং একটিমাত্র কোরে লিনিয়ার আনবাউন্ডেড সকেট গৃহণ করা।

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// টেক্সট ও ভ্যালু সোর্স পার্স করে, হিপে স্পর্শ করে না।
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // টেক্সট লিটারাল ইন-প্লেস পার্সিং: কোনো DNS কোয়েরি নেই, মধ্যমান স্ট্রিংও তৈরি হয় না। IPv4 ও IPv6
  // লিটারাল একই এন্ট্রি পয়েন্ট ভাগ করে।
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // ঠিকানা ভ্যালু ও পোর্ট ইতিমধ্যে মেমোরিতে বিদ্যমান, টুপল সোর্স শুধু সেটি `SocketAddr`-এ র্যাপ করে।
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// প্রথম ব্যবহারে দুটি পুল তৈরি হয় এবং একটি আনবাউন্ডেড সকেট গৃহণ করা হয়।
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` একটি অনির্ধারিত পুল র্যাপ করে: দুটি ফলব্যাক পুলই তখনো বিদ্যমান নেই, তাই কোর কনস্ট্রাক্ট
  // কোনো বাফার স্টোরেজ অ্যালাকেশন করে না।
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // প্রথম লোকাল বোরোর সময় arena পুল তৈরি হয়। যেহেতু এ সময় প্রবেশ করা কোর কনটেক্সটে আছি, পুল
  // তার ১ Hz রিকলেম হুকও নিবন্ধন করে।
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` অনুরোধকৃত সাইজ ধারণ করতে সক্ষম সর্বনিম্ন সাইজ ক্লাস নির্বাচন করে।
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // ড্রাইভ-হোস্টেড রিসিভ পুল ব্যাকএন্ড প্রথম বোরোর সময় তৈরি করে, পরে ক্যাশ করে; তৈরি ব্যর্থতার ফল ক্যাশ হয় না।
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // অপশন কপিযোগ্য বিল্ডার, কনট্রাক্টের `SockCfg` র্যাপ করে।
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` একটি লিনিয়ার হ্যান্ডল: গৃহণ করা মানে সেটি খরচ হয়ে বর্তমান কোরে নিবন্ধিত, তাই একই ডেস্ক্রিপ্টর
  // দুবার গৃহণ করা যায় না।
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

## নকশার পটভূমি

স্ট্যান্ডার্ড লাইব্রেরির `ToSocketAddrs` টেক্সট ডোমেইন-নেম রিজলিউশনে সমর্পণ করে, অ্যালাকেশন হতে পারে, ব্লক হতে পারে, এবং সংখ্যাগত পার্সিং ও নাম রিজলিউশন একই পথে বান্ধা রাখে। `hio_net` শুধুমাত্র সংখ্যাগত ঠিকানার দায়িত্ব নেয়: টেক্সট ইন-প্লেস `SocketAddr::parse`-এ দেওয়া হয়, ডোমেইন-নেম স্ট্রিং উপরের স্তরের `hio_dns`-এ ছেড়ে রাখা হয়। `ToSockAddr` ট্রেট দিয়ে টেক্সট, `SocketAddr`, ঠিকানা-পোর্ট টুপল ও অ্যারের মতো বিভিন্ন সোর্সকে একক করে, প্রোটোকল কোডে কলার কোনটি দিয়েছে তা বোঝার দরকার নেই; `SingleAddrIter` একক ফলাফলও ইটারেটর রূপে ফেরাতে দেয়, বক্সিং বা `Vec` অ্যালাকেশন ছাড়াই।

বাফার পুলের নির্বাচন নির্ভর করে কানেকশন সত্যিই হোস্টেড রিসিভিং ব্যবহার করে কিনা। শুধুমাত্র সাধারণ সকেটের সেন্ড-রিসিভ করে এমন প্রোগ্রামের ড্রাইভার পুলের প্রয়োজন নেই, সামান্য প্রোটোকল পার্সিং করে এমন প্রোগ্রামেরও বড় আরেনার প্রয়োজন নেই। দুটি `OnceCell` তৈরির সময়কালকে প্রথম বরো-এ পিছিয়ে রাখে, `NetBufPool::new` নিজে হি বরাদ্দ সৃষ্টি করে না, `NetCore::new` শুধুমাত্র শেয়ার্ড হ্যান্ডেলের জন্য একটি `Rc` বরাদ্দ করে; `driver_pool`-এর ব্যর্থ ফলাফল স্লটে লেখা হয় না, যাতে একটি তুখার্ড ত্রুটি পুলকে স্থায়ীভাবে অকার্যকর করে না। ড্রাইভার পুল ব্যাকএন্ড নির্ধারিত ব্লক সংখ্যা অনুযায়ী বরাদ্দ করে, লোকাল পুল সাইজ ক্লাস অনুযায়ী আরেনা ম্যাপ করে, দুটির উদ্দেশ্য ভিন্ন, তাই পরস্পর ট্রিগার করে না।

আরেনা ট্রাফিক বাম্পের সময় প্রসারিত হয়, বাম্প শেষ হলে খালি ব্লক ম্যাপড পেজ দখল করে রাখে। প্রতিটি কোরে ইতিমধ্যে এক্সিকিউটরের রিক্লেইম টিক আছে, পুলকে শুধু `ReclaimHook` হিসেবে নিবন্ধন করতে হবে, নিজস্ব টাইমার বা ব্যাকগ্রাউন্ড থ্রেডের প্রয়োজন নেই; এক সেকেন্ডের গ্রেইনুলারিটি খালি মেমোরি রিক্লেইম করার যথেষ্ট, আবার রিক্লেইম নিজেই বোঝা হয়ে ওঠে না। রিক্লেইম এক্সিকিউটরে যুক্ত করা, পুলে নয়: খালি-নির্ধারণে একক ক্লক উৎস থাকে, পুলকে নিজস্ব টাইমার ধরতে হয় না, এবং নিজে কোনো চলমান লুপে আছে কিনা ধরে নিতেও হয় না।

সকেট ডেসক্রিপ্টর শুধুমাত্র একবার নিবন্ধন করা যায়, `Unbound` কনজিউম-স্টাইল `adopt` দিয়ে এই সীমাবদ্ধতা টাইপ সিস্টেমে লেখে: হ্যান্ডেল ভ্যালু-বাই-ভ্যালু পাস করা হয়, গ্রহণের পর মূল মান আর বিদ্যমান থাকে না। পুলের অবস্থা একটি কোরের, `NetBufPool`-এর `!Send + !Sync` ক্রস-থ্রেড শেয়ারিংকে কম্পাইল-টাইম এরর করে দেয়; ক্রস-কোরে শুধু `Unbound` মুভ করা হয়, যার ধারণ করা মূল হ্যান্ডেল `Send`। এর ফলে অ্যাটমিক কাউন্টার বা লকের প্রয়োজন নেই, সঠিকতা মালিকানা দ্বারা নিশ্চিত, সিঙ্ক্রোনাইজেশন প্রিমিটিভ দ্বারা নয়।

## পারফরম্যান্স মূল্যায়ন বিবরণ

${ ./bench/detail.md }
