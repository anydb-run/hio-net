# hio_net

Binyada hevpar a koma tora hio. Beşên ku paşnavên veguhastinê bi hev re têkildar in, li heman qatê tên danîn: şiroveya lîteralên navê li cihê xwe, komên bufferên ku bi kîrokê li gorî her nukleusê tên çêkirin, sazkera vebijarkanên socket, û desteka socket-a xêzikî ku hîn ji hêrî ti nukleusê ve nehatî wergirtin.

Rûkar li dora xula bûyerê ya core-î yek hatî sêwirandin. `NetCore<D>` yek driver û yek havûza buferan hildigire, `Unbound<D>` socketekî veavakirî lê neqeydkirî nîşan dide, `ToSockAddr` tenê adresa hejmarî analîz dike, pirsên navê dêmê nake.

## Pîvandina lezgîniyê

${ ./bench.md }

## Taybetmendiyên bingehîn

- Analîza adresa bi bê-allokasyonê: `to_sock_addr` û `first_sock_addr` yên `ToSockAddr` metnê cihî wekî `SocketAddr` analîz dikin, analîza navê dêmê nake. `SingleAddrIter` encamê di `Option<SocketAddr>` li ser stêkê de dihêle, `size_hint`, `count` û `ExactSizeIterator::len` hemû ji vê qata yek derdikevin. `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` û `&T` hatine domandin; heger metn bêçare be `NetError::InvalidAddr` vedigere, heger çavkanî vala be `NetError::EmptyAddr` vedigere.
- Havûza buferan a derbasî: `NetBufPool<D>` du `OnceCell` bikar tîne da ku havûza birêvebirî ya driver û havûza arena ya herêmî cuda bihêle. `NetBufPool::new` û `NetCore::new` tenê cihên vala çêdikin, bufer namînin; `driver_pool` tenê di bîrîna yekem de ji `NetDriver::buf_pool_new` daxwaz dike, bi şikestinê cache nake, di bîrîna paşîn de dîsa dicihazir e; `local_pool` tenê di bîrîna yekem de bi `BufPool::with_cfg` havuzê çêdike. `alloc(size)` `SizeClass`ê herî biçûk ê ku `size` dihewîne hilbijêre, `alloc_class(class)` rasterast qata mezinahiyê ya diyarkirî digire.
- Hîka 1 Hz a vegerandinê: Dema komê herêmî tê çêkirin, heke gihîştibe `hio_exec::CoreContext`, bi rêya `hio_exec::try_register_reclaim` wekî `ReclaimHook` tênî teyîdkirin, û ticka vegerandina her çirkeyê ya çêkerê dûv re `on_reclaim` dibirize da ku arena vala azad bike. `is_reclaim_registered` encama teyîdkirinê raporkirî; dema di nav konteksta de nîne, kom di rewşa ne-teyîdkirî de dimîne, dikare berî lûpa destpêkirinê pêş ve were çêkirin. `trim_idle_rss(now_ns)` dema kom heye, heman rêwîşeya vegerandinê bi destê xwe destpêdike; komên ku nehatine çêkirin ji ber vê yekê nayên çêkirin; `NetBufPool` dema tê tunekirin hîka derdixe.
- Desteka socket-a xêzikî: `Unbound<D>` `NetDriver::UnboundSock` vedipêçîne, bi nirxê xwe di nav threadan de tê veguhastin; `adopt` destekê difîne û li nukleusa armancê `NetDriver::sock_adopt` dibirize, heman descriptor ji ber vê yekê nikare du caran were teyîdkirin. `OwnedSock<D>` xwedîya desteka teyîdkirî ye, destekê di `ManuallyDrop` de dihêle, dema tê tunekirin bi awayekî heman-demî tê azadkirin, `close` û `into_parts` jî destekê bi nirxê xwe didin callback-a encamdanê ya driverê an jî bûyekî din. `SockOpt` sazkerekî nûçandî yê `SockCfg` e, `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` û `with_v6_only` peyda dike; du awayên sazkirina komî di nav de rasterast ji berhemkirina `SockCfg` re tên re-bikaranîn. `NetCore<D>` bi du `Rc` driver û komê bi hev re parve dike, `clone` tenê hejmara referansê zêde dike.
- Girêdana kêm û bê heman-demîkirina threadan: crate ji bilî `thiserror` tenê ji `hio_trait`, `hio_buf` û `hio_exec` girêdayî ye, ji `hio_sync`, `hio_dns` an jî crateyên protokolan nagirêde. `NetBufPool` bi `PhantomData<*mut ()>` `!Send + !Sync` dihêle, `NetCore<D>` bi rêya `Rc<NetBufPool<D>>`-ya nav de heman sînorkirinê mîras digire; di nav threadan de tenê xwedîiya `Unbound<D>` tê veguhastin. Rewşa nav komê ji hêrî `Rc`, `Cell` û `RefCell` ve tê rêxistin, ne fermoneke atomîk heye ne jî lock.

## Rêveberiya pelan

