# hio_net

Sameiginlegur grundvöllur hio-netfangaskilunnar. Hann leggur þær sameiginlegu hluti útsendingarbaka á sama vettli: staðbundna túlkun netfangslýsinga, efnahagslega stofnaða mímblæðipöla eftir kjarna, sýkkítvalkostauðbygging, og línulega sýkkítstafli sem enn ekki eru teknir við af nokkrum kjarna.

Gáttin er hönnuð í kringum einakjarna atburðaskróf. `NetCore<D>` heldur einum drifa og einni munnfallsgrófu, `Unbound<D>` táknar soketi sem er stillt en óskráð, og `ToSockAddr` túlkar aðeins töluleg netfang án nafnsvæðisleitar.

## Frammistaðamæling

${ ./bench.md }

## Kjarnaeiginleikar

- Núllskipting í netfangatúlkun: `to_sock_addr` og `first_sock_addr` í `ToSockAddr` túlka texta staðbundin í `SocketAddr` án nafnsvæðisskýringar. `SingleAddrIter` geymir niðurstöðuna á hlaðinu í `Option<SocketAddr>`, og `size_hint`, `count` og `ExactSizeIterator::len` eru öll leiðin í sama reið. Útfært er fyrir `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` og `&T`; ógildur texti skilar `NetError::InvalidAddr`, tómur upphafspunktur skilar `NetError::EmptyAddr`.
- Seigjölfærð munnfallsgrófa: `NetBufPool<D>` notar tvær `OnceCell` til að geyma drifugrofuna og staðbundna arena grófuna. `NetBufPool::new` og `NetCore::new` skipulagga aðeins tómum reitum án munnfallsaðskiptinga; `driver_pool` biður `NetDriver::buf_pool_new` um grófu við fyrstu köllun, árangursleysi er ekki geymt, næsta köllun reyndur aftur; `local_pool` skipulaggar grófuna með `BufPool::with_cfg` við fyrstu köllun. `alloc(size)` velur minnustu `SizeClass` sem rúmar `size`, `alloc_class(class)` tekur beint tiltekinn stærðarklassa.
- 1 Hz endurnotunarkrokur: Ef staðbundinn pöll er stofnaður þegar `hio_exec::CoreContext` er þegar virkt, skráist hann sem `ReclaimHook` í gegnum `hio_exec::try_register_reclaim`; þá hvorkir sekúnduloka keyrslunnar `on_reclaim` til að losa hliðlausa arena. `is_reclaim_registered` tilkynnar skráningarútkomur; ef umhverfið er ekki komið inn heldur pöllur óskráður, er hægt að stofna pöll áður en kvikunaráflogið hefst. `trim_idle_rss(now_ns)` vaktar samlíka endurnotunarskipting en pöll sem ekki er stofnaður verður ekki stofnaður vegna þess; `NetBufPool` afskráir krukann við afleiðslu.
- Línuleg sýkkítstafli: `Unbound<D>` umbýr `NetDriver::UnboundSock` og flytur hann í gildi milli træða; `adopt` eyðir stafli og kallar `NetDriver::sock_adopt` á markkjarnanum, sömu lýsari getur því ekki verið skráð tvisvar. `OwnedSock<D>` er eigandi skráðs stafs, geymir hann í `ManuallyDrop`, frjálseð samstillandi við afleiðslu; `close` og `into_parts` skipa staflið í gildi til fullkomningshermilds drifs eða annars umbúar. `SockOpt` er endurtekjanlegur uppbyggingar fyrir `SockCfg` og veitir `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` og `with_v6_only`; tveir af safngáttunum beita beint við `SockCfg`-uppfærslunum. `NetCore<D>` deilir drifi og pöli með tveimur `Rc`; `clone` eykur aðeins vísunartal.
- Lágur samfelmingur og engin tröðsamstilling: crate-ur, fyrir além `thiserror`, er eingöngu háð `hio_trait`, `hio_buf` og `hio_exec`, ekki `hio_sync`, `hio_dns` né safnaðir crate-ar. `NetBufPool` heldur `!Send + !Sync` með `PhantomData<*mut ()>`; `NetCore<D>` erfir sömu takmörkun með `Rc<NetBufPool<D>>` innan hans; milli træða er eingöngu eiginleiki `Unbound<D>` fluttur. Ástand innan pöls er skipulagt með `Rc`, `Cell` og `RefCell`, engin atómstefna né læs.

## Skrárskipan

