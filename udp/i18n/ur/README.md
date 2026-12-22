[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio کی UDP تہہ۔ یہ [hio_net](https://docs.rs/hio_net) کے سوکیٹ بنیاد اور [hio_trait](https://docs.rs/hio_trait) کے ڈیٹاگرام ڈرائیور معاہدے پر مبنی ہے، جس میں پورٹ پول بائنڈنگ، کنیکٹڈ سوکیٹ، 64 پیکٹ بیچ رسائی اور انتقال، سیگمنٹیشن اور مریج آف لوڈ ٹیوننگ، اور اعلیٰ لوڈ میں کوآروپین تبدیلی کے بغیر نان بلاکنگ فاسٹ پاتھ شامل ہے۔

ڈیٹاگرام اسٹیک کی دو رفتاریں ہیں۔ ایسینک انٹرفیس ٹاسک کو معلق رکھتا ہے اور کورنل کے پیش رفت پر دوبارہ جگاتے ہیں؛ `try_` سلسلہ صرف ایک سسٹم کال بھیجتا ہے، سوکیٹ خالی ہو تو فوراً `None` واپس کرتا ہے۔ ایک ہی ہینڈل دونوں فراہم کرتا ہے، ری ایکٹر پہلے کئی `try_` کالز لگا کر کوئی خالی کر سکتا ہے، اور صرف واقعی خالی ہونے پر ایسینک انتظار پر لوٹتا ہے۔

## بنیادی خصوصیات

- مسلسل پورٹ پول: `UdpSock::bind_pool` `cnt` کے مطابق مسلسل پورٹس بنڈل کرتا ہے۔ جب پورٹ `P` مقرر ہو تو بالترتیب `P, P+1, …` بنڈل ہوتے ہیں؛ جب پورٹ 0 ہو تو پہلے ایک عارضی پورٹ بنڈل کیا جاتا ہے، پھر کیرنل کے منتخب کردہ پورٹ سے اگلے سلاٹس کی بنڈلنگ جاری رکھی جاتی ہے، اس لیے پول کے اندر پورٹس ہمیشہ مسلسل رہتے ہیں۔ جب پورٹس ختم ہو جائیں یا کسی بھی سلاٹ میں ناکامی ہو، تو تمام بنڈل شدہ سوکٹس سینکرونس طور پر آزاد کر دیے جاتے ہیں، کوئی ڈیسکرپٹر باقی نہیں رہتا۔
- ہینڈل سنبھالنا اور ہول پانچنگ: `UdpSock::from_std` پہلے سے بائنڈ شدہ معیاری سوکیٹ کو براہِ راست سنبھالتا ہے، ڈیسکرپٹر دوبارہ نہیں کھولتا، ہول پانچنگ مرحلے میں منتخب کردہ پورٹ اور کورنل کی حالت برقرار رہتی ہے؛ `from_unbound` رجسٹر شدہ ہینڈل کو سنبھالتا ہے۔ `connect` پہلے سے طے شدہ طرف کو مقرر کرتا ہے، `into_connected` ایک ہی ہینڈل پر مشتمل `ConnectedUdp` منتقل کرتا ہے، جو طرف کا پتہ محفوظ رکھتا ہے، اگلے رسائی/انتقال میں پتہ نہیں دیا جاتا۔
- ایک سسٹم کال کی بیچ پروسیسنگ: `UdpSendBatch` `BATCH_CAP` (64) کی حد تک لوڈ اور منزل پتہ جڑوں میں محفوظ کرتا ہے، `UdpRecvBatch` ہر خانے کے لیے ایک لکھا جانے والا بفر اور ایک میٹا ڈیٹا رکھتا ہے۔ دونوں بالترتیب `UdpBatch` اور `UdpBatchMut` کے مالکیت معاہدے کو نافذ کرتے ہیں، کورنل لوڈ پر محیط رہنے کے دوران بیچ کنٹینر محفوظ واپس کر سکتا ہے۔ واپس کی گئی تعداد کورنل کی طرف سے قبول شدہ پیکٹس کی تعداد ہے، جو کوئی لمبائی سے کم ہو سکتی ہے؛ `drain_front` اس بھیجے ہوئے حصے کو ہٹا کر باقی حصے کی بھیجائی جاری رکھ سکتا ہے، خالی کوئی کی بیچ بھیجائی `EmptyBatch` سے رد کی جاتی ہے اور ڈرائیور تک نہیں پہنچتی۔
- پول شدہ ریسپانسٹ خانے: `UdpRecvBatch::from_net_pool` کور اندر `NetBufPool` سے `SizeClass::K2` (2KB، ایک ایتھر奈ٹ فریم کے ساتھ پروٹوکول ہیڈر) درجے کے بلاک اقرض کرتا ہے، مستحکم بریسٹ میں صرف پول بلاک واپس ہوتے ہیں، نئی تقسیم نہیں ہوتی۔ ہر خانہ لوڈ وقت پر ایک بار صفر کیا جاتا ہے، اس لیے `try_recv_batch` پوری گنجائش کو محفوظ طریقے سے کورنل کے حوالے کر سکتا ہے۔
- آف لوڈ ٹیوننگ: `set_gro` ریسپانسٹ مریج آن/آف کرتا ہے، `gso_max_seg` واحد سیکشن کی زیادہ سے زیادہ لوڈ رپورٹ کرتا ہے (1 کا مطلب عدم حمایت ہے)، `set_tos_ecn` ECN بیٹس والی ٹریفک کلاس بائٹ مقرر کرتا ہے۔ غیر معاون پلیٹ فارم درخواست قبول کرتا ہے اور موجودہ رویہ برقرار رکھتا ہے، کالر کو پلیٹ فارم کی جانچ کرنے کی ضرورت نہیں۔
- نان بلاکنگ ڈرین: `try_recv_from`، `try_send_to`، `try_recv_batch`، `try_send_batch`، `try_send_gso` صرف `WouldBlock` یا `EAGAIN` پر `None` واپس کرتے ہیں، باقی تمام نتائج (شامل سخت ہدے) `Some` میں پیچھے دیے جاتے ہیں، ری ایکٹر سخت ہدے کو "موقت طور پر ڈیٹا نہیں" سمجھ کر دوبارہ کوشش نہیں کرتا۔ `send_gso` اور `try_send_gso` سیکشن لمبائی 0 پر `InvalidSegSize` سے رد کرتے ہیں اور بفر واپس کرتے ہیں؛ ایک `try_send_gso` زیادہ سے زیادہ `BATCH_CAP` سیکشنز کو احاطہ کرتا ہے، لمبے بفر کو واپس کی گئی بائٹس کی تعداد کے مطابق جاری رکھا جاتا ہے۔

## ماڈول ساخت

- `src/lib.rs`: ماڈول اعلان اور crate جڑ فلیٹ ری ایکسپورٹ۔
- `src/error.rs`: `UdpError` کی ناکامی شاخیں `Net`، `Io`، `Closed`، `ZeroPoolCnt`، `InvalidSegSize`، `EmptyBatch`، `BatchFull`، `PortOverflow`، اور `std::io::Error` میں تبدیلی۔
- `src/batch.rs`: `BATCH_CAP`، `UdpSendBatch`، `UdpRecvBatch` اور دو بیچ مالکیت نافذ کرنے والے۔
- `src/sock.rs`: `UdpSock`، `ConnectedUdp`، بندگی گارڈ اور تمام رسائی/انتقال پاتھ۔
- `examples/udp_batch.rs`: 64 پیکٹ بیچ بھیجائی، بیچ ڈرین اور سیگمنٹڈ بھیجائی کا مکمل نمونہ۔

## استعمال کے نمونے

درج ذیل مکمل قابلِ عمل نمونہ `examples/udp_batch.rs` کے مطابق ہے:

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

## ڈیزائن پس منظر

ملٹی پاتھ ایگری گیشن کی ٹھوٹ پٹ کو دو چیزوں پر منحصر ہے: ایک جگاتے پر کتنے ڈیٹاگرام لے جا سکتے ہیں، اور ایک سسٹم کال میں کتنے جمع کیے جا سکتے ہیں۔ پیکٹ وار ایسینک رسائی/انتقال میں ہر پیکٹ کو ایک اسٹیٹ مشین جگاتے کی قیمت دینی پڑتی ہے، بیچ انٹرفیس 64 ڈیٹاگرامز کو ایک سسٹم کال میں دبا دیتا ہے، ہارڈویر سیگمنٹیشن (Linux میں GSO، Windows میں USO، macOS میں `sendmsg_x`) اور ریسپانسٹ مریج (GRO/URO/`recvmsg_x`) کے ساتھ، ہر جگاتے پر منتقل کردہ بائٹس کی تعداد چند گنا بڑھ جاتی ہے۔

بیچ کنٹینر اس لیے مقررہ حد پر ڈیزائن کیا گیا۔ `BATCH_CAP` کمپائل ٹائم مستقل ہے، دونوں کنٹینرز کی ٹیبل لمبائی اس سے زیادہ نہیں، بریسٹ پیمار صرف ایک جگہ پر محدود ہے۔ بھیجائی بیچ لوڈ اور منزل پتہ دو متوازی ٹیبلز میں رکھتا ہے، انڈیکس سے پتہ لیا جاتا ہے، ڈھانچوں کے درمیان لفظ نہیں چاہیے؛ ریسپانسٹ بیچ ہر خانے کے ساتھ ایک میٹا ڈیٹا جوڑتا ہے، سورس پتہ، لوڈ لمبائی، آف لوڈ سیکشن لمبائی اور ECN بیٹس ایک ساتھ واپس آتے ہیں۔

ریسپانسٹ خانے براہِ راست کور اندر پول کے 2KB درجے سے آتے ہیں۔ 1500 بائٹ MTU پروٹوکول ہیڈر کے ساتھ بالکل ایک بلاک میں آتا ہے، پول بلاک بریسٹ کے درمیان بار بار واپس ہوتے ہیں، مستحکم حالت میں ریسپانسٹ میں ہاپ تقسیم نہیں ہوتی۔ خانے لوڈ وقت پر صفر کیے جاتے ہیں، پوری گنجائش اس لیے ابتدائی کردہ بائٹس ہیں، نان بلاکنگ بیچ ریسپانسٹ کورنل کو بالیک سلائیس دے سکتا ہے بغیر غیر ابتدائی پڑنے کے۔

نان بلاکنگ اور ایسینک ایک ہی بیچ ہینڈلز شریک کرتے ہیں، فرق صرف معنی میں ہے۔ `try_` سلسلہ سختی سے "صرف `WouldBlock`/`EAGAIN` `None` ہے" پر عمل کرتا ہے، ری ایکٹر واقعی ہدے سے متعلق ہو تو دوبارہ کوشش کی گمراہی نہیں ہوتی؛ ایسینک انٹرفیس معلق رکھنے اور جگانے کی ذمہ داری جاری رکھتا ہے۔ کالر پہلے ڈرین کر سکتا ہے پھر انتظار کر سکتا ہے، جگانے کی تعداد کو بریسٹ کی تعداد کے مساوی درجے پر محدود کر سکتا ہے۔

ہینڈلز لائنیر ہیں۔ `bind`، `bind_with_cfg`، `bind_pool`، `from_std`، `from_unbound` منفرد مالکیت منتقل کرتے ہیں، `close` اور `into_connected` ویلیو کے ذریعے لے جاتے ہیں؛ ڈیسٹرکشن `sock_drop` کے ذریعے کالنگ تھریڈ پر صفر الائنس سینکرونس ریلیز کرتی ہے، واضح `close().await` ہی ڈرائیور کی ایسینک بندش کا انتظار کرتا ہے اور غلطی واپس کرتا ہے، دونوں راستوں میں ڈیسکرپٹر کی لیک نہیں ہوتی۔
