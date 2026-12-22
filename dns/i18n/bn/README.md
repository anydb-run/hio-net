# hio_dns

hio-এর DNS রিজল্যুশন লেয়ার। সিঙ্গেল-কোর অ্যাসিঙ্ক রানটাইমে ডোমেন কয়েরি এখানেই সম্পন্ন হয়, আর `getaddrinfo`-র মতো সিঙ্ক্রোনাস ব্লকিং কল আর থ্রেড পুলে পাঠানো হয় না। সকেট [hio_net](https://docs.rs/hio_net)-এর থেকে আসে, সেন্ড/রিসিভ ড্রাইভার চুক্তি [hio_trait](https://docs.rs/hio_trait)-এর থেকে।

কোয়েরি মেসেজ একটি ফিক্সড স্ট্যাক বফারে লেখা হয়, এবং রেসপন্স সেই একই মেসেজের উপর প্যার্স করা হয়; নিরীক্ষণ ফলাফল TTL অনুযায়ী কোর-ইন্টারনালভাবে ক্যাশ করা হয়, একই নামের সমান্তরাল কোয়েরি মাত্র একবার নেটওয়ার্ক মেসেজ পাঠায়। ডুয়াল-স্ট্যাক ডোমেইন RFC 8305 অনুযায়ী সমান্তরালভাবে `A` ও `AAAA` নিরীক্ষণ করে, তারপর ইন্টারলিউভড ঠিকানা তালিকার মাধ্যমে রেস-ভিত্তিক সংযোগ স্থাপন করে।

ডিফল্টে শুধুমাত্র UDP ব্যবহার হয়। `tcp` ফিচার চালু করলে `resolve_auto`, `connect_happy` ও `connect_happy_with` যুক্ত হয়; truncated রেসপন্স স্বয়ংক্রিয়ভাবে TCP কেরি হিসেবে পরিবর্তিত হয়।

## পারফরম্যান্স মূল্যায়ন

${ ./bench.md }

## মূল বৈশিষ্ট্য

- জিরো-অ্যালোকেশন ইনকোড/ডিকোড: `encode_query` প্রশ্ন ১২৩২ বাইটের স্ট্যাক অ্যারেতে লেখে, সাথে EDNS0 OPT রেকর্ড দিয়ে ১২৩২ বাইটের UDP পেইলোড ঘোষণা করে; `decode_reply` রেসপন্স ইন-প্লেস পড়ে এবং OPT স্কিপ করে। কমপ্রেসড পন্টার শুধু কঠোরভাবে পেছনে জাম্প করবে, জাম্প সংখ্যা, টার্গেট বাউন্ডারি আর নামের দৈর্ঘ্যে সীমা আছে, দুষ্টুমি লুপ পন্টার `PointerLoop` বা `MalformedPkt` পাবে।
- সংকলন TTL ক্যাশ: নির্ধারিত সীমার ডুয়াল-লিঙ্কড LRU, স্লট ফ্রি লিস্ট থেকে পুনর্ব্যবহার করা হয়, ক্যাশ সীমায় পৌঁছালে আর বৃদ্ধি পায় না। প্রতিটি এন্ট্রি পরম মেয়াদোত্তীর্ণ সময় লেখে, 1 Hz রিকোভারি হুক মেয়াদোত্তীর্ণ এন্ট্রি মুছে ফেলে।
- চলমান কোয়েরি মার্জ: একই `(ডোমেইন, টাইপ)`-এর সমান্তরাল কোয়েরি একটি `Notify` ভাগ করে, শুধু প্রথম কলার নেটওয়ার্ক অ্যাক্সেস করে, বাকি কলাররা জাগানো হওয়ার পর একই ফলাফল পড়ে। লিডার বাতিল হলেও টাইমআউট ফলাফল প্রকাশ করা হয়, পরবর্তী কলাররা স্থায়ীভাবে ঝুলে থাকবে না।
- ডুয়াল-স্ট্যাক রেসিং: `AAAA` আর `A` একসাথে কয়েরি করা হয়। `A` আগে সফল হলে `AAAA`-কে ৫০ মিলিসেকেন্ডের ক্যাচ-আপ সময় দেওয়া হয়; `AAAA` আগে সফল হলে `A` চালিয়ে যায়, কারণ সব IPv6 চেষ্টা ব্যর্থ হলে শুধু IPv4 লিস্টই ফলব্যাক। এক ফ্যামিলি ব্যর্থ বা খালি হলে আরেকটা নিজের কয়েরি টাইমআউট পর্যন্ত অপেক্ষা করে, এক ফ্যামিলির ব্যর্থতায় আগেই ছেড়ে দেওয়া হয় না। কানেকশন গড়ার সময় IPv6, IPv4 অল্টারনেটিংভাবে সাজিয়ে ২৫০ মিলিসেকেন্ড বিরতিতে চেষ্টা শুরু করা হয়; একমাত্র ইন-ফ্লাইট চেষ্টা ব্যর্থ হলে তৎক্ষণাৎ পরবর্তী ঠিকানা শুরু করা হয়, প্রথম সফল কানেকশন সব হারানো টাস্ক বাতিল করে এবং তাদের সকেট রিক্লেম করে।
- UDP আর TCP — দুই পথ: সাধারণ রেসপন্স UDP দিয়ে যায়, নেম সার্ভার সকেট আর রিসিভ বুফার সার্ভার অনুযায়ী রিইউজড; `tcp` ফিচার চালু এবং ড্রাইভার `TcpDriver` ইমপ্লিমেন্ট করলে, ট্রাঙ্কেশন ফ্ল্যাগওয়ালা রেসপন্স স্বয়ংক্রিয়ভাবে ২-বাইট লেনথ প্রিফিক্সওয়ালা TCP কয়েরিতে বদলে যায়।
- সিস্টেম কনফিগ: `load_system_cfg` Unix-এ `/etc/resolv.conf` আর `/etc/hosts` পড়ে; Windows-এ `%SystemRoot%\System32\drivers\etc\hosts` পড়ে, আর সবসময় `localhost`-এর লুপব্যাক ঠিকানা যোগ করে। ফাইল না থাকলে `127.0.0.1:53` আর খালি হোস্ট টেবিলে ফলব্যাক, স্যান্ডবক্স আর Miri পরিবেশেও আচরণ একই থাকে।

## ফাইল লেআউট

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` এবং কমপ্রেসড পয়েন্টার সুরক্ষা।
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` এবং `load_system_cfg`।
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU স্লট টেবিল এবং চলমান কোয়েরি মার্জ।
- `src/resolver/`: `Resolver` — হোস্ট টেবিল, ক্যাশ, UDP কয়েরি আর TCP ফলব্যাকের দায়িত্ব; `mod.rs` — শেয়ার্ড স্টেট আর একক কয়েরি এন্ট্রি পয়েন্ট, `future.rs` — রেডি বা পেন্ডিং রিটার্ন টাইপ, `udp.rs` আর `tcp.rs` — দুই ট্রান্সপোর্ট পথ।
- `src/eyeball.rs`: ঠিকানা ইন্টারলিভিং, ডুয়াল-স্ট্যাক রিজল্যুশন রেস এবং সংযোগ রেস।
- `examples/dns_resolve.rs`: রিজল্যুশন, ঠিকানা ইন্টারলিভিং ও রেসের সম্পূর্ণ প্রদর্শন।

## ব্যবহার আর ইন্টারফেস

নিচের সম্পূর্ণ রানযোগ্য উদাহরণটি `examples/dns_resolve.rs`-এর সাথে মিলে যায়:

```rust
//! একটি ডুয়াল-স্ট্যাক ডোমেন রিজলভ করে পাওয়া ঠিকানাতে রেসিং শুরু করো।
//!
//! প্রোগ্রামটি ডিটারমিনিস্টিক মেমোরি ব্যাকেণ্ডে চলে: একটা টাস্ক নেম সার্ভারের ভূমিকা নেয়, রিজলভার সিমুলেটেড
//! নেটওয়ার্কে বাস্তব ডেটাগ্রাম আদান-প্রদান করে, এক্সিকিউটর সিমুলেটেড ঘড়ি এগিয়ে দেয়। তাই কোনো প্ল্যাটফর্মেই প্রিন্ট
//! করা ঠিকানার ক্রম একই থাকে।
//!
//! `--features tcp` চালু করলে, উদাহরণ [`hio_dns::connect_happy`] দিয়ে রিজলভ
//! আর কানেকশনও করে: প্রথমে TCP দিয়ে ট্রাঙ্কেটেড UDP রিপ্লাই রিট্রাই করে, তারপর একই কানেকশন রেসিং প্রয়োগ করে।

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  rc::Rc,
  time::Duration,
};

use hio_buf::{LocalBuf, LocalBufMut};
#[cfg(feature = "tcp")]
use hio_dns::connect_happy;
use hio_dns::{
  DnsCfg, EDNS_OPT_LEN, MAX_PKT_LEN, QType, Resolver, interleave_addr_li, race_connect,
};
use hio_exec::Executor;
use hio_mock::{MockDriver, MockSock};
use hio_net::{NetCore, SockOpt};
use hio_trait::{Domain, DriverCfg, IoResult, SockType, TcpDriver, UdpDriver};

/// উদাহরণ কানেকশনের পোর্ট।
const PORT: u16 = 8080;
/// উদাহরণ সার্ভারের প্রতিটি রিপ্লাইয়ের TTL।
const TTL: u32 = 60;

/// একটি আনবাউন্ডেড স্ট্রিমিং সকেট খুলে নিয়ন্ত্রণে নিয়ে আসে।
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// লুপব্যাক টেম্প পোর্টে একটি ডেটাগ্রাম সকেট বাউন্ড করে।
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// রিপ্লাই ফ্ল্যাগ ওয়ার্ড গঠন করে, ঐচ্ছিকভাবে ট্রাঙ্কেশন ফ্ল্যাগ সেট করে।
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query`-এর প্রশ্ন ইকো করে, সাথে একটি লুপব্যাক ঠিকানার আনসারসহ।
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // কয়েরির শেষের EDNS0 OPT রিপ্লায়ে ইকো হয় না।
  let question = &query[..query.len() - EDNS_OPT_LEN];
  let mut out = question.to_vec();
  out[2..4].copy_from_slice(&reply_flag(false, 0).to_be_bytes());
  out[6..8].copy_from_slice(&1u16.to_be_bytes());
  out[8..12].fill(0);
  let qtype_off = question.len() - 4;
  let qtype = u16::from_be_bytes([question[qtype_off], question[qtype_off + 1]]);
  out.extend_from_slice(&[0xC0, 0x0C]);
  out.extend_from_slice(&qtype.to_be_bytes());
  out.extend_from_slice(&1u16.to_be_bytes());
  out.extend_from_slice(&TTL.to_be_bytes());
  match ip {
    IpAddr::V4(v4) => {
      out.extend_from_slice(&4u16.to_be_bytes());
      out.extend_from_slice(&v4.octets());
    }
    IpAddr::V6(v6) => {
      out.extend_from_slice(&16u16.to_be_bytes());
      out.extend_from_slice(&v6.octets());
    }
  }
  out
}

