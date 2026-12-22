# hio_dns

שכבת פירוש ה־DNS של hio. היא מבצעת את שאילתות הדומיין בתוך רץ־זמן אֲ-סינכרוני בליבה אחת, ולא משליכה עוד קריאות סינכרוניות־עצירות כמו `getaddrinfo` לבירת קרנות. הסוכטים מגיעים מ־[hio_net](https://docs.rs/hio_net), וחזות מנוע השליחה־הקליטה מגיע מ־[hio_trait](https://docs.rs/hio_trait).

חבילות השאילתה נכתבות לזיכרון מרוץ קבוע; תגובות נפיענות באתר על החבילה המקורית. תוצאות הפיענוח נשמרות במטמון בליבה לפי TTL, ושאיילתות מקביליות באותו שם שולחות חבילת רשת אחת בלבד. בשמות מתחם דו־סטאק, פיענוח `A` ו־`AAAA` מתבצע במקביל לפי RFC 8305, ולאחר מכן רשימת כתובות מתחלפת מובילה למרוץ הקמת חיבורים.

כברירת מחדל נעשה שימוש ב־UDP בלבד. לאחר הפעלת תכונת `tcp` נוספות `resolve_auto`, `connect_happy` ו־`connect_happy_with`, ותגובות מקוצרות מוסטות אוטומטית לשאילתת TCP.

## בדיקת ביצועים

${ ./bench.md }

## תכונות מרכזיות

- קידוד ופרוק־קידוד ללא הקצאת heap: `encode_query` כותבת את השאלה למערך־מעבר של 1,232 בתים, עם רשומת EDNS0 OPT המצהירה על מטען UDP של 1,232 בתים; `decode_reply` קוראת את התגובה במקום ומפסידה את רשומות ה־OPT. מצבי דחיסה מאפשרים רק קפיצות אחורה, ומספר הקפיצות, גבולות היעד ואורך השם כולם מוגבלים; מצבי מחזור רעילים יניבו `PointerLoop` או `MalformedPkt`.
- מטמון TTL קומפקטי: LRU דו־קישורי בגודל קבוע; תאים ממוצאים מרשימה פנויה, והמטמון אינו צומח מעבר לגבול. כל רשום רושם רגע תפוגה מוחלט; הוק רחשה בתדירות 1 Hz פוער רשומות תפוגות.
- מיזוג שאילתות בדרך: שאילתות מקביליות לאותו `(שם_מתחם, סוג)` משתפות צ'יין `Notify` אחד; רק הלקוח הראשון פונה לרשת, והשאר קוראים את אותה תוצאה לאחר עירור. גם אם המוביל בוטל, תוצאת תפוגה נפרסמת; קוראים מאוחרים לא ייתקעו לנצח.
- מירוץ דו־אודר: שאלת `AAAA` ו־`A` במקביל. כש־`A` מצליח ראשון, ל־`AAAA` יש 50 מ"ש זמן רדיפה; כש־`AAAA` מצליח ראשון, `A` ממשיך לשאול, שכן רק אחרי כישלון כל ניסיונות ה־IPv6 נותרה רשימת ה־IPv4 כ־fallback. כשצד אחד נכשל או ריק, הצד השני ממשיך לחכות עד תום זמן המתנה של השאלה שלו, ולא ויתר מוקדם עקב כישלון צד יחיד. בבניית החיבור, הסדר לסירוגין IPv6, IPv4, והניסיונות מתחילים במרווח של 250 מ"ש; כשהניסיון היחיד הפעיל נכשל, מיד מתחיל הניסיון על הכתובת הבאה, והחיבור הצולח הראשון מבטל את כל המשימות הפסולות ומחזיר את הסוכטים שלהן.
- שתי נתיבות: UDP ו־TCP. תגובות רגילות עוברות ב־UDP, סוכטי שרתי־שמות וזיכרונות־קליטה נוצלים מחדש לכל שרת; כאשר תכונת `tcp` מופעלת והמנוע מיישם `TcpDriver`, תגובה עם דגל קיצוץ נמסרת אוטומטית כשאלת TCP עם קידום־אורך של שני בתים.
- הגדרת מערכת: `load_system_cfg` קוראת ב־Unix את `/etc/resolv.conf` ואת `/etc/hosts`; ב־Windows קוראת את `%SystemRoot%\System32\drivers\etc\hosts`, ותמיד מוסיפה את כתובת ה־loopback של `localhost`. בחוסר קבצים, נפלה ל־`127.0.0.1:53` ולרשימת שומות ריקה; ההתנהגות זהה בסנדבוקס וב־Miri.

## סידור קבצים

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` והגנת צ'יינים מוצמטים.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` ו־`load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, טבלת תאים LRU ומיזוג שאילתות בדרך.
- `src/resolver/`: `Resolver` – אחראי על רשימת השומות, המטמון, שאילתות ה־UDP ו־fallback ל־TCP; `mod.rs` – מצב משותף ונקודת כניסה יחידה לשאלה, `future.rs` – סוג ההחזרה למצב מוכן או תלוי, `udp.rs` ו־`tcp.rs` – שתי נתיבות ההעברה בהתאמה.
- `src/eyeball.rs`: החלפת כתובות, מרוץ פיענוח דו־סטאק ומרוץ הקמת חיבורים.
- `examples/dns_resolve.rs`: הדגמה מלאה של פיענוח, החלפת כתובות ומרוץ.

## שימוש וממשק

הדוגמה המלאה והניתנת להפעלה להלן מתאימה ל־`examples/dns_resolve.rs`:

```rust
//! פירוש דומיין דו־אודר והפעלת מירוץ על הכתובות שהתקבלו.
//!
//! התוכנה רצה על backend זיכרון דטרמיניסטי: משימה אחת משחקת תפקיד של שרת־שמות, והמפירש דרך רשת־דמיון
//! שולח וקולט דאטגרמים אמיתיים, והמבצע מזיז את השעון המדומה. לכן סדר הכתובות המודפס בכל
//! פלטפורמה זהה.
//!
//! עם הפעלת `--features tcp`, הדוגמה גם מבצעת פירוש ומתחברת דרך [`hio_dns::connect_happy`]:
//! היא תחילה מחזרת על תשובות UDP מקוצצות ב־TCP, ואז מיישמת את אותו מירוץ חיבור.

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

/// פורט החיבור בדוגמה.
const PORT: u16 = 8080;
/// ה־TTL של כל תשובה שמחזיר שרת הדוגמה.
const TTL: u32 = 60;

/// פתיחה והשתלטות על סוכט stream לא־קשור.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// קישור סוכט datagram על פורט loopback זמני.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// בניית מילת הדגלים של התגובה, עם אפשרות להעלות דגל קיצוץ.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// החזרת השאלה של `query` עם תשובת כתובת loopback אחת.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // רשומת ה־EDNS0 OPT בסוף השאלה לא מוחזרת בתגובה.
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

/// תשובה `A` עם `127.0.0.1`, תשובה `AAAA` עם `::1`, עד שה־loop יושלך.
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

## ממשק פיענוח

`Resolver::resolve` מקבל בסדר: רשימת שומות, מטמון TTL, מיזוג שאילתות פעילות, שאילתת UDP; ומחזיר רשימת כתובות `AddrList` (‏`SmallVec<[IpAddr; 4]>`, שכתובות בודדות עד 4 אינן תופסות heap). דומיינים מונרמלים לאותיות קטנות ומסירים נקודה סופית; פירסי IP מחזירים את עצמם.

`Resolver::resolve_one` היא בדיקת כתובת יחידה סנכרונית באותה טבלת יחידים: כאשר השם כבר מנורמל והרשומה ממפה כתובת יחידה בלבד במשפחת הבקשה, היא מחזירה ישירות `IpAddr` ללא בניית future, ומתאימה לקוראים המודעים בכך שהם זקוקים לכתובת אחת; בשאר המקרים מחזירה `None`, ו־`resolve` ממשיכה לבדוק מטמון ורשת.

הוא מחזיר `ResolveFuture`: פגיעה ברשומת כתובת־יחידה דולגת את הנרמול, שומרת כתובת אחת בלבד ומאססת בחזרה רק בפול הראשון; גם פגיעה במטמון או ברשימת שומות אחרת מחזירה תוצאה ישירה בפול הראשון; רק שאילתה אמיתית גובה עלות של boxing והעברה, ומכונת המצב של הרשת מאוישת כ־trait object, כך שה־future type כבר לא נושא את הפרמטר הקונקרטי שלו.

`Resolver::resolve_auto` זמין כש־`tcp` מופעל. הוא עובר קודם באותה נתיב UDP, וכשמקבל דגל קיצוץ מתחלף אוטומטית לשאלת TCP, וכותב את התוצאה המלאה לאותו מטמון; תגובות שהגרעין קצץ אותן לזיכרון־המעבר שלו, ולכן חסר דגל קיצוץ אך אי־אפשר לפצחן – אלו גם מתחלפות ל־TCP.

`connect_happy` גם כן מפיענך כתובות דו־סטאק דרך `Resolver::resolve_auto`, ולכן תגובות UDP קצוצות עוברות קודם ל־TCP לפני כניסה למרוץ הקמת חיבורים.

`connect_happy_with` הוא הצורה הגנרית של אותו תהליך: מעבר למפותר, לתחום ולפורט, הוא מקבל גם `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` המאפשר לקורא להחליט כיצד לפתוח חיבור; החיבור המנצח מוחזר יחד עם כתובתו. `connect_happy` הוא פשוט `dial` מובנה המפתח ומאמץ את זרם ה־TCP באמצעות `NetCore`.

השעון ב־`Resolver<D, C = SystemClock>` ניתן להחלפה. `Resolver::new` משתמש בשעון המערכת ובמטמון ברירת המחדל; `Resolver::with_cache` מקבל `Rc<DnsCache<C>>` עם שעון מותאם, ונוח לבדיקות או לשיתוף תוצאות קיימות; `core`, `cfg` ו־`cache` משאילים את ליבת הרשת, את ההגדרה ואת המטמון בהתאמה.

## ממשק קידוד/פענוח

`QType` מסמן `A`, `AAAA` או `TXT`. `encode_query` כותבת במערך של 1,232 בתים של הלקוח שאילתה רסורסיבית עם EDNS0 OPT ומחזירה את האורך; `decode_reply` מאמתת את מספר העסקה, את דגל התגובה ואת מצבי הדחיסה, ומפרקת את דגל הקיצוץ, את ה־TTL המינימלי ואת רשומות הכתובות. `decode_txt_li` מפרשת רשומות TXT מאותה חבילה.

## ממשק תצורה

`DnsCfg` שומרת רשימת שרתי שמות, טבלת יחידים, מועד תפוקה יחיד ומספר סיבובי ניסיון. מועד התפוקה ברירת המחדל הוא 2 שניות, עם שני סיבובי ניסיון. `with_host_map` מקבלת כל ערך שממיר ל־`AddrList`; גם `HashMap<String, Vec<IpAddr>>` וגם תוצאת `parse_host_file` ניתנים להעברה ישירה.

`parse_resolv_conf` ו־`parse_host_file` הן פונקציות פיענוח טקסט טהורות, ללא גישה למערכת הקבצים. `load_system_cfg` קורא קבצי פלטפורמה וממלא את התצורה; קבצים חסרים משאירים שרת לולאת משוב וטבלת מארבים ריקה.

## ממשק מטמון

`DnsCache<C = SystemClock>` שומר רשימות כתובות עם `QueryKey` כמפתח. `new` משתמש בשעון המערכת, `with_clock` מקבל שעון מותאם; שניהם קוראים ל־`enable_reclaim` להרשמת גוז איסוף בתדר 1 Hz כאשר כבר נמצאים בהקשר הליבה. הגוז מחזיק התייבות חלשה באמצעות `hio_exec::WeakReclaim`, אינו מאריך את זמן החיים של המטמון, ומבוטל ב־`Drop`. `insert` כותב עם TTL ברמת שניות, `get` קורא ומעדכן סדר LRU, `evict_expired` מנקה מיידית קליים שפג תוקפם; `now_ns`, `len` ו־`is_empty` משמשים לצורכי ניטור.

## ממשק מרוץ

`interleave_addr_li` מייצר רשימת כתובות יעד בהחלפה של IPv6, IPv4.

`race_resolve` מפרקת שני כתובות משפחת פרוטוקול במקביל. כאשר `A` מגיעה ראשונה, ל־`AAAA` ניתן זמן רדוף של 50 מילי-שניות; כאשר `AAAA` מגיעה ראשונה, `A` ממשיכה בפעולה ומשמרת את רשימת הגיבוי ל־IPv4. עם הפעלת תכונת ה־`tcp`, זמינה גם `race_resolve_auto`, המתאימה אוטומטית לבדיקת TCP במצב של חיתוך UDP.

`race_connect` מופעל ניסיונות חיבור אחד אחרי השני במרווח נתון; עם קבלת התוצאה הצלחה הראשונה, שאר המשימות מבוטלות.

`connect_happy_with` זמין כאשר תכונת `tcp` מופעלת, ומחבר פתרון, חפיפה כתובות ומרוץ חיבורים לקריאה אחת; הקורא מספק את `dial` והחיבור המנצח מוחזר יחד עם כתובת הצד השני. `connect_happy` הוא הגרסה המובנית ל־TCP, החוזרת ישירות `D::Sock`.

## פרטי בדיקת ביצועים

${ ./bench/detail.md }
