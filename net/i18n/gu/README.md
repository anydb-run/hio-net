# hio_net

hio નેટવર્ક સ્ટેકનો સામાન્ય આધાર. તે દરેક ટ્રાન્સપોર્ટ બેકએન્ડમાં સામાન્ય ભાગોને એ જ સ્તરે મૂકે છે: એડ્રેસ લિટરલ્સનું ઓન-સ્પોટ પાર્સિંગ, કોર-દર-કોર લેઝીલી રીતે સર્જિત બફર પૂલ, સોકેટ ઓપ્શન બિલ્ડર, અને કોઈ કોરે હજી ઉપાધારણ કરેલ ન હોય એવું રેખીય સોકેટ હેન્ડલ.

ઇન્ટરફેસ એક-કોર ઇવેન્ટ લૂપ આસપાસ ડિઝાઇન કરાયેલું છે. `NetCore<D>` એક ડ્રાઇવર અને એક બફર પૂલ ધરાવે છે, `Unbound<D>` સંરચિત પણ નોંધાયેલ ન હોયેલા સોકેટને દર્શાવે છે, અને `ToSockAddr` માત્ર સંખ્યાત્મક ઍડ્રેસ પાર્સ કરે છે, ડોમેઇન નામનો પુછાપછી કરતું નથી.

## પ્રદર્શન મૂલ્યાંકન

${ ./bench.md }

## મુખ્ય લક્ષણો

- શૂન્ય-એલોકેશન ઍડ્રેસ પાર્સિંગ: `ToSockAddr` નો `to_sock_addr` અને `first_sock_addr` ટેક્સ્ટને ઓન-સ્પોટ `SocketAddr` માં રૂપાંતરિત કરે છે, ડોમેઇન રિઝોલ્યુશન કરતું નથી. `SingleAddrIter` પરિણામને સ્ટેક પરના `Option<SocketAddr>` માં સુરક્ષિત રાખે છે, અને `size_hint`, `count` તથા `ExactSizeIterator::len` એ ત્રણેય આ એક જ ફીલ્ડમાંથી નીકળે છે. `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` અને `&T` માટે ઈમ્પ્લિમેન્ટેશન અમલમાં છે; અમાનક ટેક્સ્ટ માટે `NetError::InvalidAddr` અને ખાલી સ્રોત માટે `NetError::EmptyAddr` પરત થાય છે.
- લેઝી બફર પૂલ: `NetBufPool<D>` બે `OnceCell` વડે ડ્રાઇવર-હોસ્ટેડ પૂલ અને લોકલ એરેના પૂલ અલગ-અલગ સુરક્ષિત રાખે છે. `NetBufPool::new` અને `NetCore::new` માત્ર ખાલી સ્લોટ્સ બનાવે છે, બફર અલોકેટ કરતા નથી; `driver_pool` પહેલીવાર કૉલ થાય ત્યારે જ `NetDriver::buf_pool_new` માં વિનંતી કરે છે, નિષ્ફળતા કૅશ કરાતી નથી, નેમંદ વારા ફરી પ્રયાસ થાય છે; `local_pool` પહેલીવાર કૉલ થાય ત્યારે જ `BufPool::with_cfg` વડે પૂલ બનાવે છે. `alloc(size)` એ `size` યોગ્ય રાખી શકાય તેવું સૌથી નાનું `SizeClass` પસંદ કરે છે, અને `alloc_class(class)` સીધું નિર્દિષ્ટ સાઇઝ-ક્લાસ લઈ લે છે.
- 1 Hz રિક્લેમ હૂક: લોકલ પૂલ સર્જન સમયે જો `hio_exec::CoreContext` માં પ્રવેશ થઈ ગયો હોય, તો તે `hio_exec::try_register_reclaim` દ્વારા `ReclaimHook` તરીકે પંજાય છે, એક્ઝિક્યુટરનો દર-સેકન્ડ રિક્લેમ ટિક પછી `on_reclaim` ની કૉલ કરે છે જેથી ખાલી એરેના મુક્ત થાય. `is_reclaim_registered` પંજાયત પરિણામ રિપોર્ટ કરે છે; કોન્ટેક્સ્ટમાં પ્રવેશ ન થયું હોય તો પૂલ નોંધાયેલ રહે છે, સ્ટાર્ટઅપ લૂપ પહેલાં પૂલ બનાવી શકાય. `trim_idle_rss(now_ns)` જ્યારે પૂલ પહેલેથી હોય ત્યારે એ જ રિક્લેમ પ્રક્રિયા મેન્યુઅલી ટ્રિગર કરે છે, સર્જિત ન થયેલ પૂલ તેના કારણે સર્જિત થતો નથી; `NetBufPool` ના ડીસ્ટ્રક્ટરમાં હૂક નોંધવા દૂર કરાય છે.
- રેખીય સોકેટ હેન્ડલ: `Unbound<D>` એ `NetDriver::UnboundSock` ને વ્રેપ કરે છે, વેલ્યૂ દ્વારા ક્રોસ-થ્રેડ મૂવ થાય છે; `adopt` હેન્ડલ ઉપયોગ કરે છે અને ટાર્ગેટ કોર પર `NetDriver::sock_adopt` ની કૉલ કરે છે, એ જ ડિસ્ક્રિપ્ટર તેથી બેવારે પંજાયત થઈ શકતો નથી. `OwnedSock<D>` એ નોંધાયેલ હેન્ડલનો માલિક છે, હેન્ડલને `ManuallyDrop` માં રાખે છે, ડીસ્ટ્રક્શન સમયે સિન્ક્રોનસ રીતે મુક્ત કરે છે, `close` અને `into_parts` વેલ્યૂ દ્વારા હેન્ડલને ડ્રાઇવરના કમ્પ્લેશન કૉલબેક અથવા બીજા વ્રેપરને સોંપે છે. `SockOpt` એ `SockCfg` નો કોપિએબલ બિલ્ડર છે, જે `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` અને `with_v6_only` પ્રદાન કરે છે; જેમાં બે બેલ્ક સેટિંગ પદ્ધતિઓ સીધી `SockCfg` ની અમલ કરે છે. `NetCore<D>` બે `Rc` વાપરી ડ્રાઇવર અને પૂલ શેર કરે છે, `clone` ફક્ત રેફરન્સ કાઉન્ટ વધારે છે.
- નીચું કપલિંગ અને થ્રેડ સિન્ક્રનાઇઝેશન નથી: ક્રેટ `thiserror` સિવાય ફક્ત `hio_trait`, `hio_buf` અને `hio_exec` પર ડિપેન્ડેન્ટ છે, `hio_sync`, `hio_dns` કે પ્રોટોકોલ ક્રેટ પર નહીં. `NetBufPool` `PhantomData<*mut ()>` વાપરી `!Send + !Sync` જાળવે છે, `NetCore<D>` તેના અંદરના `Rc<NetBufPool<D>>` દ્વારા એ જ પ્રતિબંધ ધરાવે છે; ક્રોસ-થ્રેડ ફક્ત `Unbound<D>` ની માલિકી હંકારવામાં આવે છે. પૂલમાં ની અવસ્થા `Rc`, `Cell` અને `RefCell` દ્વારા સંચાલિત છે, કોઈ એટમિક ઇન્સ્ટ્રક્શન કે લોક નથી.

