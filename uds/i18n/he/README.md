[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

שכבת סוקטי תחום Unix של hio. היא מספקת זרמים מחוברים, מאזינים וחצאי קריאה וכתיבה מעל ממשק הנתיבים `UdsDriver` שב-[hio_trait](https://docs.rs/hio_trait), ומאפשרת לנהל IPC מקומי ותקשורת בתוך אותה מכונה, כמו SSH Agent, בלולאת אירועים של ליבה אחת.

הממשק מקבל `Path` בלבד, ואינו חושף סוגי מתארים, מבני כתובות או קבועי פלטפורמה; כל היכולות ברמה הנמוכה מופקדות בידי הדרייבר, אין ב-crate אף שורה של קומפילציה מותנית לפי פלטפורמה, והוא אינו תלוי בחבילות TCP, UDP, DNS, קבצים או סנכרון.

ידועים מנוהלים על פי עקרון הבעלות: `connect`, `accept` ו־`accept_unbound` מספקים יידועים רשומים או שעדיין לא נרשמו, `close().await` ממתינה שהנהג יסיים את הסגירה ומחזיר שגיאה, וההרס משחרר את היידוע באופן סנכרוני, בלי Alloкации, בשנתה הקוראת דרך `sock_drop`. שני החצאים המופרדים משתפים שומר משותף, והחיבור נסגר רק בזמן הרס החצי האחרון, ולכן אין צורך במונה אטומי או בצמידה.

## תכונות מרכזיות

- קשירת נתיבים ונתיבים מיושנים: `UnixListener::bind` ו-`bind_with_backlog` רק מעבירות את הנתיב ל-`UdsDriver::uds_bind`. הדרייבר הוא שקובע אם ניתן לפנות רשומה מיושנת; חבילה זו לעולם אינה מוחקת קבצים באופן עיוור, ולכן אינה דורסת סוקט שמאזין כעת או קבצים שאינם קשורים.
- שתי לולאות קבלה: `accept_unbound` מחזירה ידית שטרם נרשמה, והקורא יכול להשתלט עליה בליבה הנוכחית או להעבירה תחילה למדיניות מיקום; `accept` משתלטת בליבה הנוכחית; `serve` מטפלת בחיבורים בטור ובמקום; `serve_concurrent` מייצרת מטלה בליבה הנוכחית עבור כל חיבור, כך שמטפל איטי לא יעכב את לולאת הקבלה.
- פיצול מושאל ופיצול בבעלות: `split` משאילה את `ReadHalf` ואת `WriteHalf`, ללא הקצאה וללא הגדלת מונה ההפניות; `into_split` מחזירה שני חצאים בבעלות, שכל אחד מהם מחזיק בשומר משותף. הקריאה והכתיבה יכולות להתבצע במקביל בשתי מטלות, והידית נסגרת בעת השמדת החצי האחרון. `OwnedReadHalf::reunite` מאחד מחדש את שני חצאיו של אותו זרם ל-`UnixStream`; צימוד חצאים מזרמים שונים מחזיר `ReuniteError` שמכיל את שני החצאים.
- העברת ידיות אופציונלית: כאשר הדרייבר מממש את `UdsHandlePassDriver`, הפונקציות `send_with_handle` ו-`recv_with_handle` שולחות ומקבלות מתארים מקוריים באופן אטומי בהודעה אחת, כדי להעביר קבצים או סוקטים פתוחים לתהליכים באותה מכונה.

## מבנה המודולים

- `src/lib.rs`: הצהרות מודולים וייצוא מחדש משורש ה-crate.
- `src/error.rs`: וריאנטי הכשל `Net`, `Io` ו-`Closed` של `UdsError`, והמרה ל-`std::io::Error`.
- `src/stream.rs`: `UnixStream`, חיבורים וקיחת שליטה, סגירה, העברת יידועים, ושחרור יידועים באופן סנכרוני בזמן הרס.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` ושתי לולאות הקבלה.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, שומר משותף פנימי ו-`ReuniteError`.
- `examples/uds_agent.rs`: הדגמת בקשות ותגובות של SSH Agent מדומה, עם מסגרות בעלות קידומת אורך.

## דוגמת שימוש

הדוגמה המלאה והניתנת להרצה שלהלן תואמת את `examples/uds_agent.rs`; היא פועלת על רכיב עורפי דטרמיניסטי בזיכרון, ומתנהגת באופן עקבי בכל הפלטפורמות:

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

## רקע לתכנון

לזרמים מקומיים אין כתובות רשת, אלא נתיב בלבד. לאחר שהכתובת אוחדה תחת `Path`, הקורא אינו צריך להכיר את סוגי המתארים, את אופן הקידוד של `sockaddr_un` או את קבועי הפלטפורמה; קשירה, האזנה, קבלה וחיבור מופנים כולם ל-`UdsDriver`, ולכן אין ב-crate קומפילציה מותנית לפי פלטפורמה.

הסמנטיקה של נתיבים מיושנים מופקדת בידי הדרייבר, משום שרק הדרייבר יודע מהי הסיבה לכשל בקשירה בפלטפורמה הנוכחית. ב-macOS וב-Linux אפשר להשתמש תחילה בחיבור בדיקה אחד כדי להבחין בין “אין אף אחד שמאזין” לבין “הקובץ עדיין בשימוש”, ואילו ב-Windows חלים כללים אחרים עבור `AF_UNIX`; אם `hio_uds` יפעיל בעצמו את `remove_file`, הוא עלול למחוק נתיב שמאזין כעת או קובץ שאינו קשור.

סגירה היא ליניארית. `close().await` מפורש ממתינה שהנהג יסיים ומחזיר שגיאה; ההרס משחרר את היידוע באופן סנכרוני דרך `sock_drop` בשנתה הקוראת, בלי Alloкации, בלי תלות ב־executor. שתי הדרכים לא משבבות מאפיינים. הפרידה מתבצעת רק בתוך ליב יחיד: החצי המושאל הוא רק שתי pointers משותפים; החצי בעל משתף שומר אחד באמצעות `Rc`, והיידוע משוחרר באופן סנכרוני בזמן הרס החצי האחרון. כיווני קריאה וכתיבה הם עצמאיים, אך שכבת הכוננות שומרת על דורן יחיד לכל כיוון, ושינהיים לא יכולים להמתין באותו זמן לאותו כיוון.
