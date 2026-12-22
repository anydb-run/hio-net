# hio_net

La komuna fundamento de la hio reta stako. Ĝi metas la partojn komune uzatajn de la diversaj transdonoj-fonoj en la saman nivelon: lokan rezolvadon de adres-literaloj, tufaro-pulojn laze kreatajn laŭ nukleo, konstruilon de soketaj opcioj, kaj lineajn soketajn manipulojn, kiujn ankoraŭ neniu nukleo prenis.

La interfacoj estas desegnitaj ĉirkaŭ unukerna evento-ciklo. `NetCore<D>` tenas unu ŝofilon kaj unu buferpingon; `Unbound<D>` esprimas konfiguritan sed ne registritan soketon; `ToSockAddr` analizas nur numerajn adresojn, sen domajna enketado.

## Presta-taksado

${ ./bench.md }

## Esencaj trajtoj

- Nula-alcia adresa analizo: `to_sock_addr` kaj `first_sock_addr` de `ToSockAddr` transformas tekston surloke al `SocketAddr`, sen domajna analizo. `SingleAddrIter` konservas la rezulton en `Option<SocketAddr>` sur la stako; `size_hint`, `count` kaj `ExactSizeIterator::len` ĉiuj derivas el tiu unu kampo. Plenigitaj por `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` kaj `&T`; nevalida teksto donas `NetError::InvalidAddr`, malplena fonto donas `NetError::EmptyAddr`.
- Pigra buferpingo: `NetBufPool<D>` uzas du `OnceCell`-ojn por respektive konservi ŝofilan prizorgitan pingon kaj lokecan arenon. `NetBufPool::new` kaj `NetCore::new` kreas nur malplenajn lokojn, sen bufera alokio; `driver_pool` petas de `NetDriver::buf_pool_new` nur ĉe la unua voko — fiaskoj ne kaŝmemorumiĝas, kaj la sekva voko denove provas; `local_pool` kreas la pingon per `BufPool::with_cfg` nur ĉe la unua voko. `alloc(size)` elektas la plej malgrandan `SizeClass` kapablan enhavi `size`; `alloc_class(class)` rekte prenas la specitan grandeklason.
- 1 Hz rekupera hokio: la loka pulo, se ĉe kreo jam eniris `hio_exec::CoreContext`, registriĝos kiel `ReclaimHook` tra `hio_exec::try_register_reclaim`; la sekala rekupero-tako de la plenumilo poste vokas `on_reclaim` por liberigi la idle arenojn. `is_reclaim_registered` raportas la rezulton de registado; kiam ne eniris la kuntekston, la pulo restas neregistrita, do oni povas unue krei la pulon antaŭ la lanĉa cirklo. `trim_idle_rss(now_ns)` mane aktivigas la saman rekuperan procezon kiam la pulo jam ekzistas; ne kreita pulo ne estas do kreita. `NetBufPool` malregistras la hokion dum sia destruo.
- Linea soketa manipulo: `Unbound<D>` enkapsulas `NetDriver::UnboundSock` kaj moviĝas laŭ valoro trans fadenoj; `adopt` konsumas la manipulon kaj vokas `NetDriver::sock_adopt` sur la celo-nukleo, do la sama priskribo ne eblas registri dufoje. `OwnedSock<D>` estas la posedanto de registrita manipulo; ĝi konservas la manipulon en `ManuallyDrop` kaj simultane liberigas ĝin dum destruo, dum `close` kaj `into_parts` transdonas la manipulon laŭ valoro al la plenuma reaktivo de la movilo aŭ al alia enkapsulilo. `SockOpt` estas kopiebla konstruilo de `SockCfg`, kiu oferis `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` kaj `with_v6_only`; du el ili reuzas la `SockCfg`-realizaĵon por kolektaj agordmetodoj. `NetCore<D>` komumas la movilon kaj la pulon per du `Rc`; `clone` nur pligrandigas la referenc-numbron.
- Malalta koplekseco kaj sen fadene sinkronigo: la crate, krom `thiserror`, dependas nur de `hio_trait`, `hio_buf` kaj `hio_exec`, ne de `hio_sync`, `hio_dns` aŭ protokolaj crateoj. `NetBufPool` per `PhantomData<*mut ()>` restas `!Send + !Sync`; `NetCore<D>` heredas la saman limon tra la `Rc<NetBufPool<D>>` enhavita en ĝi; trans fadenoj moviĝas nur la posedo de `Unbound<D>`. La stato en la pulo organiziĝas per `Rc`, `Cell` kaj `RefCell`, sen atomaj instrukcioj kaj ŝlosiloj.

## Dosier-aranĝo

