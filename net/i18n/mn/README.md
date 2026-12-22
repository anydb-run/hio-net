# hio_net

hio сүвнэгийн цооны нийтлэг суурь. Хэрэглэгч дэслэл хэсгүүдийн хамтын хэсгийг нэг давхарт байрлуулж байна: хаягийн бичвэрийн орон дээр задалж унших, цөм тус бүрээр даалгаж бүрдүүлэх буферын пул, socket сонголтын бүтээгч, мөн ямар нэг цөмөөр гүйцэтгээгүй шугаман socket гарчиглал.

Интерфейс нэг kernel-ийн event loop-д суурилсан. `NetCore<D>` нэг driver болон нэг буферийн пул хадгалдаг, `Unbound<D>` тохиргоо хийсэн ч бүртгэлгүй socket-ийг илэрхийлдэг, `ToSockAddr` зөвхөн тоон хаягийг зааглах бөгөөд domain хайлт хийхгүй.

## Ажлын хэмжилт

${ ./bench.md }

## Үндсэн онцлогууд

- Нууц аллагагүй хаяг зааглах: `ToSockAddr`-ийн `to_sock_addr` болон `first_sock_addr` текстийг орон дээр `SocketAddr` руу зааглаж, domain зааглахгүй. `SingleAddrIter` үр дүнг stack- дээрх `Option<SocketAddr>`-д хадгалж, `size_hint`, `count` болон `ExactSizeIterator::len` эдгээр нэг хэсгээр л тодорхойлогдох. `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` болон `&T`-д хэрэгжүүлсэн; текст буруу бол `NetError::InvalidAddr`, эх сурвалж хоосон бол `NetError::EmptyAddr` буцаана.
- Lazy буферийн пул: `NetBufPool<D>` хоёр `OnceCell`-ээр driver-ийн захиалсан пул болон орон нутгийн arena пулыг тус тусад нь хадгалдаг. `NetBufPool::new` болон `NetCore::new` зөвхөн хоосон слотыг байгуулж, буфер хуваарилахгүй; `driver_pool` анх удаа дуудагдсанаар `NetDriver::buf_pool_new`-д хаягт хандана, алдаа гарвал cache-лэхгүй, дараагийн удаа дахин оролдох; `local_pool` анх удаа дуудагдсанаар `BufPool::with_cfg`-ээр пул үүсгэнэ. `alloc(size)` нь `size`-ийг багтаах хамгийн жижиг `SizeClass`-ийг сонгон, `alloc_class(class)` тодорхой хэмжээний классыг шууд авах.
- 1 Hz буцааж авах хажуугийн цуваа: дотоод пул бүтээх үед хэрэв `hio_exec::CoreContext`-д орж ирсэн бол `hio_exec::try_register_reclaim`-ээр `ReclaimHook`-д бүртгэгдэнэ, гүйцэтгэгчийн секунд бүрийн буцааж авах зэрэг дараа нь `on_reclaim`-ийг дуудагдан азاد arena-г чөлөөлөнө. `is_reclaim_registered` бүртгэлийн үр дүнг мэдээлнэ; контекстэд орохгүй үед пул бүртгэгдээгүй байх бөгөөд эхлүүлэх дугуйллын өмнө пул бүтээх боломжтой. `trim_idle_rss(now_ns)` пул аль хэдийн байгаа үед ижил буцааж авах процессыг гараар эхлүүлнэ, бүтээгдээгүй пул иймд бүтээгдэхгүй; `NetBufPool` бүтээхгүй болгох үед хажуугийн цувааг цуцална.
- Шугаман socket гарчиглал: `Unbound<D>` нь `NetDriver::UnboundSock`-ийг хамардаг, утгаар нь хэрэглэгч хооронд зөөх; `adopt` гарчиглалыг хэрэглэж зоригын цөмд `NetDriver::sock_adopt` дуудна, иймд ижил тодорхойлогч давхар бүртгэгдэхгүй. `OwnedSock<D>` нь бүртгэсэн гарчиглалын эзэн бөгөөд гарчиглалыг `ManuallyDrop`-д хадгална, бүтээхгүй болгох үед зэрэгцүүлэн чөлөөлнө, `close` бол `into_parts` нь утгаар гарчиглалыг удирдлагын дуусгалтын буцаах дуудлагад эсвэл өөр хамрагт хүргэнэ. `SockOpt` нь `SockCfg`-ийн хуулж болох бүтээгч бөгөөд `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size`, `with_v6_only` зэрэг нэрийг санал болгоно; эдгээрт дараах хоёр бүслэг тохиргооны арга шууд `SockCfg`-ийн ажиллагааг ашиглана. `NetCore<D>` нь хоёр `Rc`-ээр удирдлага бол пулыг хуваалцна, `clone` нь зүгээр л олонлох тоолуурыг нэмэгдүүлнэ.
- Бага холбоо бол хэрэглэгчийн зэрэгцүүлэл шаардлагагүй: crate нь `thiserror`-ийн гадна `hio_trait`, `hio_buf`, `hio_exec`-д л хамаарна, `hio_sync`, `hio_dns` эсвэл протоколын crate-д хамаарнагүй. `NetBufPool` нь `PhantomData<*mut ()>`-ээр `!Send + !Sync`-ийг хадгална, `NetCore<D>` нь дотны `Rc<NetBufPool<D>>`-ээр ижил хоригллыг өвлөнэ; хэрэглэгч хооронд зөвхөн `Unbound<D>`-ийн эзэнлэлийг зөөх болно. Пулын дотоод байдал `Rc`, `Cell`, `RefCell`-ээр зохион байгуулснаар, атом тулга бол хавчааргүй.

