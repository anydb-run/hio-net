# hio_net

የhio ኔትወርክ ስታክ የጋራ መሠረት። የግንኙነት ኋላዎች (transport backends) በጋራ የሚጠቀሙትን ክፍሎች በአንድ ደረጃ ላይ ያስቀምጣል፦ የአድራሻ ግልጽ-ዋጋዎችን በቦታ ላይ መፍታት፣ በሁክ (per-core) በወጥ ጊዜ የሚፈጠሩ የቅብብ ጥቅሎች፣ የጅብ አማራጭ ገንባ፣ እና ምንም ሁክ እስካልተቀበለበት ድረስ የግራ-ኋ (linear) የጅብ ግባባች።

መገለጫው ለአንድ-ኮሪ ኢቨንት ሉፕ ቁርጠኝ ነው። `NetCore<D>` አንድ ድራይቨርና አንድ ቡፎር ፖች ይይዛል፣ `Unbound<D>` ዘርፋል እንጂ አልተመዘገበም የሚል ሶክ-ሶትን ይመሰክራል፣ `ToSockAddr` የቁጥር አድራሻዎችን ብቻ ያስታምሳል፣ የሴት-ሜይን ፍለጋ አይሠራም።

## ክብደት ግምት

${ ./bench.md }

## ዋና ባህሪያት

