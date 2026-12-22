[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

طبقة UDP في hio. وهي تُبنى فوق قاعدة المقابس في [hio_net](https://docs.rs/hio_net) وعقد مشغّل مخططات البيانات في [hio_trait](https://docs.rs/hio_trait)، وتوفر ربط تجمّع المنافذ، ومقابس متصلة، وإرسالًا واستقبالًا دفعيًا بحد 64 حزمة، وضبط تفريغ معالجة التجزئة والدمج، ومسارًا سريعًا غير حاظر لا يبدّل الكوروتينات في ذروة الرشقات.

لمكدس مخططات البيانات سرعتان. فالواجهات غير المتزامنة تعلّق المهمة حتى تحرز النواة تقدمًا ثم توقظها؛ أما عائلة `try_` فلا تُصدر سوى استدعاء نظام واحد، وتعيد `None` فورًا عندما يكون المقبس فارغًا. وتوفر مجموعة المقابض نفسها الأسلوبين معًا، فيستطيع المفاعل أن يستدعي `try_` عشرات المرات تباعًا لإفراغ الطابور، ولا يتراجع إلى الانتظار غير المتزامن إلا عندما يفرغ فعلًا.

## الميزات الأساسية

- حوض منفذات متسلسل: يربط `UdpSock::bind_pool` عدد `cnt` من المنافذ المتسلسلة. عند تحديد المنفذ `P`، تُربَّط المتسلسلة `P, P+1, …`؛ أما إذا كان المنفذ 0، فيُربَّط منفذ مؤقت أولاً ثم تُربَّط الخانات اللاحقة وفق المنفذ الذي اخترته النواة، فتظلّ منفذات الحوض متسلسلة دائماً. عند نفاد المنافذ أو فشل أي خانة، تُحرَّر جميع المقابس المرتبطة بشكل متزامن دون ترك أي واصف.
- تولّي المقابض وعملية الثقب: يتولى `UdpSock::from_std` مباشرة مقبسًا قياسيًا مربوطًا مسبقًا دون إعادة فتح الواصف، ويبقى المنفذ المختار أثناء مرحلة الثقب وحالة النواة كما هما؛ أما `from_unbound` فيتولى مقبضًا لم يُسجَّل بعد. ويثبّت `connect` الطرف المقابل الافتراضي، ويسلّم `into_connected` كائن `ConnectedUdp` يحتفظ بالمقبض نفسه، ويحفظ الأخير عنوان الطرف المقابل، فلا تُمرَّر العناوين في عمليات الإرسال والاستقبال اللاحقة.
- معالجة دفعية باستدعاء نظام واحد: يحفظ `UdpSendBatch` الحمولات وعناوين الوجهة أزواجًا بحد أقصى `BATCH_CAP` (64)، ويهيئ `UdpRecvBatch` لكل خانة مخزنًا مؤقتًا قابلًا للكتابة وسجل بيانات وصفية. ويطبّق كلاهما عقد الملكية في `UdpBatch` و`UdpBatchMut` على التوالي، ويمكن لحاوية الدفعة أن تعود بأمان أثناء احتفاظ النواة بالحمولة. والعدد المعاد هو عدد الحزم التي قبلتها النواة، وقد يقل عن طول الطابور؛ وبعد أن يزيل `drain_front` هذه البادئة المرسلة يمكن متابعة إرسال الباقي، أما إرسال دفعة بطابور فارغ فيُرفض بـ`EmptyBatch` ولا يُنزَل إلى المشغّل.
- خانات استقبال مجمّعة: يستعير `UdpRecvBatch::from_net_pool` كتلًا من فئة `SizeClass::K2` (2KB، إطار إيثرنت واحد مع ترويسات البروتوكول) من `NetBufPool` في اللب، وفي الرشقات المستقرة يستعيد كتل التجمّع فقط دون تخصيص جديد. وتُصفَّر كل خانة مرة واحدة عند تعبئتها، لذا يستطيع `try_recv_batch` أن يسلّم النواة سعة الكتلة كاملة بأمان.
- ضبط تفريغ المعالجة: يشغّل `set_gro` دمج الاستقبال أو يوقفه، ويُبلغ `gso_max_seg` عن أقصى حمولة للمقطع الواحد (وتعني 1 عدم الدعم)، ويضبط `set_tos_ecn` بايت فئة حركة المرور الذي يحمل بتات ECN. وتقبل المنصات غير الداعمة الطلب مع إبقاء السلوك كما هو، فلا يحتاج المستدعي إلى استكشاف المنصة.
- الإفراغ غير الحاظر: لا تعيد `try_recv_from` و`try_send_to` و`try_recv_batch` و`try_send_batch` و`try_send_gso` القيمة `None` إلا حصرًا عند `WouldBlock` أو `EAGAIN`، أما بقية النتائج (بما فيها الأخطاء الصلبة) فتُغلَّف داخل `Some`، ولذلك لا يتعامل المفاعل مع الخطأ الصلب بوصفه “لا توجد بيانات مؤقتًا” ويعيد المحاولة. ويرفض `send_gso` و`try_send_gso` طول المقطع الصفري بـ`InvalidSegSize` ويعيدان المخزن المؤقت؛ ويغطي استدعاء `try_send_gso` الواحد `BATCH_CAP` مقطعًا كحد أقصى، أما المخزنات الأطول فيستأنف إرسالها وفق عدد البايتات المعاد.

## بنية الوحدات

- `src/lib.rs`: إعلانات الوحدات وإعادة تصدير مسطّحة من جذر الحزمة.
- `src/error.rs`: فروع الفشل في `UdpError`، وهي `Net` و`Io` و`Closed` و`ZeroPoolCnt` و`InvalidSegSize` و`EmptyBatch` و`BatchFull` و`PortOverflow`، والتحويل إلى `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP` و`UdpSendBatch` و`UdpRecvBatch` وتطبيقا ملكية الدفعات.
- `src/sock.rs`: `UdpSock` و`ConnectedUdp` وحارس الإغلاق وجميع مسارات الإرسال والاستقبال.
- `examples/udp_batch.rs`: عرض كامل للإرسال الدفعي لـ64 حزمة، والإفراغ الدفعي، والإرسال المجزأ.

## مثال الاستخدام

المثال الكامل القابل للتشغيل التالي يقابل `examples/udp_batch.rs`:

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

## خلفية التصميم

يعتمد معدل نقل تجميع المسارات المتعددة على أمرين: عدد مخططات البيانات التي يمكن سحبها في كل إيقاظ، وعدد ما يمكن تقديمه في استدعاء نظام واحد. فالإرسال والاستقبال غير المتزامنين حزمةً حزمة يدفعان تكلفة إيقاظ آلة الحالة لكل حزمة عند الرشقات الكثيفة، بينما تضغط الواجهات الدفعية 64 مخطط بيانات في استدعاء نظام واحد، وبالاقتران مع التجزئة على الأجهزة (GSO في Linux، وUSO في Windows، و`sendmsg_x` في macOS) ودمج الاستقبال (GRO/URO/`recvmsg_x`)، يتضاعف عدد البايتات المنقولة لكل إيقاظ عدة مرات.

لذلك صُممت حاويات الدفعات بحد أقصى ثابت. فالثابت `BATCH_CAP` ثابت وقت الترجمة، ولا يتجاوز طول الجدولين في الحاويتين هذا الحد، ويُقيَّد حجم الرشقة في موضع واحد فقط. وتضع دفعة الإرسال الحمولات وعناوين الوجهة في جدولين متوازيين وتلتقط العنوان بالفهرس، دون الحاجة إلى القفز بين البنى؛ أما دفعة الاستقبال فتخصص لكل خانة سجل بيانات وصفية، فيعود عنوان المصدر وطول الحمولة وطول مقطع تفريغ المعالجة وبتات ECN كلها في عملية واحدة.

تأتي خانات الاستقبال مباشرة من فئة 2KB في تجمّع اللب. فحجم MTU البالغ 1500 بايت مع ترويسات البروتوكول يقع تمامًا داخل كتلة واحدة، وتُستعاد كتل التجمّع وتُدوَّر بشكل متكرر بين الرشقات، لذلك لا يسبب الاستقبال في الحالة المستقرة أي تخصيص على الكومة. وتُصفَّر الخانات عند تعبئتها، ومن ثم تكون سعة الكتلة كلها بايتات مهيأة، ويمكن للاستقبال الدفعي غير الحاظر أن يسلّم النواة شرائح خامًا دون قراءة بيانات غير مهيأة.

تتقاسم العمليات غير الحاظرة وغير المتزامنة مجموعة المقابض نفسها، ولا يختلفان إلا في الدلالة. فتلتزم عائلة `try_` التزامًا صارمًا بأن “`WouldBlock`/`EAGAIN` وحدهما هما ما يعيد `None`”، ولا يُضلَّل المفاعل عند مواجهة خطأ حقيقي فيعيد المحاولة؛ بينما تواصل الواجهات غير المتزامنة مهمة التعليق والإيقاظ. ويمكن للمستدعي أن يفرغ أولًا ثم ينتظر، فيخفض عدد مرات الإيقاظ إلى الرتبة نفسها لعدد الرشقات.

المعرِّف خطّيّ. تسلّم `bind` و`bind_with_cfg` و`bind_pool` و`from_std` و`from_unbound` ملكيةً فريدة، وتأخذ `close` و`into_connected` بالقيمة؛ التحرير عبر `sock_drop` يتمّ بشكل متزامن دون تخصيص ذاكرة في خيط الاستدعاء، و`close().await` الصريح ينتظر الإغلاق غير المتزامن للسائق ويعيد الخطأ، ولا تسرّب المسارات الوصفاء أي واصف.
