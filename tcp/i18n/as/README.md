[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio ৰ TCP তৰ। ই [hio_net](https://docs.rs/hio_net) ৰ সকেট ভিত্তিৰ ওপৰত ৰৈখিক সকেট বিল্ডাৰ, লিষ্টেনাৰ, সংযুক্ত ষ্ট্ৰিম আৰু বিভক্ত অৰ্ধাংশ প্ৰদান কৰে, বাইন্ডিং, সংযোগ, প্ৰাপ্তি আৰু প্ৰেৰণ কৰা এক-মনৰাৰ্ড ইভেণ্ট লুপত অন্তৰ্ভুক্ত কৰে।

ইন্টাৰফেছ মালিকীয়তাৰ ওপৰত নিৰ্মিত: কনফিগাৰেচন পদ্ধতিয়ে বিল্ডাৰ খালী কৰি ঘূৰাই আনে, `bind`, `listen`, `connect` by-value ৰে হেণ্ডেল পৰিবহণ কৰে, বিভক্ত দুটা অৰ্ধাংশে একেটা ডেস্ক্ৰিপ্টাৰ ভাগ কৰে আৰু আটাইতকৈ পিছৰ অৰ্ধাংশ ধ্বংস হ'লে সংযোগ বন্ধ কৰে। সেয়ে একেটা সকেট দুবাৰে পঞ্জীয়ন নহয়, অৰ্ধাংশৰ মাজত কোনো এটমিক গণনা বা তিৰ প্ৰয়োজন নহয়।

বন্ধ কৰাৰ দুটা পথ আছে: স্পষ্ট `close().await`-এ ড্ৰাইভাৰৰ সম্পূৰ্ণতালৈ অগ্ৰাহী হৈ বন্ধৰ ত্ৰুটি উলিয়া আনে, আৰু বিনশ্নত `sock_drop` ৰ জৰিয়তে মুখ্য থ্ৰীডত কোনো মেম'ৰী প্ৰদান নকৰাকৈ সংক্ৰিয়ভাৱে হেণ্ডল মুক্ত কৰা হয়, ইভেণ্ট লুপ ব্লক নকৰে।

## প্ৰধান বৈশিষ্ট্য

- ছাৰ্ট-পাঞ্চিং পুনৰ্ব্যৱহাৰ বন্ধন: `TcpSock`-এ `set_reuse_addr`, `set_reuse_port` ব্যৱহাৰ কৰি পুনৰ্ব্যৱহাৰ বিকল্প নিৰ্ধাৰণ কৰে, `bind`-এ স্থানীয় ঠিকান খুলি বন্ধন কৰে, `connect`-এ ইতিমধ্যে বন্ধন কৰা হেণ্ডলত প্ৰত্যক্ষ সংযোগ কৰে, স্থানীয় প'ৰ্ট সংযোগৰ আগতে আৰু পিছত একেই থাকে। বন্ধন নকৰিলে, `connect`-এ সম্ভাৱ্য ঠিকান অনুসৰি প্ৰতিটো নতুন হেণ্ডল ক্ৰমে খুলে, ব্যৰ্থ হোৱাটো আগতে সংক্ৰিয়ভাৱে মুক্ত কৰি ততৰতকো চেষ্টা কৰে; `connect_with`-এ প্ৰথম পেইল'ড হেণ্ডশেকৰ সৈতে বাহিৰাৰ পৰা লৈ যায়, আৰু সকলো ব্যৰ্থ পথত বফাৰ গতিৱাদ কৰে।
- দু-মোড লিষ্টেনিং: `TcpListener::bind_reused`-এ ষ্ট্ৰী আৰু পৰ্ট দুয়োটা ৰিইউজ একে সময়তে সূচনা কৰে, বহু মনৰাৰ্ডে একেটা ষ্ট্ৰীত বাইন্ড কৰিব পাৰে, কেনেলে নতুন সংযোগকে প্ৰতিটোৰ কুইলৈ বিতৰণ কৰে; `TcpListener::bind`-এ কেৱল ষ্ট্ৰী ৰিইউজ সূচনা কৰে, পুনৰ সূচনা কৰা ছাৰ্ভাৰে মূল পৰ্ট পুনৰ প্ৰাপ্ত কৰিব পাৰে। `accept_unbound`-এ পঞ্জীয়ন নকৰা হেণ্ডেল ঘূৰাই আনে, `accept`-এ ইয়াৰ মনৰাৰ্ডত গ্ৰহণ কৰে, `serve`-এ স্পৰ্শকৰে ক্ৰমিক প্ৰসৰণ কৰে, `serve_concurrent`-এ প্ৰতিটো সংযোগৰ বাবে মনৰাৰ্ডৰ এটা টাচক উৎপন্ন কৰে। `mesh` ফিচাৰ সূচনা কৰিলে, `serve_dispatch`-এ বাইন্ড নকৰা হেণ্ডেল `SockCorePort`-লৈ প্ৰেৰণ কৰে, প্ৰতিস্থাপন নীতিয়ে ইয়াক সৰ্বনিম্ন পৰিশোধৰ কামৰ মনৰাৰ্ডলৈ পঠিয়ায়।
- সৰল ষ্ট্ৰিম আৰু প্ৰশাসিত প্ৰাপ্তি: `TcpStream`-এ নিন্দাকৈতে কেনেল বফাৰ ধৰা নৰাখে, হেণ্ডেল, ভাগ কৰা ড্ৰাইভাৰ আৰু পুল মালিক প্ৰাণী, আৰু এটা বিৰুপ প্ৰাপ্তি খিৰিকি ১২৮ বাইটৰ তলৰ অৱস্থাত সোমায়। `recv_managed`-এ ড্ৰাইভাৰ পুলৰ পৰা ব্লক ধৰে, `AsyncReadManaged::fill_buf` আৰু `consume`-এ সক্ৰিয়ভাৱে সেই ব্লকত পঢ়ে, খিৰিকি খালী হ'লেই উলিওৱা হয়।
- প্ৰয়োজন অনুসৰি জেৰ-ক'পি লিখা: `AsyncWriteRent::write` সদাৰু সাধাৰণ প্ৰেৰ্ণ পথৰে যায়; `write_zc`-এ স্পষ্টভাৱে জেৰ-ক'পি নিৰ্বাচন কৰে, পেইল'ডে `SEND_ZC_THRESHOLD` (4096 বাইট) ত স্পৰশ কৰিলে ড্ৰাইভাৰৰ জেৰ-ক'পি প্ৰেৰ্ণলৈ প্ৰেৰণ কৰে, সৰু পেইল'ড অৱশ্যে কোৰ্নেললৈ কপি কৰা হয়, সৰু ফ্ৰেমৰ বাবে পঞ্জীয়ন আৰু সম্পূৰ্ণতাই কলব্যাকৰ খৰচ বন্ধ কৰিবলৈ।
- শূন্য-এটমিক দ্বৈত অৰ্ধাংশ পূৰ্ণ-দুইওকৰি: `split`-এ `ReadHalf` আৰু `WriteHalf` ধৰি আনে, বিভাজন নকৰে আৰু প্ৰাপ্তি গণনা বৃদ্ধি নকৰে; `into_split`-এ দুটা স্বতন্ত্ৰ অৰ্ধাংশ প্ৰদান কৰে যিয়ে প্ৰতিটোৱেই ভাগ কৰা গাৰ্ড ধৰে, পঢ়া আৰু লেখা একেলগে চলাব পাৰি, হেণ্ডেল আটাইতকৈ পিছৰ অৰ্ধাংশ ধ্বংস হ'লে বন্ধ কৰে। `OwnedReadHalf::reunite`-এ একেটা ষ্ট্ৰিমৰ দুটা অৰ্ধাংশক `TcpStream`-লৈ ঘূৰাই আনে, আৰু প্ৰাপ্ত নোহোৱা প্ৰাপ্তি খিৰিকি লৈ যায়; বহু-ষ্ট্ৰিম যোজাইত দুটা অৰ্ধাংশৰে `ReuniteError` ঘূৰাই আনে।

## ফিচাৰ গেটিং

| ফিচাৰ     | অৱস্থা   | ক্ৰিয়া                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| মূল নিৰ্মাণ | কোনো ফিচাৰ নাই | স্থানীয় বাইন্ডিং, সংযোগ, লিষ্টেনিং, বিভাজন আৰু প্ৰাপ্তি-প্ৰেৰণ, [hio_mesh](https://docs.rs/hio_mesh) ৰ ওপৰত নিৰ্ভৰ নকৰে                          |
| `mesh`   | আনুগুণিক নহয় | `TcpListener::serve_dispatch` আৰু `TcpError::Mesh` যোগ কৰে, [hio_mesh](https://docs.rs/hio_mesh) নিৰ্ভৰশীলতা অনন্য কৰে |

## মডিউল গঠন

- `src/lib.rs`: মডিউল প্ৰবণ আৰু ক্ৰেট মূল পুনৰ-প্ৰেৰণ।
- `src/error.rs`: `TcpError` ৰ ব্যৰ্থ শাখা `Net`, `Io`, `Closed`, `ManagedPending` আৰু `Mesh`, আৰু `std::io::Error`-লৈ ৰূপান্তৰ।
- `src/sock.rs`: `TcpSock` বিল্ডাৰ আৰু বাইন্ডিং, সংযোগ প্ৰবাহ।
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` আৰু তিনিটা গ্ৰহণ চক্ৰ।
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, প্ৰশাসিত প্ৰাপ্তি খিৰিকি আৰু আনুগুণিক প্ৰেৰণ।
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ভিতৰৰ ভাগ কৰা গাৰ্ড আৰু `ReuniteError`।
- `examples/tcp_echo.rs`: ৰিইউজ লিষ্টেনিং, পাঞ্চড-হোল বাইন্ডিং, বিভক্ত অৰ্ধাংশ ইক' এণ্ড প্ৰশাসিত পঢ়াৰ পূৰ্ণ প্ৰদৰ্শন।

## ব্যৱহাৰৰ উদাহৰণ

তলত দিয়া পূৰ্ণ ৰনযোগ্য উদাহৰণ `examples/tcp_echo.rs`-ৰ সৈতে মিলে:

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

## নকশাৰ পটভূমি

ডেস্ক্ৰিপ্টাৰ এবাৰহে পঞ্জীয়ন কৰিব পাৰি, এই সীমাৱদ্ধই ইন্টাৰফেছৰ ৰূপ নিৰ্ধাৰণ কৰে। `TcpSock` ৰ `bind`-এ ইয়াক খালী কৰি ঘূৰাই আনে, ইতিমধ্যে বাইন্ড হৈ থকা মূল্য পুনৰ বাইন্ড কৰিলে `InvalidInput` পাব; `listen` আৰু `connect`-এ by-value ৰে হেণ্ডেল লয়, পৰিপন্থীয়ে পৰিপন্থ কৰাৰ পিছত প্ৰয়োগ কৰিব নোৱাৰে। পাঞ্চ কৰিবলৈ প্ৰয়োজনীয় তিনিটা পদক্ষেপ ৰিইউজ বিকল্প, স্থানীয় ষ্ট্ৰী বাইন্ডিং, পৰিপন্থী সংযোগ হিচাপে স্থিৰীকৃত।

লিষ্টেনাৰে একেটা ষ্ট্ৰীত বাইন্ড কৰিলে, কেনেলে নতুন সংযোগকে বেলেগ কুইলৈ বিতৰণ কৰে, মনৰাৰ্ড-মাজৰ ভাগ কৰাই কোনো তথ্য পৰিবাহিত নকৰে। `accept_unbound`-এ পঞ্জীয়ন নকৰা হেণ্ডেল ঘূৰাই আনে, প্ৰতিস্থাপন নীতিয়ে কোনো মনৰাৰ্ডত গ্ৰহণ কৰাৰ আগতেই লক্ষ্য ষ্ট্ৰী দেখিব পাৰে; `serve_dispatch`-এ হেণ্ডেলক স্পৰ্শকৰে কামৰ মনৰাৰ্ডলৈ প্ৰেৰণ কৰে, প্ৰথমে গ্ৰহণ মনৰাৰ্ডত পঞ্জীয়ন কৰি পিছলৈ স্থানান্তৰ কৰাৰ ৰাউণ্ড-ট্ৰিপ সঞ্চয় কৰে।

প্ৰবাহে কোৰ্নেল বফাৰক প্ৰকৃততে প্ৰয়োজন হোৱালৈকে ৰাখে। মেণেজ'ৰ্ড গ্ৰহণে প'ল ব্ল'কৰে এটা পাঠন বহন কৰে, উইণ্ড' খৰচ কৰাৰ পিছত দ্ৰুতগতিত গতিৱাদ কৰে, বেক'ৰে চামিট্ট কনেকচ্যন ব্ল'ক নধৰে; সাধাৰণ পাঠনে ডেৱাৰ বফাৰৰ বহন অবলম্বন কৰে। জেৰ-ক'পি প্ৰেৰ্ণে মেম'ৰী পঞ্জীয়ন আৰু সম্পূৰ্ণতাৰ অগ্ৰাহী হ'বলগা, স্থিৰ খৰচ সৰু পেইল'ডত পৰিলে লাভদায়ক নহয়, সেয়ে `write_zc`-এ `SEND_ZC_THRESHOLD` অনুসৰি জেৰ-ক'পি আৰু কপিৰ মাজত সূচনা কৰে; `AsyncWriteRent::write` এই সূচনাত অংশ নগ'ৰে, সদাৰু সাধাৰণ প্ৰেৰ্ণলৈ যায়।

বিভাজন কেৱল একক কোৰ্নেলতহে সংঘটিত হয়। বহন কৰা অৰ্ধাংশে ৰিফাৰেন্স ৰাইটং ৰখা নাই; মালিকানা অৰ্ধাংশে `Rc` ৰে এটা গাৰ্ড ভাগ কৰে, শেষ অৰ্ধাংশ বিনশ্ন কৰিলে সংক্ৰিয়ভাৱে মুক্ত কৰে। পঢ়া, লিখা দিশ প্ৰতিটো স্বাধীন, কিন্তু প্ৰস্তুত স্তৰত প্ৰতিটো দিশত কেৱল এজন প্ৰতীক্ষক ৰখা হয়, দুটা টাৰ্ফ একে দিশত একেলগে প্ৰতীক্ষা নকৰে। গাৰ্ডে `sock_drop` ৰ জৰিয়তে ডেৱাৰ থ্ৰীডত সংক্ৰিয়ভাৱে হেণ্ডল মুক্ত কৰে, টাৰ্ফ প্ৰদান নকৰে, এক্সিকুটাৰত নিৰ্ভৰ নকৰে, আৰু সঁচিও নহয়।