- ዜሮ ምክሰብ አድራሻ ትርጉም፦ `ToSockAddr` ክፍል `to_sock_addr` እና `first_sock_addr` ጽሑፍን ቦታ ላይ ወደ `SocketAddr` ያቀይራሉ፣ የሴት-ሜይን ፍለጋ አይሠሩም። `SingleAddrIter` ውጤቱን በስታክ ላይ ያለው `Option<SocketAddr>` ውስጥ ያቆያል፤ `size_hint`፣ `count` እና `ExactSizeIterator::len` ሁሉም ከዚህ አንድ መስኮት ይወጣሉ። `str`፣ `String`፣ `SocketAddr`፣ `SocketAddrV4`፣ `SocketAddrV6`፣ `(IpAddr, u16)`፣ `(Ipv4Addr, u16)`፣ `(Ipv6Addr, u16)`፣ `([u8; 4], u16)`፣ `([u8; 16], u16)`፣ `(&str, u16)`፣ `(String, u16)`፣ `[SocketAddr; N]` እና `&T` ተገኝተዋል፤ ጽሑፉ ልክ ያልሆነ ወደ `NetError::InvalidAddr` ይመለሳል፣ ምንጩ ባዶ ከሆነ ወደ `NetError::EmptyAddr` ይመለሳል።
- በድንገት የሚፈጠር ቡፎር ፖች፦ `NetBufPool<D>` ሁለት `OnceCell` በመጠቀም ድራይቨር-ጣመራዊ ፖችንና ሱር አሬና ፖችን በጋራ ይጠብቃል። `NetBufPool::new` እና `NetCore::new` ባዶ ሴል ብቻ ይገነባሉ፣ ቡፎር አይምከሱም፤ `driver_pool` የመጀመሪያውን ጊዜ ሲጠራ ብቻ ወደ `NetDriver::buf_pool_new` ይጠይቃል፣ አድልጎ ካልተፈጠረ አይቀመጥም፣ የሚቀጥለው ጥሪ እንደገና ይሞክራል፤ `local_pool` የመጀመሪያውን ጊዜ ሲጠራ ብቻ በ `BufPool::with_cfg` ፖች ይገንባል። `alloc(size)` `size`ን የሚያስቀምጥን ትንሹን `SizeClass` ይምረጣል፣ `alloc_class(class)` ያዘጋጀውን መጠን-ቅጽፍ በቀጥታ ይቀበላል።
- 1 Hz የመመለሻ ጌብ፡ የአካባቢው ጥቅል በመገንባት ጊዜ ከ `hio_exec::CoreContext` ውስጥ ከገባ፣ በ `hio_exec::try_register_reclaim` በ `ReclaimHook` ሆኖ ይመዘገባል፤ የአካስያው ከየካባባ የመመለሻ tick ከዚያ `on_reclaim` ጠርጥሮ ያስቀመጣል፣ ነፃ የሆነውን arena ለመፈት። `is_reclaim_registered` የመዝገብ ውጤትን ይገልጻል፤ ኦክስተክስት ካልገባ ጥቅሉ ያልተመዘገበ ሆኖ ይቀራል፣ ማወከስ ከወጣ ጥቅሉን ቀድሶ መገንባት ይቻላል። `trim_idle_rss(now_ns)` ጥቅሉ ከፈጠረ በኋላ ተመሳሳዩን የመመለሻ ሂደት በእጅ ይጀምራል፤ ያልተፈጠረ ጥቅል በዚህ ምክንያት አይፈጠርም፤ `NetBufPool` ሲፈሳ ጌቡ ይሰረዛል።
- የግራ-ኋ የጅብ ግባባች፡ `Unbound<D>` `NetDriver::UnboundSock` ያጥምናል፣ በዋጋ (by value) በጥሪ መካከል ይንቀሳቀሳል፤ `adopt` ግባባችን ይጠፋል እና ወደ ግላዊ ሁክ `NetDriver::sock_adopt` ይጠራል፣ ተመሳሳይ ይግላጭ ስለዚህ ሁለት ጊዜ መመዝገብ አይችልም። `OwnedSock<D>` የተመዘገበ ግባባች ባለቤት ሲሆን ግባባችን በ `ManuallyDrop` ውስጥ ይቆያል፣ ሲፈሳ በማሻሻል ይፈታል፤ `close` እና `into_parts` ግን በዋጋ ግባባችን ወደ ጌጥ የማጠናቀቅ ጥርጣራ ወይም ያልተጨበጠረ ይሰጣሉ። `SockOpt` የ `SockCfg` ቅጥዕ-ቅጥዕ ገንባ ነው፣ `with_reuse_addr`፣ `with_reuse_port`፣ `with_reuse_addr_port`፣ `with_nodelay`፣ `with_snd_buf`፣ `with_rcv_buf`፣ `with_buf_size` እና `with_v6_only` ይሰጣል፤ በዚያ ውስጥ ሁለት የቦይቺ ማስተካካያ ዘዴዎች የ `SockCfg`ን ጥገና በቀጥታ ይጠቀማሉ። `NetCore<D>` በሁለት `Rc` ጌጥንና ጥቅሉን ይያዛል፣ `clone` ርቀት ቁጥርን ብቻ ያብራል።
- ትንሽ መጣጠፊያ እና የጥሪ ማሻሻል የለም፡ crate ከ `thiserror` በስተቀር `hio_trait`፣ `hio_buf` እና `hio_exec` ብቻ ይመሳሰታል፣ `hio_sync`፣ `hio_dns` ወይም የፕሮቶኮል crate አይመሳሰትም። `NetBufPool` በ `PhantomData<*mut ()>` `!Send + !Sync` ይጠብቃል፣ `NetCore<D>` በሆነው `Rc<NetBufPool<D>>` በኩል ተመሳሳዩን ክልል ይወርሳል፤ በጥሪዎች መካከል `Unbound<D>` ማዕከል ብቻ ይንቀሳቀሳል። የጥቅሉ ውስጣዊ ሁኔታ በ `Rc`፣ `Cell` እና `RefCell` ይቆራረጣል፣ የአቶም ትእዛዞች ወይም ሎኮች የሉም።

## የፋይል አሰራር

- `src/lib.rs`፦ ሞጁል ግለጻ፣ ጭርፍ-ደረጃ ሰነድ፣ ግሎባል ሊንት ሁረጋዎች እና ጭርፍ-ሩት መዳረስ።
- `src/error.rs`፦ `NetError` መስርጭት-ቅጽፍ፣ `Result<T>` ሌጊስ እና ወደ `std::io::Error` መቀየሪያ።
- `src/addr.rs`፦ `ToSockAddr`፣ `SingleAddrIter` እና ሁሉም አድራሻ ምንጭ ተግኝተዎች።
- `src/pool.rs`፦ `NetBufPool`፣ `NetBufPoolCfg`፣ `DEFAULT_DRIVER_BUF_CAP` እና `DEFAULT_DRIVER_BUF_LEN`።
- `src/sock.rs`፡ `SockOpt`፣ `Unbound<D>`፣ `OwnedSock<D>` እና `NetCore<D>`።
- `src/split.rs`፡ `SockDropGuard<D>`፣ ማዕከላዊ `ReuniteError<R, W>`፣ እንዲሁም `forward_half!` እና `split_io!` ሁለት ማክሮዎች፤ የTCP እና UDS የቅጥዕ/ማዕከል ግማሾች እና የምጣ/መጻ (read/write) trait ጥገና በእነዚህ ይጠቀማሉ።
- `src/serve.rs`፡ `Acceptor`፣ `serve`፣ `serve_with`፣ `serve_concurrent` እና `DEFAULT_BACKLOG`፣ የTCP እና UDS የሰማኛ (listener) ተጠቃሚ። የተከብበ (sequential) ዙሪያ ጥያቄ ከጫፈ በኋላ ብቻ ይቀርጣል፣ የመከራከሪያ (handler) ጋጭ በራሱን ግንኙነት ብቻ ይጎዳል፤ `serve_with` የመከራከሪያን ሁለፋጭ ወደ ጥርጣራ ይሰጣል።
- `examples/net_base.rs`፦ አድራሻ ትርጉም፣ በድንገት የሚፈጠር ቡፎር ፖች እና ያልተተሳሰበ ሶክ-ሶት ሙሉ ውግድ።

