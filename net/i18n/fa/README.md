# hio_net

بنیاد مشترک استک شبکه hio. این ماژول بخش‌های مشترک میان بک‌اندهای مختلف انتقال را در یک لایه یکجا قرار می‌دهد: تحلیل در محل لیت‌رال‌های آدرس، استخرهای بافر به‌صورت تنبل و بر اساس هر هسته، ساختارنده گزینه‌های سوکت، و دستگیره‌های سوکت خطی که هنوز توسط هیچ هسته‌ای تصاحب نشده‌اند.

رابط‌ها برچرخهٔ رویداد تک‌هسته‌ای طراحی شده‌اند. `NetCore<D>` یک درایور و یک استخر بافر را نگه می‌دارد، `Unbound<D>` سوکتی را نشان می‌دهد که پیکرسانی شده ولی ثبت نشده است، و `ToSockAddr` فقط آدرس‌های عددی را تحلیل می‌کند و جستجوی نام دامنه انجام نمی‌دهد.

## بنچ‌مارکینگ عملکرد

${ ./bench.md }

## ویژگی‌های اصلی

- تحلیل آدرس بدون تخصیص: `to_sock_addr` و `first_sock_addr` در `ToSockAddr` متن را به‌صورت جایی به `SocketAddr` تحلیل می‌کنند و تحلیل نام دامنه انجام نمی‌شود. `SingleAddrIter` نتیجه را در یک `Option<SocketAddr>` روی پشته ذخیره می‌کند و `size_hint`، `count` و `ExactSizeIterator::len` همگی از همین یک فیلد به‌دست می‌آیند. پیاده‌سازی برای `str`، `String`، `SocketAddr`، `SocketAddrV4`، `SocketAddrV6`، `(IpAddr, u16)`، `(Ipv4Addr, u16)`، `(Ipv6Addr, u16)`، `([u8; 4], u16)`، `([u8; 16], u16)`، `(&str, u16)`، `(String, u16)`، `[SocketAddr; N]` و `&T` انجام شده است؛ متن نامعتبر `NetError::InvalidAddr` و منبع خالی `NetError::EmptyAddr` برمی‌گرداند.
- استخر بافر تنبل: `NetBufPool<D>` با دو `OnceCell` به‌ترتیب استخر تحت‌مدیریتِ درایور و استخر arena محلی را نگه می‌دارد. `NetBufPool::new` و `NetCore::new` فقط جایگاه‌های خالی ایجاد می‌کنند و بافری تخصیص نمی‌دهند؛ `driver_pool` در نخستین فراخوانی از `NetDriver::buf_pool_new` درخواست می‌کند و در صورت شکست نتیجه را در حافظه‌پوش نمی‌گذارد و فراخوانی بعدی دوباره تلاش می‌کند؛ `local_pool` در نخستین فراخوانی با `BufPool::with_cfg` استخر را می‌سازد. `alloc(size)` کوچک‌ترین `SizeClass` را که `size` را گنجاند انتخاب می‌کند و `alloc_class(class)` مستقیم همان طبقهٔ اندازهٔ معیّن را برمی‌گرداند.
- هُک بازیابی ۱ هرتز: استخر محلی هنگام ساخت، در صورت ورود به `hio_exec::CoreContext`، از طریق `hio_exec::try_register_reclaim` به‌عنوان `ReclaimHook` ثبت می‌شود و تیک بازیابی ثانیه‌ای اجرائی‌کننده سپس `on_reclaim` را فراخوانی کرده آرنای آزاد را آزاد می‌کند. `is_reclaim_registered` نتیجه ثبت را گزارش می‌دهد؛ در صورت عدم ورود به زمینه، استخر ثبت‌نشده باقی می‌ماند و می‌توان استخر را پیش از حلقه راه‌اندازی ساخت. `trim_idle_rss(now_ns)` در صورت وجود استخر، همان فرایند بازیابی را به‌صورت دستی فعال می‌کند و استخری که هنوز ساخته نشده باشد به این دلیل ساخته نمی‌شود؛ هنگام تخریب `NetBufPool` هُک لغو می‌شود.
- دستگیره‌های سوکت خطی: `Unbound<D>`، `NetDriver::UnboundSock` را پیچیده و آن را به‌صورت مقدار بین رشته‌ها جابه‌جا می‌کند؛ `adopt` دستگیره را مصرف کرده و در هستهٔ مقصد `NetDriver::sock_adopt` را فراخوانی می‌کند، ازاین‌رو همان توصیفگر نمی‌تواند دو بار ثبت شود. `OwnedSock<D>` مالک دستگیرهٔ ثبت‌شده است، دستگیره را در `ManuallyDrop` نگه می‌دارد و هنگام تخریب به‌صورت همگام آزاد می‌کند؛ `close` و `into_parts` دستگیره را به‌صورت مقدار به فراخوان پایانی درایور یا بسته‌بندی دیگر می‌سپارند. `SockOpt` ساختارندهٔ قابل‌کپی `SockCfg` است که `with_reuse_addr`، `with_reuse_port`، `with_reuse_addr_port`، `with_nodelay`، `with_snd_buf`، `with_rcv_buf`، `with_buf_size` و `with_v6_only` را فراهم می‌کند؛ دو روش تنظیم دسته‌ای مستقیماً پیاده‌سازی `SockCfg` را بازاستفاده می‌کنند. `NetCore<D>` با دو `Rc` درایور و استخر را به اشتراک می‌گذارد و `clone` صرفاً شمارندهٔ ارجاع را افزایش می‌دهد.
- نچسبندگی بالا و همگام‌سازی بدون رشته: این کریت جزو `thiserror` فقط به `hio_trait`، `hio_buf` و `hio_exec` وابسته است و به `hio_sync`، `hio_dns` یا کریت‌های پروتکل وابستگی ندارد. `NetBufPool` با `PhantomData<*mut ()>` ویژگی `!Send + !Sync` را حفظ می‌کند و `NetCore<D>` از طریق `Rc<NetBufPool<D>>` موجود در آن، همان قید را به ارث می‌برد؛ بین رشته‌ها فقط مالکیت `Unbound<D>` جابه‌جا می‌شود. وضعیت درون استخر با `Rc`، `Cell` و `RefCell` سازمان‌دهی شده و هیچ دستور اتمی یا قفلی وجود ندارد.