- `src/lib.rs`: balînkirina modulan, belgeyên crate-astê, sînorkirinên lint giştî û nûvekirina crate-kok.
- `src/error.rs`: cûdahiya meylkirina `NetError`, navbera `Result<T>` û veguhastina bo `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` û hemû domandina çavkanîyên adresa.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` û `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` û `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, `ReuniteError<R, W>`-ya giştî, û du makroyên `forward_half!`, `split_io!`; beşên bijîkirin/xwedîbûn û îcraên trait-ên xwendin/niştinê yên TCP û UDS ji wan tên re-bikaranîn.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` û `DEFAULT_BACKLOG`, bi hev re ji lîstûvanên TCP û UDS tên bikaranîn. Lûpa rêzî tenê dema qebûlkirinê bi ser neketibe dawî dibe, mirina derbarê tenê wê têkiliya xwe bi ser nehatî bandor dike; `serve_with` her mirina derbarê dide callback-a.
- `examples/net_base.rs`: nîşandana temam a analîza adresa, havûza buferan a derbasî û socketên nebûyî.

## Bikaranîn û navbera

Nimûneya temam a herikbar a jêr li gorî `examples/net_base.rs` e:

```rust
//! Navê socket li cihê xwe tê şirovekirin, bufferên komê kîrokî tên bijîkirin, û li ser yek nukleusê socket-a xêzikî ya ne-girêdayî tê wergirtin.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Çavkaniya nivîs û nirxê tê şirovekirin, bê têkiliya bi heapê re.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Şiroveya lîteralên nivîsê li cihê xwe: ne pirsîna DNS, ne jî çêkirina rastera navîn. IPv4 û IPv6
  // lîteralên xwe heman daverê parve dikin.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Nirxa navê û portê di bîrê de heye, çavkaniya tûpelê tenê wê wekî `SocketAddr` vedipêçîne.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Dema yekemê bikaranînê, du kom tên çêkirin û yek socket-a ne-girêdayî tê wergirtin.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` komê ne-destpêkkirî vedipêçîne: her du komên paşerojî hîn tune ne, ji ber vê yekê çêkirina nukleusê
  // tu storage-a bufferê nadin dest.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Yekem bijîkirina herêmî arena komê çêdike. Ji ber ku di vê demê de di nav konteksta nukleusê de ye, kom jî hîka
  // vegerandina 1 Hz a xwe teyîd dike.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` pîvanê biçûktirîn hilbijêre ku qada daxwazê bihêle.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Komê wergirtinê yê ji hêrî driverê ve dema yekem bijîkirinê tê çêkirin, dûv re tê tomarkirin; encamên serkeftina ne-bikaranînê nayên tomarkirin.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Vebijark sazkerekî nûçandî ye, `SockCfg` ya peymanê vedipêçîne.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` desteka xêzikî ye: wergirtin wê difîne û li ser nukleusa niha teyîd dike, ji ber vê yekê heman descriptor
  // nikare du caran were wergirtin.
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

## Paşdêra sêwiranê

`ToSocketAddrs`-a koma standard nivîsê dide şiroveya navê domenyê, dibe ku destê bide, dibe ku rawestîne, û şiroveya hejmarî û şiroveya navê li heman rêyê girêdide. `hio_net` tenê navê hejmarî derbas dike: nivîs li cihê xwe dide `SocketAddr::parse`, rastera navê domenyê ji hêla qata jorîn `hio_dns` ve tê. `ToSockAddr` bi trait-ê nivîs, `SocketAddr`, tûpelên nav û portê û çavkaniyên wekî rêz tên yekgirtin, koda protokolê ne pêwîst e cuda bike ka ji hêrî destpêkerê kîjan hatî dayîn; `SingleAddrIter` dibe ku encamek tena wekî îterator were veguhastin, bê tomarkirin an jî destxistina `Vec`.

Hilbijartina havûza buferan bi ser vê yekê ye ka girêdan bi rastî dîtina bi birêvebirî bikar tîne. Programên ku tenê socketên asayî dipeyivin û digirin havûza driver naçin, programên ku tenê analîza protokola biçûk dikin jî arena mezin naçin. Du `OnceCell` dema çêkirinê derbasî bîrîna yekem digirin, `NetBufPool::new` bi xwe allokasyona stûkê nake, `NetCore::new` tenê yek `Rc` ji bo destpêka hevpar dide; encema şikestina `driver_pool` di cihê de nayê nivîsîn, da ku xeleta demkîrîyek havuzê ji bo hemî caran neçar neke. Havûza driverê ji hêla pelê ve bi hejmarê xalên sabit tê dayîn, havûza herêmî ji bo qatên mezinahiyê arena naskirî ye, armanc wan cuda ne, ji ber vê yê cuda nake.

arena dema zêdekirina trafikê mezin dibe, piştî dawîbûna zêdekirinê qatên vala hîn jî rûpelên naskirî digirin. Her core-ê xwedî ticka vegerandina bikêrker e, havuz tenê wekî `ReclaimHook` qeyd bike, xwedî timer an xula paşxaneyê nabe; granuliya çirkeyekê bes e ku bîra vala vegerîne, û vegerandina xwe bîst nabe. Vegerandin li ser bikêrker e ne li ser havuzê: destpêka valayîtiyê xwedî çavkaniya saetê ya hevpar e, havuz bi xwe timer naxe, û nakeve hewcedariya ku di xulek herikbar de be.

Deskriptora socketê tenê carekê dikare were qeydkirin, `Unbound` bi `adopt` a bikêrî sînora vê yekê di sîstema tiştan de dinivîse: destpêk bi nirxê tê veguhastin, piştî girtinê nirxa asayî tune ye. Rewşa havuzê ji bo core-î yek e, `!Send + !Sync` ya `NetBufPool` parvekirina navber-xulî dike xeleya kompilekirinê; navber-core tenê `Unbound` tê veguhastin, destpêka rawestokî ya ku ew digire `Send` e. Bi vê awayî hejmartina atomîk an qelibeyan nayê hewcedarîkirin, rastbûn bi xwedîtîtiyê ne bi elementên sînorkirinê tê gerdûnkirin.

## Detayên pîvandina lezgîniyê

${ ./bench/detail.md }
