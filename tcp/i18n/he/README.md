[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

שכבת ה-TCP של hio. על בסיס הסוקטים של [hio_net](https://docs.rs/hio_net) היא מספקת בונים לינאריים של סוקטים, מאזינים, זרמים מחוברים וחצאים מפוצלים, ומרכיבה את הקישור, החיבור, הקליטה והשליחה לתוך לולאת אירועים של ליבה יחידה.

הממשק מתוכנן סביב בעלות: שיטות תצורה צורכות ומחזירות את הבונה, `bind`, `listen`, `connect` מעבירים את הידית לפי ערך, שני החצאים המפוצלים משתפים תיאור יחיד והחיבור נסגר עם הסרת החצי האחרון. סוקט זהה אינו נרשם פעמיים, ולא נדרשים עוברים אטומיים או נעילים בין החצאים.

ישנם שני מסלולי تصفية: `close().await` מוזל ממתין לדריווה לסיים ופורש שגיאת تصفية, ומהרהור משחרר אצות דרך `sock_drop` בקצב 同步 ללא תוספת בthread המרכזי, ללא עכבה של לולאת אירועים.

## תכונות מרכזיות

- הקפת إعادة שימוש מסוג חדירה: `TcpSock` משתמש ב- `set_reuse_addr` ו- `set_reuse_port` לכבוש אפשרויות إعادة שימוש, `bind` פותח ומקווה כתובת מקומית, `connect` מחבר ישירות על אצות שהוקפּו, וצורת המקצב המקומי נשארת בלתי משתנה לפני ואחרי התחברות. במצב שלא הוקפּו, `connect` פותח אצות חדשות לדעת כתובות הקנים אחד אחר השני, ובảה succeeded משחרר ב同步 trước محاولة הבאה; `connect_with` מאפשר לmüşא הMuat הראשון לצאת עם הלחיצת יד, ומשיב מחסנית בכל מסלולי הJáרחה.
- הקראה דו-מצבית: `TcpListener::bind_reused` מפעיל יחד את שימוש חוזר בכתובת ובפורט, כך שלכלים רבים ניתן לקשר לאותה כתובת והליבה מפנה חיבורים חדשים לרשימות המתנה השונות; `TcpListener::bind` מפעיל רק שימוש חוזר בכתובת, ומאפשר לשירות המתחדש להשיג את הפורט המקורי. `accept_unbound` מחזיר ידית שעוד לא נרשמה, `accept` לוקח אחריות בליבה הנוכחית, `serve` מעביר באופן סדרתי במקום, ו-`serve_concurrent` יוצר משימה בליבה הנוכחית לכל חיבור. עם התאפיינות `mesh`, `serve_dispatch` מוסר ידית שלא נקשרה ל-`SockCorePort`, ומדיניות המיקום שולחת אותה לליבת העבודה בעומס הנמוך ביותר.
- זרם צפוף וקליטה מנוהלת: `TcpStream` אינו מחזיק בבזר ליבה כאשר הוא בחוסר פעולה; הידית, ניהול המעביר והבעלים של המאגר וכן חלון קליטה אופציונלי – נרשמים במצב של פחות מ-128 בתים. `recv_managed` שוכר בלוק ממאגר המעביר, `AsyncReadManaged::fill_buf` ו-`consume` קוראים ישירות על הבלוק, וכאשר החלון מתרוקן – הבלוק מוחזר חזרה.
- כתיבה ללא שכפול לפי דרישה: `AsyncWriteRent::write` הולך תמיד במסלול העברה רגיל; `write_zc` בוחר מפורש ללא שכפול, ומעביר למסלול העברה ללא שכפול של הדריווה כאשר הMuat מגיע ל- `SEND_ZC_THRESHOLD` (4096 בைטים), ומנותחים קטנים יותר עדיין נפוצלים לתוך הליבה, לבטח שלא לשאת אתעלות רישום והקריאות חזרה עבור קטעי מקטעים קטנים.
- דו-מחצית דו-כיוונית ללא אטומים: `split` מספק הלוואה של `ReadHalf` ו-`WriteHalf` ללא הקצאה ועליית מספרי הפניות; `into_split` מוסר שני חצאי בעלות, כל אחד מחזיק משמרת משותפת; קליטה וכתיבה יכולות להימשך בו-זמנית, והידית נסגרת עם הסרת החצי האחרון. `OwnedReadHalf::reunite` מחבר שוב את שני חצאי אותו הזרם ל-`TcpStream` ומזין את חלון הקליטה שלא נצרך; זיווג בין זרמים שונים מחזיר `ReuniteError` הכולל את שני החצאים.

## שערי תכונות

| תכונה | סטטוס | תפקיד                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| בנייה ברירת המחדל | ללא תכונות | קישור מקומי, חיבור, הקראה, פיצול וקליטה/שליחה, ללא תלות ב-[hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh` | לא ברירת המחדל | מוסיפה `TcpListener::serve_dispatch` ו-`TcpError::Mesh`, ומנפיקה תלות ב-[hio_mesh](https://docs.rs/hio_mesh) |

## מבנה המודולים

- `src/lib.rs`: הצהרות מודול וייצואים חוזרים משרש ה-crate.
- `src/error.rs`: וריאנטי כשל של `TcpError` – `Net`, `Io`, `Closed`, `ManagedPending` ו-`Mesh` – והמרה ל-`std::io::Error`.
- `src/sock.rs`: בונה `TcpSock` ותהליכי קישור וחיבור.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` ושלושת לולאות הקבלה.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, חלון קליטה מנוהל ושליחה מותאמת.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, משמרת משותפת פנימית ו-`ReuniteError`.
- `examples/tcp_echo.rs`: הדגמה מלאה של הקראה עם שימוש חוזר, קישור בסגנון ניקוב, הד המפוצל של חצאים וקריאות מנוהלות.

## דוגמאות שימוש

הדוגמה המלאה והריצה הבאה תואמת ל-`examples/tcp_echo.rs`:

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

## רקע תכנוני

תיאור יכול להירשם פעם אחת בלבד, והגבלה זו קובעת את צורת הממשק. `bind` של `TcpSock` צורך ומחזיר את עצמו; קישור מחדש של ערך שכבר נקשר מחזיר `InvalidInput`; `listen` ו-`connect` לוקחים את הידית לפי ערך, כך שהקורא אינו יכול להמשיך להשתמש בה לאחר ההעברה. שלוש השלבים הנדרשים לניקוב קושבו: אפשרויות שימוש חוזר, קישור כתובת מקומית וחיבור לקצה השני.

כאשר מאזינים קושרים לאותה כתובת, הליבה אחראית על הפניית חיבורים חדשים לרשימות מתנה שונות; שיתוף בין ליות אינו גורם להעתקת נתונים. `accept_unbound` מחזיר ידית שעוד לא נרשמה, ולכן מדיניות המיקום יכולה לראות את הכתובת היעד לפני שכל ליבה לוקחת אחריות; `serve_dispatch` מוסר את הידית ישירות לליבת העבודה, ומבטל את הלוך-חזרה של רישום בליבת המקלט ולאחריו העברה.

הStream דוחה את מחסנית הליבה לזמן שהיא באמת דרושה. קליטה מתואמת משתמשת בבלוק מהמאגר כדי לקיים קריאה אחת, ומשיבה אותו فورית 枇עקבור המִשפּח של הגליון; חיבורים שבותים לא תופסים בلوك. קריאות רגילות ממשיכות לborrow מחסנית הקריאה. העברה ללא שכפול דורשת רישום זיכרון ומתנה להשלמה, ועלות קבועה על מנותחים קטנים אינה כדאית, لذا `write_zc` échange بين ללא שכפול והפצה לפי `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` לא משתתף בהחלפה זו, ופועי دائماً במסלול העברה רגיל.

הפילוח מתרחש רק בתוך גרעין יחיד. מחצית ההלוואה איננה אוחזת בספירת התייחסויות; מחצית הבעלות משתמשת ב- `Rc` למשות מחסנאי אחד, והמחסנאי האחרון משוחרר ב同步 כשמעורר המהרהור. directions הקריאה והכתיבה עצמאים כל אחד, אך שכבת הBereitschaft שומרת בכל direction אחד בלבד הממתין, ושתי המטלות אינם יכולות ממתין בDirection אותובזמן. המחסנאי משוחרר ב同步 عبر `sock_drop` על thread הקריאה, ללא אצת משימה, ללא תלות במenor, ולאישור ע陲ות.
