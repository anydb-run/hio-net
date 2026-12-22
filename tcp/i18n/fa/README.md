[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

لایهٔ TCP در hio. بر پایهٔ زیرساخت سوکت [hio_net](https://docs.rs/hio_net) سازندهٔ خطی سوکت، شنودگر، جریانِ متصل و نیمه‌های شکسته را فراهم می‌کند و عملیات بستن، اتصال، دریافت و ارسال را در حلقهٔ رویدادی تک‌هسته‌ای متمرکز می‌سازد.

رابط بر مبنای مالکیت طراحی شده: روش‌های پیکربندی سازنده را مصرف و بازمی‌گردانند، `bind`، `listen` و `connect` هندل را به‌صورت مقدار منتقل می‌کنند، دو نیمهٔ شکسته‌شده توصیف‌گرِ مشترک دارند و اتصال هنگام تخریب آخرین نیمه بسته می‌شود. این‌گونه یک سوکت هرگز دو بار ثبت نمی‌شود و بین نیمه‌ها به شمارندهٔ اتمیک یا قفل نیازی نیست.

بستن دو مسیر دارد: مسیر صریح با `close().await` که منتظر تکمیل راننده می‌ماند و خطای بستن را برمی‌گرداند، و مسیر ویرایشگر که از طریق `sock_drop` روی نیت‌ماین اصلی، هندل را به‌صورت همگام و بدون تخصیص آزاد می‌کند و حلقه رویداد را مسدود نمی‌سازد.

## ویژگی‌های اصلی

- بازاستفاده به سبک سوراخ‌کاری: `TcpSock` گزینه‌های بازاستفاده را با `set_reuse_addr` و `set_reuse_port` تنظیم می‌کند؛ `bind` هندل را باز و به آدرس محلی متصل می‌کند؛ `connect` روی هندلِ متصل‌شده مستقیماً اتصال برقرار می‌کند و پورت محلی قبل و بعد از اتصال ثابت می‌ماند. در حالت عدم اتصال، `connect` هندل‌های جدید را یکی‌یکی برای آدرس‌های کاندیدایی باز می‌کند؛ هر تلاش ناموفق ابتدا به‌صورت همگام آزاد و سپس تلاش بعدی انجام می‌شود؛ `connect_with` بار اول را همراه دستشکست بیرون می‌رساند و در تمام مسیرهای ناموفق، بافر را برمی‌گرداند.
- شنودِ دومد: `TcpListener::bind_reused` هم‌زمان بازنutzung آدرس و پورت را فعال می‌کند تا چندین هسته روی یک آدرس متصل شوند و کرنل اتصالات تازه را به صف‌های جداگانه‌شان توزیع کند؛ `TcpListener::bind` فقط بازنutzung آدرس را فعال می‌کند تا سرورِ راه‌اندازی‌شده دوباره پورت اصلی را بازیابی کند. `accept_unbound` هندلِ ثبت‌نشده را بازمی‌گرداند، `accept` در همین هسته جانشین می‌شود، `serve` به‌صورت سریال درجا پردازش می‌کند و `serve_concurrent` برای هر اتصال یک کارِ هسته‌ای مشتق می‌سازد. با فعال‌سازی ویژگی `mesh`، `serve_dispatch` هندلِ ثبت‌نشده را به `SockCorePort` می‌سپارد و استراتژی جای‌گذاری آن را به هستهٔ کم‌بارِ کار می‌فرستد.
- جریان فشرده و دریافت تحت نظارت: `TcpStream` در حالت بیکار بافر کرنل نگه نمی‌دارد؛ هندل، رانندهٔ مشترک و مالکِ استخر به‌اضافهٔ یک پنجرهٔ دریافتی اختیاری در کمتر از 128 بایتِ وضعیت جا می‌شود. `recv_managed` از استخرِ راننده بلوک وام می‌گیرد، `AsyncReadManaged::fill_buf` و `consume` مستقیماً روی همان بلوک می‌خوانند و به‌محال‌تخالی پنجره بلوک بازگردانده می‌شود.
- نوشتن بدون کپی به‌دفع: `AsyncWriteRent::write` همیشه از مسیر ارسال عادی عبور می‌کند؛ `write_zc` صریحاً ارسال بدون کپی را انتخاب می‌کند و وقتی حجم بار به `SEND_ZC_THRESHOLD` (4096 بایت) برسد، آن را به ارسال بدون کپی راننده می‌سپارد؛ بارهای کوچک‌تر همچنان به هسته کپی می‌شوند تا از هزینه ثبت و callback تکمین برای فریم‌های کوچک جلوگیری شود.
- تمام‌دوطرفه با دو نیمه و صفر اتمیک: `split` `ReadHalf` و `WriteHalf` را امانی می‌دهد، تخصیص ندارد و شمارندهٔ ارجاع را افزایش نمی‌دهد؛ `into_split` دو نیمهٔ مالکیت‌دار که هرکدام حراستگرِ مشترک دارند تحویل می‌دهد، خواندن و نوشتن هم‌زمان ممکن است و هندل هنگام تخریب آخرین نیمه بسته می‌شود. `OwnedReadHalf::reunite` دو نیمهٔ یک جریان را به `TcpStream` بازمی‌گرداند و پنجرهٔ دریافتیِ مصرف‌نشده را هم با خود می‌برد؛ جفت‌سازیِ بین‌جریان `ReuniteError` با دو نیمه بازمی‌گرداند.

## درِ ویژگی‌ها

| ویژگی   | وضعیت | نقش                                                                                                     |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| ساخت پیش‌فرض | بدون ویژگی | بستن محلی، اتصال، شنود، شکستن و فرستادن/دریافت، بدون وابستگی به [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh`   | غیرپیش‌فرض | افزودن `TcpListener::serve_dispatch` و `TcpError::Mesh`، ایجاد وابستگی به [hio_mesh](https://docs.rs/hio_mesh) |

## ساختار ماژول‌ها

- `src/lib.rs`: اعلام ماژول‌ها و بازصدورِ ریشهٔ کریت.
- `src/error.rs`: شاخه‌های خطای `TcpError` یعنی `Net`، `Io`، `Closed`، `ManagedPending` و `Mesh`، به‌همراه تبدیل به `std::io::Error`.
- `src/sock.rs`: سازندهٔ `TcpSock` و فرآیند بستن و اتصال.
- `src/listener.rs`: `TcpListener`، `DEFAULT_BACKLOG` و سه حلقهٔ پذیرش.
- `src/stream.rs`: `TcpStream`، `SEND_ZC_THRESHOLD`، پنجرهٔ دریافتیِ تحت نظارت و ارسالِ تطبیقی.
- `src/split.rs`: `ReadHalf`، `WriteHalf`، `OwnedReadHalf`، `OwnedWriteHalf`، حراستگرِ مشترکِ داخلی و `ReuniteError`.
- `examples/tcp_echo.rs`: نمایش کاملِ شنودِ بازنutzungی، بستنِ سوراخ‌شکنی، تکرارِ نیمه‌های شکسته و خواندنِ تحت نظارت.

## نمونه‌های کاربرد

نمونهٔ کاملِ قابل‌اجرای زیر معادل `examples/tcp_echo.rs` است:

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

## زمینهٔ طراحی

توصیف‌گر فقط یک بار قابل ثبت است و این قید فرم رابط را تعیین می‌کند. `bind` در `TcpSock` خود را مصرف و بازمی‌گرداند؛ مقدارِ متصل‌شدهٔ دوباره اگر بستن کند `InvalidInput` می‌دهد؛ `listen` و `connect` هندل را به‌صورت مقدار می‌برند و فراخواننده پس از واگذاری نمی‌تواند از آن استفاده کند. سه مرحلهٔ لازم برای سوراخ‌شکنی سفت‌وار به گزینه‌های بازنutzung، بستن آدرس محلی و اتصال به طرف مقابل تبدیل شده است.

وقتی شنودگرها روی یک آدرس متصل هستند، کرنل اتصالات تازه را بین صف‌های مختلف توزیع می‌کند و تقسیم‌بار بین‌هسته بدون جابه‌جایی داده انجام می‌شود. `accept_unbound` هندلِ ثبت‌نشده را بازمی‌گرداند، بنابراین استراتژی جای‌گذاری پیش از آنکه هر هسته‌ای جانشین شود آدرس مقصد را می‌بیند؛ `serve_dispatch` هندل را مستقیم به هستهٔ کار می‌سپارد و رفت‌وبرگشتِ ثبت در هستهٔ دریافتی و سپس جابه‌جایی را حذف می‌کند.

جریان، بافر هسته‌ای را به‌تأخیر می‌اندازد تا واقعاً لازم شود. دریافتِ مدیریت‌شده از بلوک‌های استخری برای یک بار خواندن استفاده می‌کند؛ پنجره فوراً پس از مصرف، بلوک را آزاد می‌کند و اتصالات بیکار بلوک نمی‌گیرند. خواندن عادی همچنان از بافر فراخوان‌کننده قرض می‌گیرد. ارسال بدون کپی نیاز به ثبت حافظه و انتظار تکمین دارد؛ هزینه ثابت آن روی بارهای کوچک به‌صرفه نیست، به همین دلیل `write_zc` بر اساس `SEND_ZC_THRESHOLD` بین بدون کپی و کپی‌کردن جابه‌جا می‌شود؛ `AsyncWriteRent::write` در این جابه‌جایی سهیم نیست و همیشه از مسیر ارسال عادی عبور می‌کند.

تقسیم فقط درون یک هسته رخ می‌دهد. نیمه قرضی شمارنده مرجع در دست نمی‌گیرد؛ نیمه مالک با `Rc` یک نگهبان را مشترک می‌کند و ویرایش آخرین نیمه، آزادسازی همگام را انجام می‌دهد. جهت‌های خواندن و نوشتن مستقل هستند، اما لایه آمادگی در هر جهت فقط یک منتظر نگه می‌دارد؛ دو وظیفه نمی‌توانند هم‌زمان یک جهت را منتظر بمانند. نگهبان از طریق `sock_drop` روی نیتِ فراخوان، هندل را به‌صورت همگام آزاد می‌کند، وظیفه‌ای تخصیص نمی‌دهد، به اجراکننده وابسته نیست و نشتی ندارد.