## ફાઇલ લેઆઉટ

- `src/lib.rs`: મોડ્યુલ ઘોષણા, ક્રેટ-સ્તરની ડોક્યુમેન્ટેશન, ગ્લોબલ લિન્ટ સાયન્સ્ટ્રેઇન્ટ અને ક્રેટ-રૂટ રિ-એક્સપોર્ટ.
- `src/error.rs`: `NetError` ની નિષ્ફળતા-શાખાઓ, `Result<T>` એલિયાસ અને `std::io::Error` તરફનો કન્વર્ઝિયન.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` અને બધા ઍડ્રેસ સ્રોત ઈમ્પ્લિમેન્ટેશન.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` અને `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` અને `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, જનરિક `ReuniteError<R, W>`, તથા `forward_half!`, `split_io!` બે મેક્રો; TCP અને UDS ના બોરો/ઓનરશિપ અર્ધ-ભાગ અને રિડ-વાઇટ ટ્રેઇટ અમલ તેમના દ્વારા પુનઃઉપયોગ થાય છે.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` અને `DEFAULT_BACKLOG`, TCP અને UDS લિસનર શેર કરે છે. સીરિયલ લૂપ ફક્ત એક્સેપ્ટ નિષ્ફળતા પર અંત થાય છે, પ્રોસેસર નિષ્ફળતા ફક્ત પોતાના જ કનેક્શનને અસર કરે છે; `serve_with` દરેક પ્રોસેસર નિષ્ફળતા કૉલબેકને સોંપે છે.
- `examples/net_base.rs`: ઍડ્રેસ પાર્સિંગ, લેઝી બફર પૂલ અને અબાઉન્ડેડ સોકેટનો સંપૂર્ણ ડેમો.

