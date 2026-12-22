[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

قاتی TCP ڕی hio. لەسەر بنەمای سوۆکتی [hio_net](https://docs.rs/hio_net) دروستکەری سوۆکتی ڕیزبەندی، گوێبەردەر، ڕووەنی پەیوەندیکراو و دوو نیوەی جیاکراوەت پێشکەش دەکات، و ڕابەستن، پەیوەندیکردن، وەرگرتن و ناردان دەکاتە ناو چوڵاوی ڕووداوی کۆری یەکدا.

ڕووکار بە سەروەری دیزاینکراوە: ڕێکخستنەکان دروستکەریان دەخۆن و دەگەڕێنەوە، `bind`، `listen`، `connect` دەستەیان بە بەها دەگرن، دوو نیوەی جیاکراوە هەمان دێسکریپتەری هاوبەس دەکەن و کاتی لابردنی دوا نیوە پەیوەندی داخات. بۆیە هەمان سوۆکت جارێکی دیکە تۆمار ناکرێت، و لەنێوان نیوەکان هژمارکردنی ئاتۆمی یان قووف پێویست نییە.

دابخستن دو ڕێڕەو هەیە: ڕێڕەوی ڕووچوو `close().await` چاوەڕوانی تەواوبوونی ڕاکێنەر دەکات و هەڵەی دابخستن دەگەڕێنێتەوە؛ ڕووخساردانش بەبۆ `sock_drop` لەسەر ڕەهەڵی سەرەکی دەستەی بەبێ داخستنەوە بە شێوەی ڕاستەوخۆ ڕادەست دەکاتەوە، ڕەمەڵانی ڕووداو ڕەمەڵان نادات.

## تایبەتمەندییە سەرەکییەکان

- بەستنەوەی بەکارهێنانەوەی شێوازی توێژ: `TcpSock` بە `set_reuse_addr` و `set_reuse_port` ئامرازەکانی بەکارهێنانەوە ڕێکخستووە، `bind` دەستەی ناوخۆیی دەکرێتەوە و بەستنەوەی ناوخۆیی دەکات، `connect` لەسەر دەستەی بەستراو ڕاستەوخۆ پەیوەندی دەکات، پۆرتی ناوخۆیی پێش و دوای پەیوەندیکردن بێگۆڕ دەمێنێتەوە. کاتێک بەستنەوە کراوە نەبێت، `connect` بۆ هەر ئاستێکی هەڵبژێردراو دەستەی نوێ دەکرێتەوە، ئەوەی شکستی هێنا سەرەتا بە شێوەی ڕاستەوخۆ ڕادەست دەکرێتەوە و دواتر هەوڵی داهاتووتر دەدرێتەوە؛ `connect_with` یەکەم بارگا لەگەڵ دەستفڕۆکە دەربەستی دەکات و لە هەموو ڕێڕەوی شکستەکاندا بۆچوون گەڕانەوە دەداتەوە.
- گوێبەردانی دوو دۆخ: `TcpListener::bind_reused` هەردوو دووبارەکردنەوەی ناونیشان و پۆرت دادەنێت، کۆرەکانی زۆر دەکرێن ڕابەست بکەنەسەر هەمان ناونیشان، کەرنڵ پەیوەندی نوێکان دابەش دەکاتەناو هێڵی ڕۆخەکانی جیاواز؛ `TcpListener::bind` تەنها دووبارەکردنەوەی ناونیشان دادەنێت، بۆ ئەوەی سێرڤەرێکی دووبارەکراوە خۆی بچێتە نەوەی پۆرتی خۆی. `accept_unbound` دەستی تۆمار نەکراو دەگەڕێنێتەوە، `accept` لەم کۆرەدا دەستی دەگرێتەوە، `serve` بە ڕیز ڕووبار دەکات، `serve_concurrent` بۆ هەر پەیوەندییەک ڕووباری کۆری یەک دەدزێت. لەگەڵ تایبەتمەندی `mesh`، `serve_dispatch` دەستی ڕابەست نەکراو دەپەڕێنێت بۆ `SockCorePort`، ڕەوتی دایەنیشاندن دەبەخشێتە کۆری کارەکاری ئارامترین.
- ڕووەنی پڕک و وەرگرتنی بەڕێوەبردن: `TcpStream` کاتی بەتاڵی بافەری کەرنڵ نەماڵێت، دەستە، هاوبەشی دەستپێکەر و خاوەنی هۆڵ و ڕووتی وەرگرتنی هەڵبژێردراو لەناو ڕوومەتی کەمتر لە 128 بایت دەچێت. `recv_managed` بلۆکێکی هۆڵ لە دەستپێکەر دەستدەگرێت، `AsyncReadManaged::fill_buf` و `consume` ڕاستەوخۆ لەسەر ئەو بلۆکە دەخوێننەوە، کاتی ڕووت خالیکردنەوە دەگەڕێتەوە.
- نووسینی بەبێ کۆپی بەپێی پێداویستی: `AsyncWriteRent::write` هەمیشە ڕێڕەوی ناردنی ئاسایی دەڕوات؛ `write_zc` بە ڕوونی بەبێ کۆپی هەڵدەبژێرێت، کاتێک بارگا گەیشتە `SEND_ZC_THRESHOLD` (4096 بایت) دەسپاردەتە ناردنی بەبێ کۆپیی ڕاکێنەر، بارگا بچووکەکان هێشتا بۆ ناوکۆپ کۆپی دەکرێن، بۆ ئەوەی لە بار و هەژماری تۆمارکردن و ڕاوکەڵانی تەواوبوون بۆ چوارچێوە بچووکەکان بپارێن.
- دوو نیوەی دووسەر-ڕووباری تەواو بەبێ ئاتۆمی: `split` `ReadHalf` و `WriteHalf` بە قەرز دەردەکات، داناوێت ناکات و ژمارەی سەندە دەنێنێتەوە؛ `into_split` دوو نیوەی خاوەن سەروەری دەبەخشێت هەریەکە دەستی گۆڕاوەی هاوبەس هەڵدەگرێت، خوێندنەوە و نووسین دەکرێت هەمانکاتی بکرێت، دەستە کاتی لابردنی دوا نیوە دادەخرێت. `OwnedReadHalf::reunite` دوو نیوەی هەمان ڕووەن دەگەڕێنێتەوە بۆ `TcpStream`، و ڕووتی وەرگرتنی خەڵات نەکراو دەبەخشێت؛ جووتی ناو ڕووەن جیاواز `ReuniteError` لەگەڵ دوو نیوە دەگەڕێنێتەوە.

## درێژەکانی تایبەتمەندی

| تایبەتمەندی     | دۆخ      | کارکردن                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| دروستکردنی بنەڕەتی | تایبەتمەندی نییە | ڕابەستن، پەیوەندیکردن، گوێبەردان، جیاکردنەوە و ناردن/وەرگرتنی ناوخۆیی، بەسەرنەئەوێنی [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | نەبنەڕەتی | `TcpListener::serve_dispatch` و `TcpError::Mesh` زیاددەکات، بەسەرنەئەوێنی [hio_mesh](https://docs.rs/hio_mesh) دەهێنێت |

## پێکهاتەی ماودەلەکان

- `src/lib.rs`：ڕایدۆرەکانی ماودەل و دووبارە-دەربازکردنی ڕیسی کەرەت.
- `src/error.rs`：شاعەکانی شکستی `TcpError` `Net`، `Io`، `Closed`، `ManagedPending` و `Mesh`، و گۆڕان بۆ `std::io::Error`.
- `src/sock.rs`：دروستکەری `TcpSock` و ڕەوتی ڕابەستن و پەیوەندیکردن.
- `src/listener.rs`：`TcpListener`، `DEFAULT_BACKLOG` و سێ چوڵاوی وەرگرتن.
- `src/stream.rs`：`TcpStream`، `SEND_ZC_THRESHOLD`، ڕووتی وەرگرتنی بەڕێوەبردن و ناردانی گۆڕاو.
- `src/split.rs`：`ReadHalf`، `WriteHalf`، `OwnedReadHalf`، `OwnedWriteHalf`، گۆڕاوەی هاوبەسی ناوخۆیی و `ReuniteError`.
- `examples/tcp_echo.rs`：نمایشی تەواو لە گوێبەردانی دووبارەکراو، ڕابەستنی پەنجی، ڕووباری نیوەی جیاکراوە و خوێندنەوەی بەڕێوەبردن.

## نموونەی بەکارهێنان

ئەم نموونەی تەواو و کارپێکراوی خوارەوە دەکەوێتە `examples/tcp_echo.rs`:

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

## باکگراوندی دیزاین

دێسکریپتەری سوۆکت تەنها جارێک دەتۆمارێتەوە، ئەم سنوورە شێوەی ڕووکار دینێرێت. `bind` ڕی `TcpSock` خۆی دەخۆت و دەگەڕێنێتەوە، ڕابەستنی بەهای ڕابەستراو `InvalidInput` دەدات؛ `listen` و `connect` دەستە لە بەها دەگرن، نووسەری ناوبژیوان دوای ڕادان دەستکاری ناکات. سێ هەنگاوی پەنج بە درێژە دادەنرێن: ڕەوتی دووبارەکردنەوە، ڕابەستن بۆ ناونیشانی ناوخۆیی، پەیوەندیکردن بۆ لایەکی بەرامبەر.

کاتی گوێبەر ڕابەست بۆ هەمان ناونیشان دەکات، کەرنڵ پەیوەندی نوێکان دابەش دەکاتە هێڵی ڕۆخە جیاوازەکان، دابەشکردنی نێوان کۆرەکان یەک جار کۆپی داتا نەدەکات. `accept_unbound` دەستی تۆمار نەکراو دەگەڕێنێتەوە، ڕەوتی دایەنیشاندن پێش ئەوەی هەر کۆرێک دەستبکاتەوە ناونیشانی ئامانج دەبینێت؛ `serve_dispatch` دەستە ڕاستەوخۆ دەبەخشێتە کۆری کارەکاری، ڕووباری پێشوو و دوای تۆمارکردن لە کۆری وەرگر و دوای گواستنەوە نەماڵێت.

ڕووبەڕووبوونەوەی ناوکۆپ بۆچوونەکانی ناوکۆپ ڕاکێنرێتەوە بۆ کاتی پێویستی ڕاستەقینە. وەرگرتنی بەڕێوەبردنەوە بە بەڵگەکانی کۆڵکە یەک وەرگرتن دەگرێتەوە، کاتێک شەپۆڵە تەواو بۆ دەبێتەوە یەدەگەڕێنێتەوە، پەیوەندیی بێکار بۆچوون نییە؛ وەرگرتنی ئاسایی بەردەوام بۆچوونی ڕاتراو دەبێت. ناردنی بەبێ کۆپی پێویستی بە تۆمارکردنی بیرگە و چاوەڕوانی تەواوبوون هەیە، هەژماری هەڵگیراو بۆ بارگا بچووکەکان گونجاو نییە، `write_zc` بۆیە بەپێی `SEND_ZC_THRESHOLD` لە نێوان بەبێ کۆپی و کۆپی گۆڕانکاری دەکات؛ `AsyncWriteRent::write` بەشداربوون ناکات لەو گۆڕانکارییەدا، هەمیشە ناردنی ئاسایی دەڕوات.

شکستن تەنیا لەناو هەرێمێکی تکایە ڕوویدەدات. نیوەی بەرێوەبردنی بۆچوون ژمارەی سەرەدانی ناگرێتەوە؛ نیوەی مەلکەیی بە `Rc` یەک پارێزەری هەژماری هاوبەش دەکات، کاتێک دوایین نیوە ڕووخسار دەبێتەوە دەستەی بە شێوەی ڕاستەوخۆ ڕادەست دەکرێتەوە. ئاراستەی خوێندنەوە و نووسین هەریەکەیان سەربەخۆن، بەڵام قاتەی چارەسەرکردنی تەواوبوون هەر ئاراستەیەک تەنیا یەک چاوەڕوان دەگرێتەوە، دوو کار نایارێت بە هاوشێوە چاوەڕوانی هەر ئاراستەیەک بکات. پارێزەری بەبۆ `sock_drop` لەسەر ڕەهەڵی ڕاتراو دەستەی بە شێوەی ڕاستەوخۆ ڕادەست دەکاتەوە، هیچ کاری نوێ ڕادەست ناکات، سەربەخۆیە لە جێبەجێکەر، و ڕەوای هەڵناتەوە.