## Файлын бүтэц

- `src/lib.rs`: модулийн заалт, crate түвшний баримтлал, глобал lint хязгаарлалт болон crate root-ын дахин экспорт.
- `src/error.rs`: `NetError`-ийн алдаагийн салбар, `Result<T>` alias болон `std::io::Error` рүү хувиргалт.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` болон бүх хаягийн эх сурвалжийн хэрэгжилт.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` болон `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>`, `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, нийтлэг `ReuniteError<R, W>`, мөн `forward_half!`, `split_io!` гэсэн хоёр макрос; TCP бол UDS-ийн зээл/эзэнлэлийн хагас бол унших/бичих интерфэйсийн гүйцэтгэлүүд эдгээрээр хуваагдана.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent`, `DEFAULT_BACKLOG`, TCP бол UDS сонсогчид хуваацна. Дараалсан дугуйлал зүгээр л зөвлөх амжилтгүй үед дуусна, боловсруулагчийн алдаа зүгээр л өөрийн холболтод нөлөөлнө; `serve_with` нь бүрхүүр боловсруулагчийн алдааг буцаах дуудлагад шилжүүлнэ.
- `examples/net_base.rs`: хаяг зааглах, lazy буферийн пул болон бүртгэлгүй socket-ийн бүрэн демо.

## Ашиглалт бол интерфэйс

Дараах бүрэн ажиллагаатай жишээ `examples/net_base.rs`-тэй тохирно:

```rust
//! Орон дээр socket хаягийг задалж унших, даалгаж бүрдүүлсэн пулын буферийг зээлэх, нэг цөмд шугаман холбоосгүй socket-ийг гүйцэтгэх.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Текст бол утгийн эх үүсвэрийг задалж унших, хуваасан санд хүрэхгүй.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Текст бичвэрийг орон дээр задалж унших: DNS асуулт хийхгүй, дунд зэрэг хичээсгүй байх. IPv4 бол IPv6
  // бичвэрүүд ижил оролтын биеийг хуваацна.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Хаягийн утга бол порт дотоод санд аль хэдийн оршдог, хоёр талт эх үүсвэр нь зүгээр л `SocketAddr`-д хамарна.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Эхний хэрэглээнд хоёр пул бүтээж, холбоосгүй socket-ийг гүйцэтгэнэ.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` нь бүтээгдээгүй пулыг хамарна: хоёр хэлтэй пул аль хэдийн оршгүй тул цогц
  // бүтээх ямар ч буферийн хадгалалыг хуваахгүй.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Эхний дотоод зээл үед arena пул бүтэнэ. Иймд цөмийн контекстэд аль хэдийн орж ирсэн тул пул
  // 1 Hz буцааж авах хажуугийн цуваагаа бүртгэнэ.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` нь хүссэн хэмжээг багтаах хамгийн жижиг хэмжээний ангиллыг сонгоно.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Удирдлагын хамрагт авсан пулыг дэслэл хэсэг эхний зээл үед бүтээж, дараа нь хадгална; бүтээх амжилтгүй үр дүнг хадгалнагүй.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Сонголт бол хуулж болох бүтээгч бөгөөд гэрээний `SockCfg`-ийг хамарна.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` бол шугаман гарчиглал: гүйцэтгэх үед нь ашиглан орших цөмд бүртгэнэ, иймд ижил тодорхойлогч
  // давхар гүйцэтгэгдэхгүй.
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

