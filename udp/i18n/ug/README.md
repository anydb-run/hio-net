[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio نىڭ UDP قەۋىتى. بۇ [hio_net](https://docs.rs/hio_net) نىڭ سوكتېس ئاساسى بىلەن [hio_trait](https://docs.rs/hio_trait) نىڭ سانلىق مەلۇمات پاكىتى سۆرۈگۈچ كېلىشىمى ئۈستىدە، پورت تۆپىمى تۇتاشتۇرۇش، باغلانغان سوكتېس، 64 پاكەت تۈركۈم يوللاش ۋە ئېلىش، سېگمېنتلاش ۋە بىرلەشتۈرۈش ئوففلود تەڭشەش، شۇنداقلا قىزىق زىللىنىشتا كوروگىن ئالماشتۇرمايدىغان نۆۋەتسۈز تېز يولنى تەمىنلەيدۇ.

سانلىق مەلۇمات پاكىتى ستېكىدا ئىككى خىل تېزلىك بار. ئاسىنخرون ئارائۇزى ۋازىپىنى توختىتىپ، يادىغۇردا ئىلگىرىلىش بولغۇچە كۈتىدۇ ھەم يەنە ئويغاتىدۇ؛`try_` تۈرى پەقەت بىر قېتىم سىستېما قۇرۇلما ئاتىدۇ، سوكتېس بوش بولغاندا ھالقىلىق `None` قايتۇرىدۇ. ئوخشاش ھاندل ھەر ئىككىسىنى بىر ۋاقىتتا تەمىنلەيدۇ، رېئاكتور بوشاقنى بوشايتىش ئۈچۈن ئالدى بىلەن نەچچە دۈزىن `try_` يوللىيالايدۇ، پەقەت ھەقىقەتەن بوش بولغاندا ئاسىنخرون كۈتمەككە قايتىدۇ.

## ئاساسىي ئالاھىدەلىكلەر

- ئۈزۈل-كېسىلۈمسىز پورت مۇلازىمىتى: `UdpSock::bind_pool` `cnt` سىغا ئاساسەن ئۈزۈل-كېسىلۈمسىز پورتلارنى باغلايدۇ. `P` پورتى بەلگىلەنگەندە `P, P+1, …` بويىچە باغلانايدۇ؛ پورت 0 بولغاندا ئالدى بىلەن ۋاقىتلىق پورت باغلىنىپ، كېيىن كېرنېل تاللاغان پورت ئارقىلىق كېيىنكى ئورۇنلارغا داۋاملىق باغلىنىلىدۇ، مۇلازىمەتتىكى پورتلار شۇنداقلا ھەمىشە ئۈزۈل-كېسىلۈمسىز بولىدۇ. پورت تۈگىگەن ياكى ھەر قانداق بىر ئورۇن مەغلۇب بولغاندا، باغلانغان بارلىق سوكتلار سىنخرون رېلاز قىلىنىدۇ، ھېچقانداق دېسكرىپتور قالمايدۇ.
- ھاندل ئالىۋېتىش ۋە تېشىق يېشىش: `UdpSock::from_std` مۇشۇنچىلا تۇتاشتۇرۇلغان ئۆلچەملىك سوكتېسنى بىۋاسىتە ئالىدۇ، تەسۋىر كۆرسىتمىسىنى قايتا ئېچمايدۇ، تېشىق يېشىش باسقۇچىدا بېكىتىلگەن پورت ۋە يادىغۇر ھالىتى ئاسلىقى شۇ ھالدا ساقلىنىدۇ؛`from_unbound` تىزىلماغان ھاندلنى ئالىدۇ. `connect` مۆلچەر سىرتقى تەرىپنى بېكىتىدۇ،`into_connected` ئوخشاش ھاندلنى ئېلىپ تۇرىدىغان `ConnectedUdp` نى سىلىۋېتىدۇ، كېيىنكىسى سىرتقى مەنزىلنى ساقلايدۇ، كېيىنكى يوللاش-ئېلىشتا مەنزىل يەنە ئۆتكۈزۈلمەيدۇ.
- بىر قېتىملىق سىستېما قۇرۇلما يۈزلىمە بىر تەرەپ قىلىش: `UdpSendBatch` `BATCH_CAP` (64) نى چوققا قىلىپ يۈك ۋە مەقسەت مەنزىلنى جۈپلەشتۈرۈپ ساقلايدۇ،`UdpRecvBatch` ھەر بىر ئورۇن ئۈچۈن بىر يېزىلىشچان بۇففېر ۋە بىر مېتاسانلىق مەلۇمات تەييارلايدۇ. ئىككىسى ئايرىم-ئايرىم `UdpBatch` بىلەن `UdpBatchMut` نىڭ ئىگىلىك كېلىشىمىنى ئەمەلىيلەشتۈرىدۇ، يادىغۇر يۈكنى قوللى تۇتقاندا يۈزلىمە ئىدىدى بىخەتەر قايتۇرالايدۇ. قايتۇرۇلغان سان يادىغۇر قاققان پاكەت سانى، ھەمىشە پۇل ئۇزۇنلۇقىدىن كىچىك بولۇشى مۇمكىن؛`drain_front` بۇ يوللانغان ئالدىنقى قىسىمنى ئېلىۋېتىش بىلەن قالغان قىسمىنى داۋاملىق يوللىغىلى بولىدۇ، بوش پۇلنىڭ يۈزلىمە يوللىشى `EmptyBatch` بىلەن رەت قىلىنىدۇ ۋە سۆرۈگۈچكە يەتكۈزۈلمەيدۇ.
- تۆپىملىك ئېلىش ئورنى: `UdpRecvBatch::from_net_pool` يادىغۇر ئىچىدىكى `NetBufPool` دىن `SizeClass::K2` (2KB، بىر ئېترنېت رامكىسى بىلەن پروتوكول بېشى) دەرىجىسىدىكى بلىكلارنى ئالىدۇ، مۇقىم زىللىنىشتا پەقەت تۆپىم بلىكىنى قايتۇرىدۇ، يەنە ئاجىرمايدۇ. ھەر بىر ئورۇن يۈكلەنگەندە بىر قېتىم نۆللەش قىلىنىدۇ،`try_recv_batch` شۇڭا بوم ئىچىدىكى تولۇق سىغىمشانلىقنى يادىغۇرغا بىخەتەر تاپشۇرالايدۇ.
- ئوففلود تەڭشەش: `set_gro` قوبۇل بىرلەشتۈرۈشنى ئېچىدۇ/ئوشتۇرىدۇ،`gso_max_seg` بىر سېگمېنتنىڭ ئەڭ چوڭ يۈكىنى خەۋىرلىشىدۇ (1 ئىكەن ئىشلىتىلمەگەنلىكىنى كۆرسىتىدۇ)،`set_tos_ecn` ECN بىتلىرىنى ئېلىپ تۇرىدىغان ئارايۈز تۈرى بايتىنى بەكىتىدۇ. قوللاشسىز پلاتفورمىلار ئىلتىماسنى قوبۇل قىلىپ ئەسلى ھەرىكىتىنى ساقلايدۇ، چاقىرىغۇچى پلاتفورمىنى ئالدىن سىناشنىڭ كېرەكسىزلىكىنى بىلىدۇ.
- نۆۋەتسۈز بوشايتىش: `try_recv_from`،`try_send_to`،`try_recv_batch`،`try_send_batch`،`try_send_gso` پەقەت `WouldBlock` ياكى `EAGAIN` دە `None` قايتۇرىدۇ، قالغان نەتىجىلەر (قىللىق خاتالىقلارنى ئۆز ئىچىگە ئالغان) ھەممىسى `Some` ئىچىدە تولقۇنلۇق كېلىدۇ، رېئاكتور قىللىق خاتالىقنى «ۋاقىتلىق سانلىق مەلۇمات يوق» دەپ سەل قىلىپ قايتا سىناپ بولمايدۇ. `send_gso` بىلەن `try_send_gso` سېگمېنت ئۇزۇنلۇقى 0 بولغاندا `InvalidSegSize` بىلەن رەت قىلىپ بۇففېرنى قايتۇرىدۇ؛ بىر قېتىملىق `try_send_gso` ئەڭ كۆپىدە `BATCH_CAP` سېگمېنتنى قاپلايدۇ، بۇنىڭدىن ئۇزۇن بۇففېر قايتۇرۇلغان بايت سانى بويىچە داۋاملىق يوللىنىدۇ.

## مودۇل قۇرۇلمىسى

- `src/lib.rs`: مودۇل ئېلان قىلىشى ۋە crate يىلتىزىنىڭ تەكشى قايتا ئاتالۇشى.
- `src/error.rs`: `UdpError` نىڭ مەغلۇپ بۆلەكلىرى `Net`،`Io`،`Closed`،`ZeroPoolCnt`،`InvalidSegSize`،`EmptyBatch`،`BatchFull`،`PortOverflow`، ھەمدە `std::io::Error` غا ئايلاندۇرۇش.
- `src/batch.rs`: `BATCH_CAP`،`UdpSendBatch`،`UdpRecvBatch` ۋە ئىككى يۈزلىمە ئىگىلىك ئەمەلىيلەشتۈرۈشى.
- `src/sock.rs`: `UdpSock`،`ConnectedUdp`، يېپىش قوغدىغۇچى ۋە بارلىق يوللاش-ئېلىش يوللىرى.
- `examples/udp_batch.rs`: 64 پاكەت يۈزلىمە يوللاش، يۈزلىمە بوشايتىش ۋە سېگمېنت يوللاشتىن تولۇق كۆرسىتىش.

## ئىشلىتىش مىسالى

تۆۋەندىكى تولۇق ئىجرا قىلىشچان مىسال `examples/udp_batch.rs` بىلەن ماس كېلىدۇ:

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

## لايىھەلەش كۆرۈنمىسى

كۆپ يوللۇق بىرلەشتۈرۈشتىكى ئۆتكۈزۈش ئىككى نەرسىگە باغلىق: بىر قېتىم ئويغىتىشتا نەچچە سانلىق مەلۇمات پاكىتى يەتكۈزۈلىدۇ، ۋە بىر قېتىم سىستېما قۇرۇلمىدا نەچچە پاكەت يوللىنىدۇ. پاكەت بويىچە ئاسىنخرون يوللاش-ئېلىش قىزىق زىللىنىشتا ھەر بىر پاكەت ئۈچۈن بىر قېتىم ھالەت مېخانىزىمى ئويغىتىش تۆلىنىدۇ، يۈزلىمە ئارائۇزى 64 سانلىق مەلۇمات پاكىتىنى بىر قېتىم سىستېما قۇرۇلمىسىغا بېسىدۇ، قىرغاق سېگمېنتلاش (Linux نىڭ GSO، Windows نىڭ USO، macOS نىڭ `sendmsg_x`) بىلەن قوبۇل بىرلەشتۈرۈش (GRO/URO/`recvmsg_x`) بىلەن بىرلىككە، ھەر بىر ئويغىتىشتا يەتكۈزۈلىدىغان بايت سانى بىر نەچچە ھەسسە ئېشىدۇ.

يۈزلىمە ئىدىدى شۇڭا بېكىتىلگەن چەك بويىچە لايىھىلەنگەن. `BATCH_CAP` يىغىش دەۋرى مۇقىمى، ئىككى ئىدىدىن ھەر ئىككىسىنىڭ جەدۋەل ئۇزۇنلۇقى بۇنىڭدىن ئاشمايدۇ، زىللىنىش كۆلەمى پەقەت بىر جايدىن چەكلەنگەن. يوللاش يۈزلىمىسى يۈك بىلەن مەقسەت مەنزىلنى ئىككى پاراللېل جەدۋەلدە ساقلايدۇ، ئىندېكس بويىچە مەنزىل ئېلىنىدۇ، قۇرۇلما ئارىسىدا سەكرەش كېرەك ئەمەس؛ ئېلىش يۈزلىمىسى ھەر بىر ئورۇنغا بىر مېتاسانلىق مەلۇمات تەييارلايدۇ، مەنبە مەنزىلى، يۈك ئۇزۇنلۇقى، ئوففلود سېگمېنت ئۇزۇنلۇقى بىلەن ECN بىتلىرى بىر قېتىمدا قايتۇرۇلىدۇ.

ئېلىش ئورنى بىۋاسىتە يادىغۇر ئىچىدىكى تۆپىمنىڭ 2KB دەرىجىسىدىن كېلىدۇ. 1500 بايتلىق MTU غا پروتوكول بېشى قوشۇلغاندا دەل بىر بلىككە سىغىدۇ، تۆپىم بلىكى زىللىنىشلار ئارىسىدا قايتا-قايتا قايتۇرۇلىدۇ، مۇقىم ھالەتتە ئېلىشتا يەر ئاجىرىمى كېلىپ چىقمايدۇ. ئورۇن يۈكلەنگەندە نۆللەش قىلىنىدۇ، بوم ئىچىدىكى تولۇق سىغىم ھەممىسى ئىگىلەنگەن بايت، نۆۋەتسۈز يۈزلىمە ئېلىش خام كېسىكنى يادىغۇرغا بىخەتەر تاپشۇرالايدۇ.

نۆۋەتسۈز بىلەن ئاسىنخرون ئوخشاش بىر تۈركۈم ھاندلنى ئورتاق ئىشلىتىدۇ، پەرق پەقەت مەنىسىدە. `try_` تۈرى «پەقەت `WouldBlock`/`EAGAIN` بولغاندا `None`» دېگەننى قاتتىق ساقلايدۇ، رېئاكتور ھەقىقىي خاتالىقكە دۇچ كەلگەندە قايتا سىناشقا سىللىمىلىمايدۇ؛ ئاسىنخرون ئارائۇزى داۋاملىق توختىتىش ۋە ئويغىتىشنى ئۆز ئۈستىگە ئالىدۇ. چاقىرىغۇچى ئالدى بىلەن بوشايتىپ كېيىن كۈتسە، ئويغىتىش سانى زىللىنىش سانى بىلەن بىر دەرىجىلىك بولىدۇ.

ھاندلېر سىزىقلىق. `bind`، `bind_with_cfg`، `bind_pool`، `from_std`، `from_unbound` يەككە ئىگىدۇ؛ `close` ۋە `into_connected` قىممەت بويىچە ئېلىۋالىدۇ؛ دېستروكتور `sock_drop` ئارقىلىق چاقىرىش تىرىدى نۆل ئاللوكاتسىيە بىلەن سىنخرون رېلاز قىلىنىدۇ، ئېنىق `close().await` قىلىنغاندىلا ھەرىكەتلەندۈرگۈچنىڭ ئاسىنخرون يېپىلىشىنى ساقلايدۇ ۋە خاتالىق قايتۇرىدۇ، ئىككى يولمۇ دېسكرىپتور سىزىپ چىقارمايدۇ.
