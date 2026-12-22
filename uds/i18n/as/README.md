[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio-ৰ Unix ডমেইন স'কেট লেয়ৰ। ই [hio_trait](https://docs.rs/hio_trait) ৰ `UdsDriver` পথ ইন্টাৰফেছৰ ওপৰত সংযুক্ত ষ্ট্ৰিম, লিচনাৰ আৰু পঢ়া-লিখা আধা প্ৰদান কৰে, একেটা মেছিনত স্থানীয় IPC, SSH Agent আদিত যোগাযোগকে একক কোৰ ইভেন্ট লুপত সামৰি লয়।

ইন্টাৰফেছে কেৱল `Path` স্বীকৰ কৰে, ডেস্ক্ৰিপ্টাৰ প্ৰকাৰ, ঠিকনা সংৰূপ বা প্লেটফৰ্ম ধ্ৰুৱক নিপ্ৰকাশ কৰে; নিম্নতলীয়া সক্ষমতা সকলো ড্ৰাইভাৰলৈ সমৰ্পণ কৰা, ক্ৰেটত কোনো প্লেটফৰ্ম চৰ্তসাপেক্ষ কম্পাইল নাই, আৰু TCP, UDP, DNS, ফাইল বা সিংক'ৰন পেকেজৰ ওপৰত নিৰ্ভৰ নাই।

হেণ্ডল মালিকত্ব অনুসৰি পৰিচালিত: `connect`, `accept` আৰু `accept_unbound` ৰেজিষ্টাৰড বা অ-ৰেজিষ্টাৰড হেণ্ডল পৰিবেশন কৰে, `close().await` ৰে ড্ৰাইভাৰে বন্ধ সম্পূৰ্ণ কৰাৰ পৰ্যন্ত অপেক্যা কৰি ত্ৰুটি ঘূৰাই দিয়ে, আৰু ডিষ্টৰক্টৰে `sock_drop` ৰে কলিং থ্ৰেডত শূন্য-অলাকেশন সিংক'ৰন মুক্ত কৰে। বিভাজন কৰা দুটা আধা এটােই গাৰ্ড ভাগ কৰে, আটাইতকৈ শেষ আধা ডিষ্টৰক্ট হোৱাৰেই সংযোগ বন্ধ হয়, গতিকে এটমািক গণনা বা লকৰ প্ৰয়োজন নাই।

## মূল বৈশিষ্ট্য

- পথ বন্ধ আৰু পুৰনো পথ: `UnixListener::bind` আৰু `bind_with_backlog` ৰে কেৱল পথ `UdsDriver::uds_bind` লৈ পঠিয়ায়। পুৰনো প্ৰৱেশীৰ পুনৰুদ্ধাৰ সম্ভৱনে ড্ৰাইভাৰে স্থিৰায়, এই পেকেজকৈ কটাতে অন্ধকৈ ফাইল মচায় নাই, গতিকে লিচনিং স'কেট বা বেৰাজি ফাইল ওপৰত লিখিব নোৱাৰে।
- দুই ধৰণৰ এক্সিপ্ট লুপ: `accept_unbound` ৰে অ-ৰেজিষ্টাৰড হেণ্ডল ঘূৰাই দিয়ে, কলৰে এই কোৰত গ্ৰহণ কৰিব পাৰে, বা প্ৰথমে প্লেচমেণ্ট নীতিলৈ দিব পাৰে; `accept` ৰে এই কোৰত গ্ৰহণ কৰে; `serve` ৰে ঠাইতে ক্ৰমিকভাৱে সংযোগ প্ৰতিকাৰ্য কৰে; `serve_concurrent` ৰে প্ৰতিটো সংযোগৰ বাবে এটা কোৰ টাস্ক উপজাতি কৰে, মন্থৰ প্ৰসেসাৰে এক্সিপ্ট লুপ ধৰি ৰাখে নাই।
- ব'ৰ' আৰু মালিকত্ব বিভাজন: `split` ৰে `ReadHalf` আৰু `WriteHalf` ব'ৰ' কৰি দিয়ে, অলাকেশন নহয়, ৰিফাৰেন্স গণনা বৃদ্ধি নহয়; `into_split` ৰে দুটা আধা পৰিবেশন কৰে যিবোৰ প্ৰতিটোৱেই ভাগ কৰা গাৰ্ড ধাৰ্য কৰে, পঢ়া আৰু লিখা দুটা টাস্কত একেলগে চলিব পাৰে, হেণ্ডল শেষ আধা ডিষ্টৰক্ট হোৱাৰেই বন্ধ হয়। `OwnedReadHalf::reunite` ৰে একে ষ্ট্ৰিমৰ দুটা আধাক পুনৰ `UnixStream` ত সংযোগ কৰে, ষ্ট্ৰিম-পাৰী জোঁট `ReuniteError` ৰে দুটা আধা সৈতে ঘূৰাই দিয়ে।
- ঐচ্ছিক হেণ্ডল প্ৰেৰণ: ড্ৰাইভাৰে `UdsHandlePassDriver` প্ৰয়োগ কৰিলে, `send_with_handle` আৰু `recv_with_handle` ৰে এটা মেছেজত এটমািকভাৱে নেন্টিভ ডেস্ক্ৰিপ্টাৰ পঠিয়াই-গ্ৰহণ কৰে, খোলা ফাইল বা স'কেটকে একেমেছিনৰ প্ৰক্ৰিয়ালৈ দিবলৈ।

## মডুল গঠন

- `src/lib.rs` : মডুল প্ৰকাৰণ আৰু ক্ৰেট মূল পুনঃ-প্ৰতিপলন।
- `src/error.rs` : `UdsError` ৰ বিফল শাখা `Net`, `Io`, `Closed`, আৰু `std::io::Error` লৈ ৰূপান্তৰ।
- `src/stream.rs` : `UnixStream`, সংযোগ আৰু গ্ৰহণ, বন্ধ, হেণ্ডল প্ৰেৰণ, আৰু ডিষ্টৰক্টৰণত সিংক'ৰন হেণ্ডল মুক্তকৰণ।
- `src/listener.rs` : `UnixListener`, `DEFAULT_BACKLOG` আৰু দুই ধৰণৰ এক্সিপ্ট লুপ।
- `src/split.rs` : `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ভিতৰৰ ভাগ কৰা গাৰ্ড আৰু `ReuniteError`।
- `examples/uds_agent.rs` : দৈৰ্ঘ্য-উপশীৰ্ষ ফ্ৰেমৰ সিমুলেটেড SSH Agent অনুৰোধ-উত্তৰ প্ৰদৰ্শন।

## ব্যৱহাৰ উদাহৰণ

তলৰ সম্পূৰ্ণ চলাই-দেখিবলগীয়া উদাহৰণটো `examples/uds_agent.rs` সৈতে পৰমিত, নিৰ্ণায়ক মেমৰীৰি বেকএন্ডত চলে, সকলো প্লেটফৰ্মত একেভাৱে আচৰণ কৰে:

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

## নিৰ্মাণ পটভূমি

স্থানীয় ষ্ট্ৰিমৰ নেটৱাৰ্ক ঠিকনা নাই, কেৱল এটা পথ আছে। ঠিকনাক `Path` ৰত এককভাৱে ৰাখিলে, কলৰে ডেস্ক্ৰিপ্টাৰ প্ৰকাৰ, `sockaddr_un` ৰ এনক'ডিং উপায় বা প্লেটফৰ্ম ধ্ৰুৱক জানিবৰ প্ৰয়োজন নাই; বন্ধ, লিচনিং, এক্সিপ্ট আৰু সংযোগ সকলো `UdsDriver` ত পৰে, ক্ৰেটত সেয়ে প্লেটফৰ্ম চৰ্তসাপেক্ষ কম্পাইল নাই।

পুৰনো পথৰ অৰ্থ ড্ৰাইভাৰৰ ওপৰত এৰা, কাৰণ কেৱল ড্ৰাইভাৰেই এই প্লেটফৰ্মৰ বন্ধ বিফলৰ কাৰণ জানে। macOS আৰু Linux ৰে প্ৰথমে এটা প্ৰ'ব চংগেচন ব্যৱহাৰ কৰি "কাৰো লিচনিং নাই" আৰু "ফাইল অৱতৰণ ব্যৱহাৰত আছে" বচল কৰিব পাৰে, Windows ৰ `AF_UNIX` নীতি আকৌ বেলেগ; `hio_uds` ৰে নিজৰে `remove_file` কৰিলে লিচনিং পথ বা বেৰাজি ফাইল মচি পেলাব পাৰে।

বন্ধ ৰৈখিক। স্পষ্ট `close().await` ৰে ড্ৰাইভাৰে সম্পূৰ্ণ কৰাৰ পৰ্যন্ত অপেক্যা কৰি ত্ৰুটি ঘূৰাই দিয়ে; ডিষ্টৰক্টৰে `sock_drop` ৰে কলিং থ্ৰেডত শূন্য-অলাকেশন সিংক'ৰন হেণ্ডল মুক্ত কৰে, এজেকুটাৰৰ ওপৰত নিৰ্ভৰ নকৰে, দুইটো পথতেই ডেস্ক্ৰিপ্টাৰ লিক নহয়। বিভাজন কেৱল একক কোৰত হয়: ব'ৰ' আধা কেৱল দুটা ভাগ কৰা ৰিফাৰেন্স; মালিকত্ব আধাৰে `Rc` ৰে এটা গাৰ্ড ভাগ কৰে, শেষ আধা ডিষ্টৰক্ট হ'লে সিংক'ৰন মুক্ত হয়। পঢ়া, লিখা দিশ প্ৰতিটো স্বাধীন, কিন্তু ৰেডি লেয়াৰত প্ৰতি দিশত কেৱল এটা ৰেণ্টাৰ ৰখা হয়, দুটা টাসকে একে দিশত একেলগে অপেক্যা কৰিব নোৱাৰে।
