# hio_net

hio نیٹ ورک اسٹیک کا مشترکہ بنیادی ڈھانچہ۔ یہ ہر ٹرانسمیشن بیک اینڈ کے مشترکہ اجزا کو ایک ہی تھری پر مرتب کرتا ہے: ایڈریس لیٹیرلز کا ان پلیس پراسنائزنگ، پرفاؤل لےجنسی بنیاد پر بننے والے بفر پولز، سوکیٹ آپشنز بلڈر، اور وہ لکیر سوکیٹ ہینڈلز جنہیں ابھی تک کسی کور نے اپنا نہیں لیا۔

انٹرفیس سنگل کور ایونٹ لوپ کے گرد ڈیزائن کیا گیا ہے۔ `NetCore<D>` ایک ڈرائیور اور ایک بفر پول رکھتا ہے، `Unbound<D>` سے مراد وہ سوکیٹ ہے جو سیٹ کردہ لیکن رجسٹرڈ نہیں، `ToSockAddr` صرف نمبر ایڈریس حل کرتا ہے، ڈومین نیماں نہیں کرتا۔

## کارکردگی کی جانچ

${ ./bench.md }

## بنیادی خصوصیات

- زیرو آلوکیشن ایڈریس حل: `ToSockAddr` کے `to_sock_addr` اور `first_sock_addr` متن کو مقامی طور پر `SocketAddr` میں حل کرتے ہیں، ڈومین حل نہیں کرتے۔ `SingleAddrIter` نتیجے کو اسٹیک پر `Option<SocketAddr>` میں محفوظ کرتا ہے، `size_hint`، `count` اور `ExactSizeIterator::len` سب اسی ایک فیلڈ سے اخذ ہوتے ہیں۔ `str`، `String`، `SocketAddr`، `SocketAddrV4`، `SocketAddrV6`، `(IpAddr, u16)`، `(Ipv4Addr, u16)`، `(Ipv6Addr, u16)`، `([u8; 4], u16)`، `([u8; 16], u16)`، `(&str, u16)`، `(String, u16)`، `[SocketAddr; N]` اور `&T` کے لیے نافذ کیا گیا ہے؛ غیر قانونی متن پر `NetError::InvalidAddr` اور خالی ذریعہ پر `NetError::EmptyAddr` واپس آتا ہے۔
- جھمٹیدار بفر پول: `NetBufPool<D>` دو `OnceCell` استعمال کرتا ہے، ایک ڈرائیور منیجڈ پول کے لیے اور دوسرہ لوکل ارینا پول کے لیے۔ `NetBufPool::new` اور `NetCore::new` صرف خالی اسلوٹس بناتے ہیں، بفرز کی آلوکیشن نہیں کرتے؛ `driver_pool` پہلی کوال میں ہی `NetDriver::buf_pool_new` سے درخواست کرتا ہے، ناکامی کو محفوظ نہیں کیا جاتا، اگلی کوال میں دوبارہ کوشش ہوتی ہے؛ `local_pool` پہلی کوال میں ہی `BufPool::with_cfg` سے پول بناتا ہے۔ `alloc(size)` `size` کو سمیٹنے والا سب سے چھوٹا `SizeClass` چنتا ہے، `alloc_class(class)` مطلوبہ سائز کلاس کو براہِ راست لیتا ہے۔
- 1 Hz ری کلیم ہوک: لوکل پول کی تخلیق کے وقت، اگر پہلے سے `hio_exec::CoreContext` میں داخل ہو چکا ہو، تو `hio_exec::try_register_reclaim` کے ذریعے اسے `ReclaimHook` کے طور پر رجسٹر کیا جاتا ہے، پھر ایگزیکوٹر کا ہر سیکنڈ ری کلیم ٹک `on_reclaim` کال کر کے خالی ایرینا آزاد کرتا ہے۔ `is_reclaim_registered` رجسٹریشن کا نتیجہ رپورٹ کرتا ہے؛ کنٹیکسٹ میں داخل نہ ہونے پر پول نان رجسٹرڈ رہتا ہے، اسٹارٹ اپ لوپ سے پہلے پہلے پول بنایا جا سکتا ہے۔ `trim_idle_rss(now_ns)` پول کے پہلے سے موجود ہونے پر اسی ری کلیم عمل کو دستی طور پر ٹرگر کرتا ہے؛ تخلیق نہ کیے گئے پول اس کے نتیجے میں تخلیق نہیں ہوتے؛ `NetBufPool` کے ڈسٹرکشن پر ہوک منظم کیا جاتا ہے۔
- لکیر سوکیٹ ہینڈلز: `Unbound<D>`، `NetDriver::UnboundSock` کو ویپ کرتا ہے اور ویلیو کے طور پر ٹھریڈز کے درمیان منتقل ہوتا ہے؛ `adopt` ہینڈل کو کانسم کرتا ہے اور ٹارگٹ کور پر `NetDriver::sock_adopt` کال کرتا ہے، اس لیے ایک ہی ڈیسکرپٹر دو بار رجسٹر نہیں کیا جا سکتا۔ `OwnedSock<D>` رجسٹرڈ ہینڈل کا مالک ہے، ہینڈل کو `ManuallyDrop` میں محفوظ رکھتا ہے، ڈسٹرکشن پر سہ فریقی طور پر آزاد کرتا ہے، جبکہ `close` اور `into_parts` ہینڈل کو ویلیو کے طور پر ڈرائیونگ کے کمپلیشن کیبیک یا کسی دوسرے ویپر کے حوالے کر دیتے ہیں۔ `SockOpt`، `SockCfg` کا کاپیابل بلڈر ہے، جس میں `with_reuse_addr`، `with_reuse_port`، `with_reuse_addr_port`، `with_nodelay`، `with_snd_buf`، `with_rcv_buf`، `with_buf_size` اور `with_v6_only` فراہم ہیں؛ ان میں سے دو بلک سیٹنگ طریقے براہ راست `SockCfg` کی کارکردگی استعمال کرتے ہیں۔ `NetCore<D>` دو `Rc` کے ذریعے ڈرائیونگ اور پول شیئر کرتا ہے، `clone` صرف رفرنس کاؤنٹ بڑھاتا ہے۔
- کم کوپلنگ اور بغیر ٹھریڈ سینکرونائزیشن: کرِیٹ `thiserror` کے علاوہ صرف `hio_trait`، `hio_buf` اور `hio_exec` پر انحصار کرتا ہے، `hio_sync`، `hio_dns` یا پروٹوکول کرِیٹس پر نہیں۔ `NetBufPool`، `PhantomData<*mut ()>` کے ذریعے `!Send + !Sync` برقرار رکھتا ہے، `NetCore<D>` اس کے اندر کے `Rc<NetBufPool<D>>` کے ذریعے اسی پابندی وراثت میں لیتا ہے؛ ٹھریڈز کے درمیان صرف `Unbound<D>` کی ملکیت منتقل ہوتی ہے۔ پول کے اندر کی صورتحال `Rc`، `Cell` اور `RefCell` کے ذریعے تنظیمی ہے، کوئی ایٹومک انسٹرکشنز یا لوکس نہیں۔