- `src/lib.rs`: Mótskráningar, crate-skrá, heildars lints og crate-rót endurskráningar.
- `src/error.rs`: `NetError` misskothólf, `Result<T>` gervinafn og umbreyting í `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` og allar netfangagrunnaútfærslur.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` og `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` og `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, almennt `ReuniteError<R, W>`, og `forward_half!` og `split_io!` tvö makkí; lán og eiginleiki helmingar og les/skrifa trait-framkvæmdir fyrir TCP og UDS beita beint við þær.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` og `DEFAULT_BACKLOG`, sameiginlegt fyrir TCP og UDS lyftingaraðila. Rófslínulegt áflog lýkur aðeins við móttökuvilla, vinnsluvilla hafir aðeins sína eigin tengingu; `serve_with` sendir hverja vinnsluvilla til hermilds.
- `examples/net_base.rs`: Fullkomin sýning á netfangatúlkun, seigjölfærðri munnfallsgrófu og óbundnum soketum.

## Notkun og mótgögn

Eftirfarandi fullkomlu keyranlega dæmið samsvarar `examples/net_base.rs`:

```rust
//! Staðbundin túlkun sýkkítneta, lán mímblæðipóla sem stofnaðir eru efnahagstælt, og tika línulegan óbundinn sýkkítstafli á einum kjarna.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Túlkar texta- og gildiskildir, snertir ekki hóp.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Staðbundin túlkun textalýsinga: engin DNS-leit og engin miðstrengur. IPv4 og IPv6
  // línulýsingar eiga sameiginlega inngang.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Netfangsgildi og port eru þegar til staðar í minni, fylkisuppreifin umbýr það eingöngu í `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Stofnar tvo pöla við fyrstu notkun og tekur við óbundnum sýkkítstafli.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` umbýr ófrumstilltan pöll: báðir óttapöla eru enn ekki til, þannig að stofnan kjarnans
  // aðgreinir engin mímblæðiminni.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Arena-pöllur er stofnaður ekki fyrr en við fyrsta staðbúna lán. Þar sem kjarnaumhverfið er þegar virkt, skráir pöllur einnig
  // 1 Hz endurnotunarkrok.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` velur minnstu stórgreina sem rýmist inn óskaðri stærð.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Móttökupóllur drifs er stofnaður af bakanum við fyrsta lán og geymdur síðan; villa við stofnun verður ekki geymd.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Valfars er endurtekjanlegur uppbyggingar, umbýr sáttmála `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` er línulegur stafli: að taka við eyðir honum og skráir á núverandi kjarna, því sömu lýsari getur ekki verið
  // tekin við tvisvar.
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

## Hönnunarbakgrunnur

Staðallibrar `ToSocketAddrs` sendir texta í netnafsótt, getur aðgert og teppið, og bindur tölutúlkun og nafnótt á sama vettli. `hio_net` ber aðeins töluverð netföng: texta er staðbundið sent í `SocketAddr::parse`, netnafnstrengir eru látnir yfir í `hio_dns` í efri vettli. `ToSockAddr` samlægir með trait texta, `SocketAddr`, netfang- og portfylli og fylki o.s.frv.; safnaðarkóð þarf ekki að greina hvers kyns uppreif kallarinn gefur. `SingleAddrIter` gerir kleipt að returna einni niðurstöðu sem ítarar án þess að pukka eða aðgeta `Vec`.

Munnfallsgrófuskipulag fer eftir því hvort tengingin notar rekna móttöku. Forrit sem aðeins sendur og mótar venjuleg soket þarf ekki drifugróa, og forrit sem aðeins gerir lítil prótótskýring þarf ekki stórar arena. Tvær `OnceCell` biða skápnun þar til fyrsta lán, `NetBufPool::new` sjálft skilar engri heiðskiptingu, `NetCore::new` skiptir aðeins einn `Rc` fyrir sameiginlega höndl; `driver_pool` árangursleysi er ekki skráð í reit, til að forðast að augnabiksmyrkri geri grófuna varanlega óheimila. Drifugrófa er skipt í fastum blokkum af baki, staðbundna grófan tengir arena eftir stærðarklassa, notkun þeirra er ólík og þær hvatja ekki hvor aðra.

Arena vex við umferðarþrep og lausar blokkir haldum stýrasíðum eftir að umferðarþrepið hefur lokið. Hver kjarni hefur þegar endurheimtstakk keyrara, grófan þarf aðeins að skrá sig sem `ReclaimHook`, þarf ekki eigin klukku eða bakgrunnsþráð; einnar sekúndu finnleiki nægir til að hreinsa lausa minni og gerir ekki sjálfa endurheimtina að byrði. Endurheimt er tekin upp af keyrara ekki grófu: lausagreiðsla er með sameiginlegan tímaupphaf, grófan sjálf þarf ekki að halda klukku og þarf ekki að gera ráð fyrir að hún sé inni í keyrandi skróf.

Soketylísir getur aðeins skráð einu sinni, `Unbound` notar notarform `adopt` til að rita þessa takmarkan í tegundakerfið: höndl fært gildi, upphafsgildið er ekki lengar til eftir að tekin var. Grófastaða tilheygir einum kjarna, `!Send + !Sync` á `NetBufPool` gerir millithræða samnýtingu að týpkvilli; millikjarna fært aðeins `Unbound`, upprunalega höndl sem hún heldur er `Send`. Þannig eru engar atómu talningar eða lög, rétta er tryggt af eiginleiki ekki samstillingareiningum.

## Frammistaðamæling: nánari upplýsingar

${ ./bench/detail.md }
