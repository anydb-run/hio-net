# hio_net

הבסיס המשותף לערימת הרשת של hio. הוא מרכז את החלקים המשותפים לכל אחורי ה־transport בשכבה אחת: ניתוח in-place של פרוזות כתובת, בריכות זיכרון ליניאריות המיווצרות באופן לא־מאוחר לכל ליבה, בוני אופציות סוקט, ושערת סוקט ליניארית שעדיין לא אומצה על ידי שום ליבה.

הממשקים מיועדים לסביבת לולאת אירועים ליבה-בד. `NetCore<D>` מחזיק נהג אחד ובריכת זיכרון אחת, `Unbound<D>` מסמן סוקט שחויג אך עדיין לא נרשם, ו-`ToSockAddr` פותר כתובות מספריות בלבד, ללא בדיקת דומיין.

## בדיקות ביצועים

${ ./bench.md }

## מאפיינים מרכזיים

- פרשנות כתובות ללא שיוך-זיכרון: `to_sock_addr` ו-`first_sock_addr` של `ToSockAddr` פותרים טקסט ל-`SocketAddr` במקום, ללא פרשנות דומיין. `SingleAddrIter` שומר את התוצאה ב-`Option<SocketAddr>` על הסטאק; `size_hint`, `count` ו-`ExactSizeIterator::len` נגזרים כולם משדה יחיד זה. מיושמים: `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` ו-`&T`; טקסט לא-חוקי מחזיר `NetError::InvalidAddr`, ומקור ריק מחזיר `NetError::EmptyAddr`.
- בריכת זיכרון לטינטיבית: `NetBufPool<D>` משתמש בשני `OnceCell` – אחד לבריכת הנהג המנוהלת ואחד לבריכת ה-arena המקומית. `NetBufPool::new` ו-`NetCore::new` בונים סלטים ריקים בלבד, ללא שיוך-זיכרון; `driver_pool` מבקש מ-`NetDriver::buf_pool_new` רק בפנייה הראשונה, כישלון אינו נשמר והפנייה הבאה מנסה שוב; `local_pool` בונה בריכה באמצעות `BufPool::with_cfg` רק בפנייה הראשונה. `alloc(size)` בוחר את `SizeClass` הקטן ביותר שמכיל את `size`, ו-`alloc_class(class)` לוקח ישירות את סוג הגודל המצוין.
- הוק אסוף 1 Hz: כאשר בריכה מקומית נוצרת והקשר `hio_exec::CoreContext` כבר פעיל, היא נרשמת דרך `hio_exec::try_register_reclaim` כ־`ReclaimHook`, וה־tick השנתי של האסוף במבצע הקוד יושב `on_reclaim` שחרור ארנות פנויות. `is_reclaim_registered` מדווח על תוצאת הרישום; כאשר אין הקשר פעיל, הבריכה נשארת ללא רישום וניתן ליצור בריכה לפני לולאת ההתראה. `trim_idle_rss(now_ns)` יושב ידנית את תהליך האסוף זהה כאשר הבריכה כבר קיימת; בריכה שלא נוצרה לא תיווצר בשל כך; `NetBufPool` מבטלת את ההוק בפיסול.
- שערת סוקט ליניארית: `Unbound<D>` עוטפת `NetDriver::UnboundSock`, מועברת ערך בין חוטים; `adopt` צורכת את השערה ומבצעת קריאה ל־`NetDriver::sock_adopt` בליבת היעד, כך שאותו משקף לא ניתן לרשום פעמיים. `OwnedSock<D>` היא בעל השערה שרומה, שומרת את השערה ב־`ManuallyDrop`, ושחרור סונכרוני בפיסול; `close` ו־`into_parts` מגישות את השערה ערך לקריאת סיום של ה־driver או לעטיפה אחרת. `SockOpt` הוא בונה ריבוי של `SockCfg`, המספק `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` ו־`with_v6_only`; שתי שיטות הגדרה קבוצתיות שבהן מנצלות ישירות את יישום `SockCfg`. `NetCore<D>` משתקפת את ה־driver ובריכות עם שני `Rc`, ו־`clone` רק מגדילה את מונה ההפניות.
- זיווג נמוך ובלעדית סנכרון חוטים: ה־crate תלוי רק ב־`hio_trait`, `hio_buf` ו־`hio_exec` בנוסף ל־`thiserror`, ולא ב־`hio_sync`, `hio_dns` או ב־crate פרוטוקול. `NetBufPool` משתמשת ב־`PhantomData<*mut ()>` כדי לשמר `!Send + !Sync`, `NetCore<D>` יורשת את האילוץ זהה דרך `Rc<NetBufPool<D>>` שבה; בין חוטים מועברת רק בעלות על `Unbound<D>`. מצב בתוך הבריכה מאורגן עם `Rc`, `Cell` ו־`RefCell`, ללא פקודות אטומיות ונעלולים.

## סידור קבצים