## Захиалгын үндэслэл

Стандарт саны `ToSocketAddrs` нь текстыг нэрийн зүйлийн задалж уншихад өгч, хуваах боломжтой, саатуулах боломжтой, мөн тоон задалж унших бол нэрийн задалж уншихийг ижил замыд холбосон байдаг. `hio_net` нь зүгээр л тоон хаягийг бэлэглэнэ: текстийг орон дээр `SocketAddr::parse`-д өгнө, нэрийн хичээсний дээд давхрыг `hio_dns`-д үлдэнэ. `ToSockAddr` нь интерфэйсээр текст, `SocketAddr`, хаяг бол порт хоёр талт бол массив зэрэг эх үүсвэрийг нэгтгэнэ, протоколын код нь дуудлагын ямар төрлийг өгснийг ялгах шаардлагагүй; `SingleAddrIter` нь нэг үр дүнг мөн итератор хэлбэрээр буцаах боломжтой болгоно, хичээслэг хуваах эсвэл `Vec` хуваах шаардлагагүй.

Буферийн пулын сонголт холболт үнэхээр managed receive-ийг хэрэглэж эсэхээс хамаардаг. Зүгхөн хэвтнэл socket-ийг илгээж авах программ driver пул шаардахгүй, бага зэрэг protocol зааглах программ том arena мөн шаардахгүй. Хоёр `OnceCell` үүсгэх цагийг анхны хэрэглэ рүү хуваарна, `NetBufPool::new` өөрөө heap allocation үүсгэхгүй, `NetCore::new` зөвхөн shared handle-д нэг `Rc` хуваарна; `driver_pool`-ийн алдаа үр дүн слотод бичигдэхгүй, нэг удаагийн түрэлт алдаа пулыг түрмэ болгохоос сэргийлнэ. Driver пул backend нь тогтмол block тоогоор хуваардаг, орон нутгийн пул size class-ээр arena-д хэлбэлж, хоёр нь зорилгоороо ялгаатай, тиймээс бие биенээ эхлүүлэхгүй.

Arena болон traffic-ын дундаас өсөх, дараагаар чөлөөт блок mapping page эзэлсээр байна. Үүнийгээр нэг kernel-д алдагдсан reclaim tick байгаа, пул зөвхөн `ReclaimHook`-д бүртгүүлэхэд хангахаар, өөрөө таймер эсвэл background thread шаардахгүй; секундэн зэрэгцээ чөлөөт memory-г залгихад хангалттай, reclaim өөрөө ачаалал болгохгүй. Reclaim пул дээр биш executor дээр хангасан: чөлөөт тодорхойлолтын нэг цогц цаг хугацааны эх сурвалжтай, пул өөрөө таймер хадгалахгүй, ямар нэгэн execution loop-д байгааг хүлээхгүй.

Socket descriptor зөвхөн нэг удаа бүртгэгдэж, `Unbound` нь consumption-ээ `adopt`-ээр ийм хязгаарлалтыг төлөв системд бичнэ: handle утгаар дамжуулдаг, эзлэгдснөөр эхний утга олддохгүй. Пулын төлөв нэг kernel-ийнх, `NetBufPool`-ийн `!Send + !Sync` нь thread-үүдийн хооронд shared-ыг компил үед алдаа болгож; kernel-үүдийн хооронд зөвхөн `Unbound`-ийг шилжүүлнэ, түүний хадгалж буй raw handle нь `Send`. Иймээс atomic counter эсвэл lock-гүй, зөв байдлыг синхрончлох хэрэгсэл биш эзлэлтийн дарааллаар баталгаажуулна.

## Ажлын хэмжилтийн дэлгэрэнгүй

${ ./bench/detail.md }