## چیدمان فایل‌ها

- `src/lib.rs`: اعلام ماژول‌ها، مستندات سطح کریت، قیود lint سراسری و بازصادرات از ریشهٔ کریت.
- `src/error.rs`: شاخه‌های شکست `NetError`، نام مستعار `Result<T>` و تبدیل به `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`، `SingleAddrIter` و پیاده‌سازیِ تمام منابع آدرس.
- `src/pool.rs`: `NetBufPool`، `NetBufPoolCfg`، `DEFAULT_DRIVER_BUF_CAP` و `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`، `Unbound<D>`، `OwnedSock<D>` و `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`، `ReuniteError<R, W>` عمومی، و دو مکرو `forward_half!` و `split_io!`؛ نیمه‌های قرض/مالکیت TCP و UDS و پیاده‌سازی‌های trait خواندن/نوشتن توسط آن‌ها بازاستفاده می‌شوند.
- `src/serve.rs`: `Acceptor`، `serve`، `serve_with`، `serve_concurrent` و `DEFAULT_BACKLOG` که میان گوشه‌گیرهای TCP و UDS مشترک است. حلقهٔ سریایی فقط هنگام شکست پذیرش پایان می‌یابد و شکست پردازنده صرفاً بر همان اتصال خود اثر می‌گذارد؛ `serve_with` هر شکست پردازنده را به فراخوان می‌سپارد.
- `examples/net_base.rs`: نمایش کاملِ تحلیل آدرس، استخر بافر تنبل و سوکتِ نامربوط.

## استفاده و رابط

نمونهٔ کامل و قابل‌اجرای زیر متناظر با `examples/net_base.rs` است:

