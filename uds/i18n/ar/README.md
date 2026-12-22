[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

طبقة جوارب نطاق يونكس في hio. تُوفّر فوق واجهة المسار `UdsDriver` في [hio_trait](https://docs.rs/hio_trait) تدفّقات متّصلة، ومستمعات، وأنصاف قراءة وكتابة، لتُضمّن اتّصالات داخلية على نفس الآلة — مثل IPC المحلي وSSH Agent — في حلقة أحداث أحادية النواة.

الواجهة تعترف بـ `Path` فقط، ولا تُظهر أنواع المُوصِفات أو هياكل العناوين أو ثوابت المنصّة؛ تُكلَّف القدرات المنخفضة بالكامل إلى المُحرِّك، ولا يوجد سطر واحد من الترميز الشرطي المعتمد على المنصّة داخل الحزمة، كما لا تعتمد على TCP أو UDP أو DNS أو الملفات أو الحزم المتزامنة.

تُدار المؤشرات حسب الملكية: `connect` و`accept` و`accept_unbound` تسلّم مؤشرات مسجّلة أو غير مسجّلة، و`close().await` ينتظر إتمام المحرّك الإغلاق ويعيد خطأً، بينما يُحرَّر المؤشر عند التفكّك عبر `sock_drop` متزامنًا وبلا تخصيص ذاكرة في خيط الاستدعاء. النصفا المنفصلان يتشاركان حارسًا واحدًا، ولا يُغلق الاتصال إلا عند تفكّك آخر نصف، فلا حاجة إلى عداد ذرّي أو قفل.

## أبرز الميزات

- ربط المسار والمسارات القديمة: `UnixListener::bind` و`bind_with_backlog` لا تفعلان سوى تسليم المسار إلى `UdsDriver::uds_bind`. تحديد ما إذا كان العنصر القديم قابلًا للاسترداد يعود إلى المُحرِّك، وهذه الحزمة لا تحذف الملفات عشوائيًا أبدًا، لذا لن تُغطّي جواربًا قيد الاستماع أو ملفات غير ذات صلة.
- حلّقتان لقبول اتّصالات: `accept_unbound` يُرجِع مقبضًا لم يُسجَّل بعد، فيستطيع المُستدعي تولّيه على هذه النواة أو إسناده أولًا إلى سياسة التموضع؛ `accept` يولّيه على هذه النواة؛ `serve` يعالج اتّصالات تسلسليًا في مكانها؛ و`serve_concurrent` يشتِّت مهمة محلية لكلّ اتّصال، فلا تُبطِّئ المعالجات البطيئة حلقة القبول.
- القرض وتقسيم الملكية: `split` يُقرِض `ReadHalf` و`WriteHalf` دون تخصيص أو زيادة عدّاد الإشارة؛ `into_split` يُسلِّم نصفين مملوكين يحمل كلٌّ منهما حارسًا مشتركًا، فيمكن إجراء القراءة والكتابة بالتوازي في مهمّتين، ويُغلق المقبض عند تدمير آخر نصف. `OwnedReadHalf::reunite` يدمج نصفَي نفس التدفّق في `UnixStream`، وإقران بين تدفّقات مختلفة يُرجِع `ReuniteError` يتضمن النصفين.
- تسليم المُقابض الاختياري: عند تنفيذ المُحرِّك لـ`UdsHandlePassDriver`، تُرسل `send_with_handle` وتستقبل `recv_with_handle` المُوصِفات الأصلية بشكل ذرّي ضمن رسالة واحدة، لتسليم ملف أو جوارب مفتوح إلى عملية على نفس الآلة.

## بنية الوحدات

- `src/lib.rs`: إعلانات الوحدات وإعادة التصدير من جذر الحزمة.
- `src/error.rs`: فروع الفشل في `UdsError` وهي `Net` و`Io` و`Closed`، بالإضافة إلى التحويل إلى `std::io::Error`.
- `src/stream.rs`: `UnixStream`، والاتصال والانتزاع، والإغلاق، ونقل المؤشرات، والإتلاف المتزامن للمؤشرات عند التفكّك.
- `src/listener.rs`: `UnixListener` و`DEFAULT_BACKLOG` والحلّقتان لقبول اتّصالات.
- `src/split.rs`: `ReadHalf` و`WriteHalf` و`OwnedReadHalf` و`OwnedWriteHalf` والحارس الداخلي المشترك و`ReuniteError`.
- `examples/uds_agent.rs`: عرض توضيحي لمحاكاة طلبات واستجابات SSH Agent بإطارات بادئة الطول.

## مثال على الاستخدام

المثال التام القابل للتنفيذ أدناه يُوافِق `examples/uds_agent.rs`، يعمل على مُخرِج ذاكرة حتمي، ويُسجِّل سلوكًا متطابقًا على جميع المنصّات:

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

## خلفية التصميم

التدفّقات المحلية لا تحمل عنوانًا شبكيًا، بل مسارًا واحدًا فقط. بعد توحيد العنوان في `Path`، لا يحتاج المُستدعي إلى معرفة نوع المُوصِف أو ترميز `sockaddr_un` أو ثوابت المنصّة؛ فكلّ من الربط والاستماع والقبول والاتّصال يقع على عاتق `UdsDriver`، ولذلك لا يوجد ترميز شرطي معتمد على المنصّة داخل الحزمة.

تسليم دلالة المسارات القديمة إلى المُحرِّك يعود إلى أن المُحرِّك فقط هو الذي يعرف أسباب فشل الربط على المنصّة. يمكن لنظامَي macOS وLinux استخدام اتّصال استكشافي واحد لتمييز «لا أحد يستمع» عن «الملف لا يزال مستخدمًا»، بينما تختلف قواعد `AF_UNIX` في Windows؛ لو أن `hio_uds` نفّذ `remove_file` بنفسه، فقد يحذف مسارًا قيد الاستماع أو ملفًا غير ذي صلة.

الإغلاق خطّي. الاستدعاء الصريح لـ `close().await` ينتظر إتمام المحرّك ويعيد خطأً؛ التفكّك يمرّ عبر `sock_drop` ليحرّر المؤشر متزامنًا وبلا تخصيص في خيط الاستدعاء، دون اعتماد على المنفّذ، ولا يتسرّب المعرّف في المسارين معًا. الانقسام يحدث داخل نواة واحدة فقط: نصفا الاستعارة هما مرجعان مشتركان، ونصفا الملكية يتشاركان حارسًا عبر `Rc`، ويُحرَّر متزامنًا عند تفكّك آخر نصف. اتجاهات القراءة والكتابة مستقلة عن بعضها، لكن طبقة الجاهزية تحتفظ بانتظار واحد لكل اتجاه، فلا يمكن لمهمتَين الانتظار على الاتجاه نفسه في آن واحد.
