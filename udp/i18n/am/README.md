[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

የ hio የ UDP ንዝሮ። በ [hio_net](https://docs.rs/hio_net) ሶኬት መሠረት እና በ [hio_trait](https://docs.rs/hio_trait) የዳታግራም ገብነት ስምምነት ላይ፣ የፖርት ጥላ መያዝ፣ የተገናኘ ሶኬቶች፣ የ 64 ፓኬት ቅጥያ ማስገባትና ማስወጣት፣ የመክፈልት እና የማገናዘብ ኦፎልድ ጥበደኝነት፣ እንዲሁም በሞቀ ታፍታቶች ውስጥ ኮሮችን ሳይቀይር የማይቆም ፈጣን መንገድ ያቀርባል።

የዳታግራም መዋቅሩ ሁለት ፍጥነት አለው። የአሲንክሮናስ መተግበሪያ ሥራን ይያዛል፣ ክርክ ወደፊት እስኪሄድ ድረስ ይጠብቃል፤ የ `try_` ስርዓት አንድ ጊዜ ብቻ ውጤታማ ሥርዓት ጠቀሜታን ያስጀምራል፣ ሶኬቱ ባዝቧል ሲሆን ወዲያውኑ `None` ይመልሳል። ተመሳሳይ ሳህን ሁለቱንም በአንድ ጊዜ ይሰጣል፤ ሪአክተሩ በመጀመሪያ ብዙ `try_` ጠቀሜታዎችን ቀስጥሮ ሰራጁን ሙሉ ለሙሉ ማቅረብ ይችላል፣ ብታድ ሲባዝቅ ብቻ ወደ አሲንክሮናስ ጠባይ ይመለሳል።

## ዋና ድንኬቶች

- ተከብብ ፖርት ግዕዝ፦ `UdpSock::bind_pool` በ `cnt` መሰረት ተከብብ ፖርቶችን ይገዛል። ፖርት `P` ሲቀመጥ በተከባባይ `P, P+1, …` ይገዛል፤ ፖርቱ 0 ከሆነ መጀመሪያ ጊዜኛ ፖርት ይገዛል፣ ከዚያም በቁልፍ (kernel) የተመረጠው ፖርት ቀጣዩ ስፍቶችን ይቀጥላል፣ ስለዚህ በግዕዙ ውስጥ ያሉ ፖርቶች ሁልጊዜ ተከብብ ናቸው። ፖርቶች ከተጠናከሩ ወይም ማንኛውም ስፍት ከዘገተ፣ የተገዙ ሶኬቶች ሁሉ በድርቀት ይቀርጻሉ፣ ደረጃ አይተርፍም።
- የሳህን ግዥ እና ጥቆት፦ `UdpSock::from_std` ቀድሞ የተያዘ መደበኛ ሶኬትን ቀጥቶ ይቀበላል፣ መግለጫውን ዳግም አያከፍትም፤ የጥቆት ደረጃ ላይ የተመረጠው ፖርት እና የክርክ ሁነታ ሳይቀየር ይቆያል። `from_unbound` አልተመዝገበም ያለውን ሳህን ይቀበላል። `connect` ንዑስ ተቀባይን ይይዛል፣ `into_connected` ተመሳሳይ ሳህንን ጠጥቶ ያለውን `ConnectedUdp` ይሰጣል፤ ይህ ደግሞ የተቀባይን አድራሻ ይያዛል፣ ቀጣይ ማስገባትና ማስወጣት አድራሻ አይላልም።
- የአንድ ውጤታማ ሥርዓት ጠቀሜታ ቅጥያ፦ `UdpSendBatch` በ `BATCH_CAP` (64) የላይ ገደብ ጭነትን እና ግብ ቦታን በጥንድ ይጠብቃል፣ `UdpRecvBatch` ለእያንዳንዱ ቦታ አንድ ጽሕፈት ክፍል እና አንድ ሜታዳታ ያዘጋጃል። ሁለቱም በተገልጋይ `UdpBatch` እና `UdpBatchMut` የሥጋት ስምምነትን ይረዳሉ፣ ክርክ ጭነቱን ሲያይዝ ቅጥያ አሠራሩ ላኪት መመለስ ይችላል። የተመለሰው ቁጥር ክርክ የቀበላቸው ፓኬቶች ናቸው፣ ከሰራጁ ርዝመት ይልት ሊያንሱ ይችላሉ፤ `drain_front` የተላኩትን ቀዳሚ ክፍል ያስወግዳል፣ ከዚያ ቀሪውን መላክ ይቀጥላል፤ ባዝቧል ሰራጅ ቅጥያ ማስገባት በ `EmptyBatch` ይታከላል፣ ወደ ገብነት አይወርድም።
- የባልክ ማስወጣት ቦታዎች፦ `UdpRecvBatch::from_net_pool` ከክርክ ውስጥ `NetBufPool` `SizeClass::K2` (2KB፣ አንድ የኢትርነት ፍረም እና የፕሮቶኮል ራስ) ደረጃን ይቀበላል፣ በሰላማዊ ታፍታቶች ውስጥ የባልክ ቦታዎችን ብቻ ይመልሳል፣ አዳዲስ አይመድብም። እያንዳንዱ ቦታ በመጫን ጊዜ አንድ ጊዜ ይታጠባል፣ `try_recv_batch` ስለዚህ ሙሉን ተቀባይነት ወደ ክርክ በላኪት ሊሰጥ ይችላል።
- ኦፎልድ ጥበደኝነት፦ `set_gro` የማገናዘብ መገናዘብ ይቀያይራል፣ `gso_max_seg` የአንድ ክፍል ፕጣ ወሳኝ ጭነትን ይሰጣል (1 ማለት አይደግፍም)፣ `set_tos_ecn` የ ECN ቦታዎችን የሚሸካ የፍሰት አይነት ሃያ ቢት ይጠራል። ያልረጎበሩ መዋቅሮች ጠያቂውን ይቀበላሉ ግን ዋና ዘርፋቸውን ይቆጣጠራሉ፣ ጠቀሚያ መዋቅር ማጥያቂያ ሳይሰራ ይችላል።
- የማይቆም ማቅረብ፦ `try_recv_from`፣ `try_send_to`፣ `try_recv_batch`፣ `try_send_batch`፣ `try_send_gso` ብቻ በ `WouldBlock` ወይም `EAGAIN` ጊዜ `None` ይመልሳሉ፣ ሌሎች ውጤቶች (እንደ ጠንካራ ስህተቶች) ሁሉ በ `Some` ውስጥ ይገኛሉ፣ ሪአክተሩ ጠንካራ ስህተትን «ጊዜያዊ ዳታ የለም» ብሎ መዳግም አይደረግም። `send_gso` እና `try_send_gso` ክፍል ርዝመት 0 ሲሆን በ `InvalidSegSize` ይታከላሉ ማኑከረውን ይመልሳሉ፤ አንድ `try_send_gso` ከ `BATCH_CAP` ክፍሎች ባልበለጠ አይገለጽም፣ ያረጉ ማኑከረዎች በተመለሰው ባይት ቁጥር ተከታታይ መላክ ይቀጥላሉ።

## የሞዱል መዋቅር

- `src/lib.rs`፦ የሞዱል መግለጫዎች እና በ crate መሠረት ላይ ያለ ል፠ ዳግማዊ ማስገባት።
- `src/error.rs`፦ `UdpError` የግፈታ ቅጣቶች `Net`፣ `Io`፣ `Closed`፣ `ZeroPoolCnt`፣ `InvalidSegSize`፣ `EmptyBatch`፣ `BatchFull`፣ `PortOverflow`፣ እንዲሁም ወደ `std::io::Error` መቀየር።
- `src/batch.rs`፦ `BATCH_CAP`፣ `UdpSendBatch`፣ `UdpRecvBatch` እና ሁለቱ የቅጥያ ሥጋት ስሌቶች።
- `src/sock.rs`፦ `UdpSock`፣ `ConnectedUdp`፣ የመዝጊያ መጠበቂያ እና ሁሉም የማስገባት/ማስወጣት መንገዶች።
- `examples/udp_batch.rs`፦ የ 64 ፓኬት ቅጥያ ማስገባት፣ ቅጥያ ማቅረብ እና የመክፈልት ማስገባት ሙሉ ምሳሌ።

## የጥቀም ምሳሌ

የሚከተለው ሙሉ ሊሰራ የሚችል ምሳሌ ከ `examples/udp_batch.rs` ጋር ይዛመዳል፦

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

## የዲዛይን ሥራ

የብዙ መንገድ ጥገና ብቃት ሁለት ነገሮችን ይመርጣል፦ አንድ ጊዜ ሲተነሳ ስንት ዳታግራሞች ይያዛሉ፣ እና አንድ ውጤታማ ሥርዓት ጠቀሜታ ስንትን ያስጀምራል። ፓኬት በፓኬት አሲንክሮናስ ማስገባት/ማስወጣት በሞቀ ታፍታቶች ውስጥ ለእያንዳንዱ ፓኬት የሁነታ ሞገስ ጊዜ አስፈልጎታል፣ ቅጥያ መተግበሪያ 64 ዳታግራሞችን ወደ አንድ ውጤታማ ሥርዓት ጠቀሜታ ያስቀምጣል፣ ከቁሳቁስ መክፈልት (Linux GSO፣ Windows USO፣ macOS `sendmsg_x`) እና የማገናዘብ መገናዘብ (GRO/URO/`recvmsg_x`) ጋር በመጣመር፣ በእያንዳንዱ ጊዜ የሚያጓጓዙ ባይቶች በጉዱ ላይ ይጨምራሉ።

ስለዚህ ቅጥያ አሠራሮች በቋሚ ገደብ ይታወቃሉ። `BATCH_CAP` የኮምፒል ጊዜ ሀሳብ ነው፣ ሁለቱም አሠራሮች ሰሌዳ ርዝመት ከዚህ አይብረግም፣ የታፍታ መጠን በአንድ ቦታ ብቻ ይገደባል። የማስገባት ቅጥያ ጭነትን እና ግብ ቦታን በሁለት ሰፊ ሰሌዳዎች ውስጥ ያስቀምጣል፣ በመለያ ቁጥር ቦታ ይይዛል፣ በሕጻፎች መካከል ማምራት አያስፈልግም፤ የማስወጣት ቅጥያ ለእያንዳንዱ ቦታ አንድ ሜታዳታ ያዘጋጃል፣ ምንጭ ቦታ፣ ጭነት ርዝመት፣ ኦፎልድ ክፍል ርዝመት እና ECN ቦታ ሁሉ በአንድ ጊዜ ይመለሳሉ።

የማስወጣት ቦታዎች ቀጥተኛ ከክርክ ውስጡ ባልክ 2KB ደረጃ ናቸው። 1500 ባይት MTU ጋር የፕሮቶኮል ራስ በትክክል አንድ ቁጠባ ውስጥ ይገባል፣ የባልክ ቦታዎች በታፍታቶች መካከል ይቀራረባሉ፣ በሰላማዊ ሁኔታ ውስጥ ማስወጣት የመድብ ያልሰራ ሥራ አይፈጥርም። ቦታዎች በመጫን ጊዜ ይታጠባሉ፣ ሙሉ ተቀባይነት ስለዚህ ሁሉ የተጠቀሙ ባይቶች ናቸው፣ የማይቆም ቅጥያ ማስወጣት ላምራ ሽፋን ወደ ክርክ ማስገባት ያስችላል ሌልሳይ ዘገያ ሳይኖር።

የማይቆም እና አሲንክሮናስ ተመሳሳይ ሳህን ይካፈላሉ፣ ልዩነቱ ትርጉም ብቻ ነው። የ `try_` ስርዓት በቀዝቼ «ብቻ `WouldBlock`/`EAGAIN` ሲሆን `None`» ይከተላል፣ ሪአክተሩ እውነተኛ ስህተት ሲያጋጥም ተሳታፎ መዳግም አይሆንም፤ አሲንክሮናስ መተግበሪያ ግን ግጥምና ጉነኝ ይቀጥላል። ጠቀሚያ መጀመሪያ ማቅረብ ከግባ ጠባይ ይችላል፣ የጉነኝ ቁጥር ከታፍታ ቁጥር ጋር በተመሳሳይ ደረጃ ላይ ማውረድ ይችላል።

ህንጻዎች ሪኒየር ናቸው። `bind`፣ `bind_with_cfg`፣ `bind_pool`፣ `from_std`፣ `from_unbound` ባለቤትነትን ያስጠፋሉ፤ `close` እና `into_connected` በቋን ያዙ፤ መፍን በ `sock_drop` በሚጠራው ግድ (calling thread) በዜሮ-ግዥ (zero-allocation) በድርቀት ይቀርጻል፣ ንጽጽር `close().await` ግን ድራይቨርን ገጣጭ (asynchronous) መዝጋት ይጠባባቃል እና ስህተት ይመልሳል፣ ሁለቱም መንገዶች ደረጃን አይፈሳጉም።
