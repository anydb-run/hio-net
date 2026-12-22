# hio_dns

لایهٔ DNS در hio. این لایهٔ پرس‌وجوی نام دامنه را درون رانت‌تایم ناهمزam تک‌هسته‌ای انجام می‌دهد و دیگر فراخوانی همگام و مسدودکنندهٔ `getaddrinfo` را به استخر رشته نمی‌سپارد. سوکت‌ها از [hio_net](https://docs.rs/hio_net) و قرارداد درایوی ارسال و دریافت از [hio_trait](https://docs.rs/hio_trait) تأمین می‌شود.

بسته‌های درخواست در بافرِ پشتهٔ ثابت نوشته می‌شوند و پاسخ‌ها روی همان بستهٔ اصلی تفسیر می‌گردند؛ نتایج تفسیر بر اساس TTL در هستهٔ داخلی کش می‌شوند و درخواست‌های همزمانِ هم‌نام تنها یک بستهٔ شبکه ارسال می‌کنند. دامنه‌های دوشاخه‌ای بر اساس RFC 8305 به‌صورت موازی برای `A` و `AAAA` حل می‌شوند، سپس با فهرستِ نشانی‌های جابه‌جا برای رقابت در برقراری ارتباط استفاده می‌شود.

پیش‌فرض فقط از UDP استفاده می‌کند. با فعال‌سازی ویژگی `tcp`، توابع `resolve_auto`، `connect_happy` و `connect_happy_with` افزوده می‌شوند و پاسخ‌های بریده‌شده به‌صورت خودکار به پرس‌وجوی TCP تغییر می‌کنند.

## ارزیابی عملکرد

${ ./bench.md }

## ویژگی‌های کلیدی

- رمزگذاری و رمزگشایی بدون اتصال هپی: `encode_query` پرسش‌ها را در آرایهٔ ۱۲۳۲ بایتی روی استک می‌نویسد و یک رکورد EDNS0 OPT اضافه می‌کند که بار UDP به‌اندازهٔ ۱۲۳۲ بایت را اعلام می‌کند؛ `decode_reply` پاسخ را در جایگاه خود می‌خواند و رکورد OPT را رد می‌کند. اشاره‌گرهای فشرده‌سازی فقط جهشِ سخت به‌سمت عقب را مجاز می‌دانند؛ تعداد جهش‌ها، مرز مقصد و طول نام همگی سقف دارند و اشاره‌گرهای حلقه‌ایِ خصمانه `PointerLoop` یا `MalformedPkt` برمی‌گردانند.
- کشِ TTL فشرده: LRU دوشکفت‌زنجیره‌ای با سقف ثابت، مکان‌ها از لیستِ آزاد بازچرخانی می‌شوند و کش پس از رسیدن به سقف دیگر رشد نمی‌کند. هر ورودی لحظهٔ انقضای مطلق را ثبت می‌کند و هُکِ بازیابیِ 1 Hz، ورودی‌های منقضی را پاک می‌کند.
- ادغام درخواست‌های در حالِ انجام: درخواست‌های همزمانِ یک `(دامنه، نوع)` یک `Notify` مشترک دارند، تنها اولین فراخواننده به شبکه دسترسی دارد و فراخواننده‌های دیگر پس از بیدار شدن همان نتیجه را می‌خوانند. هنگام لغوِ رهبر، نتیجهٔ مهلت‌گذرانی نیز منتشر می‌شود و فراخواننده‌های متأخر تا ابد آویخته نمی‌مانند.
- مسابقهٔ دونامه: پرس‌وجوی همزمان `AAAA` و `A`. اگر `A` زودتر موفق شود، `AAAA` پنجاه میلی‌ثانیه زمان تعقیب می‌گیرد؛ اگر `AAAA` زودتر موفق شود، `A` پرس‌وجو را ادامه می‌دهد، زیرا پس از شکست تمام تلاش‌های IPv6 فقط فهرست IPv4 برای بازگشت وجود دارد. اگر یکی از خانواده‌ها شکست بخورد یا خالی باشد، خانوادهٔ دیگر تا مهلت پرس‌وجوی خود ادامه می‌دهد و به‌دلیل شکست یک‌جانبه زودتر تسلیم نمی‌شود. هنگام برقراری اتصال، آدرس‌ها به‌ترتیب جابه‌جایی IPv6 و IPv4 مرتب می‌شوند و تلاش‌ها با فاصلهٔ ۲۵۰ میلی‌ثانیه آغاز می‌شوند؛ اگر تنها تلاشِ در جریان شکست بخورد، فوراً آدرس بعدی آغاز می‌شود و نخستین اتصال موفق، تمام وظایف بازنده را لغو و سوکت‌های آن‌ها را بازیابی می‌کند.
- دو مسیر UDP و TCP: پاسخ‌های عادی از UDP عبور می‌کنند و سوکت سرور نام و بافر دریافت به‌ازای هر سرور بازتولید می‌شوند؛ اگر ویژگی `tcp` فعال باشد و درایو `TcpDriver` را پیاده‌سازی کرده باشد، پاسخ‌هایی که نشان بریده‌شدگی دارند به‌طور خودکار به پرس‌وجوی TCP با پیشوند طولِ دوبایتی تبدیل می‌شوند.
- پیکربندی سیستم: `load_system_cfg` در Unix فایل‌های `/etc/resolv.conf` و `/etc/hosts` را می‌خواند؛ در ویندوز `%SystemRoot%\System32\drivers\etc\hosts` را می‌خواند و همواره آدرس حلقهٔ `localhost` را تکمیل می‌کند. در نبود فایل‌ها، به `127.0.0.1:53` و جدول میزبان خالی بازمی‌گردد و رفتار در محیط‌های ساندباکس و Miri همسان می‌ماند.

## چیدمان فایل‌ها

- `src/codec.rs`: `QType`، `encode_query`، `decode_reply`، `DnsReply` و محافظت از نشانگرهای فشرده.
- `src/conf.rs`: `DnsCfg`، `parse_resolv_conf`، `parse_host_file` و `load_system_cfg`.
- `src/cache.rs`: `DnsCache`، `QueryKey`، جدولِ مکان‌های LRU و ادغامِ درخواست‌های در حالِ انجام.
- `src/resolver/`: `Resolver` مسئول جدول میزبان، کش، پرس‌وجوی UDP و بازگشت TCP است؛ `mod.rs` وضعیت مشترک و نقطهٔ ورودیِ تک‌پرسش، `future.rs` نوع بازگشتیِ برقرارشده یا در انتظار، و `udp.rs` و `tcp.rs` به‌ترتیب دو مسیر انتقال.
- `src/eyeball.rs`: جابه‌جاییِ نشانی‌ها، رقابتِ حلِ دوشاخه‌ای و رقابتِ برقراریِ ارتباط.
- `examples/dns_resolve.rs`: نمایشِ کاملِ حل، جابه‌جاییِ نشانی و رقابت.

## کاربرد و رابط

نمونهٔ کاملِ قابلِ اجرا زیر معادلِ `examples/dns_resolve.rs` است:

```rust
//! حل یک نام دامنهٔ دونامه و آغاز مسابقه برای آدرس‌های به‌دست‌آمده.
//!
//! برنامه روی پشتیابی قطعی درونی اجرا می‌شود: یک وظیفه نقش سرور نام را بازی می‌کند و حل‌گر از طریق شبیه‌سازی
//! شبکه، داده‌گرام‌های واقعی را ارسال/دریافت می‌کند و اجراکننده ساعت شبیه‌سازی را جلو می‌برد. بنابراین ترتیب آدرس‌های چاپ‌شده در هر
//! سکو یکسان است.
//!
//! پس از فعال‌سازی `--features tcp`، نمونه همچنین از طریق [`hio_dns::connect_happy`] حل
//! و اتصال می‌کند: نخست پاسخ‌های بریده‌شدهٔ UDP را با TCP تکرار می‌کند، سپس همان مسابقهٔ برقراری اتصال را اعمال می‌کند.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  rc::Rc,
  time::Duration,
};

use hio_buf::{LocalBuf, LocalBufMut};
#[cfg(feature = "tcp")]
use hio_dns::connect_happy;
use hio_dns::{
  DnsCfg, EDNS_OPT_LEN, MAX_PKT_LEN, QType, Resolver, interleave_addr_li, race_connect,
};
use hio_exec::Executor;
use hio_mock::{MockDriver, MockSock};
use hio_net::{NetCore, SockOpt};
use hio_trait::{Domain, DriverCfg, IoResult, SockType, TcpDriver, UdpDriver};

/// پورت اتصال نمونه.
const PORT: u16 = 8080;
/// TTL هر پاسخ برگردانده‌شده از سمت سرور نمونه.
const TTL: u32 = 60;

/// باز کردن و تصاحب یک سوکت جریانیِ پیوندنشده.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// پیوند یک سوکت داده‌گرامی روی پورت موقتی حلقه.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// ساخت کلمهٔ پرچم‌های پاسخ، با امکان‌دار قرار دادن پرچم بریده‌شدگی.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// تکرار پرسشِ `query` همراه با یک پاسخ آدرس حلقه.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT در انتهای پرسش در پاسخ تکرار نمی‌شود.
  let question = &query[..query.len() - EDNS_OPT_LEN];
  let mut out = question.to_vec();
  out[2..4].copy_from_slice(&reply_flag(false, 0).to_be_bytes());
  out[6..8].copy_from_slice(&1u16.to_be_bytes());
  out[8..12].fill(0);
  let qtype_off = question.len() - 4;
  let qtype = u16::from_be_bytes([question[qtype_off], question[qtype_off + 1]]);
  out.extend_from_slice(&[0xC0, 0x0C]);
  out.extend_from_slice(&qtype.to_be_bytes());
  out.extend_from_slice(&1u16.to_be_bytes());
  out.extend_from_slice(&TTL.to_be_bytes());
  match ip {
    IpAddr::V4(v4) => {
      out.extend_from_slice(&4u16.to_be_bytes());
      out.extend_from_slice(&v4.octets());
    }
    IpAddr::V6(v6) => {
      out.extend_from_slice(&16u16.to_be_bytes());
      out.extend_from_slice(&v6.octets());
    }
  }
  out
}

/// پاسخ `127.0.0.1` برای `A` و `::1` برای `AAAA`، تا حلقه ردّ شود.
async fn serve(driver: Rc<MockDriver>, sock: MockSock) {
  loop {
    let (res, buf) = driver
      .udp_recv_from(&sock, LocalBufMut::with_cap(MAX_PKT_LEN))
      .await;
    let Ok((n, src)) = res else {
      continue;
    };
    let query = &buf.as_slice()[..n];
    let qtype_off = query.len() - 4 - EDNS_OPT_LEN;
    let qtype = u16::from_be_bytes([query[qtype_off], query[qtype_off + 1]]);
    let ip = if qtype == QType::Aaaa.code() {
      IpAddr::V6(Ipv6Addr::LOCALHOST)
    } else {
      IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let pkt = reply_pkt(query, ip);
    let _ = driver
      .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
      .await;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let (server, nameserver) = bind_udp(&core)?;
  let _server_task = exec.spawn(serve(Rc::clone(&driver), server));

  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(1);
  let resolver = Resolver::new(core.clone(), cfg);

  let listener = open_stream(&core)?;
  core
    .driver()
    .tcp_bind(&listener, SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)))?;
  core.driver().tcp_listen(&listener, 16)?;

  exec.block_on(async {
    let v4_li = resolver.resolve("example.com", QType::A).await?;
    let v6_li = resolver.resolve("example.com", QType::Aaaa).await?;
    println!("A    {v4_li:?}");
    println!("AAAA {v6_li:?}");

    let addr_li = interleave_addr_li(&v6_li, &v4_li, PORT);
    println!("race {addr_li:?}");
    let dial_core = core.clone();
    let sock = race_connect(addr_li, Duration::from_millis(250), move |addr| {
      let core = dial_core.clone();
      async move {
        let unbound =
          core.open_unbound(Domain::from_addr(addr), SockType::Stream, &SockOpt::new())?;
        let sock = unbound.adopt(core.driver())?;
        core.driver().tcp_connect(&sock, addr).await?;
        Ok(sock)
      }
    })
    .await?;
    println!("connected {:?}", core.driver().tcp_peer_addr(&sock)?);
    drop(sock);

    #[cfg(feature = "tcp")]
    {
      let (sock, peer) = connect_happy(&resolver, "example.com", PORT).await?;
      println!("happy {peer:?}");
      drop(sock);
    }
    Ok::<(), Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## رابط‌های حل

`Resolver::resolve` به ترتیب جدول میزبان، کش TTL، ادغام در جریان و پرس‌وجوی UDP مقدار را می‌گیرد و فهرست آدرس‌های نوع درخواستی `AddrList` را برمی‌گرداند (`SmallVec<[IpAddr; 4]>`؛ یک تا چهار آدرس معمولی روی هپ قرار نمی‌گیرد). نام دامنه به‌طور یکسان به حروف کوچک تبدیل و نقطهٔ پایانی آن حذف می‌شود؛ مقدار صریح IP خود را برمی‌گرداند.

`Resolver::resolve_one` پرتابهٔ همگامِ تک‌آدرس روی همان جدول میزبان است: اگر نام به‌دست‌آمده باشد و آیتم جدول فقط یک آدرس از خانوادهٔ درخواستی را نگاشت کند، مستقیماً `IpAddr` برمی‌گرداند و future نمی‌سازد؛ مناسب فراخوان‌هایی که می‌دانند فقط یک آدرس لازم دارند. در سایر موارد `None` برمی‌گرداند و `resolve` ادامهٔ بررسی کش و شبکه را بر عهده دارد.

`ResolveFuture` برمی‌گرداند: برخورد در جدول میزبانِ تک‌آدرس، نرمال‌سازی نام را رد می‌کند، تنها یک آدرس را ذخیره و در نخستین پرس‌پس‌پرتی آماده و برمی‌گرداند؛ جست‌وجو در جدول و این آماده‌سازی هر دو در فراخوان‌کننده درون‌خطی‌سازی می‌شوند. برخورد کش یا سایر جداول میزبان نیز در نخستین پرس‌پس‌پرتی مستقیم نتیجه را می‌دهد. تنها وقتی پرس‌وجوی واقعی آغاز شود، هزینهٔ جعبه‌بندی و انتقال پرداخت می‌شود و ماشین حالت شبکه به‌صورت trait object جعبه‌بندی می‌شود، به‌طوری که آینده‌نوع دیگر پارامتر نوع معین آن را همراه نمی‌کند.

`Resolver::resolve_auto` هنگام فعال بودن ویژگی `tcp` در دسترس است. نخست از همان مسیر UDP عبور می‌کند، پس از دریافت پرچم بریده‌شدگی به‌طور خودکار به پرس‌وجوی TCP تغییر می‌دهد و نتیجهٔ کامل را در همان کش می‌نویسد؛ پاسخ‌هایی که کرنل داده‌گرام بیش‌ازاندازه را به بافر خود بریده و فاقد پرچم بریده‌شدگی‌اند اما قابل تحلیل نیستند، نیز به TCP تغییر مسیر می‌دهند.

`connect_happy` نیز از طریق `Resolver::resolve_auto` نشانی‌های دوشاخه‌ای را حل می‌کند، بنابراین پاسخ‌های UDPِ قطع‌شده ابتدا مسیرِ TCP را طی کرده و سپس وارد رقابتِ برقراریِ ارتباط می‌شوند.

`connect_happy_with` فرم عمومی همان فرایند است: علاوه بر تحلیل‌گر، نام دامنه و پورت، یک `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` می‌پذیرد که شیوه برقراری اتصال را فراخوان تعیین می‌کند؛ برنده همراه با آدرسش بازگشت داده می‌شود. `connect_happy` صرفاً یک `dial` داخلی است که با `NetCore` جریان TCP را باز و اداره می‌کند.

ساعت در `Resolver<D, C = SystemClock>` قابل جایگزینی است. `Resolver::new` از ساعت سیستم و کش پیش‌فرض استفاده می‌کند؛ `Resolver::with_cache` یک `Rc<DnsCache<C>>` با ساعت سفارشی می‌پذیرد تا آزمایش یا به‌اشتراک‌گذاری نتایج موجود را آسان کند؛ `core`، `cfg` و `cache` به‌ترتیب ارجاعی به هسته شبکه، پیکربندی و کش دارند.

## رابط‌های کدگذاری و رمزگشایی

`QType` نشان‌دهندهٔ `A`، `AAAA` یا `TXT` است. `encode_query` یک پرس‌وجوی بازگشتی همراه EDNS0 OPT در آرایهٔ ۱۲۳۲ بایتی فراخوان‌کننده می‌نویسد و طول را برمی‌گرداند؛ `decode_reply` شمارهٔ تراکنش، بیت پاسخ و اشاره‌گرهای فشرده‌سازی را اعتبارسنجی می‌کند، پرچم بریده‌شدگی، حداقل TTL و رکوردهای آدرس را استخراج می‌کند. `decode_txt_li` رکوردهای TXT همان دیتاگرام را تحلیل می‌کند.

## رابط‌های پیکربندی

`DnsCfg` فهرست سرورهای نام، جدول میزبان‌ها، مهلت یک‌بار و تعداد دورهای تلاش مجدد را ذخیره می‌کند. مهلت پیش‌فرض ۲ ثانیه و دو دور تلاش مجدد است. `with_host_map` هر مقداری را می‌پذیرد که به `AddrList` تبدیل شود؛ خروجی `HashMap<String, Vec<IpAddr>>` و `parse_host_file` را می‌توان مستقیم وارد کرد.

`parse_resolv_conf` و `parse_host_file` توابعِ تفسیرِ متنیِ خالص هستند و به سیستمِ فایل دسترسی ندارند. `load_system_cfg` فایل‌های پلتفرم را می‌خواند و پیکربندی را پر می‌کند؛ در غیابِ فایل، سرورِ حلقه و جدولِ میزبانِ خالی حفظ می‌شود.

## رابط‌های کش

`DnsCache<C = SystemClock>` فهرست آدرس‌ها را با کلید `QueryKey` ذخیره می‌کند. `new` از ساعت سیستم استفاده می‌کند و `with_clock` ساعت سفارشی می‌پذیرد؛ هر دو در صورت ورود به بافت هسته‌ای `enable_reclaim` را فراخوانده و هوک آزادسازی ۱ Hz را ثبت می‌کنند. هوک از طریق `hio_exec::WeakReclaim` ارجاع ضعیفی نگه می‌دارد و عمر کش را افزایش نمی‌دهد؛ هنگام `Drop` لغو ثبت می‌شود. `insert` با TTL ثانیه‌ای می‌نویسد، `get` می‌خواند و ترتیب LRU را به‌روز می‌کند، `evict_expired` موارد منقضی‌شده را فوری پاک می‌کند؛ `now_ns`، `len` و `is_empty` برای پایش به کار می‌روند.

## رابط‌های رقابت

`interleave_addr_li` فهرستِ نشانی‌های هدف را به‌نوبت IPv6 و IPv4 تولید می‌کند.

`race_resolve` دو خانواده آدرس را به‌طور موازی حل می‌کند. اگر `A` زودتر برسد، به `AAAA` پنجاه میلی‌ثانیه مهلت تعقیب داده می‌شود؛ اگر `AAAA` زودتر برسد، `A` ادامه می‌دهد و فهرست بازگشت IPv4 حفظ می‌شود. با فعال‌سازی ویژگی `tcp`، `race_resolve_auto` نیز در دسترس است که هنگام بریدگی UDP به‌طور خودکار به پرس‌وجوی TCP بازمی‌گردد.

`race_connect` با فاصلهٔ داده‌شده، تلاش‌های اتصال را یکی‌یکی آغاز می‌کند و پس از بازگشتِ اولین نتیجهٔ موفق، وظایفِ باقی‌مانده را لغو می‌نماید.

`connect_happy_with` با فعال‌سازی ویژگی `tcp` در دسترس است؛ تحلیل، تناوب آدرس‌ها و رقابت برقراری اتصال را در یک فراخوانی واحد ترکیب می‌کند. فراخوان `dial` را فراهم می‌کند و اتصال برنده را همراه با آدرس طرف مقابل برمی‌گرداند. `connect_happy` نسخه TCP داخلی آن است و مستقیماً `D::Sock` را برمی‌گرداند.

## جزئیات ارزیابی عملکرد

${ ./bench/detail.md }
