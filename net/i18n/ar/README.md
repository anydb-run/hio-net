# hio_net

القاعدة المشتركة للمنصة الشبكية hio. تجمع المكونات المشتركة بين محركات النقل في طبقة واحدة: التحليل المباشر للقيم الحرفية للعناوين، مسارات المخازن المؤقتة المُنشأة كسلاً لكل نواة، منشئ خيارات المنافذ، وكذلك مقابض المنافذ الخطية التي لم تتولاها أي نواة بعد.

صُمّمت الواجهات حول حلقة أحداث أحادية النواة. يحتفظ `NetCore<D>` بمحرّك وحوض مخازن مؤقتة، ويمثّل `Unbound<D>` مقابس مُهيّأة لكن غير مسجّلة، بينما لا يحلّل `ToSockAddr` عناوين رقمية فحسب، ولا يجري استعلامات نطاق.

## تقييم الأداء

${ ./bench.md }

## خصائص أساسية

- تحليل العنوان بدون تخصيص: يحلّل `to_sock_addr` و`first_sock_addr` في `ToSockAddr` النصّ في موقعه إلى `SocketAddr` دون تحليل نطاق. يحفظ `SingleAddrIter` النتيجة في حقل `Option<SocketAddr>` على المخزن الفوقاني، وتُستنتج `size_hint` و`count` و`ExactSizeIterator::len` من هذا الحقل الواحد. نُفّذ على `str` و`String` و`SocketAddr` و`SocketAddrV4` و`SocketAddrV6` و`(IpAddr, u16)` و`(Ipv4Addr, u16)` و`(Ipv6Addr, u16)` و`([u8; 4], u16)` و`([u8; 16], u16)` و`(&str, u16)` و`(String, u16)` و`[SocketAddr; N]` و`&T`؛ ويُعاد `NetError::InvalidAddr` عند نصّ غير صالح، و`NetError::EmptyAddr` عند مصدر فارغ.
- حوض مخازن مؤقتة كسول: يستخدم `NetBufPool<D>` خليّتين من `OnceCell` لحفظ حوض المحرّك المؤسّس وحوض الساحة المحلية على التوالي. يُقيّم `NetBufPool::new` و`NetCore::new` خانة فارغة فقط دون تخصيص مخازن؛ `driver_pool` يطلب من `NetDriver::buf_pool_new` عند الاستدعاء الأول فقط، ولا يُخزَّن الفشل، ويُعاد المحاولة عند الاستدعاء التالي؛ `local_pool` يُقيم الحوض باستخدام `BufPool::with_cfg` عند الاستدعاء الأول فقط. يختار `alloc(size)` أصغر `SizeClass` يتّسع لحجم `size`، بينما يأخذ `alloc_class(class)` فئة الحجم المحدّدة مباشرة.
- خطاف الاستعادة بتردد 1 هرتز: عند إنشاء المسار المحلي، إذا دخلت بالفعل إلى `hio_exec::CoreContext`، يُسجَّل كـ `ReclaimHook` عبر `hio_exec::try_register_reclaim`، ثم يستدعي مؤقت الاستعادة الدوري في المنفِّذ دالة `on_reclaim` لتحرير الساحة الفارغة. تُميِّن `is_reclaim_registered` نتيجة التسجيل؛ عند عدم دخول السياق يبقى المسار غير مسجَّل ويمكن إنشاؤه قبل حلقة الإقلاع. يستدعي `trim_idle_rss(now_ns)` يدوياً نفس عملية الاستعادة عندما يكون المسار قائماً مسبقاً، والمسار غير المنشأ لن يُنشأ بهذه العملية؛ تُلغي `NetBufPool` تسجيل الخطاف عند التفكيك.
- مقابض المنافذ الخطية: تغلف `Unbound<D>` كائن `NetDriver::UnboundSock`، وتُحرَّك بالقيمة عبر الخيوط؛ تستهلك `adopt` المقبض وتستدعي `NetDriver::sock_adopt` في النواة المستهدفة، فلا يمكن تسجيل الوصف نفسه مرتين. `OwnedSock<D>` هو المالك للمقبض المسجَّل، يُخزَّن المقبض في `ManuallyDrop` ويُحرَّر التزامن عند التفكيك، بينما تُسلِّم `close` و`into_parts` المقبض بالقيمة إلى استرجاع إكمال السائق أو إلى غلاف آخر. `SockOpt` منشئ قابل للنسخ لـ `SockCfg`، يوفر `with_reuse_addr` و`with_reuse_port` و`with_reuse_addr_port` و`with_nodelay` و`with_snd_buf` و`with_rcv_buf` و`with_buf_size` و`with_v6_only`؛ طريقتا الإعداد الجماعي التابعتان تعيدان مباشرة استخدام تطبيق `SockCfg`. `NetCore<D>` يشارك السائق والمسار عبر `Rc` ثنائي، و`clone` يزدِّد فقط عدد المراجع.
- اقتران منخفض بدون التزامن بين الخيوط: تعتمد هذه الحزمة فقط على `hio_trait` و`hio_buf` و`hio_exec` إضافةً إلى `thiserror`، ولا تعتمد على `hio_sync` أو `hio_dns` أو حزم البروتوكول. يحافظ `NetBufPool` على `!Send + !Sync` عبر `PhantomData<*mut ()>`، و`NetCore<D>` يرث القيد نفسه عبر `Rc<NetBufPool<D>>` فيه؛ النقل بين الخيوط يقتصر على نقل ملكية `Unbound<D>` فقط. حالة داخل المسار منسَّقة عبر `Rc` و`Cell` و`RefCell`، دون تعليمات ذرّية أو أقفال.