## መጠቀም እና መገቢያ

ከታች ያለው ሙሉ ግሪፊኛ ውግድ `examples/net_base.rs` ይወዳድራል፦

```rust
//! የጅብ አድራሻዎችን በቦታ ላይ ይፈታ፣ በወጥ ጊዜ የተፈጠረ የጥቅል ቅብብ ቅጥዕ ይጠቀም፣ እና በአንድ ሁክ ላይ የግራ-ኋ ያልተዋሃደ ጅብ ይቀበል።

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// ጽሕፈት እና ዋጋ ምንጮችን ይፈታ፣ ሂፕ አይመሰሰትም።
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // የጽሕፈት ግልጽ-ዋጋዎች በቦታ ላይ ይፈታሉ፡ DNS ጥያቄ አይደረግም፣ መካከለኛ ጽሕፈትም አይፈጥርም። IPv4 እና IPv6
  // ግልጽ-ዋጋዎች ተመሳሳይ መግቢያ ይጠቀማሉ።
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // የአድራሻ ዋጋ እና ፖርት ከመጀመሪያውከሌ ማሽነ ባለ፣ የጥቅል ምንጭ ጥቅሉን ወደ `SocketAddr` ብቻ ያጥምናል።
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// በመጀመሪያው ወቅት ሁለት ጥቅሎችን ይፈጥራል፣ ምንም ሁክ ያልተቀበለውን ጅብ ይቀበላል።
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` ያልተነሣ ጥቅል ያጥምናል፦ ሁለቱም ድጋፍ ጥቅሎች ግድያ አልተፈጠሩም፣ ስለዚህ የኪነል መገንባት
  // ምንም ቅብብ ቅጥዕ አይመዘዝም።
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // ማሽነ የአካባቢ ቅጥዕ ከተገኘ የarena ጥቅሉ ይፈጠራል። ይህ ወቅት ኪነል ኦክስተክስት ውስጥ ቢሆንም፣ ጥቅሉ
  // 1 Hz የመመለሻ ጌቡን ይመዝግባል።
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` ጥያቄውን የሚስብ ትንሹን የመጠን ክፍል ይምረጣል።
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // የጌጥ የመቀባዊ ጥቅሉ በኋላ በመጀመሪያ ቅጥዕ ጊዜ ይፈጠራል፣ ከዚያ በኋላ ይቅጥቃል፤ መፈጠር ካልተሳካ ውጤቱ አይቅጥቅም።
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // አማራጭ ቅጥዕ-ቅጥዕ ገንባ ሲሆን፣ የኪነት `SockCfg` ያጥምናል።
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` የግራ-ኋ ግባባች ነው፡ መቀበል ይጠፋል እና ወደ ጉዕዞ ሁክ ይመዝግባል፣ ስለዚህ ተመሳሳይ ይግላጭ
  // ሁለት ጊዜ መቀበል አይቻልም።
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

## ሙገቶ ታሪክ