```rust
//! آدرس سوکت را در محل تحلیل کنید، بافر استخر تنبل‌ساخته را قرض بگیرید و یک سوکت خطی نبسته‌شده را روی یک هسته تصاحب کنید.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// منبع متن و مقدار را تحلیل می‌کند بدون تماس با انباشت.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // تحلیل در محل لیت‌رال‌های متنی: بدون جستجوی DNS و بدون تولید رشتهٔ میان‌بند. IPv4 و IPv6
  // لیت‌رال‌ها از یک ورودی مشترک استفاده می‌کنند.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // مقدار آدرس به‌علاوه پورت از قبل در حافظه وجود دارد؛ منبع متره فقط آن را در `SocketAddr` پیچیده.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// هنگام اولین استفاده دو استخر ساخته و یک سوکت نبسته‌شده تصاحب می‌شود.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` یک استخر غيرمبتلا را پیچیده: هنوز هیچ‌کدام از دو استخر پشتیبانی وجود ندارند، بنابراین ساخت هسته
  // هیچ حافظه بافری اختصاص نمی‌دهد.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // استخر آرنا فقط هنگام اولین قرضی محلی ساخته می‌شود. از آنجا که در این لحظه در زمینهٔ ورودی هسته هستیم، استخر
  // هُک بازیابی ۱ هرتز خود را نیز ثبت می‌کند.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` کوچک‌ترین کلاس اندازه را انتخاب می‌کند که بتواند اندازهٔ درخواستی را گنجاند.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // استخر دریافت با مدیریت درایور توسط بک‌اند هنگام اولین قرضی ساخته و سپس کش می‌شود؛ نتیجهٔ شکست ساخت کش نمی‌شود.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // گزینه‌ها ساختارندهٔ قابل‌کپی هستند که `SockCfg` قراردادی را پیچیده.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` یک دستگیرهٔ خطی است: تصاحب آن را مصرف و در هستهٔ فعلی ثبت می‌کند، ازاین‌رو همان توصیفگر نمی‌تواند
  // دو بار تصاحب شود.
  let sock = unbound.adopt(core.driver())?;
  println!("adopted socket: {sock:?}");
  Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
  parse_demo()?;
  core_demo()?;
  Ok(())
}
```

## زمینهٔ طراحی

`ToSocketAddrs` کتابخانهٔ استاندارد، متن را به تجزیهٔ نام دامنه می‌سپارد که ممکن است تخصیص حافظه داشته باشد و ممکن است مسدود شود و تحلیل عددی و تجزیهٔ نام را در یک مسیر یکجا می‌بندد. `hio_net` فقط آدرس عددی را بر عهده دارد: متن به‌صورت محلی به `SocketAddr::parse` سپرده می‌شود و رشتهٔ نام دامنه برای `hio_dns` لایهٔ بالایی باقی می‌ماند. `ToSockAddr` با trait، منابع متن، `SocketAddr`، متر آدرس و پورت و آرایه را یکسان می‌کند تا کد پروتکل نیازی به تمایز نوع ورودی فراخواننده نداشته باشد؛ `SingleAddrIter` امکان بازگشت یک نتیجه به‌صورت ایتراتور را بدون جعبه‌بندی یا تخصیص `Vec` فراهم می‌کند.

انتخاب استخر بافر بستگی دارد که آیا اتصال واقعاً از دریافت تحت‌مدیریت استفاده می‌کند. برنامه‌ای که فقط با سوکت‌های معمولی می‌فرستد و می‌گیرد نیازی به استخر درایور ندارد و برنامه‌ای که تحلیل پروتکلیِ اندکی انجام می‌دهد هم نیازی به arenaهای بزرگ ندارد. دو `OnceCell` موقعیت ایجاد را تا نخستین ارجاع به تأخیر می‌اندازد؛ `NetBufPool::new` به‌خودی‌خود تخصیصی روی تپه ایجاد نمی‌کند و `NetCore::new` فقط یک `Rc` برای دستگیرهٔ مشترک تخصیص می‌دهد. نتیجهٔ شکست `driver_pool` در جایگاه ثبت نمی‌شود تا یک خطای زودگذر استخر را برای همیشه غیرقابل‌دسترسی نسازد. استخر درایور توسط بک‌اندر با تعداد ثابتی بلوک تخصیص می‌یابد و استخر محلی بر اساس طبقهٔ اندازه arena نگاشت می‌کند؛ کاربرد این دو متفاوت است و یکدیگر را برنمی‌انگیزند.

arena در هنگام جهش ترافیک گسترش می‌یابد و پس از پایان جهش، بلوک‌های آزاد هنوز صفحات نگاشت‌شده را اشغال کرده‌اند. هر هسته از پیش تیک بازیابیِ اجراکننده را دارد و استخر فقط کافی است به‌عنوان `ReclaimHook` ثبت شود؛ نیازی به تایمر یا رشتهٔ پس‌زمینهٔ اختصاصی ندارد. دقتِ یک‌ثانیه‌ای برای بازیابی حافظهٔ آزاد کافی است و خودِ بازیابی بار اضافی نمی‌گذارد. بازیابی به اجراکننده آویزان است نه به استخر: تعیینِ حالت آزاد از یک منبع ساعتِ واحد بهره می‌برد، استخر خودش نیاز به نگهداری تایمر ندارد و نیازی به فرضِ اینکه در یک حلقهٔ فعال باشد هم نیست.

توضیح‌نامهٔ سوکت فقط یک بار قابل ثبت است؛ `Unbound` با `adopt` مصرفی این قید را در سیستم نوع می‌نویسد: دستگیره به‌صورت مقدار منتقل می‌شود و پس از تصاحب، مقدار اصلی دیگر وجود ندارد. حالت استخر متعلق به تک‌هسته است و `!Send + !Sync` در `NetBufPool` اشتراک‌گذاری بین‌رشته‌ای را خطای کامپایلر می‌کند؛ بین‌هسته‌ای فقط `Unbound` جابه‌جا می‌شود و دستگیرهٔ اصلیِ در اختیار آن `Send` است. این‌گونه نیازی به شمارندهٔ اتمیک یا قفل نیست و درستی را مالکیت تضمین می‌کند نه پرایمیتوهای هم‌زمان‌سازی.

## جزئیات بنچ‌مارکینگ عملکرد

${ ./bench/detail.md }
