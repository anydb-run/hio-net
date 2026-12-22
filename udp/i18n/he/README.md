[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

שכבת ה־UDP של hio. היא פועלת מעל בסיס הסקיזות של [hio_net](https://docs.rs/hio_net) ומעל חוזה דרייבר הדאטגרמים של [hio_trait](https://docs.rs/hio_trait), ותורמת: קישור בריכת פורטים, סקיזות מחוברות, שליחה וקבלה במצבי 64 חבילות, התאמת offload לחיתוך ולמיזוג, וכן מסלול מהיר לא־חסום ללא החלפת קורוזין בתנודות burst חמות.

לצבר הדאטגרמים יש שני מצבי מהירות. הממשק האסינכרוני מעציר את המשימה ומעיר אותה רק כשהגרעין מדווח על התקדמות; סדרת ה־`try_` מבצעת קריאת מערכת יחידה בלבד ומחזירה מיד `None` כשהסקיז ריק. אותן ידיות מספקות את שני המצבים יחד — ה־reactor יכול לשגר עשרות `try_` ברצף עד לריקון התור, ולהחריג להמתנה אסינכרונית רק כשהתור באמת ריק.

## תכונות מרכזיות

- באסן פורטים רצוף: `UdpSock::bind_pool` מקשר פורטים רצופים לפי `cnt`. כשנרמז פורט `P` מראש, קושרים ברצף `P, P+1, …`; כשהפורט הוא 0, קודם קושרים פורט זמני ואז ממשיכים לקישור שארית הסורים לפי הפורט שהליבה בחרה, ולכן הפורטים בבאסן תמיד רצופים. כשנגמרו הפורטים או כשלה סורה כלשהי, כל הסוקטים שהוקשרו משוחררים באופן סנכרוני, בלי להשאיר מציין.
- החזקת ידיות ו־NAT traversal: `UdpSock::from_std` לוקחת סקיז std שכבר קושר ללא פתיחה מחדש של המשאב; הפורט שבחרו בשלב ה־punching וסטטוס הגרעין נשמרים כ־הם. `from_unbound` לוקחת ידית שעדיין לא רומזרה. `connect` קובע את הצד השני ברירת־המחדל, ו־`into_connected` מחזיר `ConnectedUdp` המחזיק את אותה ידית; האחרון שומר את כתובת הצד השני, ובמבצעי שליחה/קבלה שלאחר מכן אין להעביר כתובת.
- עיבוד צבר בקריאת מערכת יחידה: `UdpSendBatch` שומר נתונים וכתובת יעד בזוגות, בכפוף ל־`BATCH_CAP` (64); `UdpRecvBatch` מכין לכל מקום בּuffer כתיבה ורשומת מטא־דאטה. השניים מיישמים את חוזה הבעלות של `UdpBatch` ו־`UdpBatchMut` בהתאמה, כך שהמכולת הצברית יכולה להחזיר בבטחה בעוד הגרעין מחזיק את הנתונים. הספירה המוחזרת היא מספר החבילות שקיבל הגרעין, שעשוי להיות קטן ממידת התור; `drain_front` מסירה את הקידומת שנשלחה ומאפשרת להמשיך לשלוח את השארית. שליחת צבר על תור ריק נדחתת ב־`EmptyBatch` ולא מועברת לדרייבר.
- מקומות קבלה מהבריכה: `UdpRecvBatch::from_net_pool` מושלת חטיבות מדרג `SizeClass::K2` (2KB, פריימ־אתרנט אחד כולל כותרות פרוטוקול) מ־`NetBufPool` בגרעין. בתנודות burst יציבות מועברות חטיבות הבריכה בלבד, ללא הקצאה חדשה. כל מקום נמסר לאפס פעם אחת בעת הטעינה, ולכן `try_recv_batch` יכולה להעביר בבטחה את כל יכולת החטיבה לגרעין.
- התאמת offload: `set_gro` מפעיל או מכבה מיזוג קבלה, `gso_max_seg` מדווח על גודל חלק־א' המקסימלי (1 מצוין שלא נתמך), `set_tos_ecn` מגדיר את תו־ה־ToS הכולל סיביות ECN. פלטפורמות שאינן נתמכות מקבלות את הבקשה ושומרות על ההתנהגות הקודמת; הקורא אינו צריך לחקור את הפלטפורמה.
- ריקון לא־חסום: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` מחזירות `None` רק במצב `WouldBlock` או `EAGAIN`; תוצאות אחרות (כולל שגיאות קשות) ארוזות ב־`Some`, כך שה־reactor לא יטעה להתייחס לשגיאה קשה כ־'אין נתונים רגעונית' ויישם ניסיון חוזר. `send_gso` ו־`try_send_gso` דוחות בגודל חלק 0 באמצעות `InvalidSegSize` ומחזירות את הבּuffer; קריאה אחת של `try_send_gso` מכסה לכל היותר `BATCH_CAP` חלקים, ובּuffer ארוך יותר מושלך להמשך לפי מספר הבָּייטים המוחזר.

## מבנה המודולים

- `src/lib.rs`: הצהרות מודול ושנמתי־ייצוא שטוחים בר־ה־crate.
- `src/error.rs`: ענפי השגיאה של `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` — והמרה ל־`std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` ויישומי בעלות הצבריים בשניים.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, משמרי סגירה וכל מסלולי השליחה והקבלה.
- `examples/udp_batch.rs`: הדגמה מלאה של שליחת צבר של 64 חבילות, ריקון צברי ושליחה מחוקה.

## דוגמת שימוש

להלן דוגמה מלאה ניתנת להרצה המתאימה ל־`examples/udp_batch.rs`:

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

## רקע עיצובי

התעבורה של אגרגציה רב־מסלולית תלויה בשני גורמים: כמה דאטגרמים ניתן ללקוט בהערה אחת וכמה ניתן להגיש בקריאת מערכת אחת. שליחה/קבלה אסינכרונית חבילה־אחרי־חבילה בתנודות burst חמות מטילה הערה של מצב־מכונה לכל חבילה; ממשק הצבר דוחס 64 דאטגרמים ל־syscall אחד, בשילוב עם חיתוך חומרה (GSO ב־Linux, USO ב־Windows, `sendmsg_x` ב־macOS) ומיזוג קבלה (GRO/URO/`recvmsg_x`), וכופל פי כמה את מספר הבָּייטים המנועים לכל הערה.

מכולות הצבר מעוצבות לפי גבול קבוע. `BATCH_CAP` הוא קבוע בשלב התרגום; אורך השניצ'ים בשתי המכולות לא עולה עליו, וגודל ה־burst מוגבל במקום אחד בלבד. צבר השליחה שומר נתונים וכתובות יעד בשני טבלאות מקבילות ומקבל כתובת לפי אינדקס, ללא מעברים בין מבנים; צבר הקבלה מצרף לכל מקום רשומת מטא־דאטה אחת החוזרת בשלמותה: כתובת מקור, אורך נתונים, אורך חלק offload וסיביות ECN.

מקומות הקבלה מגיעים ישירות מהבריכה הגרעינית בדרגת 2KB. MTU של 1500 בָּייטים כולל כותרות פרוטוקול נכנס בדיוק לחטיבה אחת; חטיבות הבריכה מועברות שוב ושוב בין bursts, ובמצב יציב הקבלה אינה יוצרת הקצאות ש־heap. המקום נמסר לאפס בעת הטעינה, כך שכל יכולת החטיבה מורכבת מבָּייטים מיוזגים, וקבלה צברית לא־חסומה יכולה להעביר פרגמנט חשוף לגרעין ללא קריאה לא־מיוזגת.

הממשק הלא־חסום והאסינכרוני משתמשים באותן ידיות; ההבדל סמנטי בלבד. סדרת ה־`try_` מקיימת בהקפדה: 'רק `WouldBlock`/`EAGAIN` מחזירות `None`', כך שה־reactor לא ייכשל בנפיקת ניסיון חוזר מול שגיאה אמיתית; הממשק האסינכרוני ממשיך לשאת באחריות העצירה וההערה. הקורא יכול לרוקן תחילה ואז להמתין, ולהוריד את מספר ההערות לסדר־גודל זהה למספר ה־bursts.

ידיות הן ליניאריות. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` מגישים בעלים יחיד; `close` ו-`into_connected` לוקחים על־פי ערך; הרס דרך `sock_drop` משחרר באופן סנכרוני בלי אסוקה בטיירד ההזמנה, וה־`close().await` המפורש הוא שמונה על הדרייבר לסגור באופן א־סנכרוני ומחזיר שגיאה; שני הנתיבים אינם מדליפים מציין.