## توزيع الملفات

- `src/lib.rs`: إعلانات الوحدات، وتوثيق الصندوق على مستوى الصندوق، وقيد المراجعة العام، وإعادة تصدير جذر الصندوق.
- `src/error.rs`: فرع فشل `NetError`، وسمّ `Result<T>`، والتحويل إلى `std::io::Error`.
- `src/addr.rs`: `ToSockAddr` و`SingleAddrIter` وكلّ تنفيذات مصادر العنوان.
- `src/pool.rs`: `NetBufPool` و`NetBufPoolCfg` و`DEFAULT_DRIVER_BUF_CAP` و`DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt` و`Unbound<D>` و`OwnedSock<D>` و`NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`، و`ReuniteError<R, W>` العام، بالإضافة إلى الماكروين `forward_half!` و`split_io!`؛ تُعيد أنصاف الاستعارة/الملكية الخاصة بـ TCP وUDS وتطبيقات خاصية القراءة والكتابة استخدامهما.
- `src/serve.rs`: `Acceptor` و`serve` و`serve_with` و`serve_concurrent` و`DEFAULT_BACKLOG`، مشتركة بين أجهزة الاستماع الخاصة بـ TCP وUDS. الحلقة التسلسلية تنتهي فقط عند فشل الاستقبال، وفشل المعالج لا يؤثر إلا على اتصاله الخاص؛ تُسلِّم `serve_with` كل فشل للمعالج إلى دالة الاستدعاء.
- `examples/net_base.rs`: عرض شامل لتحليل العنوان، وحوض مخازن مؤقتة كسول، ومقبس غير مرتبط.

## الاستخدام والواجهة

ما يلي مثال قابل للتشغيل كاملاً يقابِل `examples/net_base.rs`：

```rust
//! حلّ عناوين المنافذ في الموقع، واستعارة مخازن المسار المُنشأة كسلاً، والتحكُّم بمنفذ خطي غير مرتبط في نواة واحدة.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// تحليل مصادر النص والقيمة دون لمس المكدَّس.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // التحليل المباشر للقيم الحرفية النصية: لا استعلام DNS ولا توليد سلاسل وسيطة. عناوين IPv4 وIPv6
  // تشترك القيم الحرفية في نفس المدخل.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // قيمة العنوان مع المنفذ موجودة مسبقاً في الذاكرة، ومصدر العنصرين يلتفّ فقط على `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// عند أول استخدام يُنشئ مسارين، ويتحكَّم بمنفذ غير مرتبط.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // يلتفّ `NetCore::new` على مسار غير مهيَّأ: كلا المسارين الاحتياطيين غير موجودين بعد، لذا بناء النواة
  // لا يُخصِّص أي تخزين للمخازن المؤقتة.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // أول استعارة محلية تُنشئ مسار الساحة. بما أننا في سياق نواة داخِل، سيُسجَّل
  // خطاف الاستعادة بتردد 1 هرتز للمسار.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` يختار أصغر فئة حجم تستوعب حجم الطلب.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // مسار الاستقبال المُدار من السائق يُنشئه المحرك الخلفي عند أول استعارة، ثم يُخزَّن في ساحة؛ نتائج الفشل غير مخزَّنة.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // الخيارات منشئ قابل للنسخ يلتفّ على `SockCfg` من العقد.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` مقبض خطي: الاستحواذ يستهلكه ويسجّله في النواة الحالية، فلا يمكن
  // الاستحواذ عليه مرتين.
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