## فائل کا انداز

- `src/lib.rs`: ماڈول اعلان، کریٹ درجہ دستاویزات، عالمی لینٹ پابندیوں اور کریٹ روٹ ری ایکسپورٹ۔
- `src/error.rs`: `NetError` کے ناکام شاخیں، `Result<T>` کے الیاس اور `std::io::Error` میں تبدیلی۔
- `src/addr.rs`: `ToSockAddr`، `SingleAddrIter` اور تمام ایڈریس ذرائع کی عملداری۔
- `src/pool.rs`: `NetBufPool`، `NetBufPoolCfg`، `DEFAULT_DRIVER_BUF_CAP` اور `DEFAULT_DRIVER_BUF_LEN`۔
- `src/sock.rs`: `SockOpt`، `Unbound<D>`، `OwnedSock<D>` اور `NetCore<D>`۔
- `src/split.rs`: `SockDropGuard<D>`، عمومی `ReuniteError<R, W>`، اور `forward_half!`، `split_io!` دو میکرو؛ TCP اور UDS کے برور/آکونرہداری آدھے حصے اور ریڈ/رائیٹ ٹریٹ عملیاتیات ان کی جانب سے دہرا کی جاتی ہیں۔
- `src/serve.rs`: `Acceptor`، `serve`، `serve_with`، `serve_concurrent` اور `DEFAULT_BACKLOG`، TCP اور UDS لسنرز کے درمیان مشترکہ۔ سیریل لوپ صرف ایکسپٹ فیل پر ختم ہوتا ہے، پروسیسر فیل صرف اپنی ہی کنکشن پر اثر انداز ہوتی ہے؛ `serve_with` ہر پروسیسر فیل کو کیبیک پر منتقل کر دیتا ہے۔
- `examples/net_base.rs`: ایڈریس حل، جھمٹیدار بفر پول اور ان باؤنڈ سوکیٹس کا مکمل مظاہرہ۔