- `src/lib.rs`: modulaj deklaroj, paketa nivela dokumentado, globalaj lint-limoj kaj retadoj de la paketa radiko.
- `src/error.rs`: malsukcesaj branĉoj de `NetError`, `Result<T>`-aliaĵo kaj konverso al `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` kaj ĉiuj adresa fonta plenigoj.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` kaj `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` kaj `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, la ĝenerala `ReuniteError<R, W>`, kaj la du makroj `forward_half!` kaj `split_io!`; la pruntaj/posedaj duonoj kaj la legado-skrivado trait-realizaĵoj de TCP kaj UDS reuziĝas de ili.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` kaj `DEFAULT_BACKLOG`, komune uzataj de TCP kaj UDS aŭskultiloj. La seria cirklo finiĝas nur kiam akcepto fiaskas; procesilo-fiasko influas nur sian propran konekton; `serve_with` transdonas ĉiun procesilo-fiaskon al la reaktivo.
- `examples/net_base.rs`: kompleta demonstrado de adresa analizo, pigra buferpingo kaj nebinditaj soketoj.

## Uzo kaj interfaĉo

Jena kompleta, enebla ekzemplo korespondas al `examples/net_base.rs`:

```rust
//! Loke rezolvi soketajn adresojn, prunti laze kreitajn pulajn tufarojn, kaj preni linean nebinditan soketon sur unu nukleo.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Rezolvi tekstajn kaj valorajn fontojn, ne tuŝante la gruon.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Tekstaj literaloj loke rezolviĝas: neniu DNS-kveto, neniu mezula ŝnuro. IPv4 kaj IPv6
  // literaloj komumas la saman enirejon.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Adresa valoro kaj porto jam ekzistas en memoro; la tupla fonto nur enkapsulas ĝin kiel `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Ĉe unua uzo krei du pulojn kaj preni unu nebinditan soketon.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` enkapsulas neinitialigitan pulon: ambaŭ rezervaj puloj ankoraŭ ne ekzistas, do la konstruo de la kerno
  // ne asignas ian tufaran stokejon.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // La unua loka prunto kreas la areno-pulon. Ĉar ni jam estas en la enira kerna kunteksto, la pulo ankaŭ registros
  // sian 1 Hz rekuperan hokion.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` elektas la plej malgrandan grandklason, kiu povas enhavi la petitan grandecon.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // La movila prizorgata ricevopulo kreiĝas de la fono ĉe la unua prunto kaj poste kashas; fiaskoj de kredo ne kashas.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // La opcioj estas kopiebla konstruilo, enkapsulanta la kontraktan `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` estas linea manipulo: preno konsumas ĝin kaj registras ĝin al la nuna nukleo, do la sama priskribo ne povas
  // preni dufoje.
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

## Dezajna fono

La `ToSocketAddrs` de la norma biblioteko transdonas tekston al domena rezolvo, kio povas asigni aŭ bloki, kaj ligas numeran rezolvadon kaj noman rezolvadon sur la sama vojo. `hio_net` prizorgas nur numerajn adresojn: tekston oni loke transdonas al `SocketAddr::parse`, domenan ŝnuron oni lasas al la supera `hio_dns`. `ToSockAddr` per trait unuigas tekstajn, `SocketAddr`-ajn, adres-portajn tuplojn kaj arajn fontojn; la protokola kodo ne bezonas distingi, kion la vokanto donis; `SingleAddrIter` eblas al singulara rezulto reveni en iterilo-formo sen skatuli aŭ asigni `Vec`.

La elekto de buferpingo dependas de ĉu la konekto vere uzas prizorgitan ricevadon. Programoj kiuj nur sendas kaj ricevas per normalaj soketoj ne bezonas ŝofilan pingon; programoj kiuj faras nur malmulte da protokola analizo ne bezonas grandan arenon. Du `OnceCell`-oj postenigas la kreon ĝis la unua preno; `NetBufPool::new` mem ne generas stakan alocion; `NetCore::new` alokas nur unu `Rc` por la komparta manĝo; malsukceso de `driver_pool` ne skribiĝas al la loko, evitinte ke unu paŭda eraro lasu la pingon por ĉiam nedispona. La ŝofila pingo estas allokita de la malantaŭo laŭ fiksita blokquantumo; la lokeca pingo mapas arenon laŭ grandeklasoj; iliaj uzoj malsamas, do ili ne reciproke trigas.

La areno vastiĝas dum trafika piko; post la piko la laŭzaj blokoj plu okupas mapitajn paĝojn. Ĉiu kerno jam havas ekzektilan rekvigan takton; la pingo nur registras sin kiel `ReclaimHook`, sen propra horloĝilo aŭ fona fadeno; unu-sekunda granuleco sufiĉas por rekovi laŭzon memoron kaj ne faras la rekvivan mem ŝarĝon. La rekvigo pendetas ĉe la ekzektilo, ne ĉe la pingo: la laŭzo-juĝo havas unuecan horloĝfonton; la pingo mem ne devas teni horloĝilon, ne devas supozi sin ene de iu rulumanta ciklo.

Soketa priskribilo registriĝu nur unufoje; `Unbound` metas tiun limon en la tiposistemon per konsumo-baza `adopt`: la manĝo transiras per valoro, kaj post preno la originalo ne plu ekzistas. La stato de la pingo apartenas al unu kerno; `!Send + !Sync` de `NetBufPool` faras transfadenan kompartadon kompildan eraron; interkernene moveblas nur `Unbound`, kies tenata originala manĝo estas `Send`. Tiele ne bezonas atoma nombro aŭ ŝlosilo; ĝusteco garantatas per posedaĵo, ne per sinkronigaj bazprimitivoj.

## Detaloj de la presta-taksado

${ ./bench/detail.md }
