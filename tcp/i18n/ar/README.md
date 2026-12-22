[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

طبقة TCP في hio. توفّر فوق قاعدة المنافذ في [hio_net](https://docs.rs/hio_net) منشئًا خطّيًا للمنافذ ومستمعًا وتيارًا متّصلًا ونصفَي تقسيم، حابسةً الربط والاتصال والاستقبال والإرسال في حلقة أحداث أحادية النواة.

صُمِّمت الواجهات وفق مبدأ الملكية: تستهلك طرق التهيئة المنشئ وتعيده، وتُنقل المقابض في `bind` و`listen` و`connect` بالقيمة، ويشارك نصفَا التقسيم المُفصَّل نفس الوصف وتُغلق الواجهة عند هدم النصف الأخير. لا يُسجَّل نفس المنفذ مرّتين، ولا حاجة إلى عدّاد ذرّي أو قفل بين النصفين.

يتتبّع الإغلاق مسارَين: مسار `close().await` الصريح الذي ينتظر اكتمال السائق ثم يعيد خطأ الإغلاق، ومسار مُتلفِّ الحذف الذي يُحرِّر المقبض متزامنًا عبر `sock_drop` على المسار الرئيسي دون أي تخصيصات، دون عرقلة حلقة الأحداث.

## الميزات الأساسية

- إعادة استخدام الربط بنمط «النقْب»: يُضبط `TcpSock` خيارات إعادة الاستخدام عبر `set_reuse_addr` و`set_reuse_port`؛ يفتح `bind` ويربط العنوان المحلي، فيُنفّذ `connect` التوصيل مباشرةً على المقبض المرتبط مسبقًا ويبقى المنفذ المحلي ثابتًا قبل وبعد الاتصال. وعند غياب الربط، يفتح `connect` مقابض جديدة تباعًا لكل عنوان مرشّح، ويُحرَّر المقبض الفاشل متزامنًا قبل محاولة التالي؛ بينما يتيح `connect_with` أن تُرسل أول حمولة ضمن مصافحة الإقران، ويُعيد المخزن المؤقت على جميع مسارات الفشل.
- استماع ثنائي الوضعية: يُفعّل `TcpListener::bind_reused` إعادة استخدام العنوان والمنفذ معًا، فيسمح للنوى المتعددة بالربط على نفس العنوان ويتولّى النواة توزيع الاتصالات الجديدة على طوابيرها؛ أمّا `TcpListener::bind` فيُفعّل إعادة استخدام العنوان فقط، لتستعيد الخوادم المعاد إطلاقها منفذها الأصلي مباشرةً. يعيد `accept_unbound` مقبضًا غير مسجَّل، ويتولّى `accept` الاستلام على النواة الحالية، وتعالج `serve` الطلبات تسلسليًا في المكان، و`serve_concurrent` تنشئ مهمة على النواة الحالية لكل اتصال. عند تفعيل خاصية `mesh`، تُسلّم `serve_dispatch` المقابض غير المرتبطة إلى `SockCorePort` فتوجّهها سياسة الإسكان إلى نواة العمل الأقلّ تحميلًا.
- تيار مدمج واستقبال مُدار: لا يملك `TcpStream` مخازن نواة عند الخمول، بل يتّسع حالته بأقلّ من 128 بايت للمقبض ومحرّك مُشارَك ومالك حوض وخانة استقبال اختيارية. يستأجر `recv_managed` كتلًا من حوض المحرّك، وتقرأ `AsyncReadManaged::fill_buf` و`consume` مباشرةً على تلك الكتلة فتُعاد فور استنفاد النافذة.
- كتابة بدون نسخ عند الطلب: يتبع `AsyncWriteRent::write` دائمًا مسار الإرسال العادي؛ بينما تختار `write_zc` صراحةً مسار بدون نسخ، وعند بلوغ الحمولة حدّ `SEND_ZC_THRESHOLD` (4096 بايت) تُسَلَّم إلى الإرسال بدون نسخ في السائق، أمّا الحصص الأصغر فتُستنسخ إلى النواة لا سيّاقًا، تفاديًا لتكلفة التسجيل واستدعاءات الإتمام على الحصص الصغيرة.
- نصفان فائقيّان بلا ذرّية: يُعرقل `split` `ReadHalf` و`WriteHalf` دون تخصيص ذاكرة أو زيادة عداد مرجعي؛ وتُسلّم `into_split` نصفَين مملوكين يتشارك كلٌّ منهما حارسًا، فيعمل القراء والكتّاب بالتوازي ويُغلق المقبض عند هدم النصف الأخير. يعيد `OwnedReadHalf::reunite` نصفَي تيار واحد إلى `TcpStream` مع نافذة الاستقبال غير المستهلَكة، ويعيد التقاء بين تيارين مختلفين `ReuniteError` يحمل النصفين.

## تقييد الميزات

| الميزة     | الحالة   | الوظيفة                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| البناء الافتراضي | بدون ميزات | ربط محلي، اتصال، استماع، تقسيم وإرسال واستقبال، دون اعتماد على [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | غير افتراضي | يضيف `TcpListener::serve_dispatch` و`TcpError::Mesh`، ويزيد اعتماد [hio_mesh](https://docs.rs/hio_mesh) |

## بنية الوحدات

- `src/lib.rs`: إعلانات الوحدات وإعادة تصدير جذر crate.
- `src/error.rs`: فروع الفشل في `TcpError` وهي `Net` و`Io` و`Closed` و`ManagedPending` و`Mesh`، وتحويلها إلى `std::io::Error`.
- `src/sock.rs`: منشئ `TcpSock` ومسار الربط والاتصال.
- `src/listener.rs`: `TcpListener` و`DEFAULT_BACKLOG` وثلاث حلقات قبول.
- `src/stream.rs`: `TcpStream` و`SEND_ZC_THRESHOLD` ونافذة الاستقبال المُدار والإرسال التكيّفي.
- `src/split.rs`: `ReadHalf` و`WriteHalf` و`OwnedReadHalf` و`OwnedWriteHalf` والحارس الداخلي المُشارَك و`ReuniteError`.
- `examples/tcp_echo.rs`: عرض كامل يجمع الاستماع المعاد استخدامه والربط على نمط فتح الثقب وإيكو بنصفَي التقسيم والقراءة المُدارة.

## مثال استخدام

المثال التالي الكامل القابل للتشغيل يقابل `examples/tcp_echo.rs`:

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

## خلفية التصميم

الوصف يُسجَّل مرّة واحدة فقط، وهذا القيد يحدّد شكل الواجهات. يستهلك `bind` في `TcpSock` ويعيد نفسه، فإن حاولت ربط قيمة مرتبطة أصلًا حصلت على `InvalidInput`؛ وتُنقل `listen` و`connect` المقبض بالقيمة فلا يستطيع الدائن مواصلة استخدامه بعد التسليم. الخطوات الثلاث المطلوبة لفتح الثقب ثابتة: خيارات إعادة الاستخدام، ربط العنوان المحلّي، والاتصال بالطرف المقابل.

عند ربط المستمعين على نفس العنوان، يتولّى النواة توزيع الاتصالات الجديدة على طوابير مختلفة فتتوزّع الأحمال بين النوى دون نقل بيانات إضافي. يعيد `accept_unbound` مقبضًا غير مسجَّل فيرى الإجراء سياسة الإسكان العنوان الهدف قبل أن تتولّى أيّ نواة الاستلام؛ وتُسلّم `serve_dispatch` المقبض مباشرةً إلى نواة العمل موفّرةً رحلة التسجيل على نواة الاستقبال ثمّ النقل.

تُؤخِّر البِثّ تخصيص مخازن النواة حتى الحاجة الفعلية. يستقبل الاستقبال المُدار بكتل من الحوض لحفظ قراءة واحدة، فتُرجع فور استهلاك النافذة، فلا تحتلّ الاتصالات الخاملة أيّ كتل؛ ولا يزال الاستقبال العادي يستعير المخزن من المُستدعي. يتطلب الإرسال بدون نسخ تسجيل الذاكرة وانتظار الإتمام، فالتكلفة الثابتة لا تناسب الحصص الصغيرة؛ ولذلك تُبَدِّل `write_zc` بين بدون نسخ وبالنسخ وفقًا لـ`SEND_ZC_THRESHOLD`؛ أمّا `AsyncWriteRent::write` فلا تشارك في هذا التبديل وتبقى على مسار الإرسال العادي.

يحدث التقسيم داخل نواة واحدة فقط. لا تحمل النصف المُستعار أيّ عداد إحالة؛ بينما يشترك النصف المالك في حارس واحد عبر `Rc`، وعند تلفّفة الأخير يُحرَّر متزامنًا. اتجاها القراءة والكتابة مستقلّان، لكن طبقة الاستعداد تحتفظ بناتج واحد لكل اتجاه، فلا تستطيع مهمّتان انتظار نفس الاتجاه معًا. يُحرَّر الحارس متزامنًا على مسار الاستدعاء عبر `sock_drop`، دون تخصيص مهام، ودون اعتماد على منفّذ، ودون تسرّب.