## استعمال اور انٹرفیس

ذیل میں مکمل چلانے یوگ مثال `examples/net_base.rs` کے مطابق ہے:

```rust
//! ایڈریس کو ان پلیس پراسنائز کرنے، لےجنسی بنیاد پر بننے والے پول بفرز کو برور کرنے، اور ایک ہی کور پر لکیر نان باؤنڈ سوکیٹ کو اپنانے کے لیے۔

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// متن اور ویلیو ذرائع کو پراسنائز کرتا ہے، ہیپ کا تعلق نہیں رکھتا۔
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // متن لیٹیرلز کا ان پلیس پراسنائزنگ: کوئی DNS کوئری نہیں، نہ درمیانی سٹرنگز بنتی ہیں۔ IPv4 اور IPv6
  // لیٹیرلز ایک ہی اندروزی استعمال کرتے ہیں۔
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // ایڈریس ویلیو اور پورٹ پہلے سے میموری میں موجود ہیں، ٹیوپل ذرائع صرف اسے `SocketAddr` میں ویپ کرتے ہیں۔
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// پہلی بار استعمال پر دو پولز بنانے اور ایک نان باؤنڈ سوکیٹ کو اپنانے کے لیے۔
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` ایک نان ابتدائی پول کو ویپ کرتا ہے: دونوں بیک اپ پولز ابھی موجود نہیں ہیں، اس لیے کنسٹرکشن کور
  // کوئی بھی بفر اسٹوریج متعارف نہیں کرتا۔
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // پہلی لوکل برور پر ایرینا پول بنایا جاتا ہے۔ چونکہ اس وقت کور کنٹیکسٹ میں داخل ہو چکا ہے، پول اس کے ساتھ
  // اپنا 1 Hz ری کلیم ہوک بھی رجسٹر کرتا ہے۔
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` مطلوبہ سائز کو سمیٹ سکیں سب سے چھوٹا سائز کلاس چنتا ہے۔
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // ڈرائیونگ زیر نگرانی رسیپٹ پول کو بیک اینڈ پہلی برور پر بناتا ہے، اس کے بعد کیش کیا جاتا ہے؛ تخلیق میں ناکامی کا نتیجہ کیش نہیں ہوتا۔
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // آپشنز کاپیابل بلڈر ہیں، کنٹریکٹ کے `SockCfg` کو ویپ کرتے ہیں۔
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` لکیر ہینڈل ہے: اپنانا اسے کانسم کرتا ہے اور موجودہ کور پر رجسٹر کرتا ہے، اس لیے ایک ہی ڈیسکرپٹر
  // دو بار اپنا نہیں لیا جا سکتا۔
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

## ڈیزائن پس منظر

