# hio_dns

طبقة تحليل DNS في hio. تُنجز استعلامات النطاقات ضمن وقت تشغيل غير متزامن أحادي النواة، دون رمي استدعاءات متزامنة محاصرة مثل `getaddrinfo` في مسبح الخيوط. مأخذ المقابس من [hio_net](https://docs.rs/hio_net)، وعقد سائق الإرسال والاستقبال من [hio_trait](https://docs.rs/hio_trait).

تُكتب رسائل الاستعلام في مُخزن مكدَس ثابت، وتُحلَّل الاستجابات على الرسالة الأصلية؛ تُخزَّن نتائج التحليل مؤقتًا داخل النواة حسب TTL، ولا يُرسَل أي حزمة شبكة إلا مرةً واحدةً للاستعلامات المتزامنة ذات الاسم نفسه. تُحلَّل النطاقات ثنائية المكدَس `A` و`AAAA` بالتوازي وفقًا لـ RFC 8305، ثم يُشغَّل سباق إنشاء اتصال بقائمة عناوين متبادلة.

افتراضيًا، يُستخدَم بروتوكول UDP فقط. بعد تفعيل ميزة `tcp`، تضاف `resolve_auto` و`connect_happy` و`connect_happy_with`، وتُحوَّل الاستجابات المقطوعة تلقائيًا إلى استعلامات TCP.

## تقييم الأداء

${ ./bench.md }

## الميزات الأساسية

- ترميز وفكّ ترميز دون ربط كومة: تكتب `encode_query` السؤال في مصفوفة مكدس بحجم 1232 بايت، مع سجل EDNS0 OPT يُعلِن حمولة UDP بحجم 1232 بايت؛ وتقرأ `decode_reply` الاستجابة في مكانها وتتخطّى OPT. لا يُسمح بالمؤشّرات المضغوطة إلّا بالقفز للخلف فقط، مع حدٍّ أقصى لعدد القفزات وحدود الهدف وطول الاسم، وتُنتج المؤشّرات الدوارة الخبيثة `PointerLoop` أو `MalformedPkt`.
- ذاكرة مؤقتة TTL مضغوطة: LRU ذو سلسلتين بحد أقصى ثابت، تُعاد استخدام الفتحات من قائمة الفراغ، ولا تنمو بعد بلوغ الحد. يسجّل كل عنصر لحظة انتهاء الصلاحية المطلقة، وينظّف خطاف الاستعادة بتردد 1 Hz العناصر المنتهية.
- دمج الاستعلامات الجارية: الاستعلامات المتزامنة لنفس `(اسم النطاق, النوع)` تتشارك `Notify` واحدًا، والناقل الأول فقط هو الذي يصل إلى الشبكة، بينما تقرأ بقية الناقلين نفس النتيجة بعد الإيقاظ. عند إلغاء القائد يُنشر أيضًا نتيجة تجاوز الوقت، فلا يتعلّق المتأخرون بشكل دائم.
- سباق ثنائي المكدس: استعلام `AAAA` و`A` بالتوازي. عند نجاح `A` أولًا، تحصل `AAAA` على مهلة 50 ملّي ثانية للتحاقّ؛ عند نجاح `AAAA` أولًا، يستمرّ `A` في الاستعلام، لأنه بعد فشل جميع محاولات IPv6 لا يبقى سوى قائمة IPv4 كبديل. عند فشل أحد المكدسين أو فراغه، يستمرّ الآخر حتى انتهاء مهلة استعلامه، دون التخلّي المبكر بسبب فشل مكدس واحد. عند إنشاء الاتصال، تُرتَّب العناوين بالتناوب بين IPv6 وIPv4، وتُستهلّ المحاولات بفواصل 250 ملّي ثانية؛ عند فشل المحاولة الوحيدة الجارية، يُستهلّ العنوان التالي فورًا، ويُُلغي أوّل اتصال ناجح جميع المهزومة ويُعيد مقابسها.
- مساران: UDP وTCP. تمرّ الاستجابات العادية عبر UDP، مع إعادة استخدام مقابس خوادم الأسماء ووسائد الاستقبال لكلّ خادم. عند تفعيل خاصية `tcp` وتنفيذ السائق لـ`TcpDriver`، تُحوَّل تلقائيًا الاستجابات ذات علم القَصّ إلى استعلام TCP بسمة طول من بايْتين.
- تهيئة النظام: تقرأ `load_system_cfg` في Unix ملفَّي `/etc/resolv.conf` و`/etc/hosts`؛ وفي Windows تقرأ `%SystemRoot%\System32\drivers\etc\hosts`، وتُكمّل دائمًا عنوان الإرجاع الخاصّ بـ`localhost`. عند غياب الملفّ، يعود النظام إلى `127.0.0.1:53` وجدول مضيفات فارغ، مع الحفاظ على اتّساق السلوك في بيئات الصندوق الرمليّ وMiri.

## تخطيط الملفّات

- `src/codec.rs`: `QType`، `encode_query`، `decode_reply`، `DnsReply`، وحماية المؤشرات المضغوطة.
- `src/conf.rs`: `DnsCfg`، `parse_resolv_conf`، `parse_host_file`، و`load_system_cfg`.
- `src/cache.rs`: `DnsCache`، `QueryKey`، جدول فتحات LRU، ودمج الاستعلامات الجارية.
- `src/resolver/`: يتولّى `Resolver` جدول المضيفات والتخزين المؤقّت واستعلامات UDP والبديل عبر TCP؛ و`mod.rs` للحالة المشتركة ونقطة دخول الاستعلام الوحيدة، و`future.rs` لنوع الإرجاع الجاهز أو المعلَّق، و`udp.rs` و`tcp.rs` لمسارَي النقل على التوالي.
- `src/eyeball.rs`: تبديل العناوين، سباق تحليل المكدَسين، وسباق إنشاء الاتصال.
- `examples/dns_resolve.rs`: عرض كامل للتحليل وتبديل العناوين والسباق.

## الاستخدام والواجهة

المثال التالي قابل للتشغيل بالكامل ويقابِل `examples/dns_resolve.rs`:

```rust
//! تحليل نطاق ثنائي المكدس وإطلاق سباق على العناوين الناتجة.
//!
//! يعمل البرنامج على وحدة خلفية ذاكرية حتمية: مهمة واحدة تمثّل خادم الأسماء، والمُحلِّل يُسلس عبر شبكة
//! محاكاة إرسال واستقبال حزم حقيقية، ويُدفع المنفّذ بالوقت المحاكي. لذا يبقى ترتيب العناوين المطبوعة ثابتًا على
//! أيّ منصّة.
//!
//! عند تفعيل `--features tcp`، سيحلّل المثال أيضًا عبر [`hio_dns::connect_happy`]
//! ويُنشئ اتصالًا: يُعيد أولًا استجابة UDP المقصوصة عبر TCP، ثمّ يطبّق سباق إنشاء الاتصال ذاته.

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

/// منفذ الاتصال التجريبي.
const PORT: u16 = 8080;
/// زمن العيش لكلّ استجابة يعيدها خادم الأمثلة.
const TTL: u32 = 60;

/// فتح مقبس تدفقي غير مرتبط والتقطّط حيازته.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// ربط مقبس حزم على منفذ إرجاع مؤقّت.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// بناء كلمة أعلام الاستجابة، مع إمكانية تعيين علم القَصّ اختياريًا.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// إعادة سؤال `query` مع إجابة بعنوان إرجاع واحد.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // سجل EDNS0 OPT في نهاية الاستعلام لا يُعاد في الاستجابة.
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

/// إجابة `A` بـ`127.0.0.1` و`AAAA` بـ`::1`، حتى يُستبعَد الدوُّر.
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

## واجهة التحليل

يأخذ `Resolver::resolve` القيم بتسلسل جدول المضيفات ثمّ التخزين المؤقّت حسب TTL ثمّ دمج الاستعلامات الجارية ثمّ استعلام UDP، ويُعيد قائمة عناوين `AddrList` من النوع المطلوب (`SmallVec<[IpAddr; 4]>`، لا تشغل العناوين من واحدة إلى أربعة كومةً عاديًا). تُحوَّل الأسماء المجهورية إلى أحرف صغيرة وتُستأصل نقطة النهاية؛ وتُعاد محددات عناوين IP كما هي.

`Resolver::resolve_one` مُستَشعر متزامن لعنوان واحد على نفس جدول المضيفات: إذا كان الاسم معياريًّا وأنّ العنصر يُقابل عنوانًا واحدًا فقط من العائلة المطلوبة، يُعيد `IpAddr` مباشرةً دون بناء future، مناسب للمُستدعَيات التي تحتاج عنوانًا واحدًا معروفًا؛ في الحالات الأخرى يُعيد `None` ويتولّى `resolve` البحث في التخزين المؤقّت والشبكة.

يُعيد `ResolveFuture`: عند إصابة جدول المضيفات لعنوان واحد، تُهمَل معايرة الاسم ويُحفَظ العنوان الوحيد ويُجمَّع عند أوّل استجواب، مع تضمين البحث والتجميع في المُستدعيّ؛ إصابات التخزين المؤقّت أو بقية جدول المضيفات تُعطي النتيجة مباشرةً عند أوّل استجواب كذلك؛ فقط الاستعلام الفعليّ يتحمّل تكلفة التغليف والنقل، وتُغلَّف آلة حالة الشبكة ككائن سمة، فلا يحمل النوع المستقبليّ بعد الآن معلمة نوعه المحدّد.

`Resolver::resolve_auto` متاح عند تفعيل خاصية `tcp`. يتّبع أولًا نفس مسار UDP، وعند وصول علم القَصّ يتحوّل تلقائيًا إلى استعلام TCP ويكتب النتيجة الكاملة في نفس التخزين المؤقّت؛ والاستجابات التي يقصّها النواة حزمًا تفوق وسادته فيفتقر إلى علم القَصّ ولا يمكن تحليلها تتحوّل هي أيضًا إلى TCP.

تمرّ `connect_happy` أيضًا عبر `Resolver::resolve_auto` لتحليل عناوين المكدَسين، لذا تُستدرك الاستجابات المقطوعة من UDP عبر TCP أولًا، ثم تدخل سباق إنشاء الاتصال.

`connect_happy_with` هي الصيغة العامة لنفس التدفّق: إلى جانب المُحلِّل والنطاق والمنفذ، تقبل `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`، فيُحدِّد المُستدعي طريقة إنشاء الاتصال ويُعاد الفائز مع عنوانه. و`connect_happy` ليست سوى `dial` المدمجة التي تفتح بثّة TCP عبر `NetCore` وتُسيّرها.

يمكن استبدال السّاعة في `Resolver<D, C = SystemClock>`. يستخدم `Resolver::new` ساعة النظام والذاكرة المؤقتة الافتراضية؛ بينما يقبل `Resolver::with_cache` قيمة `Rc<DnsCache<C>>` بساعة مخصّصة، مما يسهّل الاختبار أو مشاركة نتائج موجودة؛ و`core` و`cfg` و`cache` تستعير كلٌّ من نواة الشبكة والإعدادات والذاكرة المؤقتة على التوالي.

## واجهة الترميز وفك الترميز

يُمثّل `QType` أيًّا من `A` أو `AAAA` أو `TXT`. تكتب `encode_query` استعلامًا تكراريًّا مع EDNS0 OPT في مصفوفة المُستدعيّ بحجم 1232 بايت وتُعيد الطول؛ وتتحقّق `decode_reply` من رقم المعاملة وبت الاستجابة والمؤشّرات المضغوطة، وتستخرج علم القَصّ وأدنى TTL وسجالات العناوين. يحلّل `decode_txt_li` سجالات TXT في نفس الحزمة.

## واجهة الإعداد

يحفظ `DnsCfg` قائمة خوادم الأسماء، وجدول المستضيفات، والحد الزمني للاستعلام الواحد، وعدد جولات إعادة المحاولة. الحد الزمني الافتراضي 2 ثانية، وإعادة المحاولة لجولتين. يقبل `with_host_map` أي قيمة يمكن تحويلها إلى `AddrList`، ويمكن تمرير `HashMap<String, Vec<IpAddr>>` ونتيجة `parse_host_file` مباشرة.

`parse_resolv_conf` و`parse_host_file` دالتا تحليل نصوص صافيتان لا تلمسان نظام الملفات. تقرأ `load_system_cfg` ملفات المنصة وتعبّئ الإعداد؛ عند غياب الملفات تُبقي خادم الحلقة وجداول أصحاب فارغة.

## واجهة الذاكرة المؤقتة

تحتفظ `DnsCache<C = SystemClock>` بقوائم العناوين محمّلةً بـ `QueryKey`. يستخدم `new` ساعة النظام، بينما يقبل `with_clock` ساعة مخصّصة؛ وكلاهما يستدعي `enable_reclaim` لتسجيل خطّاف استرداد بتردد 1 Hz عند الدخول إلى سياق النواة. يحمل خطّاف الاسترداد مرجعًا ضعيفًا عبر `hio_exec::WeakReclaim` ولا يطيل عمر الذاكرة المؤقتة، ويُُلغى التسجيل عند تنفيذ `Drop`. يكتب `insert` بصلاحية زمنية (TTL) على مستوى الثواني، ويقرأ `get` ويُحدِّث ترتيب LRU، بينما ينظّف `evict_expired` فورًا العناصر المنتهية الصلاحية؛ وتُستخدم `now_ns` و`len` و`is_empty` للمراقبة.

## واجهة السباق

تولّد `interleave_addr_li` قائمة عناوين الهدف بالتناوب بين IPv6 وIPv4.

يحلّ `race_resolve` عناوين عائلتين بالتوازي. عند وصول `A` أولاً، تحصل `AAAA` على مهلة قُدّمة 50 مللي ثانية؛ وعند وصول `AAAA` أولاً، يستمر `A` في التشغيل مع الاحتفاظ بقائمة التراجع إلى IPv4. بعد تمكين خاصية `tcp`، يتوفر أيضًا `race_resolve_auto` الذي يتراجع تلقائيًا إلى استعلام TCP عند تقصير UDP.

تُشغّل `race_connect` محاولات الاتصال واحدة تلو الأخرى بفواصل محددة، وعند عودة أول نتيجة ناجحة تُلغى المهام المتبقية.

يتوفّر `connect_happy_with` عند تفعيل ميزة `tcp`، فيدمج التحليل وتبديل العناوين وسباق إنشاء الاتصال في استدعاء واحد، حيث يُقدِّم المُستدعي `dial` ويُعاد الاتصال الفائز وعنوان الطرف الآخر. أما `connect_happy` فهي النسخة المدمجة بـ TCP منه، وتُعيد `D::Sock` مباشرةً.

## تفاصيل تقييم الأداء

${ ./bench/detail.md }
