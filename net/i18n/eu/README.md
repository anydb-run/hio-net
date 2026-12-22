# hio_net

hio sare-stakaren oinarri komuna da. Garraio-backend guztien artean partekatutako zatiak maila berean kokatzen ditu: helbide-literalen tokiko analisatzea, nukleo bakoitzeko beharraz sortutako buffer-pilak, socket aukera-ehurgailua, eta oraindik nuklorik ez du hartutako socket linealen manudunak.

Interfazeak nukleo baten ziklo-gertaera baten inguruan diseinatuta daude. `NetCore<D>` kontrolatzaile bat eta bufere-toki bat ditu, `Unbound<D>` konfiguratua baina ezregistroztatutako socket bat adierazten du, eta `ToSockAddr` zenbaki-helbideak soilik lerratzen ditu, domeinu-bilaketa egin gabe.

## Prestazio-ebaluaketa

${ ./bench.md }

## Ezaugarri nagusiak

- Zenbaki-helbiden lerrota banakarpenik gabe: `ToSockAddr`-ren `to_sock_addr` eta `first_sock_addr` testua tokiko `SocketAddr` gisa lerratzen dute, domeinu-lerrota egin gabe. `SingleAddrIter` emaitza stackeko `Option<SocketAddr>` batean gordetzen du, eta `size_hint`, `count` eta `ExactSizeIterator::len` denak eremu horretik eratorri dira. `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` eta `&T`-rako inplementazioak daude; testu baliogabeak `NetError::InvalidAddr` itzultzen du, iturria hutsa bada `NetError::EmptyAddr`.
- Atzeratutako bufere-tokia: `NetBufPool<D>` bi `OnceCell` erabiltzen ditu kontrolatzailearen tokiko tokia eta tokiko arena-tokia bereizi eta gordetzeko. `NetBufPool::new` eta `NetCore::new` huts slotak soilik sortzen dituzte, buferek ez; `driver_pool` lehen deialdian `NetDriver::buf_pool_new`-eri eskatu orduan, porrota ez da kaxetuan gordetzen, hurrengo deialdian berriro saiakera egiten du; `local_pool` lehen deialdian `BufPool::with_cfg`-rek tokia sortzen du. `alloc(size)` `size` kontena dezakeen txiki `SizeClass` aukeratu egiten du, eta `alloc_class(class)` zuzenean emandako tamaina-klasea hartzen du.
- 1 Hz berreskuratze-hooka: pila lokalak sortzean `hio_exec::CoreContext` barruan badago, `hio_exec::try_register_reclaim` bidez `ReclaimHook` gisa erregistratzen da, eta exekutzailearen segundo-ko berreskuratze tick-ak gero `on_reclaim` deitu eta arena libreak askatzen ditu. `is_reclaim_registered` erregistro-emaitza ematen du; testuinguruan sartu gabean pila erregistragabe mantentzen da, eta abiarazte-zikloaren aurretzen pila eraikiz gero, ez da erregistratzen. `trim_idle_rss(now_ns)` pila badago, berreskuratze-prozesu bera eskuz abiarazten du; sortu gabeko pila ez da horretarako sortzen; `NetBufPool` desegitean hooka deserregistratzen da.
- Socket linealen manudunak: `Unbound<D>` `NetDriver::UnboundSock` zapaltzen du, balioz hili zehar mugitzen da; `adopt` manuduna kontsumitu eta helburu-nuklean `NetDriver::sock_adopt` deitzen du, deskribatzaile bera beraz ezin da bi aldiz erregistratu. `OwnedSock<D>` erregistratutako manudunaren jabea da, manuduna `ManuallyDrop`-en gordetzen du, desegitean sinkronoki askatzen du; `close` eta `into_parts` manuduna balioz gidatzailearen osagarri-callbackari edo beste zapaltzaile batera ematen diote. `SockOpt` `SockCfg`-ren kopiatu daitekeen ehurgailua da, `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` eta `with_v6_only` eskaintzen ditu; bien artean bi metodo masibok `SockCfg`-ren inplementazioa zuzenean berrabiltzen dute. `NetCore<D>` gidatzailea eta pilak `Rc` bi bidez partekatzen ditu, `clone` erreferentzia-kontagailua soilik handitzen du.
- Lotura baxua eta hili-sinkronizaziorik gabe: crate-ak `thiserror`-ren gainetik `hio_trait`, `hio_buf` eta `hio_exec`-en gainean soilik dependetzen du, `hio_sync`, `hio_dns` edo protokolo crate-engan ez du dependetzen. `NetBufPool`-ek `PhantomData<*mut ()>` erabiltzen du `!Send + !Sync` mantentzeko, `NetCore<D>` barneko `Rc<NetBufPool<D>>` bidez murrizketa bera jasotzen du; hili zehar `Unbound<D>`-ren jabetza soilik mugitzen da. Pila barruko egoera `Rc`, `Cell` eta `RefCell` bidez antolatzen da; instrukzio atomikorik ezta blokeorik ez.

## Fitxategi-banaketa

- `src/lib.rs`: modulu-deklarazioak, crate-mailako dokumentazioa, globall lint murrizketa eta crate erroren berriro esportak.
- `src/error.rs`: `NetError`-ren porrota adarreak, `Result<T>` aliasa eta `std::io::Error`-ra bihurketa.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` eta helbide-iturri guztien inplementazioak.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` eta `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` eta `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, orokor `ReuniteError<R, W>`, eta `forward_half!`, `split_io!` makro bi; TCP eta UDS-ren mailekua/jabetza erdiak eta irakurketa/idazketa trait inplementazioak makro horiek berrabiltzen dituzte.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` eta `DEFAULT_BACKLOG`, TCP eta UDS entzuleek partekatzen dutenak. Zirikulu serialeak hartzeak huts egin badu soilik amaitzen du; prozesatzailearen hutsa bere konexioa baino ez du eragiten; `serve_with` prozesatzailearen huts bakoitza callback-ari ematen dio.
- `examples/net_base.rs`: helbide-lerrota, atzeratutako bufere-tokia eta lotu gabeko socketen adibide osatu bat.

