[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio-এর Unix ডোমেইন সকেট স্তর। এটি [hio_trait](https://docs.rs/hio_trait) এর `UdsDriver` পাথ ইন্টারফেসের ওপর সংযুক্ত স্ট্রিম, লিসনার ও পড়ার-লিখার হাফ প্রদান করে, স্থানীয় IPC, SSH Agent-এর মতো একই মেশিনের ভেতরের যোগাযোগকে সিঙ্গেল-কোর ইভেন্ট লুপে সংকুচিত করে।

ইন্টারফেস শুধু `Path` চেনে, ডেসক্রিপ্টর টাইপ, ঠিকানা স্ট্রাকচার বা প্ল্যাটফর্ম ধ্রুবক প্রকাশ করে না; নিম্নস্তরের ক্ষমতা সম্পূর্ণভাবে ড্রাইভারে হস্তান্তরিত, crate-এ একটিও প্ল্যাটফর্ম-কন্ডিশনাল কম্পাইল লাইন নেই, এবং TCP, UDP, DNS, ফাইল বা সিঙ্ক্রোনাস প্যাকেজের উপর নির্ভরশীল নয়।

হ্যান্ডেল স্বত্ব অনুযায়ী পরিচালনা করা হয়: `connect`, `accept` ও `accept_unbound` নিবন্ধিত বা অনিবন্ধিত হ্যান্ডেল হস্তান্তর করে, `close().await` ড্রাইভার দ্বারা বন্ধ সম্পন্ন হওয়া পর্যন্ত অপেক্ষা করে এবং ত্রুটি ফেরত দেয়, ডিসপোজিশন `sock_drop`-এর মাধ্যমে কলিং থ্রেডে শূন্য অ্যালোকেশনে সিঙ্ক্রোনাসভাবে মুক্তি দেয়। বিভাজিত দুটি অর্ধেক একই গার্ড শেয়ার করে; শেষ অর্ধেক ডিসপোজ হলেই সংযোগ বন্ধ হয়, তাই পারমাণবিক কাউন্টার বা লক প্রয়োজন নেই।

## মূল বৈশিষ্ট্য

- পাথ বাইন্ডিং ও পুরনো পাথ: `UnixListener::bind` ও `bind_with_backlog` শুধু পাথ `UdsDriver::uds_bind`-এর কাছে সমর্পণ করে। পুরনো এন্ট্রি কি পুনরুদ্ধারযোগ্য তা ড্রাইভারই নির্ধারণ করে, এই প্যাকেজ কখনো অন্ধভাবে ফাইল মুছে ফেলে না, তাই লিসেনিং সকেট বা অন্য কোনো ফাইল ওভাররাইট করে না।
- দুই ধরনের অ্যাকসেপ্ট লুপ: `accept_unbound` নিবন্ধনবিহীন হ্যান্ডেল ফেরত দেয়, কলার বর্তমান কোরে নিজে হাতে নেবে অথবা আগে প্লেসমেন্ট স্ট্র্যাটেজিকে তুলে দেবে; `accept` বর্তমান কোরে নিজে হাতে নেয়; `serve` স্থানে ধারাবাহিকভাবে সংযোগ প্রক্রিয়া করে; `serve_concurrent` প্রতিটি সংযোগের জন্য একটি বর্তমান-কোর টাস্ক জন্ম দেয়, ধীর প্রসেসর অ্যাকসেপ্ট লুপকে পেছিয়ে ফেলে না।
- বোরো ও মালিকানা বিভাজন: `split` `ReadHalf` ও `WriteHalf` বোরো করে, অ্যালোকেশন নেই, রেফারেন্স কাউন্ট বাড়ানো হয় না; `into_split` দুটি স্বতন্ত্র মালিকানা-হাফ হস্তান্তর করে, প্রতিটি শেয়ারড গার্ড ধারণ করে, পড়া ও লেখা দুটি টাসকে একসাথে চলতে পারে, হ্যান্ডেল শেষ হাফের ডিসপসিশনে বন্ধ হয়। `OwnedReadHalf::reunite` একই স্ট্রিমের দুটি হাফকে পুনরায় `UnixStream`-এ একত্র করে, ভিন্ন স্ট্রিমের জোড়ায় দুটি হাফসহ `ReuniteError` ফেরত দেয়।
- ঐচ্ছিক হ্যান্ডেল পাসিং: ড্রাইভার `UdsHandlePassDriver` ইমপ্লিমেন্ট করলে, `send_with_handle` ও `recv_with_handle` একটি মেসেজে অ্যাটমিকভাবে নেটিভ ডেসক্রিপ্টর পাঠায় ও নেয়, যা একই মেশিনের প্রসেসে খোলা ফাইল বা সকেট হস্তান্তর করতে ব্যবহৃত হয়।

## মডিউল কাঠামো

- `src/lib.rs`: মডিউল ডিক্লারেশন ও crate রুট রি-এক্সপোর্ট।
- `src/error.rs`: `UdsError`-এর ব্যর্থ শাখা `Net`, `Io`, `Closed`, এবং `std::io::Error`-এ রূপান্তর।
- `src/stream.rs`: `UnixStream`, সংযোগ ও গ্রহণ, বন্ধ, হ্যান্ডেল হস্তান্তর, এবং ডিসপোজিশনে সিঙ্ক্রোনাস হ্যান্ডেল মুক্তি।
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` ও দুই ধরনের অ্যাকসেপ্ট লুপ।
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, অভ্যন্তরীণ শেয়ারড গার্ড ও `ReuniteError`।
- `examples/uds_agent.rs`: দৈর্ঘ্য-পূর্বসূচি ফ্রেমের সিমুলেটেড SSH Agent রিকোয়েস্ট-রেসপন্স ডেমো।

## ব্যবহারের উদাহরণ

নিচের সম্পূর্ণ চালনযোগ্য উদাহরণটি `examples/uds_agent.rs`-এর সাথে মিলে যায়, নিশ্চিত মেমরি ব্যাকএন্ডে চলে, প্রতিটি প্ল্যাটফর্মে অভিন্ন আচরণ:

```rust
//! Simulated SSH agent request and response over a Unix domain socket.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform. Every message is a `u32` big-endian length followed by
//! that many payload bytes, the framing a real agent uses.

use std::{error::Error, io, path::Path, rc::Rc};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{AsyncReadRent, AsyncWriteRent, DriverCfg};
use hio_uds::{UnixListener, UnixStream};

/// Length of the big-endian frame prefix.
const HEAD_LEN: usize = 4;

/// Payload of one simulated `SSH_AGENTC_SIGN_REQUEST`.
const REQUEST: &[u8] = b"sign this payload";

/// Local path of the simulated agent socket.
const AGENT_PATH: &str = "/tmp/hio_uds_agent_demo.sock";

/// Writes one length-prefixed frame.
async fn write_frame<S: AsyncWriteRent>(sink: &mut S, payload: &[u8]) -> io::Result<()> {
  let len = u32::try_from(payload.len()).expect("frame length fits u32");
  let mut framed = Vec::with_capacity(HEAD_LEN + payload.len());
  framed.extend_from_slice(&len.to_be_bytes());
  framed.extend_from_slice(payload);
  let (res, _buf) = sink.write_all(framed).await;
  res
}

/// Reads one length-prefixed frame.
async fn read_frame<S: AsyncReadRent>(src: &mut S) -> io::Result<Vec<u8>> {
  let (res, head) = src.read_exact(vec![0u8; HEAD_LEN]).await;
  res?;
  let len = usize::try_from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]))
    .expect("frame length fits usize");
  let (res, body) = src.read_exact(vec![0u8; len]).await;
  res?;
  Ok(body)
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // The path is bound once; the driver decides whether a stale entry may be
  // reclaimed, so a live agent is never replaced.
  let listener = UnixListener::bind(core.clone(), Path::new(AGENT_PATH))?;

  exec.block_on(async move {
    // The agent accepts one connection, answers the request and closes.
    let agent_task = spawn_local(async move {
      let mut agent = listener.accept().await?;
      let request = read_frame(&mut agent).await?;
      let mut response = vec![0x0e];
      response.extend_from_slice(&[0x42; 256]);
      write_frame(&mut agent, &response).await?;
      Ok::<_, io::Error>(request)
    });

    // The client connects and splits, so one direction writes while the other
    // reads the reply through the shared half.
    let client = UnixStream::connect(core, Path::new(AGENT_PATH)).await?;
    let (rd, wr) = client.into_split();
    let mut out = &wr;
    write_frame(&mut out, REQUEST).await?;
    let mut src = &rd;
    let response = read_frame(&mut src).await?;

    let request = agent_task.await??;
    assert_eq!(request, REQUEST);
    assert_eq!(response.len(), 257);
    println!("agent answered {} bytes", response.len());
    Ok::<(), io::Error>(())
  })?;
  Ok(())
}
```

## ডিজাইন পটভূমি

লোকাল স্ট্রিমের নেটওয়ার্ক ঠিকানা নেই, শুধু একটি পাথ আছে। ঠিকানা এককভাবে `Path`-এ পরিণত করার পর, কলারকে ডেসক্রিপ্টর টাইপ, `sockaddr_un`-এর এনকোডিং পদ্ধতি বা প্ল্যাটফর্ম ধ্রুবক জানতে হয় না; বাইন্ডিং, লিসেনিং, অ্যাকসেপ্ট ও সংযোগ সবই `UdsDriver`-এর ওপর ন্যস্ত, তাই crate-এ কোনো প্ল্যাটফর্ম-কন্ডিশনাল কম্পাইল নেই।

পুরনো পাথের সেন্টিক্স ড্রাইভারের ওপর ন্যস্ত, কারণ শুধু ড্রাইভারই প্ল্যাটফর্মের বাইন্ডিং ব্যর্থতার কারণ জানে। macOS ও Linux একটি প্রোব সংযোগ দিয়ে «কেউ শুনছে না» ও «ফাইল এখনও ব্যবহৃত হচ্ছে» পৃথক করতে পারে, Windows-এর `AF_UNIX` নিয়ম আবার ভিন্ন; `hio_uds` নিজে `remove_file` করলে লিসেনিং পাথ বা অন্য কোনো ফাইল মুছে ফেলার ঝুঁকি থাকে।

বন্ধ রৈখিক। স্পষ্ট `close().await` ড্রাইভার সম্পন্ন হওয়া পর্যন্ত অপেক্ষা করে এবং ত্রুটি ফেরত দেয়; ডিসপোজিশন `sock_drop`-এর মাধ্যমে কলিং থ্রেডে শূন্য অ্যালোকেশনে সিঙ্ক্রোনাসভাবে হ্যান্ডেল মুক্তি দেয়, এক্সিকিউটরের উপর নির্ভর করে না, দুই পথই ডেস্ক্রিপ্টর লিক করে না। বিভাজন শুধু সিংগল কোরের মধ্যে: বোরো অর্ধেক মাত্র দুটি শেয়ার্ড রেফারেন্স; অ্যাকাউন্টরি অর্ধেক `Rc` দিয়ে একই গার্ড শেয়ার করে, শেষ অর্ধেকের ডিসপোজিশনে সিঙ্ক্রোনাস মুক্তি দেয়। পড়া ও লেখা দিক পৃথক, তবে রেডি লেভেলে প্রতি দিকে মাত্র একজন অপেক্ষাকারী থাকে, দুটি টাস্ক একই দিকের জন্য সমবেত অপেক্ষা করতে পারে না।
