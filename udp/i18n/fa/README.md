[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

لایه UDP در hio. این لایه بر بستر سوکت [hio_net](https://docs.rs/hio_net) و قرارداد درایور داده‌گرامی [hio_trait](https://docs.rs/hio_trait)، امکان اتصال استخر پورت، سوکت‌های متصل، انتقال داده‌ای ۶۴ بسته‌ای، تنظیم آفلودِ تقسیم‌بندی و ادغام، و مسیر سریع غیرمسدودکننده بدون تعویض کوروتین در برست‌های پرتراکم را فراهم می‌کند.

استک داده‌گرامی دو سرعت دارد. رابط ناهم‌زمان وظیفه را تعلیق می‌کند و منتظر می‌ماند تا هسته پیشروی‌ای بدهد و آن را بیدار کند؛ مجموعه `try_` تنها یک فراخوانی سیستمی می‌فرستد و اگر صف سوکت خالی باشد فوراً `None` برمی‌گرداند. یک مجموعه دستگیره هم‌زمان هر دو را در اختیار می‌دهد؛ رِاکتور می‌تواند ده‌ها `try_` پشت‌سرهم بفرستد تا صف را تخلیه کند و تنها وقتی واقعاً خالی بود به انتظار ناهم‌زمان برگردد.

## ویژگی‌های محوری

- استخر پورت‌های پیوسته: `UdpSock::bind_pool` پورت‌های پیوسته را به‌تعداد `cnt` متصل می‌کند. هنگام مشخص‌شدن پورت `P`، به‌توالی `P, P+1, …` را متصل می‌کند؛ اگر پورت 0 باشد، ابتدا یک پورت موقت متصل شده و سپس اسلات‌های بعدی را با پورت انتخاب‌شده توسط هسته ادامه می‌دهد؛ بنابراین پورت‌های استخر همواره پیوسته باقی می‌مانند. در صورت اتمام پورت‌ها یا ناکامی هر اسلات، تمام سوکت‌های متصل‌شده به‌صورت همزمان آزاد می‌شوند و هیچ توصیف‌کننده‌ای باقی نمی‌ماند.
- دریافت دستگیره و سوراخ‌کاری: `UdpSock::from_std` مستقیماً سوکت استانداردِ متصل‌شده را می‌پذیرد، توصیف‌گر را دوباره باز نمی‌کند و پورت و وضعیت هسته‌ای انتخاب‌شده در مرحله سوراخ‌کاری بدون تغییر حفظ می‌شوند؛ `from_unbound` دستگیره‌ای را می‌پذیرد که هنوز ثبت نشده است. `connect` نقطه مقابل پیش‌فرض را ثابت می‌کند، `into_connected` یک `ConnectedUdp` که با همان دستگیره است تحویل می‌دهد؛ این شیء آدرس نقطه مقابل را ذخیره می‌کند و در انتقال‌های بعدی دیگر آدرس لازم نیست.
- پردازش دسته‌ای با یک فراخوانی سیستمی: `UdpSendBatch` بار و آدرس مقصد را به‌جفت و حداکثر تا `BATCH_CAP` (۶۴) ذخیره می‌کند؛ `UdpRecvBatch` برای هر اسلات یک بافر قابل‌نوشتن و یک سطر متاداده آماده می‌کند. این دو به‌ترتیب قرارداد مالکیت `UdpBatch` و `UdpBatchMut` را پیاده‌سازی می‌کنند و در مدتی که هسته بار را در اختیار دارد، ظرفیت دسته‌ای می‌تواند به‌طور ایمن بازگردد. عدد برگشته تعداد بسته‌های پذیرفته‌شده توسط هسته است و ممکن است کمتر از طول صف باشد؛ `drain_front` پیش‌فیکسِ فرستاده‌شده را حذف می‌کند و ارسال بخش باقی‌مانده ادامه می‌یابد، و ارسال دسته‌ای با صف خالی با `EmptyBatch` رد می‌شود و به درایور منتقل نمی‌گردد.
- اسلات‌های دریافتی استخری: `UdpRecvBatch::from_net_pool` بلوک‌های رده `SizeClass::K2` (۲ کیلوبایت، یک فریم اترنت به‌علاوه سر پروتکل) را از `NetBufPool` داخل هسته قرض می‌گیرد؛ در برست‌های پایدار فقط بلوک‌های استخر بازیابی می‌شوند و تخصیص جدیدی انجام نمی‌شود. هر اسلات هنگام بارگذاری یک‌بار صفر می‌شود، بنابراین `try_recv_batch` می‌تواند کل ظرفیت بلوک را ایمن به هسته بسپارد.
- تنظیم آفلود: `set_gro` ادغام دریافتی را روشن/خاموش می‌کند، `gso_max_seg` بیشینه بارِ یک قطعه را گزارش می‌دهد (۱ یعنی پشتیبانی نمی‌شود)، `set_tos_ecn` بایت کلاس ترافیکِ حامل بیت‌های ECN را تنظیم می‌کند. پلتفرم‌های بدون پشتیبانی درخواست را پذیرفته و رفتار قبلی را حفظ می‌کنند؛ کلیه‌کننده نیازی به شناسایی پلتفرم ندارد.
- تخلیه غیرمسدودکننده: `try_recv_from`، `try_send_to`، `try_recv_batch`، `try_send_batch`، `try_send_gso` به‌طور سخت‌گیرانه تنها در صورت `WouldBlock` یا `EAGAIN` مقدار `None` برمی‌گردانند؛ سایر نتایج (شامل خطاهای سخت) در `Some` قرار می‌گیرند و رِاکتور خطاهای سخت را به‌عنوان «فعلاً داده‌ای نیست» تفسیر نکرده و دوباره تلاش نمی‌کند. `send_gso` و `try_send_gso` در صورت طول قطعه صفر، با `InvalidSegSize` رد می‌شوند و بافر را برمی‌گردانند؛ یک `try_send_gso` حداکثر `BATCH_CAP` قطعه را پوشش می‌دهد و بافرهای طولانی‌تر بر اساس تعداد بایت‌های برگشته ادامه ارسال می‌یابند.

## ساختار ماژول‌ها

- `src/lib.rs`: اعلام ماژول‌ها و بازخروج تخت (ری‌اکسپورت) از ریشه crate.
- `src/error.rs`: شاخه‌های شکست `UdpError`: `Net`، `Io`، `Closed`، `ZeroPoolCnt`، `InvalidSegSize`، `EmptyBatch`، `BatchFull`، `PortOverflow`، و تبدیل به `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`، `UdpSendBatch`، `UdpRecvBatch` و دو پیاده‌سازی مالکیت دسته‌ای.
- `src/sock.rs`: `UdpSock`، `ConnectedUdp`، نگهبانِ بستن و تمامی مسیرهای انتقال.
- `examples/udp_batch.rs`: نمایش کامل ارسال دسته‌ای ۶۴ بسته، تخلیه دسته‌ای و ارسال قطعه‌قطعه.

## نمونه استفاده

نمونه زیر کامل و قابل‌اجرا است و با `examples/udp_batch.rs` مطابقت دارد:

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

## زمینه طراحی

نرخ عبور جمع‌بندی چندمسیره به دو چیز بستگی دارد: چند داده‌گرام در هر بیدار شدن قابل انتقال است و چند بسته در هر فراخوانی سیستمی قابل ثبت است. انتقال ناهم‌زمان بسته‌به‌بسته در برست‌های پرتراکم، برای هر بسته یک‌بار هزینه بیدار شدن ماشهین حالت دارد؛ رابط دسته‌ای ۶۴ داده‌گرام را در یک فراخوانی سیستمی فشرده می‌کند و به‌همراه آفلودِ سخت‌افزاری تقسیم‌بندی (GSO در Linux، USO در Windows، `sendmsg_x` در macOS) و ادغام دریافتی (GRO/URO/`recvmsg_x`)، تعداد بایت‌های جابه‌جا شده در هر بیدار شدن چندبرابر می‌شود.

ظرفیت‌های دسته‌ای به‌این‌دلیل با سقف ثابت طراحی شده‌اند. `BATCH_CAP` یک ثابت زمان کامپایل است؛ طول جدول هر دو ظرفیت از آن فراتر نمی‌رود و مقیاس برست تنها در یک نقطه محدود می‌شود. دسته‌ایِ ارسال بار و آدرس مقصد را در دو جدول موازی قرار می‌دهد؛ آدرس با ایندکس گرفته می‌شود و پرش بین سازه‌ها لازم نیست. دسته‌ایِ دریافت برای هر اسلات یک سطر متاداده قرار می‌دهد؛ آدرس مبدأ، طول بار، طول قطعه آفلود و بیت ECN یک‌جا برگردانده می‌شود.

اسلات‌های دریافتی مستقیماً از رده ۲ کیلوبایتی استخر داخل هسته می‌آیند. MTU ۱۵۰۰ بایتی به‌علاوه سر پروتکل دقیقاً در یک بلوک جا می‌شود؛ بلوک‌های استخر بین برست‌ها مکرراً بازیابی می‌شوند و در حالت پایدار، دریافت تخصیص روی هیپ ایجاد نمی‌کند. اسلات هنگام بارگذاری صفر می‌شود، بنابراین کل ظرفیت بلوک بایت‌های اولیه‌سازی‌شده است و دریافت دسته‌ای غیرمسدودکننده می‌تواند یک اسلایس خام را به هسته بسپارد بدون خطر خواندن داده‌ای اولیه‌سازی‌نشده.

غیرمسدودکننده و ناهم‌زمان از یک مجموعه دستگیره استفاده می‌کنند؛ تفاوت فقط در سِمانتیک است. مجموعه `try_` به‌دقت از قاعده «فقط `WouldBlock`/`EAGAIN` منجر به `None` می‌شود» پیروی می‌کند و رِاکتور هنگام مواجهه با خطای واقعی فریب نخورده و دوباره تلاش نمی‌کند؛ رابط ناهم‌زمان همچنان وظیفه تعلیق و بیدار کردن را بر عهده دارد. کلیه‌کننده می‌تواند ابتدا صف را تخلیه کند و سپس منتظر بماند، تا تعداد بیدار شدن‌ها به همان مرتبۀ تعداد برست‌ها برسد.

دستگیره خطی است. `bind`، `bind_with_cfg`، `bind_pool`، `from_std` و `from_unbound` مالکیت یکتا را تحویل می‌دهند و `close` و `into_connected` آن را به‌صورت مقدار دریافت می‌کنند؛ تخریب از طریق `sock_drop` در رشتهٔ فراخوانی بدون تخصیص حافظه به‌صورت همزمان انجام می‌شود و تنها `close().await` صریح انتظار بستن ناهمگام توسط درایور را می‌کشد و خطا را بازمی‌گرداند؛ در هیچ‌کدام از این دو مسیر توصیف‌کننده‌ای نشت نمی‌کند.
