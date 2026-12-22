[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

قۆناغی UDP ی hio. بەسەر بنەمای سوکێتی [hio_net](https://docs.rs/hio_net) و گرێبەستی دراوی داتاگرامی [hio_trait](https://docs.rs/hio_trait)ەوە، بەستنی پۆڵی پۆرت، سوکێتی پەیوەندیکراو، ناردن و وەرگرتنی ٦٤ پێکی بە توخم، ڕێکخستنی داشبڕینەوەی بەشکردن و یەکگرتن، و ڕێڕەوی خێرای بێ‌بەڵێن بەبێ گۆڕینی کۆرۆتین لەژێر توخمی گەرمدا پێشکەش دەکات.

دوای خێرایی بۆ ستۆکی داتاگرام هەیە. ڕووکاری ناتەواو کارە وەستاوێنێت و تا کێرنێل پێشکەوتنێکی هەیە ناچێتەوە؛ زنجیرەی `try_` تەنها جارێک بەڵێنی سیستەم دەنێرێت، کاتێک سوکێت بەتاڵ بێت دەستبەجێ `None` دەگەڕێنێتەوە. هەمان دەستی ڕووکار هەردوایان پێشکەش دەکات، ڕەئاکتۆر دەتوانێت سەرەتا دەیان `try_` پێکەوە بنێرێت بۆ بەتاڵکردنی زنجیرە، و تەنها کاتێک بەڕاستی بەتاڵ بوو بگەڕێتەوە بۆ چاوەڕوانیی ناتەواو.

## تایبەتمەندی سەرەکی

- گەڕی پۆرتی بەردەوام: `UdpSock::bind_pool` بەپێی `cnt` پۆرتە بەردەوامەکان دەبەستێت. کاتێک پۆرتی `P` دیاری کراوە، بە ڕیزبەندی `P, P+1, …` دەبنێنەوە؛ کاتێک پۆرت 0 بێت، سەرەتا پۆرتی موقتارێک دەبەستێت، دواتریش بە پۆرتەکانی هەڵبژێردراوی کەرنێل بەردەوامی شوێنەکانی داهاتووی دەکات، بۆیە پۆرتەکانی ناو پۆل هەمیشە بەردەوام دەمێننەوە. کاتێک پۆرت تێکەشردرێن یان هەر شوێنێک سەر نەکەوێت، هەموو سوکێتە بەستراوەکان بە شێوەیەکی هەمانکاتی ڕادەخرێن، هیچ دێسکریپتۆرەکە ناوەستێت.
- دەستی گرتنەوە و چوونەوە: `UdpSock::from_std` سوکێتی ستانداردی پێشتر بەسکراوەکە دەستبەجێ دەگرێتەوە، دەسکریپتۆری نوێ دەنێژێتەوە، پۆرتی هەڵبژێردراو لە قۆناغی چوونەوە و دۆخی کێرنێل بە ڕەنگە ڕێک هەڵدەگیرێن؛ `from_unbound` دەستی تۆمارنەکراوەکە دەگرێتەوە. `connect` کۆنەڕای بنەڕەت فێکس دەکات، `into_connected` `ConnectedUdp` بۆ دەستبەرداری دەبێت کە هەمان دەست هەڵدەگرێت، ئەو شتەی دواتر ناونیشانی کۆنەڕا هەڵدەگرێت، ناردن و وەرگرتنی داهاتوو دووبارە ناونیشانی نادەنێرن.
- تۆخمی بەڵێنی سیستەمی تاک: `UdpSendBatch` بەسەماکی `BATCH_CAP` (٦٤) بارگا و ناونیشانی ئامانج بە جۆری جووت هەڵدەگرێت، `UdpRecvBatch` بۆ هەر پۆستێک پارچەیەکی بۆنیشاندن و یەک داتای مێتا ئامادە دەکات. هەردوایان بە جیاوازی گرێبەستی دەرەتی `UdpBatch` و `UdpBatchMut` جێبەجێ دەکەن، لە کاتی هەڵگرتنی بارگای کێرنێلدا قوتابی تۆخم دەتوانێت بە سەلامەتی بگەڕێتەوە. ژمارەی گەڕاوژماردراو ژمارەی پێکەکانی کێرنێلی قبووڵکراوە دەگەڕێنێتەوە، دەبێت کەمتر لە درێژایی زنجیرە بێت؛ `drain_front` دوای لابردنی ڕووکارە بەردەوامەکەی ڕازایە دوایین بەش ناردن بەردەوام دەبێت، ناردنی تۆخمی زنجیرەی بەتاڵ بە `EmptyBatch` ڕەت دەکرێتەوە و نایەنێرێتە دراووس.
- پۆستی وەرگرتنی پۆڵکردراو: `UdpRecvBatch::from_net_pool` لە `NetBufPool`ی ناو کێرنێلەوە پارچەی پۆلی `SizeClass::K2` (٢KB، یەک فەرمی ئیترنێت لەگەڵ سەرپێی پرۆتۆکۆڵ) وەردەگرێت، لەژێر توخمی ڕاوەشاندوودا تەنها پارچەکانی پۆڵ دەگەڕێننەوە، دابەشکردنی نوێ ناکات. هەر پۆستێک لەکاتی چوونەژوورەوە جارێک سێفر دەکرێت، `try_recv_batch` بۆیە دەتوانێت بە سەلامەتی هەموو وڵاتیی پارچەی بۆ کێرنێل دابەش بکات.
- ڕێکخستنی داشبڕینەوە: `set_gro` داخستن و کردنەوەی یەکگرتنی وەرگرتن، `gso_max_seg` زانیاری بارگای گەورەی تاک بەش ڕاپۆرت دەکات (١ واتە پشتگیری ناکات)، `set_tos_ecn` بەیتیی جۆری جوڵەی بارگەی ECN ڕێک دەخات. پلاتفۆرمەکانی پشتگیری نەکراو داواکاری قبووڵ دەکەن و ڕەفتاری بنەڕەتی ڕا دەخەنەوە، ڕاکێشەری پێویستی پشکنینی پلاتفۆرم نییە.
- بەتاڵکردنی بێ‌بەڵێن: `try_recv_from`، `try_send_to`، `try_recv_batch`، `try_send_batch`، `try_send_gso` بە هەرەسەختی تەنها لە `WouldBlock` یان `EAGAIN` کاتێک `None` دەگەڕێننەوە، ئەنجامەکانی تر (تێکەڵاوی هەڵەی قاتەر) هەموو لەناو `Some`دا دەکەون، ڕەئاکتۆر هەڵەی قاتەری وەک "داتای لەدەستدراو" نەدەزەنێتەوە و دووبارە ناکات. `send_gso` و `try_send_gso` کاتێک درێژایی بەش 0 بێت بە `InvalidSegSize` ڕەت دەکرێنەوە و بەفرۆکە دەگەڕێننەوە؛ جارێک `try_send_gso` بەلێو `BATCH_CAP` بەش دەکەوێت، بەفرۆکەی درێژتر بەپێی ژمارەی بەیتە گەڕاوژماردراوە بەردەوام دەکرێت.

## پێکهاتەی مۆدوول

- `src/lib.rs`: ڕاگەیاندنی مۆدوول و دووبارە پێشکەشکردنی دەستبەڕاستی ڕەگی کریت.
- `src/error.rs`: نیشانەکانی شکستی `UdpError` یەکەم `Net`، `Io`، `Closed`، `ZeroPoolCnt`، `InvalidSegSize`، `EmptyBatch`، `BatchFull`، `PortOverflow`، و گۆڕینەوە بۆ `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`، `UdpSendBatch`، `UdpRecvBatch` و دوو جێبەجێکردنی دەرەتی توخم.
- `src/sock.rs`: `UdpSock`، `ConnectedUdp`، گارانی داخستن و هەموو ڕێڕەوانی ناردن و وەرگرتن.
- `examples/udp_batch.rs`: نمایشی تەواوی ناردنی توخمی ٦٤ پێکی، بەتاڵکردنی توخم و ناردنی بەشکراو.

## نموونەی بەکارهێنان

ئەم نموونەی تەواوی کارلێککراوی خوارەوە لەگەڵ `examples/udp_batch.rs` بۆ هەبووە:

```rust
//! Moves a burst of datagrams through one batched system call and drains the
//! replies through the non-blocking path.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, net::Ipv4Addr, rc::Rc};

use hio_buf::{PooledBuf, SizeClass};
use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{DriverCfg, IoBufMut};
use hio_udp::{BATCH_CAP, UdpRecvBatch, UdpSendBatch, UdpSock};

/// Datagrams one burst moves.
const PKT_CNT: usize = BATCH_CAP;

/// Payload length of one datagram.
const PKT_LEN: usize = 64;

/// Segment payload size of the coalesced send.
const SEG_LEN: u16 = 256;

/// Bytes the coalesced send carries, spread over several segments.
const GSO_LEN: usize = SEG_LEN as usize * 4;

/// Rents one 2 KB pool block holding `len` bytes of `seq`.
fn payload_block(core: &NetCore<MockDriver>, seq: u8, len: usize) -> PooledBuf {
  let mut buf = core.pool().alloc_class(SizeClass::K2);
  for slot in &mut buf.as_uninit()[..len] {
    slot.write(seq);
  }
  // SAFETY: the loop above initialized exactly the first `len` bytes, which never
  // exceeds the block capacity.
  unsafe { buf.set_len(len) };
  buf
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Both sockets bind an ephemeral loopback port.
  let sender = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let receiver = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let peer = receiver.local_addr()?;

  exec.block_on(async move {
    // One batch queues one datagram per block rented from the core pool, and the
    // whole queue goes out in a single system call.
    let mut batch = UdpSendBatch::new();
    for seq in 0..PKT_CNT {
      batch.push(payload_block(&core, seq as u8, PKT_LEN), peer)?;
    }
    let (res, _batch) = sender.send_batch(batch).await;
    assert_eq!(res?, PKT_CNT);

    // The receiver drains the burst with one batched receive, then reads the
    // metadata of every datagram it published.
    let mut burst = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP);
    let cnt = receiver
      .try_recv_batch(&mut burst)
      .expect("a queued burst never waits")
      .expect("batched receive");
    assert_eq!(cnt, PKT_CNT);
    for idx in 0..cnt {
      let (payload, meta) = burst.pkt(idx).expect("published datagram");
      assert_eq!(payload.len(), meta.len);
      assert_eq!(meta.addr, sender.local_addr()?);
    }

    // A coalesced send splits one buffer into fixed segments, and the receiver
    // reports one metadata entry per datagram the kernel delivered.
    let payload = payload_block(&core, 0xA5, GSO_LEN);
    let (res, _buf) = sender.send_gso(payload, peer, SEG_LEN).await;
    assert_eq!(res?, GSO_LEN);
    let mut got = 0;
    while got < GSO_LEN {
      match receiver.try_recv_batch(&mut burst) {
        Some(Ok(seg_cnt)) => {
          for idx in 0..seg_cnt {
            let (part, _meta) = burst.pkt(idx).expect("published datagram");
            got += part.len();
          }
        }
        Some(Err(err)) => return Err(err.into()),
        None => break,
      }
    }
    assert_eq!(got, GSO_LEN);

    sender.close().await?;
    receiver.close().await?;
    println!("moved {PKT_CNT} datagrams in one batch and drained {got} segmented bytes");
    Ok::<_, Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## بنەمای دیزاین

ڕەنگە بەرهەمەکانی کۆبوونەوەی ڕێڕەوی زۆر بەسەر دوو شتدان جێگیر دەبن: چ پێک داتاگرامێک لە هەر ڕێوێکەوە دەبات و چ ڕووبارێک لە هەر بەڵێنێکی سیستەمدا دەکرێت. ناردن و وەرگرتنی پێکی پێکی ناتەواو لەژێر توخمی گەرمدا بۆ هەر پێکێک جارێک ڕێووبارگۆڕی مەشینی دۆخ پێویستە، ڕووکاری توخمی ٦٤ داتاگرام دەخاتە ناو جارێک بەڵێنی سیستەم، لەگەڵ بەشکردنی هاردوێر (GSO ی Linux، USO ی Windows، `sendmsg_x` ی macOS) و یەکگرتنی وەرگرتن (GRO/URO/`recvmsg_x`)، ژمارەی بەیتە ڕاکراو لە هەر ڕێوێکدا چەند هێلکە بەرز دەبێتەوە.

بۆیە قوتابیی تۆخم بەسەر سەمایکە درێژکەوتوودا دیزاین دەکرێت. `BATCH_CAP` نائگۆڕی کاتی کۆمپایلە، درێژایی تەلەکانی هەردوو قوتابی نایپەڕێت، قەبارەی توخم تەنها لە یەک شوێندا ڕێک دەخرێتەوە. تۆخمی ناردن بارگا و ناونیشانی ئامانج لە دوو تەلی پارالێڵدا دەگرێت، ناونیشان بەپێی ئەندێکس وەردەگرێت، پێویستی گواستنەوە لەنێو قوتەکاندا نییە؛ تۆخمی وەرگرتن بۆ هەر پۆستێک داتای مێتایک ڕادەگەڵێنێت، ناونیشانی سەرچاوە، درێژایی بارگا، درێژایی بەشی داشبڕینەوە و بیتەی ECN هەموو لە جارێکدا دەگەڕێنەوە.

پۆستی وەرگرتن ڕاستەوخۆ لە پۆڵی ناو کێرنێلەوە لە پۆلی ٢KB هێنارائێت. MTU ی ١٥٠٠ بەیت لەگەڵ سەرپێی پرۆتۆکۆڵ دەگاتە ناو پارچەیەک، پارچەکانی پۆڵ لەنێو توخمەکاندا بارێک هەڵدەگیرێنەوە، لە دۆخی ڕاوەشاندوودا وەرگرتن هیچ دابەشکردنێکی هێپ پەیدا ناکات. پۆستەکان لەکاتی چوونەژوورەوە سێفر دەکرێن، هەموو وڵاتیی پارچە بۆیە بەیتە ئامادەکراوین، وەرگرتنی تۆخمی بێ‌بەڵێن دەتوانێت پارچەی نەڕێکخراو بۆ کێرنێڵ بدات بەبێ خوێندنەوەی بەیتە ئامادەنەکراو.

بێ‌بەڵێن و ناتەواو هەمان دەستی تۆخم بەکاری دەهێنن، جیاوازی تەنها لە مانایە. زنجیرەی `try_` بە هەرەسەختی ڕێبەری "تەنها `WouldBlock`/`EAGAIN` دەبێت `None` بێت" جێبەجێ دەکات، ڕەئاکتۆر کاتێک هەڵەی ڕاستەقینە ڕووبەڕووی کردەوە ناو دەبنێت بۆ دووبارەکردنەوە؛ ڕووکاری ناتەواو بەردەوام وەستان و ڕێووبارگۆڕ ڕادەگرێت. ڕاکێشەری دەتوانێت سەرەتا بەتاڵ بکات و پاشان چاوەڕێ بکات، ژمارەی ڕێووبارگۆڕ بچێتە هەمان پلەی ژمارەی توخم.

هەڵە یەکجارییە. `bind`، `bind_with_cfg`، `bind_pool`، `from_std`، `from_unbound` خاوەن یەکتار دەردەخەن، `close` و `into_connected` بە ڕێگای بەهایان دەست بەسەر دەکەن؛ ڕاکردن بە `sock_drop` لە ڕیسکەری هەمان ڕیوای بەبێ هەر جیاگرتنێک ڕادەخرێت، تەنها `close().await` ڕەوانی داوای ڕاکردنی نامەوداوە دەکات و هەڵەی دەگەڕێنێتەوە، هەردوو ڕێگا دێسکریپتۆرەکە ناوەستێن.