## ઉપયોગ અને ઇન્ટરફેસ

નીચેનું સંપૂર્ણ ચલાવી શકાય તેવું ઉદાહરણ `examples/net_base.rs` ને અનુરૂપ છે:

```rust
//! સોકેટ એડ્રેસનું ઓન-સ્પોટ પાર્સિંગ, લેઝીલી સર્જિત પૂલ બફરનો ઉપયોગ, અને એક જ કોર પર રેખીય અબાઉન્ડેડ સોકેટનું ઉપાધારણ.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// ટેક્સ્ટ અને વેલ્યૂ સ્રોત પાર્સ કરે છે, હીપનો સંપર્ક કરતું નથી.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // ટેક્સ્ટ લિટરલ ઓન-સ્પોટ પાર્સિંગ: DNS ક્વેરી ન કરાય, ના કોઈ મધ્યવર્તી સ્ટ્રિંગ ઉત્પન્ન થાય. IPv4 અને IPv6
  // લિટરલ એ જ ઇનલે શેર કરે છે.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // એડ્રેસ વેલ્યૂ અને પોર્ટ પહેલેથી મેમરીમાં હોય છે, ટ્યૂપલ સ્રોત તેને ફક્ત `SocketAddr` માં વ્રેપ કરે છે.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// પ્રથમ વારે ઉપયોગ બે પૂલ સર્જે છે, અને એક અબાઉન્ડેડ સોકેટનું ઉપાધારણ કરે છે.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` એ અઇનિશિયલેઝ્ડ પૂલ વ્રેપ કરે છે: બે ફોલબેક પૂલ હજી અસ્તિત્વમાં નથી, તેથી કોર્નું સંરચન
  // કોઈ બફર સ્ટોરેજ ફાળવતું નથી.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // પ્રથમ લોકલ ઋણ જ્યારે એરેના પૂલ સર્જાય છે. તે સમયે કોર કોન્ટેક્સ્ટમાં પ્રવેશ થઈ ગયું હોવાથી, પૂલ તેનું
  // 1 Hz રિક્લેમ હૂક પંજે કરે છે.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` પ્રસંગમાં પોસ્ટ કદ યોગ્ય રાખી શકતો સૌથી નાનો સાઇઝ ક્લાસ પસંદ કરે છે.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // ડ્રાઇવર-હોસ્ટેડ રિસિવ પૂલ બેકએન્ડ પ્રથમ વારે ઋણ સમયે સર્જે છે, પછી કેશ કરે છે; સર્જન નિષ્ફળતાનું પરિણામ કેશ થતું નથી.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // ઓપ્શન કોપિએબલ બિલ્ડર છે, કન્હક્ટનું `SockCfg` વ્રેપ કરે છે.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` રેખીય હેન્ડલ છે: ઉપાધારણ તેનો ઉપયોગ કરીને વર્તમાન કોરમાં પંજે કરે છે, તેથી એ જ ડિસ્ક્રિપ્ટર
  // બેવારે ઉપાધારણ થઈ શકતો નથી.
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

## ડિઝાઇન પૃષ્ઠભૂમિ

સ્ટાન્ડર્ડ લાઇબ્રેરીનું `ToSocketAddrs` ટેક્સ્ટને ડોમેન નામ રિઝોલ્યુશનને સોંપે છે, જે ફાળવણી કરી શકે છે, બ્લોક કરી શકે છે, અને સંખ્યાત્મક પાર્સિંગ અને નામ રિઝોલ્યુશનને એ જ પથમાં બાંધી દે છે. `hio_net` ફક્ત સંખ્યાત્મક એડ્રેસનું કામ કરે છે: ટેક્સ્ટ ઓન-સ્પોટ `SocketAddr::parse` ને સોંપાય છે, ડોમેન નામ સ્ટ્રિંગ ઊપરના સ્તરના `hio_dns` ને છોડવામાં આવે છે. `ToSockAddr` ટ્રેઇટ ટેક્સ્ટ, `SocketAddr`, એડ્રેસ અને પોર્ટ ટ્યૂપલ તથા એરે જેવા સ્રોતોનું સંકલન કરે છે, પ્રોટોકોલ કોડને કોલરે કયો સ્રોત આપ્યો તે જુદાવંતી જોવાની જરૂર નથી; `SingleAddrIter` એક જ પરિણામ પણ ઈટરેટર રૂપે પરત કરી શકે છે, બૉક્સિંગ અથવા `Vec` ફાળવ્યા વિના.

