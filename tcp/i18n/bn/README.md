[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio-এর TCP লেয়ার। এটি [hio_net](https://docs.rs/hio_net)-এর সকেট ভিত্তির উপর রৈখিক সকেট বিল্ডার, লিস্টেনার, সংযুক্ত স্ট্রিম এবং স্প্লিট আধা-সেকশন প্রদান করে, বাইন্ডিং, কানেকশন, রিসিপশন ও সেন্ডিংকে একক-কোর ইভেন্ট লুপে সমন্বিত করে।

ইন্টারফেস মালিকানা-ভিত্তিক নকশা: কনফিগারেশন মেথড বিল্ডারকে খপান করে ফেরত দেয়, `bind`, `listen`, `connect` হ্যান্ডেলকে by-value হস্তান্তর করে, স্প্লিটের দুটি আধা-সেকশন একই ডেস্ক্রিপ্টর ভাগ করে এবং শেষ আধা-সেকশন ধ্বংসের পর সংযোগ বন্ধ করে। ফলে একই সকেট দুইবার রেজিস্টার হয় না, আধা-সেকশনগুলোর মধ্যে অ্যাটমিক কাউন্টার বা লকও প্রয়োজন পড়ে না।

বন্ধ করার দুটি পথ: স্পষ্ট `close().await` ড্রাইভার সম্পূর্ণ হওয়ার অপেক্ষা করে এবং বন্ধের ত্রুটি ফেরত দেয়; ডিস্ট্রাক্টর `sock_drop`-এর মাধ্যমে মূল থ্রেডে শূন্য বরাদ্দে সিঙ্ক্রোনাসভাবে হ্যান্ডেল মুক্ত করে, ইভেন্ট লুপ ব্লক করে না।

## মূল বৈশিষ্ট্য

- পিচ-স্টাইল রিইউজ বাইন্ডিং: `TcpSock` `set_reuse_addr`, `set_reuse_port` দিয়ে রিইউজ অপশন সেট করে, `bind` স্থানীয় ঠিকানা খুলে বাইন্ড করে, `connect` ইতিমধ্যে বাইন্ড করা হ্যান্ডেলের উপর সরাসরি সংযোগ স্থাপন করে, স্থানীয় পোর্ট সংযোগের আগেও পরেও অপরিবর্তিত থাকে। বাইন্ড না থাকলে, `connect` প্রতিটি প্রার্থী ঠিকানা অনুযায়ী নতুন হ্যান্ডেল খোলে, ব্যর্থ হওয়াটি প্রথমে সিঙ্ক্রোনাসভাবে মুক্ত করে তারপর পরবর্তী চেষ্টা করে; `connect_with` প্রথম পেলোড হ্যান্ডশেকের সাথে বেরিয়ে যেতে দেয় এবং সব ব্যর্থতা পথে বাফার ফেরত দেয়।
- ডুয়াল-মোড লিস্টেনিং: `TcpListener::bind_reused` ঠিকানা ও পোর্ট উভয় রিইউজ একসাথে সক্রিয় করে, একাধিক কোর একই ঠিকানায় বাইন্ড করতে পারে, নিউক্লিয়াস নতুন সংযোগকে প্রত্যেকটির নিজস্ব কোতে ভাগ করে; `TcpListener::bind` শুধুমাত্র ঠিকানা রিইউজ সক্রিয় করে, রিস্টার্ট করা সার্ভার মূল পোর্ট সরাসরি ফিরে পেতে পারে। `accept_unbound` অরেজিস্টার্ড হ্যান্ডেল ফেরত দেয়, `accept` বর্তমান কোরে গ্রহণ করে, `serve` সেই জায়গাতেই সিরিয়ালভাবে প্রসেস করে, `serve_concurrent` প্রতিটি সংযোগের জন্য একটি কোর-স্থানীয় টাস্ক ডিরাইভ করে। `mesh` ফিচার সক্রিয় করলে, `serve_dispatch` আনবাইন্ড হ্যান্ডেলকে `SockCorePort`-এ হস্তান্তর করে, প্লেসমেন্ট স্ট্র্যাটেজি সেটি সর্বনিম্ন লোডযুক্ত ওয়ার্ক কোরে পাঠায়।
- কমপ্যাক্ট স্ট্রিম ও ম্যানেজড রিসিভ: `TcpStream` অব্যবহৃত অবস্থায় নিউক্লিয়াল বুফার ধারণ করে না, হ্যান্ডেল, শেয়ার্ড ড্রাইভার ও পুল মালিক এবং একটি ঐচ্ছিক রিসিভ উইন্ডো ১২৮ বাইটের কম স্টেটে প্যাক করা থাকে। `recv_managed` ড্রাইভার পুল থেকে ব্লক লোন নেয়, `AsyncReadManaged::fill_buf` ও `consume` সরাসরি সেই ব্লকে পড়ে, উইন্ডো খালি হলেই ফেরত দেয়।
- প্রয়োজনে শূন্য-কপি লেখা: `AsyncWriteRent::write` সর্বদা সাধারণ প্রেরণ পথ ধরে; `write_zc` স্পষ্টভাবে শূন্য-কপি নির্বাচন করে, পেলোড `SEND_ZC_THRESHOLD` (4096 বাইট) অতিক্রম করলে ড্রাইভারের শূন্য-কপি প্রেরণে তুলে দেয়, ক্ষুদ্র পেলোড এখনও কিউনেলে কপি করা হয়, যাতে ছোট ফ্রেমের জন্য নিবন্ধন ও সম্পূর্ণতা কলব্যাকের খরচ পড়তে না হয়।
- জিরো-অ্যাটমিক ডুয়াল-হাফ ফুল-ডুপ্লেক্স: `split` `ReadHalf` ও `WriteHalf` লোন করে, কোনো অ্যালোকেশন বা রিফারেন্স কাউন্ট বাড়ায় না; `into_split` দুটি স্বতন্ত্র শেয়ার্ড গার্ড ধারণকারী অসেন্ডেড আধা-সেকশন হস্তান্তর করে, পড়া ও লেখা একসাথে চলতে পারে, হ্যান্ডেল শেষ আধা-সেকশন ধ্বংস হলে বন্ধ হয়। `OwnedReadHalf::reunite` একই স্ট্রিমের দুটি আধা-সেকশনকে `TcpStream`-এ একত্র করে, এবং অসেবিত রিসিভ উইন্ডো নিয়ে যায়; ক্রস-স্ট্রিম পেয়ারিং-এ দুটি আধা-সেকশনসহ `ReuniteError` ফেরত দেয়।

## ফিচার গেটিং

| ফিচার     | অবস্থা   | কার্য                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| ডিফল্ট বিল্ড | কোনো ফিচার নেই | লোকাল বাইন্ডিং, কানেকশন, লিস্টেনিং, স্প্লিট ও রিসিভ/সেন্ড, [hio_mesh](https://docs.rs/hio_mesh)-এর কোনো নির্ভরতা নেই                          |
| `mesh`   | নন-ডিফল্ট | `TcpListener::serve_dispatch` ও `TcpError::Mesh` যোগ করে, [hio_mesh](https://docs.rs/hio_mesh) নির্ভরতা আনা হয় |

## মডিউল গঠন

- `src/lib.rs`: মডিউল ঘোষণা ও ক্রেট রুট রি-এক্সপোর্ট।
- `src/error.rs`: `TcpError`-এর ব্যর্থতা শাখা `Net`, `Io`, `Closed`, `ManagedPending` ও `Mesh`, এবং `std::io::Error`-এ কনভার্সন।
- `src/sock.rs`: `TcpSock` বিল্ডার ও বাইন্ডিং, কানেকশন প্রক্রিয়া।
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` ও তিন ধরনের অ্যাকসেপ্ট লুপ।
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, ম্যানেজড রিসিভ উইন্ডো ও অ্যাডাপ্টিভ সেন্ডিং।
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ইন্টারনাল শেয়ার্ড গার্ড ও `ReuniteError`।
- `examples/tcp_echo.rs`: রিইউজ লিস্টেনিং, পাঞ্চিং-স্টাইল বাইন্ডিং, স্প্লিট আধা-সেকশন ইকো ও ম্যানেজড রিডিংয়ের সম্পূর্ণ ডেমো।

## ব্যবহারের উদাহরণ

নিচের সম্পূর্ণ চালনযোগ্য উদাহরণটি `examples/tcp_echo.rs`-এর সাথে সামঞ্জস্যপূর্ণ:

```rust
//! Echo one payload through a reused listener and a split, full-duplex stream.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, io, net::Ipv4Addr, rc::Rc};

use hio_buf::IoBufExt;
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_tcp::{OwnedReadHalf, OwnedWriteHalf, SEND_ZC_THRESHOLD, TcpListener, TcpSock};
use hio_trait::{AsyncReadManaged, AsyncReadRent, DriverCfg, TcpDriver};

/// Sends the whole initialized prefix through the shared write half.
///
/// A send may accept only part of the payload, so the unsent tail is retried as
/// a slice of the returned buffer.
async fn send<D: TcpDriver>(wr: &OwnedWriteHalf<D>, mut buf: Vec<u8>) -> io::Result<Vec<u8>> {
  let mut sent = 0;
  while sent < buf.len() {
    let (res, view) = wr.write_zc(buf.slice(sent..)).await;
    buf = view.into_inner();
    match res? {
      0 => return Err(io::Error::from(io::ErrorKind::WriteZero)),
      cnt => sent += cnt,
    }
  }
  Ok(buf)
}

/// Echoes every received byte back through the shared halves.
async fn echo<D: TcpDriver>(
  mut rd: &OwnedReadHalf<D>,
  wr: &OwnedWriteHalf<D>,
) -> io::Result<usize> {
  let mut total = 0;
  // One buffer is reused across iterations; a receive replaces its prefix.
  let mut buf = vec![0u8; SEND_ZC_THRESHOLD];
  loop {
    let (res, back) = rd.read(buf).await;
    let cnt = res?;
    buf = back;
    if cnt == 0 {
      return Ok(total);
    }
    total += cnt;
    // `write_zc` takes the zero-copy path at or above 4 KiB and copies below.
    buf = send(wr, buf).await?;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Address and port reuse lets several cores bind the same listening address.
  let listener = TcpListener::bind_reused(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let addr = listener.local_addr()?;

  exec.block_on(async move {
    // Reuse flags let the client pick its local port before connecting, so the
    // bound address survives the handshake.
    let bound = TcpSock::new_v4(core.clone())
      .set_reuse_addr(true)
      .set_reuse_port(true)
      .set_nodelay(true)
      .bind((Ipv4Addr::LOCALHOST, 0))?;
    let local = bound.local_addr()?;
    let client = bound.connect(addr).await?;

    let (server, peer) = listener.accept().await?;
    assert_eq!(peer, local);

    // The server halves run on their own task: one direction reads while the
    // other writes.
    let (rd, wr) = server.into_split();
    let echo_task = spawn_local(async move { echo(&rd, &wr).await });

    // The client writes from its own task while this task reads the echoes.
    let (mut crd, cwr) = client.into_split();
    let payload = vec![b'e'; SEND_ZC_THRESHOLD];
    let writer = spawn_local(async move {
      let buf = send(&cwr, payload).await?;
      Ok::<_, io::Error>((cwr, buf))
    });

    // Managed windows read the echo: fill, copy the bytes, then consume them.
    let mut got = Vec::with_capacity(SEND_ZC_THRESHOLD);
    while got.len() < SEND_ZC_THRESHOLD {
      let window = crd.fill_buf().await?;
      if window.is_empty() {
        return Err(io::Error::new(
          io::ErrorKind::UnexpectedEof,
          "echo ended before the payload came back",
        ));
      }
      let cnt = window.len().min(SEND_ZC_THRESHOLD - got.len());
      got.extend_from_slice(&window[..cnt]);
      crd.consume(cnt);
    }

    let (cwr, echoed) = writer.await??;
    assert_eq!(echoed, got);

    // Rejoining the halves restores one stream, which is closed explicitly.
    let stream = crd.reunite(cwr).expect("halves belong to the same stream");
    stream.close().await?;

    let total = echo_task.await??;
    assert_eq!(total, SEND_ZC_THRESHOLD);
    println!("echoed {total} bytes");

    // The same address stays reusable: a second live listener shares `addr`.
    let second = TcpListener::bind_reused(core, addr)?;
    assert_eq!(second.local_addr()?, addr);

    second.close().await?;
    listener.close().await?;
    Ok(())
  })?;
  Ok(())
}
```

## নকশা ব্যাকগ্রাউন্ড

ডেস্ক্রিপ্টর একবারই রেজিস্টার করা যায়, এই সীমাবদ্ধতা ইন্টারফেসের গঠন নির্ধারণ করে। `TcpSock`-এর `bind` নিজেকে খপান করে ফেরত দেয়, ইতিমধ্যে বাইন্ড করা মান আবার বাইন্ড করলে `InvalidInput` পাওয়া যায়; `listen` ও `connect` হ্যান্ডেলকে by-value গ্রহণ করে, কলার হস্তান্তরের পরে আর ব্যবহার করতে পারে না। পাঞ্চিংয়ের জন্য প্রয়োজনীয় তিন ধাপকে রিইউজ অপশন, লোকাল ঠিকানা বাইন্ডিং এবং পেয়ার-এন্ড কানেকশনে স্থায়ীকৃত করা হয়।

লিস্টেনার একই ঠিকানায় বাইন্ড করলে, নিউক্লিয়াস নতুন সংযোগকে ভিন্ন কোতে ভাগ করে, ক্রস-কোর শেয়ারিংয়ে কোনো ডেটা ট্রান্সফার হয় না। `accept_unbound` অরেজিস্টার্ড হ্যান্ডেল ফেরত দেয়, প্লেসমেন্ট স্ট্র্যাটেজি তাই যেকোনো কোর গ্রহণের আগেই টার্গেট ঠিকানা দেখতে পায়; `serve_dispatch` হ্যান্ডেলকে সরাসরি ওয়ার্ক কোরে হস্তান্তর করে, আগে রিসিভিং কোরে রেজিস্ট্রেশন করে পরে স্থানান্তরের যাতায়াত এড়াতে।

স্ট্রিম কিউনেল বাফারকে প্রকৃতপক্ষে প্রয়োজন হওয়া পর্যন্ত বিলম্বিত রাখে। ব্যবস্থাপিত গ্রহণ পুল ব্লক দিয়ে একটি পড়া বহন করে, উইন্ডো খরচ শেষ হলে সাথে সাথেই ফেরত দেয়, নিষ্ক্রিয় সংযোগ ব্লক দখল করে না; সাধারণ পড়া দর্শককারীর বাফার ভাড়া করতে থাকে। শূন্য-কপি প্রেরণে মেমোরি নিবন্ধন ও সম্পূর্ণতার অপেক্ষা করতে হয়, স্থির খরচ ছোট পেলোডের জন্য যুক্তিসংগত নয়, তাই `write_zc` `SEND_ZC_THRESHOLD` অনুযায়ী শূন্য-কপি ও কপির মধ্যে সুইচ করে; `AsyncWriteRent::write` সেই সুইচে অংশ নেয় না, সর্বদা সাধারণ প্রেরণ পথ ধরে।

বিভাজন কেবল একক কোরে ঘটে। ভাড়া করা অর্ধেক রেফারেন্স কাউন্ট ধারণ করে না; মালিকানা অর্ধেক `Rc` দিয়ে একটি গার্ড শেয়ার করে, শেষ অর্ধেক ডিস্ট্রাক্ট হলে সিঙ্ক্রোনাসভাবে মুক্ত হয়। পড়া ও লেখার দিক প্রত্যেকই স্বাধীন, কিন্তু রেডি লেয়ার প্রতিটি দিকে একটিমাত্র অপেক্ষক রাখে, দুটি টাস্ক একই দিকে একযোগে অপেক্ষা করতে পারে না। গার্ড `sock_drop` দিয়ে কলিং থ্রেডে হ্যান্ডেল সিঙ্ক্রোনাসভাবে মুক্ত করে, টাস্ক বরাদ্দ করে না, এক্সিকিউটারের উপর নির্ভর করে না, এবং লিক করে না।
