[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

قەتەی سۆکێتی ڕووی ئونیکسی hio. لەسەر ڕووکارە ڕێچەکی `UdsDriver` ی [hio_trait](https://docs.rs/hio_trait) دا، ڕوودانی پەیوەستکراو، گوێگر و نیوەی خوێندنەوە/نووسین پیشان دەدات، و پەیوەندییە ناوخۆییەکانی وەک IPC و SSH Agent ڕاکێشانیان دەکاتە چرخەی ڕوودانی یەک-کرێ.

ڕووکار تەنها `Path` دەناسێت، جۆری ڕەوتەر، پێکهاتەی ناونیشان یان ناسنامەی پلاتفۆرم بەردەست ناکات؛ هەموو توانای بنەڕەتی بۆ درایڤر دەستڕاوەستاوە، تەنیا ڕیزێکی کۆمپایلکردنی شەرتی پلاتفۆرم لە crateەکەدا نییە، و بەرەوەستوونی بە TCP، UDP، DNS، فایل یان پاکێجی هاوکاتی نییە.

تۆمەرەکان بە مافی خاوەنەیی بەڕێوە دەچن: `connect`، `accept` و `accept_unbound` تۆمەری تۆمارکراو یان تۆمارنەکراو دەدەنەوە، `close().await` چاوەڕێی تەواوبوونی داخستنی درایڤر دەکات و هەڵە دەگەڕێنێتەوە، ڕادان بە `sock_drop` لە هێڵی ڕاوێژکەر بەبێ دابەشکردن بە شێوەیەکی هاوکات تۆمەری ڕەوان دەکات. دوو نیوەی جیابووەکە پاسەوانێکی هاوبەشیان هەیە، پەیوەندی تەنیا کاتێک کە دوایین نیوە ڕادگیرێت دەخرێتەوە، بۆیە پێویستی بە ژمارەسەرەکی ئاتۆمی یان قووف نییە.

## تایبەتمەندی بنەڕەتی

- بستن بە ڕێچەکی و ڕێچەکی کەو: `UnixListener::bind` و `bind_with_backlog` تەنها ڕێچەکە دەدەن بە `UdsDriver::uds_bind`. ئەوەی ئایا تۆمەری کەو دەستخۆش دەبێت یان نا، درایڤر پێی دەبێت؛ ئەم پاکێجە هەرگیز بەبێ ئاگاداری فایل نەماڵەوە، بۆیە سۆکێتێک کە لە گوێگرتنەکەیە یان فایلێکی ناپەیوەست ناڵێنێت.
- دوو چرخەی وەرگرتن: `accept_unbound` تۆمەری تۆمارنەکراو دەگەڕێنێتەوە، ڕاوێژکەر دەتوانێت لە کرەی خۆی سەرپەرشتی بکات یان سەرەتا بداتە چارەسەری دانان؛ `accept` لە کرەی خۆی سەرپەرشتی دەکات؛ `serve` پەیوەندییەکان بە ڕێکەوتنی ڕاستەوخۆ ڕەوت دەدات؛ `serve_concurrent` بۆ هەر پەیوەندییەک ڕاوێژێکی کرەی خۆی دروست دەکات، پرۆسەر هێمن چرخەی وەرگرتن ناکات.
- قرێدان و جیابوونەوەی مافی خاوەنەیی: `split` `ReadHalf` و `WriteHalf` بە قرێدان دەداتەوە، دابەش ناکات، ژمارەی سەرەکی زیادە ناکات؛ `into_split` دوو نیوەی مافی خاوەنەیی دەداتەوە کە هەر یەک پاسەوانێکی هاوبەشی خۆی هەیە، خوێندنەوە و نووسین دەتوانێت لە دوو ڕاوێژدا هاوکات ڕۆوان بێت، تۆمەر کاتێک کە دوایین نیوە ڕادگیرێت دەخرێتەوە. `OwnedReadHalf::reunite` دوو نیوەی ڕوودانی هاوشێوە دەگەڕێنێتەوە بۆ `UnixStream`، ئەگەر ڕاستکردنەوە لە نێوان دوو ڕوودانی جیاواز بێت، `ReuniteError` بە دوو نیوە دەگەڕێنێتەوە.
- ڕەوانکردنی ئارامی تۆمەر: کاتێک درایڤر `UdsHandlePassDriver` جێبەجێ دەکات، `send_with_handle` و `recv_with_handle` ڕەوتەری بنەڕەتی بە شێوەیەکی ئاتۆمی لە هەمان نامەیەک دەنێرن و وەردەگرن، بۆ ئەوەی فایل یان سۆکێتێکی کراوە بدەن بە پرۆسەی هەمان ئامێر.

## پێکهاتەی مۆدیولەکان

- `src/lib.rs`: ڕایاندنی مۆدیولەکان و دووپاتکردنەوەی ڕەگی crate.
- `src/error.rs`: شاخەکانی شکستی `UdsError` وەک `Net`، `Io`، `Closed`، و گۆڕانکاری بۆ `std::io::Error`.
- `src/stream.rs`: `UnixStream`، پەیوەستکردن و وەرگرتن، داخستن، ڕەوانکردنی تۆمەر، و ڕەوانی هاوکاتی تۆمەر لە کاتی ڕادان.
- `src/listener.rs`: `UnixListener`، `DEFAULT_BACKLOG` و دوو چرخەی وەرگرتن.
- `src/split.rs`: `ReadHalf`، `WriteHalf`، `OwnedReadHalf`، `OwnedWriteHalf`، پاسەوانی ناوخۆیی و `ReuniteError`.
- `examples/uds_agent.rs`: نموونەی سیموڵاسیۆنی داواکاری/وەڵامی SSH Agent بە فەرمی پێشگری درێژایی.

## نموونەی بەکارهێنان

نموونەی تەواو و جێبەجێکراوی خوارەوە لەوانەی `examples/uds_agent.rs` دەگونجێت، لەسەر بنەما بیری دیاریکراو ڕەوت دەکات، لە هەموو پلاتفۆرمەکاندا ڕەفتاری هەمان شتە:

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

## دۆخی دیزاین

ڕوودانی ناوخۆیی ناونیشانی تۆڕی نییە، تەنها یەک ڕێچەکی هەیە. دوای یەکگرتنەوەی ناونیشان بۆ `Path`، ڕاوێژکەر پێویستی بە زانیاری جۆری ڕەوتەر، شێوازی کۆدکردنی `sockaddr_un` یان ناسنامەی پلاتفۆرم نییە؛ بستن، گوێگرتن، وەرگرتن و پەیوەستکردن هەموو لەسەر `UdsDriver` دانراون، بۆیە تەنیا ڕیزێکی کۆمپایلکردنی شەرتی پلاتفۆرم لە crateەکەدا نییە.

مانای ڕێچەکی کەو بۆ درایڤرە، چونکە تەنها درایڤر زانیاریی سبەبە شکستی بستنی ئەم پلاتفۆرمە هەیە. macOS و Linux دەتوانن بە پەیوەستکردنێکی پشکنین جیابوونەوەی «هەندێک کەس گوێ نادات» لە «فایل هێشتا بەکارهێنراوە» بکەن، ڕێسا `AF_UNIX` ی Windows جیاوازە؛ `hio_uds` ئەگەر خۆی `remove_file` بکات، دەتوانێت ڕێچەکی گوێگرتن یان فایلێکی ناپەیوەست ڕەوان بکات.

داخستن ڕاستەوخۆیە. داخستنی ڕاستەوخۆ `close().await` چاوەڕێی تەواوبوونی درایڤر دەکات و هەڵە دەگەڕێنێتەوە؛ ڕادان بە `sock_drop` لە هێڵی ڕاوێژکەر بەبێ دابەشکردن بە شێوەیەکی هاوکات تۆمەری ڕەوان دەکات، بەرەو جێبەجێکەر نەپێویستە، هەردوو ڕێچەکە ڕەوتەر ناڵێنن. جیابوونەوە تەنیا لە ناو کرەی تاکدا ڕوودەدات: نیوەی قرێکراو تەنها دوو سەرەداڵی هاوبەشە؛ نیوەی مافی خاوەنەیی بە `Rc` پاسەوانێکی هاوبەش دەبەستێت، دوایین نیوە ڕادگێت ڕەوانی هاوکات دەکات. ڕووی خوێندنەوە و نووسین سەربەخاونە، بەڵام ڕووی ئامادەیی هەموو ڕوویەک تەنها یەک چاوەڕووی هەیە، دوو ڕاوێژ ناتوانن لە هاوکاتی چاوەڕێی ڕوویەکی هاوشێوە بکەن.