የመደብር `ToSocketAddrs` ጽሕፈትን ወደ የዴይነ ምንስት ይሰጣል፣ ማቀሳቀስ ሊያደርግ ይችላል፣ ማቆም ሊያደርግ ይችላል፣ እና የዳታ ምንስት ከመጠን ምንስት በአንድ መንገድ ይያያዛል። `hio_net` የዳታ አድራሻዎችን ብቻ ይወስናል፦ ጽሕፈት በቦታ ላይ `SocketAddr::parse` ይሰጣል፣ የዴይነ ምልክት ላይኛው `hio_dns` ይተዋል። `ToSockAddr` በ trait ጽሕፈት፣ `SocketAddr`፣ የአድራሻ እና ፖርት ጥቅሎች እና ማስ ያሉ ምንጮችን ይያያዛል፣ የፕሮቶኮል ኮድ ጠሪው የሚያቀርበው ምን መሆኑን ለመለየት አያስፈልግም፤ `SingleAddrIter` አንድ ውጤት በጅነሪተር መልኩ እንኳ ይመልሳል፣ ማሽን ወይም `Vec` ማቀሳቀስ ሳያስፈልግ።

የቡፎር ፖች ምርጫ በአገናኞች ተመላሽ ተጠቀሟል ከሚል ጋር ይወሰናል። ንፅፅራይ-ምላሽ ሶክ-ሶት ብቻ የሚሠሩ ፕሮግራሞች ድራይቨር-ፖች አያስፈልጋቸውም፣ የተራ-ፕሮቶኮል ትርጉም ብቻ የሚሠሩ ፕሮግራሞችም ትላልቅ አሬና አያስፈልጋቸውም። ሁለቱ `OnceCell` የፍጠረት ጊዜ ወደ የመጀመሪያው ተጠቃሚ ይዘጋጃሉ፣ `NetBufPool::new` ዛሬ ሄፕ ምክሰብ አያመጣም፣ `NetCore::new` ለኮሚ-ሁንድ ባህሪ አንድ `Rc` ብቻ ይምክሳል፤ `driver_pool` መስርጭት ውጤት ወደ ሴል አይጻፍም፣ አንድ ጊዜያዊ ስህተት ፖችን ምስክር አይያዘውም። ድራይቨር-ፖች በፒጭት በቋሚ ቁጥር ይምከሳሉ፣ ሱር-ፖች በመጠን-ቅጽፍ ወደ አሬና ይገናኛሉ፣ ሁለቱም ተለያየ ቁሳ ስላላቸው አንዱ ሌላውን አይቀስታም።

አሬና በትራፊክ ተፈጥሯ ጊዜ ይሰፋል፣ ተፈጥራ ሲያበቃ ነፃ ቁጥሮች ግን ጋራ-ገጽታ ሴሎችን ያይዛሉ። እያንዳንዱ ኮሪ ኤክ-ኪውተር ተመላሽ ስኬር አለው፤ ፖች በ `ReclaimHook` መመዝገብ ብቻ ያስፈልጋቸዋል፣ የራሱ ጊዜኛ ወይም በኋላ ጥገን-ሴት አያስፈልጋቸውም፤ በሰከንድ ጥገን-ሴት ነፃ መዝገብ ቁጠር ለሚፈጅ ይቻላል፣ ተመላሽ ሂደት ራሱ ግዴታ አይሆንም። ተመላሽ ከፖች ጋር ከምዘክት ኤክ-ኪውተር ጋር ነው፦ ነፃ-ወሳዝ ንፅፅረት አንድ ሰዓት-ምንጭ አለው፣ ፖች ራሳቸው ጊዜኛ ይይዛሉ፣ ከተግሥ-ሉፕ ውስጥ መሆን ይጠብቃሉ።

ሶክ-ሶት ዴስክ-ሪፕተር አንድ ጊዜ ብቻ መመዝገብ ይችላል፣ `Unbound` በመጠፊያ `adopt` ይህን ሁረጋ ወደ ወይ-ሲስተም ያስገባል፦ ሁንድሉ በቫልዩ ይላለፋል፣ ከተጠፋ በኋላ ዋና ባህሪ አይኖርም። የፖች ከፊት ለአንድ ኮሪ ስለሆነ፣ `NetBufPool` የ `!Send + !Sync` በጥገን-ሴት ክፍፈትን ወደ ገነ-ስፈል ስህተት ይቀይራል፤ ከኮሪ በኮሪ `Unbound` ባህሪ ብቻ ይንቀሳቀሳል፣ ያይዘው የመጀመሪያ ሁንድሉ `Send` ነው። በዚህ መንገድ አቶሚክ ቁጥር ወይም ሌቅ አያስፈልግም፣ ትክክለኝነት በባህሪ ካለበት እንጂ በሰነጠባ-አካል አይጠበቅም።

## የክብደት ግምት ዝርዝር

${ ./bench/detail.md }