- `src/lib.rs`: הצהרות מודול, מסמכים ברמת ה-crate, אילוצי lint גלובליים והגדרות יצוא מחדש שורש.
- `src/error.rs`: ענפי כישלון של `NetError`, alias של `Result<T>` והמרה ל-`std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` וכל יישומי מקורות כתובות.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` ו-`DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` ו־`NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, `ReuniteError<R, W>` כללי, וכן שני המקרו־s `forward_half!` ו־`split_io!`; חצאי ההשארה/הבעלות של TCP ו־UDS ויישומי trait לקריאה/כתיבה מנוצלים על־ידיהם.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` ו־`DEFAULT_BACKLOG`, משותף למאזיני TCP ו־UDS. לולאה סריקליים מסתיימת רק בחוסר הצלחת קליטה, כישלון מטפל משפיע רק על ההתקשרות שלו; `serve_with` מגיש כל כישלון מטפל לקריאת חזרה.
- `examples/net_base.rs`: הדמיה מלאה של פרשנות כתובות, בריכת זיכרון לטינטיבית וסוקט לא-קשור.

## שימוש וממשות

הדוגמה המלאה והריצה-ליציאה הבאה מתאימה ל-`examples/net_base.rs`:

```rust
//! ניתוח כתובת סוקט במקום, השארה של בריכות זיכרון ליניאריות שנוצרו באופן לא־מאוחר, ואיסוף סוקט ליניארי לא־קשור על ליבה בודדת.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// ניתוח מקורות טקסט וערכים, ללא מגע בזיכרון ערמה.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // ניתוח in-place של פרוזות טקסט: ללא שאילתת DNS, גם לא יוצרת מחרוזת ביניים. IPv4 ו־IPv6
  // פרוזות משותפות לאותה כניסה.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // ערך כתובת ופורט כבר קיימים בזיכרון, מקור מטבעה רק עוטף אותו כ־`SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// בפעם הראשונה יוצרות שתי בריכות, וקולטות סוקט לא־קשור.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` עוטפת בריכה לא־מוגדרת: שתי בריכות רזרבה עדיין לא קיימות, לכן בניית ליבת
  // לא משדרת אף זיכרון לזיכרון ליניארי.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // השארה מקומית ראשונה היא שיצרת בריחת arena. מכיוון שכעת בהקשר ליבה פעיל, הבריכה תרשום גם את
  // הוק האסוף 1 Hz שלה.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` בוחרת את כית הגודל הקטנה ביותר שתוכל להכיל את הגודל הנדרש.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // בריחת קליטה בניהול ה־driver נוצרת על ידי האחורי בהשארה הראשונה, ומאז מטומטמת; תוצאת כישלון יצירה אינה מטוממת.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // אופציות הן בונה ריבוי, עטפה על `SockCfg` של החוזה.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` היא שערה ליניארית: איסוף יצרוך אותה וירשום אותה על הליבה הנוכחית, ולכן אותו משקף אינו יכול
  // לאיסוף פעמיים.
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

## רקע עיצובי

`ToSocketAddrs` בספרייה הסטנדרטית מגישת טקסט לניתוח שמות, עשויה לשדרת זיכרון, עשויה לחסום, ומשלבת ניתוח ערכים וניתוח שמות באותו מסלול. `hio_net` מטפלת רק בכתיובת מספרית: טקסט נעבור in-place ל־`SocketAddr::parse`, מחרוזות שם נשארות ל־`hio_dns` בשכבה העליונה. `ToSockAddr` מאחדת עם trait מקורות של טקסט, `SocketAddr`, מטבעות כתובת ופורט ומערכים, קוד פרוטוקול אינו צריך להבחין באיזה מקור נמסר; `SingleAddrIter` מאפשרת להחזיר תוצאה בודדת כמאיטר, ללא צורך באיפוח או בשדרת `Vec`.

בחירת בריכת הזיכרון תלויה בהאם החיבור אכן משתמש בקליטה מנוהלת. תוכנות שמשדרות ומקליטות דרך סוקטים רגילים אינן זוכות לבריכת נהג; תוכנות שמפצרות פרוטוקול בלבד אינן זוכות ל-arena גדולה. שני `OnceCell` דוחים את זמן היצירה לפנייה הראשונה; `NetBufPool::new` אינו מייצר שיוכי-זיכרון עצמאיים, ו-`NetCore::new` משותק רק `Rc` אחד לידוי משותף. כישלון של `driver_pool` אינו נרשם לסלט, כדי למנוע משגיאה זמנית להפוך את הבריכה ללא-זמינה לתמיד. בריכת הנהג משותקת על-ידי האחורי לפי מספר חלקים קבוע, והבריכה המקומית משתתקת arena לפי כיתות גודל – שתיהן בעלות תפקידים שונים ולכן אינן מגבירות זו את זו.

ה-arena מתרחב בעת התפרצויות תעבורה; לאחר ההתפרצות, חלקים ריקים עדיין תופסים עמודות. לכל ליבה יש כבר טיק גבייה במריץ, ולכן הבריכה רק צריכה להירשם כ-`ReclaimHook`, ללא צורך במצבי זמן או דירקטורי רקע; גרינוליות של שנייה מספיקה לגביית זיכרון פנוי, מבלי שהגבייה עצמה תהיה עומס. הגבייה תלויה במריץ ולא בבריכה: קביעת מלואה מנוהלת ממקור זמן אחיד, והבריכה עצמה אינה צריכה לשאת מצבי זמן או להניח שהיא נמצאת בתוך לולאה פעילה.

מאפיין סוקט ניתן להרשמה פעם אחת בלבד; `Unbound` כופה את האילוץ הזה במערכת הסוגים דרך `adopt` בשימוש צורכי: הידוי מועבר כערך, ולאחר אימוץ הערך המקורי לא קיים עוד. מצב הבריכה שייך לליבה בודדת; `!Send + !Sync` של `NetBufPool` הופך שיתוף בין-דירקטורי לשגיאת קומפילציה; בין ליבות מוזזת בעלות של `Unbound` בלבד, והידוי הגולמי שהוא מחזיק הוא `Send`. כך אין צורך במצבים אטומיים או נעילות, והנכונות מובטחת על-ידי בעלות ולא על-ידי אפיליות סינכרון.

## פרטי בדיקות ביצועים

${ ./bench/detail.md }