/// `A`-এর জন্য `127.0.0.1`, `AAAA`-এর জন্য `::1` রিপ্লাই, লুপ ড্রপ হওয়া পর্যন্ত।
async fn serve(driver: Rc<MockDriver>, sock: MockSock) {
  loop {
    let (res, buf) = driver
      .udp_recv_from(&sock, LocalBufMut::with_cap(MAX_PKT_LEN))
      .await;
    let Ok((n, src)) = res else {
      continue;
    };
    let query = &buf.as_slice()[..n];
    let qtype_off = query.len() - 4 - EDNS_OPT_LEN;
    let qtype = u16::from_be_bytes([query[qtype_off], query[qtype_off + 1]]);
    let ip = if qtype == QType::Aaaa.code() {
      IpAddr::V6(Ipv6Addr::LOCALHOST)
    } else {
      IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let pkt = reply_pkt(query, ip);
    let _ = driver
      .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
      .await;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let (server, nameserver) = bind_udp(&core)?;
  let _server_task = exec.spawn(serve(Rc::clone(&driver), server));

  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(1);
  let resolver = Resolver::new(core.clone(), cfg);

  let listener = open_stream(&core)?;
  core
    .driver()
    .tcp_bind(&listener, SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)))?;
  core.driver().tcp_listen(&listener, 16)?;

  exec.block_on(async {
    let v4_li = resolver.resolve("example.com", QType::A).await?;
    let v6_li = resolver.resolve("example.com", QType::Aaaa).await?;
    println!("A    {v4_li:?}");
    println!("AAAA {v6_li:?}");

    let addr_li = interleave_addr_li(&v6_li, &v4_li, PORT);
    println!("race {addr_li:?}");
    let dial_core = core.clone();
    let sock = race_connect(addr_li, Duration::from_millis(250), move |addr| {
      let core = dial_core.clone();
      async move {
        let unbound =
          core.open_unbound(Domain::from_addr(addr), SockType::Stream, &SockOpt::new())?;
        let sock = unbound.adopt(core.driver())?;
        core.driver().tcp_connect(&sock, addr).await?;
        Ok(sock)
      }
    })
    .await?;
    println!("connected {:?}", core.driver().tcp_peer_addr(&sock)?);
    drop(sock);

    #[cfg(feature = "tcp")]
    {
      let (sock, peer) = connect_happy(&resolver, "example.com", PORT).await?;
      println!("happy {peer:?}");
      drop(sock);
    }
    Ok::<(), Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## রিজল্যুশন ইন্টারফেস

`Resolver::resolve` হোস্ট টেবিল, TTL ক্যাশ, ইন-ফ্লাইট কোয়ালেশিং, UDP কয়েরির ক্রমানুসারে মান নেয়, রিকোয়েস্টেড টাইপের ঠিকানার লিস্ট `AddrList` (`SmallVec<[IpAddr; 4]>`, সাধারণত ১-৪টি ঠিকানা হীপ নেয় না) রিটার্ন করে। ডোমেন নাম এক্সপ্লিসিটলি লোয়ারকেস করে শেষের ডট বাদ দেওয়া হয়; IP লিটারাল সরাসরি নিজেকে রিটার্ন করে।

`Resolver::resolve_one` একই হোস্ট টেবিলের সিঙ্ক্রোনাস সিঙ্গেল-ঠিকানা প্রোব: নাম নরমালাইজড এবং টেবিল এন্ট্রি শুধু একটি রিকোয়েস্টেড ফ্যামিলির ঠিকানায় ম্যাপ করলে সরাসরি `IpAddr` রিটার্ন করে, future তৈরি করে না — শুধু একটি ঠিকানা দরকার এমন কলারের জন্য উপযুক্ত; অন্য ক্ষেত্রে `None` রিটার্ন করে, `resolve` ক্যাশ আর নেটওয়ার্ক চেক চালিয়ে যায়।

এটি `ResolveFuture` রিটার্ন করে: সিঙ্গেল-ঠিকানা হোস্ট টেবিল হিটে নাম নরমালাইজেশন স্কিপ করে, শুধু একটি ঠিকানা সেভ করে প্রথম পোলে সমাবেশ করে রিটার্ন, টেবিল লুকআপ আর সমাবেশ উভয়ই কলারে ইনলাইনড; ক্যাশ বা অন্য হোস্ট টেবিল হিটও প্রথম পোলেই সরাসরি ফলাফল দেয়; শুধু আসল কয়েরি শুরু করলেই বক্সিং আর ট্রান্সমিশন খরচ বহন হয়, আর নেটওয়ার্ক স্টেট মেশিন trait object হিসেবে বক্সড, ফিউচার টাইপ আর তার কনক্রিট টাইপ প্যারামিটার বহন করে না।

`Resolver::resolve_auto` `tcp` ফিচার চালু থাকলে ব্যবহারযোগ্য। প্রথমে একই UDP পথে যায়, ট্রাঙ্কেশন ফ্ল্যাগ পেয়ে স্বয়ংক্রিয়ভাবে TCP কয়েরিতে বদলে, সম্পূর্ণ ফলাফল একই ক্যাশে লেখে; নিউকেল ওভারসাইজড ডেটাগ্রাম নিজের বুফারে ট্রাঙ্কেট করে, ফলে ট্রাঙ্কেশন ফ্ল্যাগ ছাড়াও পার্স করা যায় না এমন রেসপন্সও TCP-এ বদলে যায়।

`connect_happy` একইভাবে `Resolver::resolve_auto`-এর মাধ্যমে ডুয়াল-স্ট্যাক ঠিকানা নিরীক্ষণ করে, তাই ট্রাঙ্কেটেড UDP রেসপন্স প্রথমে TCP-এ পূরণ হয়, তারপর সংযোগ রেসে প্রবেশ করে।

`connect_happy_with` একই প্রক্রিয়ার সাধারণ রূপ: রেজোলভার, ডোমেইন ও পোর্টের পাশাপাশি এটি `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` গ্রহণ করে, যেখানে কলার সংযোগ স্থাপনের পদ্ধতি নির্ধারণ করেন এবং জয়ী সংযোগ ও তার ঠিকানা একসঙ্গে ফেরত দেওয়া হয়। `connect_happy` মূলত `NetCore` ব্যবহার করে TCP স্ট্রিম খুলে নেওয়া builtin `dial`।

`Resolver<D, C = SystemClock>`-এর ক্লক পরিবর্তনযোগ্য। `Resolver::new` সিস্টেম ক্লক ও ডিফল্ট ক্যাশ ব্যবহার করে; `Resolver::with_cache` কাস্টম ক্লকের `Rc<DnsCache<C>>` গ্রহণ করে, যা টেস্টিং বা বিদ্যমান ফলাফল ভাগ করতে সুবিধাজনক; `core`, `cfg` ও `cache` যথাক্রমে নেটওয়ার্ক কোর, কনফিগারেশন ও ক্যাশ ঋণ হিসেবে গ্রহণ করে।

## এনকোড-ডিকোড ইন্টারফেস

`QType` `A`, `AAAA` বা `TXT` প্রকাশ করে। `encode_query` কলারের ১২৩২ বাইটের অ্যারেতে EDNS0 OPTসহ একটি রিকার্সিভ কয়েরি লেখে এবং লেনথ রিটার্ন করে; `decode_reply` ট্রানজ্যাকশন আইডি, রেসপন্স বিট আর কমপ্রেসড পন্টার যাচাই করে, ট্রাঙ্কেশন ফ্ল্যাগ, মিনিমাল TTL আর ঠিকানা রেকর্ড বের করে। `decode_txt_li` একই প্যাকেটের TXT রেকর্ড পার্স করে।

## কনফিগারেশন ইন্টারফেস

`DnsCfg` নাম সার্ভার তালিকা, হোস্ট টেবিল, একক টাইমআউট এবং পুনরায় চেষ্টার রাউন্ড সংখ্যা সংরক্ষণ করে। ডিফল্ট টাইমআউট 2 সেকেন্ড, পুনরায় চেষ্টার 2 রাউন্ড। `with_host_map` এমন যেকোনো মান গ্রহণ করে যা `AddrList`-এ রূপান্তরযোগ্য, এবং `HashMap<String, Vec<IpAddr>>` ও `parse_host_file`-এর ফলাফল সরাসরি পাস করা যায়।

`parse_resolv_conf` এবং `parse_host_file` বিশুদ্ধ টেক্সট পার্সিং ফাংশন, ফাইল সিস্টেম অ্যাক্সেস করে না। `load_system_cfg` প্ল্যাটফর্ম ফাইল পড়ে এবং কনফিগারেশনে পূরণ করে; ফাইল না থাকলে লুপব্যাক সার্ভার ও খালি হোস্ট টেবিল অপরিবর্তিত থাকে।

## ক্যাশ ইন্টারফেস

`DnsCache<C = SystemClock>` `QueryKey` কী হিসেবে ঠিকানার তালিকা সংরক্ষণ করে। `new` সিস্টেম ক্লক ব্যবহার করে, `with_clock` কাস্টম ক্লক গ্রহণ করে; দুটোই কোর কনটেক্সটে প্রবেশ করলে `enable_reclaim` কল করে 1 Hz রিক্লেইম হুক নথিভুক্ত করে। হুকটি `hio_exec::WeakReclaim`-এর মাধ্যমে weak reference ধারণ করে, ক্যাশের জীবনকাল বাড়ায় না, `Drop`-এর সময় আনরেজিস্টার্ড হয়। `insert` সেকেন্ড-স্তরের TTL দিয়ে লেখে, `get` পড়ে এবং LRU ক্রম রিফ্রেশ করে, `evict_expired` তৎক্ষণাৎ মেয়াদোত্তীর্ণ এন্ট্রি পরিষ্কার করে; `now_ns`, `len` ও `is_empty` পর্যবেক্ষণের জন্য ব্যবহৃত হয়।

## রেস ইন্টারফেস

`interleave_addr_li` IPv6, IPv4 ধারাবাহিকভাবে টার্গেট ঠিকানা তালিকা তৈরি করে।

`race_resolve` সমান্তরালভাবে দুই ধরনের ঠিকানা বিশ্লেষণ করে। `A` আগে শেষ হলে `AAAA`-কে 50 মিলিসেকেন্ডের ধাবান-সময় দেওয়া হয়; `AAAA` আগে শেষ হলে `A` চলতে থাকে এবং IPv4 ফলব্যাক তালিকা সংরক্ষিত থাকে। `tcp` ফিচার চালু করলে `race_resolve_auto`-ও প্রদান করা হয়, যা UDP ট্রাংকেট হলে স্বয়ংক্রিয়ভাবে TCP ক্যুরিতে ফিরে যায়।

`race_connect` নির্ধারিত ব্যবধানে একে একে সংযোগ চেষ্টা শুরু করে, প্রথম সফল ফলাফল ফেরত এলে বাকি সব টাস্ক বাতিল হয়।

`connect_happy_with` `tcp` ফিচার চালু থাকলে উপলব্ধ, যা রেজোলিউশন, ঠিকানা আন্তর্ভুক্তি ও সংযোগ-রেসিংকে একটি কলে একত্রিত করে; কলার `dial` প্রদান করেন এবং জয়ী সংযোগ ও পিয়ার ঠিকানা ফেরত দেওয়া হয়। `connect_happy` এর builtin TCP সংস্করণ, যা সরাসরি `D::Sock` ফেরত দেয়।

## পারফরম্যান্স মূল্যায়ন বিবরণ

${ ./bench/detail.md }
