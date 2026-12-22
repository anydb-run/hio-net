# hio_dns

hio کا ڈی این ایس ریزالویشن لیئر۔ یہ سٹاکٹرک غیر ہم وقت رن ٹائم میں ڈومین ناموں کی تفتیش مکمل کرتا ہے، اب `getaddrinfo` جیسی سینکرونس بلاکنگ کالز کو تھریڈ پول میں نہیں دیا جاتا۔ سوکٹ [hio_net](https://docs.rs/hio_net) سے آتے ہیں، ٹرانسمیشن ڈرائیور کا معاہدہ [hio_trait](https://docs.rs/hio_trait) سے ملتا ہے۔

پوچھ گچھ پیغام کو ایک مقررہ اسٹیک بفر میں لکھا جاتا ہے، جواب اصل پیغام پر ہی تحلیل ہوتا ہے؛ تحلیل شدہ نتائج کو TTL کے مطابق کور کے اندر کیش کیا جاتا ہے، ایک ہی نام کی متوازی پوچھ گچھ صرف ایک نیٹ ورک پیغام بھیجتی ہے۔ ڈوئل اسٹیک ڈومینز RFC 8305 کے مطابق `A` اور `AAAA` کی متوازی تحلیل کرتے ہیں، پھر ملٹی سل شدہ ایڈریس فہرست سے مقابلے میں کنکشن بناتے ہیں۔

ڈیفالٹ طور پر صرف UDP استعمال ہوتی ہے۔ `tcp` فیچر فعال کرنے پر `resolve_auto`، `connect_happy` اور `connect_happy_with` شامل ہو جاتے ہیں، اور منقطع ردعمل خودکار طور پر TCP کوئری میں بدل جاتے ہیں۔

## کارکرد کی جانچ

${ ./bench.md }

## مرکزی خصوصیات

- بغیر ہِپ کے جوڑنے والا انکوڈنگ/ڈیکوڈنگ: `encode_query` سوال کو 1232 بائٹ کے اسٹیک ایرے میں لکھتا ہے، اور EDNS0 OPT ریکارڈ شامل کرتا ہے جو 1232 بائٹ UDP لوڈ کی وضاحت کرتا ہے؛ `decode_reply` جواب کو جگہ پر پڑھتا ہے اور OPT کو چھوڑ دیتا ہے۔ کمپریشن پوائنٹر صرف سخت پیچھے کی جانب چھلانگ کی اجازت دیتا ہے، چھلانگوں کی تعداد، منزل کی حد اور نام کی لمبائی سب کی حدیں مقرر ہیں، بدعتمد لوپنگ پوائنٹر `PointerLoop` یا `MalformedPkt` دے گا۔
- مختصر TTL کیش: مقررہ حد کی ڈبل لنکڈ LRU، خانے فری لنک لیست سے دوبارہ استعمال ہوتے ہیں، کیش حد تک پہنچنے کے بعد مزید نہیں بڑھتا۔ ہر اندازے میں مطلق ختم ہونے کا وقت درج ہوتا ہے، 1 Hz واپسی ہُک ختم شدہ اندازے صاف کر دیتی ہے۔
- زیرِ عمل پوچھ گچھ کے ملاپ: ایک ہی `(ڈومین، قسم)` کی متوازی پوچھ گچھ ایک `Notify` شیئر کرتی ہیں، صرف پہلا کالر نیٹ ورک تک رسائی حاصل کرتا ہے، باقی کالرز بیدار ہونے کے بعد اسی نتیجے کو پڑھتے ہیں۔ لیڈر منسوخ ہو تو ٹائم آؤٹ نتیجہ بھی شائع ہوتا ہے، بعد والے کالرز ہمیشہ کے لیے پھنسے نہیں رہتے۔
- ڈبل اسٹیک ریس: `AAAA` اور `A` دونوں کی تفتیش ایک ساتھ۔ `A` پہلے کامیاب ہو تو `AAAA` کو 50 ملی سیکنڈ کا پیچھا کرنے کا وقت دیا جاتا ہے؛ `AAAA` پہلے کامیاب ہو تو `A` تفتیش جاری رکھتا ہے، کیونکہ تمام IPv6 کوششوں کے ناکام ہونے پر صرف IPv4 فہرست موجود رہتی ہے۔ ایک فیملی ناکام یا خالی ہو تو دوسری فیملی اپنی تفتیش کے ٹائمو آؤٹ تک انتظار جاری رکھتی ہے، ایک فیملی کی ناکامی سے قبل وقت پر دست برداری نہیں کی جاتی۔ کنکشن بناتے وقت IPv6، IPv4 کو باقاعدگی سے ترتیب دیا جاتا ہے، 250 ملی سیکنڈ کے وقفے سے کوششیں شروع کی جاتی ہیں؛ واحد جاری کوشش ناکام ہو تو اگلے ایڈریس پر فوری کوشش شروع کی جاتی ہے، پہلی کامیاب کنکشن تمام ہارنے والے ٹاسک منسوخ کرے گی اور ان کے سوکٹ واپس لے لے گی۔
- UDP اور TCP دو راستے: عام جوابات UDP سے گزرتے ہیں، نیوم سروسر کے سوکٹ اور وصولی بافر سروسر کے حساب سے دوبارہ استعمال ہوتے ہیں؛ `tcp` فیچر آن ہونے پر اور ڈرائیور `TcpDriver` عمل دے تو، ٹرنکیشن فلگ والا جواب خودکار طور پر دو بائٹ لمبائی پریفکس والے TCP سوال میں تبدیل ہو جاتا ہے۔
- سسٹم کنفیگ: `load_system_cfg` Unix پر `/etc/resolv.conf` اور `/etc/hosts` پڑھتا ہے؛ Windows پر `%SystemRoot%\System32\drivers\etc\hosts` پڑھتا ہے، اور ہمیشہ `localhost` کا لو بیک ایڈریس شامل کر دیتا ہے۔ فائل غائب ہو تو `127.0.0.1:53` اور خالی ہوسٹ میپ پر واپسی کی جاتی ہے، سنبکس اور Miri ماحول میں رویہ یکساں رہتا ہے۔

## فائل لے آؤٹ

- `src/codec.rs`: `QType`، `encode_query`، `decode_reply`، `DnsReply` اور کمپرڈ پوائنٹر تحفظ۔
- `src/conf.rs`: `DnsCfg`، `parse_resolv_conf`، `parse_host_file` اور `load_system_cfg`۔
- `src/cache.rs`: `DnsCache`، `QueryKey`، LRU خانہ فہرست اور زیرِ عمل پوچھ گچھ کے ملاپ۔
- `src/resolver/`: `Resolver`، ہوسٹ میپ، کیش، UDP تفتیش اور TCP فоллбэк کی ذمہ دار؛ `mod.rs` مشترکہ حالت اور واحد سوالی انٹری پوائنٹ، `future.rs` تیار یا فیصلہ ناپاس ریٹرن ٹائپ، `udp.rs` اور `tcp.rs` بالترتیب دو ٹرانسمیشن راستے۔
- `src/eyeball.rs`: ایڈریس ملٹی سل، ڈوئل اسٹیک تحلیل مقابلہ اور کنکشن مقابلہ۔
- `examples/dns_resolve.rs`: تحلیل، ایڈریس ملٹی سل اور مقابلے کا مکمل نمونہ۔

## استعمال اور انٹرفیس

درج ذیل مکمل قابلِ عمل نمونہ `examples/dns_resolve.rs` سے مطابقت رکھتا ہے:

```rust
//! ایک ڈبل اسٹیک ڈومین نام کو حل کرنا اور حاصل شدہ ایڈریسز پر ریس شروع کرنا۔
//!
//! پروگرام ایک متعین میموری بیک اینڈ پر چلتا ہے: ایک ٹاسک نیوم سروسر کا کردار ادا کرتا ہے، ریزولور متعارف
//! نیٹ ورک کے ذریعے حقیقی ڈیٹاگرام بھیجتا اور موصول کرتا ہے، ایکزیوٹر متعارف گھڑی کو آگے بڑھاتا ہے۔ لہذا چھپائے گئے ایڈریسز کا ترتیب کسی بھی
//! پلیٹ فارم پر یکساں ہوتا ہے۔
//!
//! `--features tcp` آن کرنے پر، مثال [`hio_dns::connect_happy`] کے ذریعے بھی حل
//! اور کنکشن بناتا ہے: یہ پہلے ٹرنکیٹ شدہ UDP جواب کی TCP پر ازسر نو کوشش کرتا ہے، پھر وہی کنکشن ریس لاگو کرتا ہے۔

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

/// مثال کے کنکشن کا پورٹ۔
const PORT: u16 = 8080;
/// مثال کے سروسر سائیڈ کی جانب سے ہر جواب کا TTL۔
const TTL: u32 = 60;

/// ایک غیر منسلک اسٹریم سوکٹ کھولنا اور اس پر کنٹرول سنبھالنا۔
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// لو بیک ٹیمپوری پورٹ پر ایک ڈیٹاگرام سوکٹ منسلک کرنا۔
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// جواب کے فلگ ورڈ بنانا، اختیاری طور پر ٹرنکیشن فلگ سیٹ کر سکتے ہیں۔
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` کا سوال واپس کرنا، اور ایک لو بیک ایڈریس جواب لگایا۔
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // سوال کے آخر میں EDNS0 OPT جواب میں واپس نہیں کی جاتی۔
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

/// `A` پر `127.0.0.1` جواب، `AAAA` پر `::1` جواب، جب تک لوپ خارج نہ ہو جائے۔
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

## تحلیل انٹرفیس

`Resolver::resolve` ہوسٹ میپ، TTL کیش، جاری میں ملاپ، اور UDP تفتیش کے ترتیب سے ویلیو اخذ کرتا ہے، مطلوبہ ٹائپ کی ایڈریس فہرست `AddrList` (`SmallVec<[IpAddr; 4]>`، عام ایک سے چار ایڈریسز ہِپ نہیں لیتے) واپس کرتا ہے۔ ڈومین نام یونیفارمی طور پر چھوٹے حروف میں تبدیل اور آخری پوائنٹ ہٹا دیا جاتا ہے؛ IP لیٹرل خود کو واپس کر دیتا ہے۔

`Resolver::resolve_one` اسی ہوسٹ میپ کا سینکرونس سنگل ایڈریس پروب ہے: جب نام نرمل کر دیا گیا ہو اور میپ انٹری صرف ایک مطلوبہ فیملی ایڈریس پر مشتمل ہو تو براہِ راست `IpAddr` واپس کیا جاتا ہے، فیوچر نہیں بنایا جاتا، یہ ان کالرز کے موزوں ہے جنہیں معلوم ہو کہ صرف ایک ایڈریس درکار ہے؛ باقی صورتوں میں `None` واپس کیا جاتا ہے، اور `resolve` کیش اور نیٹ ورک کی تفتیش جاری رکھتا ہے۔

یہ `ResolveFuture` واپس کرتا ہے: سنگل ایڈریس ہوسٹ میپ ہٹ پر نام کی نرملائزیشن چھوڑ دی جاتی ہے، صرف ایک ایڈریس محفوظ کی جاتی ہے اور پہلی پولینگ پر اسامبل کر کے واپس کیا جاتا ہے، میپ کی تفتیش اور یہ اسامبل دونوں کالنگ سائیڈ میں ان لائن کیے جاتے ہیں؛ کیش یا باقی ہوسٹ میپ ہٹ بھی پہلی پولینگ پر براہِ راست نتیجہ دیتا ہے؛ صرف حقیقی تفتیش شروع ہونے پر ایکس بینگ اور ٹرانسمیشن کی قیمت ادا کی جاتی ہے، اور نیٹ ورک اسٹیٹ مشین کو ٹریٹ آبیکٹ میں ڈالا جاتا ہے، فیوچر ٹائپ اب اس کی مخصوص ٹائپ پیرامیٹرز کو نہیں لیتا۔

`Resolver::resolve_auto` `tcp` فیچر آن ہونے پر دستیاب ہے۔ یہ پہلے اسی UDP راستے سے گزرتا ہے، ٹرنکیشن فلگ موصول ہونے پر خودکار طور پر TCP تفتیش پر منتقل ہو جاتا ہے، اور مکمل نتیجہ اسی کیش میں لکھ دیتا ہے؛ کرنل نے طویل ڈیٹاگرام کو اپنے بافر پر چھوٹا کیا ہو اور اس لیے ٹرنکیشن فلگ نہ ہو مگر حل نہ ہو سکے تو بھی TCP پر منتقلی کی جاتی ہے۔

`connect_happy` بھی `Resolver::resolve_auto` کے ذریعے ڈوئل اسٹیک ایڈریسز حل کرتا ہے، اس لیے truncation شدہ UDP جوابات پہلے TCP سے مکمل ہوتے ہیں، پھر کنکشن مقابلے میں داخل ہوتے ہیں۔

`connect_happy_with` اس ہی عمل کی عمومی شکل ہے: ریزولور، ڈومین اور پورٹ کے علاوہ یہ `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` بھی قبول کرتی ہے، جس سے کالر فیصلہ کرتا ہے کہ کنکشن کیسے قائم کیا جائے، اور فاتح اپنا پتہ سمیت واپس ملتا ہے۔ `connect_happy` صرف وہ داخلی `dial` ہے جو `NetCore` کے ذریعے TCP اسٹریم کھولتی ہے اور اسے اپنی گرفت میں لیتی ہے۔

`Resolver<D, C = SystemClock>` میں گھڑی تبدیل کی جا سکتی ہے۔ `Resolver::new` سسٹم کلاک اور ڈیفالٹ کیش استعمال کرتا ہے؛ `Resolver::with_cache` کسٹم کلاک والے `Rc<DnsCache<C>>` کو قبول کرتا ہے، جو ٹیسٹنگ یا موجودہ نتائج کے اشتراک کے لیے مفید ہے؛ `core`، `cfg` اور `cache` بالترتیب نیٹ ورک کور، کنفیگریشن اور کیش کو باور کرتے ہیں۔

## انکوڈنگ/ڈیکوڈنگ انٹرفیس

`QType` `A`، `AAAA` یا `TXT` کو ظاہر کرتا ہے۔ `encode_query` کالنگ سائیڈ کے 1232 بائٹ ایرے میں EDNS0 OPT والا ایک ریکرسیو سوال لکھتا ہے اور لمبائی واپس کرتا ہے؛ `decode_reply` ٹرانزیکشن نمبر، ریسپانس بیٹ اور کمپریشن پوائنٹرز کی تصدیق کرتا ہے، ٹرنکیشن فلگ، کم از کم TTL اور ایڈریس ریکارڈز خارج کرتا ہے۔ `decode_txt_li` اسی پیٹرم کے TXT ریکارڈز کو حل کرتا ہے۔

## کنفیگریشن انٹرفیس

`DnsCfg` میں نیٹ ورک سرورز کی فہرست، ہوسٹ میپ، سنگل ٹائم آؤٹ اور ری ٹرائل راؤنڈز محفوظ ہوتے ہیں۔ ڈیفالٹ ٹائم آؤٹ 2 سیکنڈ ہے، ری ٹرائل دو راؤنڈز۔ `with_host_map` کوئی بھی ویلیو قبول کرتا ہے جو `AddrList` میں تبدیل ہو سکے، لہٰذا `HashMap<String, Vec<IpAddr>>` اور `parse_host_file` کا نتیجہ براہِ راست پاس کیا جا سکتا ہے۔

`parse_resolv_conf` اور `parse_host_file` خالص ٹیکسٹ پارسنگ فنکشن ہیں، فائل سسٹم تک رسائی نہیں کرتے۔ `load_system_cfg` پلیٹ فارم فائلیں پڑھتا ہے اور کنفیگریشن بھرتا ہے؛ فائلیں نہ ہوں تو لوپ بیک سرور اور خالی ہوسٹ ٹیبل برقرار رہتا ہے۔

## کیش انٹرفیس

`DnsCache<C = SystemClock>` `QueryKey` کو کلید بنا کر ایڈریس کی فہرستیں محفوظ کرتا ہے۔ `new` سسٹم کلاک استعمال کرتا ہے، `with_clock` کسٹم کلاک قبول کرتا ہے؛ دونوں جب کور کنٹیکسٹ میں پہلے سے داخل ہوں تو `enable_reclaim` کو کال کر کے 1 Hz ریکلیم ہک رجسٹر کرتے ہیں۔ ہک `hio_exec::WeakReclaim` کے ذریعے کمزور حوالہ رکھتا ہے اور کیش کی عمر میں اضافہ نہیں کرتا، `Drop` پر یہ ناامال کیا جاتا ہے۔ `insert` سیکنڈ کے درجے کے TTL کے ساتھ لکھتا ہے، `get` پڑھتا ہے اور LRU ترتیب تازہ کرتا ہے، `evict_expired` فوری طور پر میعاد گزرنے والے اندراجات صاف کرتا ہے؛ `now_ns`، `len` اور `is_empty` مشاہدے کے لیے ہیں۔

## مقابلہ انٹرفیس

`interleave_addr_li` IPv6، IPv4 کی متبادل ترتیب سے مقصد ایڈریس فہرست پیدا کرتا ہے۔

`race_resolve` دونوں ایڈریس فیملیز کو متوازی طور پر حل کرتا ہے۔ جب `A` پہلے ملتا ہے تو `AAAA` کو 50 ملی سیکنڈ کا اضافی وقت ملتا ہے؛ جب `AAAA` پہلے ملتا ہے تو `A` جاری رہتا ہے، IPv4 فال بیک لیسٹ برقرار رہتی ہے۔ `tcp` فیچر فعال کرنے پر `race_resolve_auto` بھی دستیاب ہوتا ہے، جو UDP ٹرنکیشن پر خودکار طور پر TCP کوری پر فال بیک کرتا ہے۔

`race_connect` دیا گیا وقفہ ہر کوشش کو الگ الگ شروع کرتا ہے، پہلا کامیاب نتیجہ واپس آنے پر باقی ٹیمز منسوخ ہو جاتے ہیں۔

`connect_happy_with` `tcp` فیچر فعال ہونے پر دستیاب ہوتی ہے؛ یہ ریزولوشن، ایڈریس انٹرلیونگ اور کنکشن ریسنگ کو ایک ہی کال میں جمع کر دیتی ہے، جہاں کالر `dial` فراہم کرتا ہے، اور فاتح کنکشن کے ساتھ کائی کا پتہ واپس ملتا ہے۔ `connect_happy` اس کا داخلی TCP ورژن ہے، جو براہِ راست `D::Sock` واپس کرتا ہے۔

## کارکرد کی جانچ کی تفصیلات

${ ./bench/detail.md }
