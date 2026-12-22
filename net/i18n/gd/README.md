# hio_net

Bunait choitcheann staic lìonra hio. Cuiridh e na pàirtean a tha co-roinneil eadar earrannan cùil gluaisidh anns an aon ìre: briseadh-litreachan seòladairean an-àite, bàidh-bùird a' cruthachadh gu loidsireach air gach cearball, togailiche roghainnean seòcaid, is làimhsean seòcaid sreathach nach deach a ghabhail a-steach le cearball sam bith fhathast.

Tha an eadar-aghaidh air a dhealbhadh mu thimall lùb-tùis aon-chridhe. Tha `NetCore<D>` a' cumail dràibhear agus pool buffer, tha `Unbound<D>` a' ciallachadh socket air a cho-òrdachadh ach gun a bhith air a chlàradh, agus tha `ToSockAddr` a' parsadh seòladaichean àireamhach a-mhàin, gun sgrùdadh ainm-lìonra.

## Deuchainnean coileanaidh

${ ./bench.md }

## Prìomh fheartan

- Parseadh seòladh gun allocaidh: tha `to_sock_addr` is `first_sock_addr` de `ToSockAddr` a' parsadh teacsa san àite gu `SocketAddr`, gun parseadh ainm-lìonra. Tha `SingleAddrIter` a' cur an toraidh ann an `Option<SocketAddr>` air an stac, is tha `size_hint`, `count` is `ExactSizeIterator::len` uile a' togail bhon aon rath seo. Air an cur an gnìomh: `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` is `&T`; ma tha an teacsa mì-laghail thilleadh `NetError::InvalidAddr`, ma tha an tùs falamh thilleadh `NetError::EmptyAddr`.
- Pool buffer lùgh-mhodhail: tha `NetBufPool<D>` a' cleachdadh dà `OnceCell` gus pool dràibhear-stèidhichte agus pool arena ionadail a chumail fa leth. Tha `NetBufPool::new` is `NetCore::new` a' cruthachadh slaodan falamh a-mhàin, gun allocaidh buffer; air a' chiad ghairm a-mhàin a dh'fheuch `driver_pool` ri `NetDriver::buf_pool_new`, chan eil toradh meudachaidh air a chur ann am memorachadh, a' feuchadh a-rìrin air an ath ghairm; air a' chiad ghairm a-mhàin a chruthaich `local_pool` pool le `BufPool::with_cfg`. Tha `alloc(size)` a' taghadh an `SizeClass` as lugha a ghabhas `size`, is tha `alloc_class(class)` a' gabhail an clàsa-mheud sònraichte gu dìreach.
- Crogadh ath-tharraing 1 Hz: ma tha am bàidh ionadail ann an `hio_exec::CoreContext` mu thràth nuair a thèid a chruthachadh, clàraichidh e mar `ReclaimHook` tro `hio_exec::try_register_reclaim`, is gheibh an tick ath-tharraing gach diog aig an ruadhair `on_reclaim` air a ghairm gus an arena saor a sgaoileadh. Tha `is_reclaim_registered` a' toirt aithisg air toradh an t-clàraidh; nuair nach eil am bàidh ann an t-eisimeileachd, bidh e neo-chlàraichte, agus faodar a chruthachadh ro shiostaman toiseach. Bidh `trim_idle_rss(now_ns)` a' toirt a-steach a' chùis ath-tharraing aig an aon àite nuair a tha am bàidh ann mu thràth; chan eil bàidh nach deach a chruthachadh air a chruthachadh air an adhbhar seo; nuair a thèid `NetBufPool` a sgrios, thèid a' chrogadh a chur a-mach.
- Làimhsean seòcaid sreathach: tha `Unbound<D>` a' cuairteachadh `NetDriver::UnboundSock`, is a' gluasad mar luach eadar hreathan; bidh `adopt` a' caitheadh a' làimhs agus a' gairm `NetDriver::sock_adopt` air an cearball targaid, mar sin chan urrainn an aon mhìneachadh a bhith air a chlàradh dà uair. Tha `OwnedSock<D>` na dhèidheadair air làimhs clàraichte, a' cumail a' làimhs ann an `ManuallyDrop`, a' sgaoileadh gu co-thaobhach nuair a thèid a sgrios; bidh `close` is `into_parts` a' toirt a' làimhs mar luach gu cùl-tachartas crìochnachaidh an ruadhair no gu cuairt eile. Tha `SockOpt` na thogailiche a ghabhas a chopaig airson `SockCfg`, a' toirt seachad `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size`, is `with_v6_only`; tha dhà dhiubh a' cleachdadh còd `SockCfg` a-rèir. Bidh `NetCore<D>` a' roinn an ruadhair is am bàidh tro dhà `Rc`, is bidh `clone` a' cur ris an àireamh iomraidh a-mhàin.
- Còmhlachd ìosal is gun cho-aontaidh hreathan: chan eil an crate a' cleachdadh ach `thiserror` a bharrachd air `hio_trait`, `hio_buf`, is `hio_exec`; chan eil `hio_sync`, `hio_dns`, no cratean prothoid ag iarraidh. Bidh `NetBufPool` a' cleachdadh `PhantomData<*mut ()>` gus `!Send + !Sync` a chumail, is tha `NetCore<D>` a' foillseachd an aon cheàrnu tro `Rc<NetBufPool<D>>` a-muigh; air a' ghluasad eadar hreathan, chan eil ach còdarachd `Unbound<D>` gan gluasad. Tha staid a' bhaids air a chur ann le `Rc`, `Cell`, is `RefCell`, gun dhòighean atomach no cuibheanan.