## خلفية التصميم

خاصية `ToSocketAddrs` في المكتبة القياسية تُسلِّم النص إلى حلّ أسماء النطاقات، فقد تُخصِّص وقد تُعطِّل، وتربط التحليل العددي مع حلّ الاسم في مسار واحد. يتحمّل `hio_net` العناوين العددية فقط: يُسلِّم النص مباشرةً إلى `SocketAddr::parse`، وتُترك سلاسل أسماء النطاقات للطبقة الأعلى `hio_dns`. يوحِّد `ToSockAddr` عبر خاصية مصادر النص و`SocketAddr` وعناصر العنوان مع المنفذ والمصفوفات، فلا يحتاج كود البروتوكول إلى التمييز عن نوع المصدر الذي سلَّمه المستدعي؛ يسمح `SingleAddrIter` بإرجاع نتيجة مفردة على شكل متكرر دون تغليف أو تخصيص `Vec`.

يعتمد اختيار حوض المخازن المؤقتة على ما إذا كانت الوصلة تستخدم الاستقبال المؤسّس فعلاً. البرامج التي ترسل وتستقبل عبر مقابس عادية لا تحتاج حوض المحرّك، والبرامج التي تجرى عليها بروتوكولات قليلة لا تحتاج ساحة كبيرة. مؤسّستا `OnceCell` تؤجّلان إنشاء الحوض حتى أول استعارة، و`NetBufPool::new` لا يولّد تخصيصاً على الكومة بذاته، بينما يخصص `NetCore::new` `Rc` واحدة للمقبض المشترك فقط؛ لا يُكتب فشل `driver_pool` في الخانة، لتفادي جعل الحوض غير متاح نهائياً بسبب خطأ لحظي. يُوزّع المحرّك حوضه بعدد كتل ثابت، ويُطابق الحوض المحليّ الساحة وفق فئات الحجم، ولكلٍّ دور مختلف، فلا يُحرّك أحدهما الآخر.

تتوسّع الساحة عند هجمة حركة، وبعد انتهاء الهجمة لا تزال الكتل الخاملة تحتلّ صفحات مُرقّمة. كل نواة تملك بالفعل نبضة استرداد للمنفّذ، فلا يحتاج الحوض سوى التسجيل كـ `ReclaimHook`، دون مؤقّت داخلي أو خيط خلفي؛ دقّة الثانية كافية لاسترداد الذاكرة الخاملة دون أن يكون الاسترداد عبئاً في حدّ ذاته. يعلَّق الاسترداد على المنفّذ لا على الحوض: لتحديد الخمول مصدر ساعة موحّد، فلا يحمل الحوض مؤقّتا، ولا يفترض وجوده داخل حلقة عاملة.

لا يمكن تسجيل مُعرِّف المقبس سوى مرّة واحدة، ويُترجم `Unbound` هذه القيود إلى نظام الأنواع عبر `adopt` الاستهلاكي: يُمرَّر المقبض بالقيمة، وبعد التبني لا يبقى الأصل. حالة الحوض تخصّ نواة واحدة، ويجعل `!Send + !Sync` في `NetBufPool` مشاركة عبر الخيوط خطأ تجميع؛ عبر النوى لا يُحرَّك سوى `Unbound`، والمقبض الخام الذي يحمله هو `Send`. هكذا لا حاجة لعدّادات ذرّية أو أقفال، والصحة مضمونة بالملكية لا بطُليّات المزامنة.

## تفاصيل تقييم الأداء

${ ./bench/detail.md }