اسٹینڈرڈ لائبریری کا `ToSocketAddrs` متن کو ڈومین نیم ریزالوشن پر چھوڑ دیتا ہے، جو متعارف کر سکتا ہے، بلاک کر سکتا ہے، اور عددی پراسنائزنگ کو ناؤن ریزالوشن کے ساتھ ایک ہی راستے پر بائنڈ کرتا ہے۔ `hio_net` صرف عددی ایڈریسز کا ذمہ ہے: متن ان پلیس `SocketAddr::parse` پر دیا جاتا ہے، ڈومین نام سٹرنگز اوپر والے `hio_dns` کے لیے چھوڑی جاتی ہیں۔ `ToSockAddr` ٹریٹ کے ذریعے متن، `SocketAddr`، ایڈریس اور پورٹ ٹیوپلز اور ایریز جیسے ذرائع کو یکسر کرتا ہے، پروٹوکول کوڈ کو فرق نہیں لہنا پڑتا کہ کالر نے کون سا دیا ہے؛ `SingleAddrIter` ایک سنگل نتیجے کو بھی آئیٹریٹر شکل میں واپس کرنے کی اجازت دیتا ہے، بغیر باکسنگ یا `Vec` متعارف کرنے کے۔

بفر پول کے انتخاب کا انحصار اس بات پر ہے کہ کنکشن واقعی منیجڈ ریسیپشن استعمال کر رہا ہے یا نہیں۔ صرف معمولی سوکیٹس کے ذریعے بھیجنا اور موصول کرنے والے پروگراموں کو ڈرائیور پول کی ضرورت نہیں، اور تھوڑے پروٹوکول حل کرنے والے پروگراموں کو بڑے اریناس کی بھی ضرورت نہیں۔ دو `OnceCell` تخلیق کا وقت پہلی قرض لینے تک مؤخر کر دیتے ہیں، `NetBufPool::new` خود گیلڈ آلوکیشن پیدا نہیں کرتا، `NetCore::new` شیئرڈ ہینڈل کے لیے صرف ایک `Rc` الوکیٹ کرتا ہے؛ `driver_pool` کی ناکامی کا نتیجہ اسلوٹ میں درج نہیں کیا جاتا، تاکہ ایک عارضی غلطی سے پول مستقل طور پر دستیاب نہ رہے۔ ڈرائیور پول بیک اینڈ کے ذریعے مقررہ بلاکس میں الوکیٹ ہوتا ہے، لوکل پول سائز کلاس کے مطابق ارینا میپ کرتا ہے، دونوں کا مقصد مختلف ہے اس لیے ایک دوسرے کو متحرک نہیں کرتے۔

ارینا ٹریفک بٹے پر کشیدہ ہوتا ہے، بٹے کے بعد اڈل بلاکس ابھی بھی میپڈ پیجز پر قبضے میں ہوتے ہیں۔ ہر کور پر پہلے سے ایگزیکوٹر کا ریکلیم ٹک موجود ہے، پول کو صرف `ReclaimHook` کے طور پر رجسٹرڈ ہونا ہے، خود سے ٹائمر یا بیک گراؤنڈ ٹھریڈ کی ضرورت نہیں؛ ایک سیکنڈ کی دھڑام اڈل میموری ریکلیم کے لیے کفایت ہے، اور ریکلیم خود بوجھ نہ بنے۔ ریکلیم ایگزیکوٹر پر چنکی ہوئی ہے، پول پر نہیں: اڈل فیصلے کا ایک متحد کلک سورس موجود ہے، پول کو خود ٹائمر نہیں رکھنا، اور نہ یہ فرض کرنا ہے کہ وہ کسی چلتے لوپ میں ہے۔

سوکیٹ ڈیسکرپٹر صرف ایک بار رجسٹرڈ ہو سکتا ہے، `Unbound` اس پابندی کو کانسومنگ `adopt` کے ذریعے ٹائپ سسٹم میں لکھ دیتا ہے: ہینڈل ویلیو پر منتقل ہوتا ہے، قبول کرنے کے بعد اصل ویلیو مزید موجود نہیں رہتی۔ پول کی حالت سنگل کور کی ہے، `NetBufPool` کا `!Send + !Sync` کرس ٹھریڈ شیئرنگ کو کمپائل ایرر بناتا ہے؛ کرس کور میں صرف `Unbound` منتقل ہوتا ہے، جس کی ملکیت والا اصل ہینڈل `Send` ہے۔ اس طرح کوئی ایٹامک کاؤنٹس یا لوکس نہیں چاہیے، درستگی ملکیت سے یقینی ہے، سنکرونائزیشن پرنپس نہیں۔

## کارکردگی کی جانچ کی تفصیلات

${ ./bench/detail.md }