## Erabilera eta interfazea

Hona hemen `examples/net_base.rs`-ekin bat datorren adibide osatu eta egin daitekeena:

```rust
//! Tokian analisatu socket-helbideak, beharraz sortutako pila-bufferak mailekatu, eta nukleu bakarran socket lineal ez-hartuak hartzeko.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Testua eta balio-iturriak analisatu, heap-a ukitu gabe.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Testu-literalak tokian analizatzen dira: ez da DNS bilaketa egiten, ezta bitarteko kate sortzen. IPv4 eta IPv6
  // literalak sarrera bera partekatzen dute.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Helbide-balioa eta porta memoriaan badira, meta-iturriak ba `SocketAddr`-en zapaltzen du soilik.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Lehen erabileran pila bi sortu eta socket ez-hartu bat hartzeko.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` hasi gabeko pila bat zapaltzen du: bi pila babesleak oraindik ez dira, beraz nukleoa eraikitzean
  // ez da buffer-biltegirik banatzen.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Lehen maileketa lokalean sortzen da arena pila. Orduan nukleu-testuinguru barruan egonik, pila gainera erregistratzen du
  // bere 1 Hz berreskuratze-hooka.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` eskaera-tamainari egokiena den tamaina-klase txikiena aukeratzen du.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Gidatzailearen kudeatutako jasotze-pila atera-bidea lehen mailekatan sortzen du, eta gero cachean gordetzen du; sortzeko huts-emaitzak ez dira cacheatzen.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Aukerak kopiatu daitekeen ehurgailua dira, kontratuko `SockCfg` zapaltzen dutena.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` socket linealen manuduna da: hartzeko orduan kontsumitzen da eta nukleu unean erregistratzen da, beraz deskribatzaile bera ezin da
  // bi aldiz hartu.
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

## Diseinu-oinarrizko testuingurua

Std-kako `ToSocketAddrs` testua domeno-izendapenari ematen dio, banatu dezake, blokeatu dezake, eta zenbaki-analisia eta izen-analisia bide berean lotzen ditu. `hio_net` zenbaki-helbideak baino ez ditu kudeatzen: testua tokian `SocketAddr::parse`-i ematen zaio, eta domeinu-kateak goiko mailako `hio_dns`-i uzten zaizkio. `ToSockAddr` trait bidez testua, `SocketAddr`, helbide-eta-portu metak eta matrizeak itoklde gisa batzen ditu, protokolo-kodeak deitzaileak zein eman duen bereizi beharrik ez du; `SingleAddrIter` emaitza bakarra ere iteratzaile-forman itzultzeko uzten du, kaxatuz gabe edo `Vec` banatzen gabe.

Bufere-tokiaren aukerak konektioek erabat jasangarri jasotzen duten ala ez ardatzen du. Socket arruntak bidaltzen eta jasotzen dituzten programen ez dute kontrolatzaile-tokia behar, eta protokolo-lerrota txikiak egiten dituztenek ere ez dute arena handiak behar. Bi `OnceCell`-ek sortze-unea lehen erabilera-ra atzeratzen dute, `NetBufPool::new`-k berberik ez du banakarpenik sortzen, eta `NetCore::new`-k partekatutako eskaini baterako `Rc` bat soilik banatzen du; `driver_pool`-ren porrota ez da slotera idazten, aldi bereko akats batek tokia etengabe erabilgarri ez ezartzeko. Kontrolatzaile-tokia atzekoak bloke finkoetan banatzen du, eta tokiko tokia tamaina-klausetara arena maletzen du; biek helburu desberdinak dituzte, beraz elkarren eragiten ez dute.

Arena traffic-pikartu batean handitzen da, pikartua amaitu ondoren hutsak blokeak oraindik orri-mapatuta daude. Nukleo bakoitzak exekutzailearen berreskuratze-tick-a du, tokia soilik `ReclaimHook` gisa erregistratu behar da, kronometro berezia edo atzeko hiri-beharkik ez; segundoko granularitatea hutsaren memori-a berreskuratzera nahikoa da, eta berreskuratzeak bera ez da karga bihurtzen. Berreskuratzea exekutzaileari lotzen zaio, tokiar ez: hutsaren xedapena erloju-iturri batzua du, eta tokia bera ez du kronometerik behar, ez du bere burua ziklo martxan dagoelako suposatzen behar.

Socket deskribatzailea behin soilik erregistratu daiteke, `Unbound`-k kontsumo-estilo `adopt`-rek murrizketa hori sistematikara idazten du: eskainia balioz pasatzen da, onartu ondoren balio jatorria ez da geratzen. Tokiko egoera nukleo batera dagokio, `NetBufPool`-en `!Send + !Sync` hiri-hiri partekatzea konpilazio-akatsa bihurtzen du; nukleo-hiriko mugimendua `Unbound` soilik da, eta jasangarri duen jatorrizko eskainia `Send` da. Horrela atomiko-zenbaketa edo segururik beharrik ez, zuzentasuna jabetzak eta sinkronizazio-primitibek ez dakar.

## Prestazio-ebaluaketa xehetasunak

${ ./bench/detail.md }