## Cuspair na failean

- `src/lib.rs`: an comharrachadh moduill, docaighean ìre-crate, cunnradaichean lint cruinneach is ath-dhùileachadh freumh an crate.
- `src/error.rs`: na bogaichean meudachaidh `NetError`, an t-àilean `Result<T>` is an tionndadh gu `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` is gach cur an gnìomh tùs seòladh.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` is `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>`, is `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, `ReuniteError<R, W>` coitcheann, is na dà mhaic `forward_half!` is `split_io!`; bidh na leth-phàirtean còdarachd/guilean TCP is UDS agus na cruthan-àichead leughadh/sgrìobhadh gan cleachdadh a-rèir.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent`, is `DEFAULT_BACKLOG`, a tha coitcheann do lìstnearan TCP is UDS. Bidh an cuairt sreathach a' crìochnachadh nuair a thathar a' còmhrag air bruidheadh a-mhàin; bidh bruidheadh a' chom-pàirtiche a' buaidh ach an ceangail aca fhèin; bidh `serve_with` a' toirt gach bruidheadh chom-pàirtiche gu cùl-tachartas.
- `examples/net_base.rs`: sealladh slàn de parseadh seòladh, pool buffer lùgh-mhodhail is socket neo-chèangailte.

## Cleachdadh is eadar-aghaidhean

Tha an eisimpleir slàn a ghabhas a ruith gu h-ìseal a leanas a' freagairt ri `examples/net_base.rs`:

```rust
//! Briseadh seòladh seòcaid an-àite, a' gabhail bàidh-bùird a chaidh a chruthachadh gu loidsireach, is a' gabhail a-steach làimhs seòcaid sreathach neo-chuingichte air aon cearball.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Briseadh teacsa is foinsichean luach, gun an t-acras a bhuain.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Briseadh litreachan teacsa an-àite: chan eil fios ag earrann DNS, chan eil e ag obair gu h-eadar-mhearach. IPv4 is IPv6
  // litreachan a' cleachdadh an aon bheulaibh.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Tha luach seòladaire is port ann ann am cuimhne mu thràth; chan eil tùbhan a' toirt a-mach ach cuairteachadh gu `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Cruthaich dhà bhàidh air a' chiad chleachdadh, is gabhail a-steach seòcaid neo-chuingichte.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // Tha `NetCore::new` a' cuairteachadh bàidh neo-thòisichte: chan eil na dhà bhàidh cùil ann fhathast, mar sin chan eil an kernel
  // a' sgaradh stòras bùird sam bith.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Chan eil bàidh arena air a chruthachadh ach air a' chiad chleachdadh ionadail. Leis gu bheil sinn ann an co-theacsa kernel ann mu thràth, clàraichidh am bàidh
  // a chrogadh ath-tharraing 1 Hz cuideachd.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // Bidh `alloc` a' taghadh an t-seòrsa-meud as lugha a ghabhas an meud a thathar a' faighneachd a chumail.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Bidh am bàidh gabhail a tha an ruadhar a' cleachdadh air a chruthachadh le cùis gluaisidh air a' chiad chleachdadh, agus air a chumail às deidh sin; chan eil toradh meadhachd cruthachaidh air a chumail.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Tha na roghainnean nan togailiche a ghabhas a chopaig, a' cuairteachadh `SockCfg` a' ghnìomh.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // Tha `Unbound` na làimh sreathach: bidh gabhail a-steach a' caitheadh is a' clàradh e air an cearball a tha ann, mar sin chan eil an aon mhìneachadh
  // gabhail a-steach dà uair faoide.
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