બફર પૂલની પસંદગી જોડાણ ખરેખરે હોસ્ટેડ રિસિપિંગ વાપરે છે કે નહીં એના પર આધાર રાખે છે. માત્ર સામાન્ય સોકેટ મોકલ-પ્રાપ્ત કરતો પ્રોગ્રામ ડ્રાઇવર પૂલ ધરાવતો નથી, અને માત્ર થોડું પ્રોટોકોલ પાર્સિંગ કરતો પ્રોગ્રામ પણ મોટા એરેનાની જરૂર નથી. બે `OnceCell` એ સર્જનનો સમય પ્રથમ ઓછી દફારીને સૂચવી દે છે, `NetBufPool::new` પોતે હીપ એલોકેશન ઉત્પન્ન કરતું નથી, અને `NetCore::new` માત્ર શેરેડ હેન્ડલ માટે એક `Rc` અલોકેટ કરે છે; `driver_pool` ની નિષ્ફળતા સ્લોટમાં લખાતી નથી, જેથી એક ક્ષણિક ભૂલ પૂલને કાયમી રીતે અઉપયોગી બનાવતી નથી. ડ્રાઇવર પૂલ બેકએન્ડ દ્વારા નિશ્ચિત બ્લોક-કાઉન્ટ પ્રમાણે અલોકેટ થાય છે, અને લોકલ પૂલ સાઇઝ-ક્લાસ પ્રમાણે એરેના માપે છે—બંનેના ઉપયોગ અલગ છે, એટલે એકબીજાને ટ્રિગર કરતા નથી.

એરેના ટ્રાફિક-સ્પાઇક વખતે વિસ્તરે છે, અને સ્પાઇક પૂરું થ્યા પછી ઇડલ બ્લોક્સ મેપ્ડ પેજ ધરાવ્યાં રહે છે. દરેક કોર પાસે એક્ઝિક્યુટરનો રિક્લેમ ટિક હોય છે, પૂલને માત્ર `ReclaimHook` તરીકે નોંધવું પડે છે—પોતાની ગાડિયમીટર કે બેકગ્રાઉન્ડ થ્રેડ નહીં; એક સેકન્ડનું વર્ગીકરણ ઇડલ મેમરી રિક્લેમ માટે પૂરતું છે, અને રિક્લેમ પોતે ભાર બનતું નથી. રિક્લેમ એ પૂલ પર નહીં, એક્ઝિક્યુટર પર લગાવવામાં આવ્યું છે: ઇડલ નિર્ણયનો એકસમાન ક્લોક સ્રોત હોય છે, પૂલ પોતે ગાડિયમીટર ધરાવતું નથી, નેમંદ પોતે કોઈ ચાલતા લૂપમાં છે એ ધારતું નથી.

સોકેટ ડેસ્ક્રિપ્ટર માત્ર એકવાર નોંધાયેલો હોઈ શકે, `Unbound` એ વાદ-વિવાદ-પ્રારૂપ `adopt` વડે આ સાયન્સ્ટ્રેઇન્ટને ટાઇપ સિસ્ટમમાં લખે છે: હેન્ડલ મૂલ્ય-બાય-વેલ્યુ પસાર થાય છે, અને ગ્રહણ પછી મૂળ મૂલ્ય વધુ ન રહે. પૂલની સ્થિતિ એક-કોરની છે, `NetBufPool` નું `!Send + !Sync` ત્રાંસ-થ્રેડ શેરિંગને કંપાઇલ-ટાઇમ ભૂલ બનાવે છે; ત્રાંસ-કોર માત્ર `Unbound` નું મૂવ કરે છે, અને તે ધરાવતું મૂળભૂત હેન્ડલ `Send` છે. આમ કોઈ એટમિક કાઉન્ટ કે લોકની જરૂર નથી, સાચાઈ માલિકી-હક દ્વારા છે—સિંક્રોનાઇઝેશન પ્રાથમિકો દ્વારા નહીં.

## પ્રદર્શન મૂલ્યાંકન વિગત

${ ./bench/detail.md }
