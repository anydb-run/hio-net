[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio نىڭ Unix دۆمېن سوكتى قاتلىقى. ئۇ [hio_trait](https://docs.rs/hio_trait) نىڭ `UdsDriver` يول ئارائۈزىسى ئۈستىدە باغلانغان ئېقىم، دۆۋەتچى ۋە ئوقۇش/يېزىش يېرىملىرىنى تەمىنلەيدۇ؛ يەرلىك IPC، SSH Agent قاتارلىق بىر ئۈسكۈنە ئىچىدىكى ئالاقە ۋەزىپىلىرىنى يەككە ئۆزەك ۋاقىيلىق دەۋرىگە بىرلەشتۈرىدۇ.

ئارائۈزى پەقەت `Path` نى تونۇيدۇ؛ تەسۋىرى تۈرى، ئادىرس قۇرۇلمىسى ياكى سۇپا تۇراقلىق قىممىتىنى سىرتقا كۆرسەتمەيدۇ؛ ئاستى قاتلام ئىقتىدارلىرىنىڭ ھەممىسى ھەيدىگۈچكە ۋەكىلەت قىلىنغان، crate ئىچىدە بىر قۇر سۇپا-شارتلىق تەرجىمە يوق، TCP، UDP، DNS، ھۆججەت ياكى sync پاكېتىغا ئىشارە يوق.

دەسلىكلەر ئىگىلىك بويىچە باشقۇرۇلىدۇ: `connect`، `accept` ۋە `accept_unbound` تىزىملىتىلغان ياكى تېخى تىزىملىتىلمىغان دەسلىكلەرنى سىلەپ تاپشۇرىدۇ، `close().await` ھەيدەپ قىلغۇچنىڭ تاقاشنى تاماملىشىنى كۈتۈپ خاتالىق قايتۇرىدۇ، يېيىلما بولسا `sock_drop` ئارقىلىق چاقىرىش تىتىقىدا نۆل ئۈلۈش سىنگخرون بويىچە ئاجىتىدۇ. بۆلۈنگەن ئىككى يېرىم بىر ساقچىنى ئورتاق ئىشلىتىدۇ، ئاخىرقى يېرىم يېيىلگەندىلا ئالاقى تاقىلىدۇ، شۇڭا ئاتوم ساناق ياكى قۇلۇپ تەلەپ قىلىنمايدۇ.

## نۇقتىلىق ئالاھىدىلىكلەر

- يول باغلىنىش ۋە كېڭەك يول: `UnixListener::bind` ۋە `bind_with_backlog` پەقەت يولنى `UdsDriver::uds_bind` گە ئۆتكۈزىدۇ. كېڭەك خاتىرىلەرنىڭ قايتا ئېلىشقا بولىدىغانلىقىنى ھەيدىگۈچ قارار قىلىدۇ؛ بۇ پاكېت ھەرگىز تەپسىلىسىز ھۆججەت ئۆچۈرمەيدۇ، شۇڭا دۆۋەتۈۋاتقان سوكتى ياكى ئۇۋال ھۆججەتنى ئۈستىدە يېزىپ تۇتقۇزمايدۇ.
- ئىككى خىل قوبۇل دەۋرى: `accept_unbound` تىزىملانمىغان ساقلىغۇچ قايتۇرىدۇ، چاقىرىغۇچى ھازىرقى ئۆزەكتە قوبۇل قىلالايدۇ ياكى ئالدى بىلەن ئورۇنلاشتۇرۇش ستراتېگىيەسىگە بېرەلەيدۇ؛ `accept` ھازىرقى ئۆزەكتە قوبۇل قىلىدۇ؛ `serve` ئورۇندا تەرتىپ بويىچە ئالاقە بىرلىرىنى ھەل قىلىدۇ؛ `serve_concurrent` ھەر بىر ئالاقە ئۈچۈن ھازىرقى ئۆزەكتە بىر ۋەزىپە قوزغايدۇ، ئاستى ھەل قىلغۇچىلار قوبۇل دەۋرىنى تۇتقۇزمايدۇ.
- قارىمۇ-قارامۇق ۋە مالىيەت بۆلۈش: `split` `ReadHalf` ۋە `WriteHalf` نى قارىمۇ-قارامۇق ھالدا ئۆتكۈزىدۇ، بىرلىك ئايرىش ياكى ئىشارە سانىنى ئاشقۇزمەيدۇ؛ `into_split` ئىككى مالىيەت يېرىملىقىنى ھەر بىرى ئورتاق ساقچىنى ھۆرگەن ھالدا ئۆتكۈزىدۇ، ئوقۇش ۋە يېزىش ئىككى ۋەزىپىدە تەڭ ۋاقىتتا داۋاملاشتۇرۇلىدۇ، ساقلىغۇچ ئاخىرقى يېرىملىق drop بولغاندا تۈپ بۇلىنىدۇ. `OwnedReadHalf::reunite` بىر ئېقىمنىڭ ئىككى يېرىملىقىنى قايتا `UnixStream` غا بىرلەشتۈرىدۇ، ئېقىملار ئارىسىدىكى جۈپلەش ئىككى يېرىملىقى بار `ReuniteError` قايتۇرىدۇ.
- ئارزىلما ساقلىغۇچ تاپشۇرۇش: ھەيدىگۈچ `UdsHandlePassDriver` نى ئورۇندىغان بولسا، `send_with_handle` ۋە `recv_with_handle` بىر خەۋەر ئىچىدە تۇغما تەسۋىرىنى ئاتوملۇق ھالدا ئەۋەتىش/قىزىشىدۇ؛ بۇ ئېچىلغان ھۆججەت ياكى سوكتىنى بىر ئۈسكۈنە پروتسىپلىرىغا تاپشۇرۇشتا ئىشلىتىلىدۇ.

## مودۇل قۇرۇلمىسى

- `src/lib.rs`：مودۇل ئېلانلىرى ۋە crate تۈپىدىكى قايتا-ئېلانلىرى.
- `src/error.rs`：`UdsError` نىڭ مەغلۇب بۆلەكلىرى `Net`، `Io`، `Closed` ۋە `std::io::Error` غا ئالماشتۇرۇش.
- `src/stream.rs`: `UnixStream`، ئۇلىنىش ۋە تاپشۇرۇۋېلىش، تاقاش، دەسلىك تاپشۇرۇش، ۋە يېيىلگەندە سىنگخرون دەسلىك ئاجىتىش.
- `src/listener.rs`：`UnixListener`، `DEFAULT_BACKLOG` ۋە ئىككى خىل قوبۇل دەۋرى.
- `src/split.rs`：`ReadHalf`، `WriteHalf`، `OwnedReadHalf`، `OwnedWriteHalf`، ئىچكى ئورتاق ساقچى ۋە `ReuniteError`.
- `examples/uds_agent.rs`：ئۇزۇنلۇق ئالدى قوشۇمچىلىق رامكىلىق مىسالى SSH Agent تەلەپ-جاۋاب كۆرسىتىشى.

## ئىشلىتىش مىساللىرى

تۆۋەندىكى تولۇق ئىجرا قىلىدىغان مىسال `examples/uds_agent.rs` كە ماس كېلىدۇ؛ بېكىتىلگەن ھوش يېتەكچىسى ئۈستىدە ئىجرا بولىدۇ، بارلىق سۇپىلاردا ئوخشاش كۆرسىتىلىدۇ:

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

## لايىھىلەش ئارقا كۆرۈنۈشى

يەرلىك ئېقىملارنىڭ تور ئادىرىسى يوق، پەقەت بىر يول بار. ئادىرسنى بىرلىكتە `Path` قىلىپ بىرلەشتۈرگەندىن كېيىن، چاقىرىغۇچى تەسۋىرى تۈرى، `sockaddr_un` كودلاش ئۇسۇلى ياكى سۇپا تۇراقلىق قىممىتىنى بىلىشى كېرەك ئەمەس؛ باغلىنىش، دۆۋەتىش، قوبۇل قىلىش ۋە ئالاقە قۇرۇش بارلىقى `UdsDriver` غا تۈشىدۇ، شۇڭا crate ئىچىدە سۇپا-شارتلىق تەرجىمە يوق.

كېڭەك يولنىڭ مەنىسىنى ھەيدىگۈچكە ۋەكىلەت قىلىش سەۋەبى، پەقەت ھەيدىگۈچلا بۇ سۇپىنىڭ باغلىنىش مەغلۇب سەۋەبىنى بىلىدۇ. macOS بىلەن Linux دە ئالدى بىلەن بىر تەكشۈرۈش باغلىنىشى ئارقىلىق «ھېچكىم دۆۋەتمەۋاتقان» بىلەن «ھۆججەت يەنىلا ئىشلىتىلىۋاتقان» نى پەرقلەندۈرۈش مۈمكىن؛ Windows نىڭ `AF_UNIX` قائىدىلىرىمۇ پەرقلىق؛ ئەگەر `hio_uds` ئۆزى `remove_file` قىلسا، دۆۋەتۈۋاتقان يول ياكى ئۇۋال ھۆججەتنى ئۆچۈرۈۋەتمۇشلىرى بار.

تاقاش سىزىقلىق. ئېنىق `close().await` ھەيدەپ قىلغۇچ تاماملانغاندىن كېيىن خاتالىق قايتۇرىدۇ؛ يېيىلما `sock_drop` ئارقىلىق چاقىرىش تىتىقىدا نۆل ئۈلۈش سىنگخرون بويىچە دەسلىكنى ئاجىتىدۇ، ئىجراچىغا تايانمايدۇ، ئىككى يولدا بولسىمۇ تەسۋىرلىگۈچ سىزىلمايدۇ. بۆلۈش پەقەت بىر يادرودا بولىدۇ: قارىماق يېرىم پەقەت ئىككى ئورتاق سۈرئەت بولۇپ، ئىگىلىك يېرىم `Rc` ئارقىلىق بىر ساقچىنى ئورتاق ئىشلىتىدۇ، ئاخىرقى يېرىم يېيىلگەندە سىنگخرون ئاجىتىدۇ. ئوقۇش، يېزىش يۆنىلىشلىرى ھەر بىرى مۇستەقىل، لېكىن تەييار قاتلام ھەر يۆنىلىشتە بىردىن كۈتۈپ تۇرغۇچى قالدۇرىدۇ، ئىككى ۋەزىپە بىر يۆنىلىشنى بىرۋاقلا كۈتمەيدۇ.