## Cùl-raon an dealbhaidh

Bidh `ToSocketAddrs` aig a' leabharlann stannardach a' toirt teacsa gu briseadh ainm-loidhne, a dh'fhaodas sgairteadh no cumail, is a' ceangal briseadh-àireamhach is briseadh-ainm air aon shlighe. Chan eil `hio_net` ach a' toirt seachad seòlaidhean àireamhach: bidh teacsa air a bhriseadh an-àite le `SocketAddr::parse`, is fàgaidh sreangan ainm-loidhne airson `hio_dns` san ìre os cionn. Tha `ToSockAddr` a' cleachdadh trait gus teacsa, `SocketAddr`, tùbhan seòladaire is port, is arrayan a chur an aon chruth; chan fheum còd prothoid aithne a dhèanamh air an seòrsa a thug an t-èisteachdair. Tha `SingleAddrIter` a' ceadachadh toradha aonair a bheir a-mach mar iterator, gun a bhith a' cuairteachadh no `Vec` a sgairteadh.

Tha taghadh pool buffer an urra ri a bheil ceangal a' cleachdadh faighinn-stèidhichte gu tur. Prògram a bhios a' cur is a' faighinn socket àbhaisteach a-mhàin chan eil feum air pool dràibhear, is prògram a bhios a' dèanamh parseadh pròtacaid beag a-mhàin chan eil feum air arena mòr. Tha dà `OnceCell` a' cur an t-sealladh cruthachaidh air a' chiad fhaighne; chan eil `NetBufPool::new` a' cruthachadh allocaidh stàca fhèin, is tha `NetCore::new` a' toirt a-mach aon `Rc` airson an dealain choitcheann a-mhàin; chan eil toradh meudachaidh `driver_pool` air a sgrìobhadh don slaod, gus seachain mearachd fada a dhèanamh a' pool mì-ruigsinneach gu bràth. Tha an pool dràibhear air a thairg le cùl-taobh le àireamh chionn stèidhichte, is tha an pool ionadail a' mapadh arena le clàsan-mheud; tha eaconnan eadar-dhealaichte aca, mar sin chan eil am fear eile a' toirt a-steach.

Tha arena a' leudachadh nuair a tha brùthadh trafaid ann, is tha blocaichean saora fhathast a' gabhail duilleagan-mapa às deidh an brùthaid. Tha gach cridhe mu thràt le tick ath-ghhabhail an lìonadair; chan fheum ach a chlàradh an pool mar `ReclaimHook`, gun timer fhèin no snàithlean cùil; tha mion-àireamh aon-dhiog gu leòr airson cuimhne saor a ath-ghhabhail, gun a bhith a' dèanamh ath-ghhabhail fhèin na bhlàths. Tha ath-ghhacadh air a chur san lìonadair, chan ann sa pool: tha tùs uair aonadach aig sgrùdadh saorachaidh, chan eil feum air an pool timer a chumail, is chan fheum e a bhith a' gabhail gu bheil e ann an lùb-tùis a tha a' ruith.

Chan urrainn dìsghribear socket a chlàradh ach aon uair; tha `Unbound` a' cleachdadh `adopt` siubhlachaidh gus an cunnradh seo a sgrìobhadh sa chriostal-ghnè: tha dealanan air an cur air luach, is às deidh gabhail a-ghàirdeachd chan eil an luach tùs ann tuilleadh. Tha staid pool a' buntainn ri aon chridhe; tha `!Send + !Sync` de `NetBufPool` a' dèanamh roinn thar snàithleanan meudachadh co-dhèanamh; thar chridhe chan eil ach seilbhachd `Unbound` air a ghluasad, is tha an dealan tùs a tha a' cumail ann a' cur an gnìomh `Send`. Mar sin gun fheum air àireamh-atomach no luag, is tha ceartachd air a ghearradh le seilbh, chan e le prìomhan sioncronachaidh.

## Mion-fhiosrachadh deuchainnean coileanaidh

${ ./bench/detail.md }
