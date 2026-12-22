[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

لایهٔ سوکت دامنهٔ Unix در hio. بر روی رابط مسیر `UdsDriver` در [hio_trait](https://docs.rs/hio_trait) جریان‌های متصل، شنونده‌ها و نیمه‌های خواندن و نوشتن را فراهم می‌کند و ارتباطات داخل یک دستگاه مانند IPC محلی و SSH Agent را در یک حلقهٔ رویدادی تک‌هسته‌ای جمع می‌بندد.

رابط فقط `Path` را می‌پذیرد و انواع توصیفگر، ساختارهای نشانی یا ثابت‌های پلتفرم را لو نمی‌دهد؛ تمام توانمندی‌های پایه به درایور واگذار شده است، داخل کریت هیچ‌گونه کامپایل مشروط پلتفرم وجود ندارد و وابستگی‌ای به TCP، UDP، DNS، فایل یا بسته‌های همگام ندارد.

دسته‌ها بر اساس مالکیت مدیریت می‌شوند: `connect`، `accept` و `accept_unbound` دسته‌های ثبت‌شده یا هنوز ثبت‌نشد را تحویل می‌دهند؛ `close().await` در انتظار اتمام بستن توسط درایور می‌ماند و خطا را بازمی‌گرداند؛ و داسکاتور از طریق `sock_drop` روی نخ فراخوان‌کننده بدون تخصیص حافظه، به‌صورت همگام دسته را آزاد می‌کند. دو نیمهٔ جدا‌شده یک نگهبان مشترک دارند و اتصال تنها هنگام داسکاتور یافتن آخرین نیمه بسته می‌شود، از این‌رو شمارندهٔ اتمیک یا قفل لازم نیست.

## ویژگی‌های اصلی

- اتصال مسیر و مسیرهای معیوب: `UnixListener::bind` و `bind_with_backlog` فقط مسیر را به `UdsDriver::uds_bind` می‌سپارند. آیا یک ورودی معیوب قابل بازیابی است یا نه را درایور تعیین می‌کند؛ این بسته هرگز به‌صورت کورکورانه فایل را حذف نمی‌کند، بنابراین روی سوکتِ در حال شنود یا فایلِ نامربوط نخواهد نوشت.
- دو حلقهٔ پذیرش: `accept_unbound` دستاوردی هنوز ثبت‌نشده برمی‌گرداند؛ فراخوان می‌تواند در این هسته آن را به عهده بگیرد یا ابتدا به سیاست جایگذاری بسپارد؛ `accept` در این هسته به عهده گرفته می‌شود؛ `serve` اتصالات را به‌صورت سریال در محل پردازش می‌کند؛ `serve_concurrent` برای هر اتصال یک وظیفهٔ تک‌هسته‌ای می‌سازد و پردازنده‌های کند حلقهٔ پذیرش را معطل نمی‌کنند.
- وام‌گیری و شکافت مالکیت: `split` `ReadHalf` و `WriteHalf` را به‌صورت وام می‌دهد، تخصیصی انجام نمی‌دهد و شمارندهٔ ارجاع اضافه نمی‌کند؛ `into_split` دو نیمهٔ مالکیت‌دار با گارد مشترک تحویل می‌دهد، خواندن و نوشتن می‌توانند همزمان در دو وظیفه پیش بروند و دستاورد هنگام محو شدن آخرین نیمه بسته می‌شود. `OwnedReadHalf::reunite` دو نیمهٔ یک جریان را دوباره به `UnixStream` برمی‌گرداند و جفت‌سازی بین‌جریان `ReuniteError` همراه با دو نیمه برمی‌گرداند.
- انتقال دستاورد اختیاری: وقتی درایور `UdsHandlePassDriver` را پیاده‌سازی کند، `send_with_handle` و `recv_with_handle` توصیفگر بومی را به‌صورت اتمیک در یک پیام ارسال و دریافت می‌کنند، برای تحویل فایل یا سوکتِ بازِ‌شده به فرآیندهای هم‌دستگاه.

## ساختار ماژول‌ها

- `src/lib.rs`: اعلام ماژول‌ها و بازتعریف در ریشهٔ کریت.
- `src/error.rs`: شاخه‌های خطای `UdsError` شامل `Net`، `Io`، `Closed` و تبدیل به `std::io::Error`.
- `src/stream.rs`: `UnixStream`، اتصال و تصاحب، بستن، دست‌به‌دست کردن دسته، و آزادسازی همگام دسته هنگام داسکاتور.
- `src/listener.rs`: `UnixListener`، `DEFAULT_BACKLOG` و دو حلقهٔ پذیرش.
- `src/split.rs`: `ReadHalf`، `WriteHalf`، `OwnedReadHalf`، `OwnedWriteHalf`، گارد مشترک داخلی و `ReuniteError`.
- `examples/uds_agent.rs`: نمایش درخواست-پاسخ عامل SSH شبیه‌سازی‌شده با چارچوب پیشوند طول.

## نمونه‌های استفاده

نمونهٔ کامل و قابل‌اجرای زیر معادل `examples/uds_agent.rs` است؛ روی پس‌زمینهٔ حافظه‌ای قطعی اجرا می‌شود و رفتار یکسانی در همه پلتفرم‌ها دارد:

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

## زمینهٔ طراحی

جریان‌های محلی نشانی شبکه‌ای ندارند، فقط یک مسیر دارند. پس از یکپارچه‌سازی نشانی‌ها به‌صورت `Path`، فراخوانان نیازی به دانستن نوع توصیفگر، روش رمزگذاری `sockaddr_un` یا ثابت‌های پلتفرم ندارند؛ اتصال، شنود، پذیرش و برقراری اتصال همگی به `UdsDriver` واگذار شده و داخل کریت کامپایل مشروط پلتفرم وجود ندارد.

معنای مسیرهای معیوب به درایور واگذار شده چون فقط درایور علت شکست اتصال در پلتفرمِ فعلی را می‌داند. macOS و Linux می‌توانند با یک اتصال آزمایشی «هیچ‌کس در حال شنود نیست» را از «فایل هنوز در حال استفاده است» متمایز کنند، اما قوانین `AF_UNIX` در Windows نیز متفاوت است؛ اگر `hio_uds` خودش `remove_file` را صدا می‌زد، ممکن بود مسیری که در حال شنود است یا فایلِ نامربوط را حذف کند.

بستن خطی است. `close().await` صریح در انتظار اتمام کار درایور می‌ماند و خطا را بازمی‌گرداند؛ داسکاتور از طریق `sock_drop` روی نخ فراخوان‌کننده بدون تخصیص حافظه، به‌صورت همگام دسته را آزاد می‌کند و به اجراکننده وابسته نیست؛ در هیچ‌یک از این دو مسیر نشتی توضیح‌نما رخ نمی‌دهد. تقسیم‌بندی فقط درون یک هسته انجام می‌شود: نیمهٔ امانی صرفاً دو ارجاع مشترک است و نیمهٔ مالکیتی یک نگهبان را از طریق `Rc` به اشتراک می‌گذارد و هنگام داسکاتور آخرین نیمه به‌صورت همگام آزاد می‌شود. مسیرهای خواندن و نوشتن مستقل از یکدیگرند، اما لایهٔ آمادگی برای هر مسیر تنها یک منتظر نگه می‌دارد و دو وظیفه نمی‌توانند هم‌زمان روی یک مسیر در انتظار بمانند.
