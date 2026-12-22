# hio_net

Die gemeenskaplike fondament van die hio-netwerkstapel. Dit plaas die gedeeltes wat deur die verskillende transport-agterkante gedeel word, op dieselfde vlak: in-plaas-ontleding van adreslitterale, per-kern lui aangemaakte bufferpoele, sokkieopsie-bouers, en lineêre sokkie-handvatsels wat nog deur geen kern oorgeneem is nie.

Die interfac is ontwerp rondom 'n enkelkern-gebeurtenissiklus. `NetCore<D>` hou 'n drywer en 'n bufferpoel, `Unbound<D>` stel 'n opgestelde maar ongeneamde sokkiet voor, en `ToSockAddr` ontsyfer slegs numeriese adresse sonder domeinnaam-navrawe.

## Porseveringstesting

${ ./bench.md }

## Kernkenmerke

- Nul-toewysing adres-ontsyfering: `to_sock_addr` en `first_sock_addr` van `ToSockAddr` ontsyfer teks in-plaas na `SocketAddr`, sonder domeinnaam-ontsyfering. `SingleAddrIter` stoor die resultaat in 'n `Option<SocketAddr>` op die stak; `size_hint`, `count` en `ExactSizeIterator::len` word almal uit hierdie een veld afgelei. Geïmplementeer vir `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` en `&T`; ongeldige teks gee `NetError::InvalidAddr` terug, 'n leë bron gee `NetError::EmptyAddr` terug.
- Lui bufferpoel: `NetBufPool<D>` gebruik twee `OnceCell`s om die drywer-gebestuurde poel en die plaaslike arena-poel te stoor. `NetBufPool::new` en `NetCore::new` skep slegs leë skakels sonder buffer-toewysing; `driver_pool` vra slegs by die eerste aanroep aan `NetDriver::buf_pool_new` – mislukkinge word nie geredenietou, die volgende aanroep probeer weer; `local_pool` skep die poel by die eerste aanroep met `BufPool::with_cfg`. `alloc(size)` kies die kleinste `SizeClass` wat `size` kan huisves, en `alloc_class(class)` haal die spesifieke grootteklas direk.
- 1 Hz-herwinningshuik: As die plaaslike poel tydens aanmaak reeds binne `hio_exec::CoreContext` is, word dit via `hio_exec::try_register_reclaim` geregistreer as `ReclaimHook`; die uitvoerder se per-sek herwinnings-tik roep daarna `on_reclaim` aan om vrye arenas te ontslaan. `is_reclaim_registered` rapporteer die registrasietuiste; as die konteks nie betree is nie, bly die poel ongereistreer, en die poel kan voor die opstartlus aangemaak word. `trim_idle_rss(now_ns)` doen 'n handmatige trigger van dieselfde herwinningsvloei as die poel reeds bestaan; 'n poel wat nie aangemaak is nie, word nie daardeur aangemaak nie; `NetBufPool` ontregistreer die huik tydens dekonstruksie.
- Lineêre sokkie-handvatsels: `Unbound<D>` omsluit `NetDriver::UnboundSock` en word per-waarde oor draadvattings verskuif; `adopt` verbruik die handvat en roep op die teikenkern `NetDriver::sock_adopt` aan, sodat dieselfde deskriptor nie tweemaal geregistreer kan word nie. `OwnedSock<D>` is die besitter van 'n geregistreerde handvat, bewaar die handvat in `ManuallyDrop` en stel dit sinchronies vry tydens dekonstruksie; `close` en `into_parts` hand die handvat per-waarde oor aan die dryf se voltooi-terugoproep of 'n ander omsluiting. `SockOpt` is 'n kopieerbare bouer vir `SockCfg` en bied `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` en `with_v6_only`; twee van die groepsinstellingsmetodes hergebruik die `SockCfg`-implementasie direk. `NetCore<D>` deel die dryf en die poel deur twee `Rc`-instansies, en `clone` verhoog slegs die verwysingstelling.
- Lae koppelvlak en geen draadvatting-sinchronisasie nie: die crate hang, behalwe `thiserror`, slegs af van `hio_trait`, `hio_buf` en `hio_exec`, nie van `hio_sync`, `hio_dns` of protokolle-crate nie. `NetBufPool` gebruik `PhantomData<*mut ()>` om `!Send + !Sync` te handhaaf, en `NetCore<D>` erf dieselfde beperking via die ingeslote `Rc<NetBufPool<D>>`; oor draadvattings word slegs die eienaarskap van `Unbound<D>` verskuif. Die poel-toestand word georganiseer deur `Rc`, `Cell` en `RefCell`, sonder atomiese instruksies en slote.

## Lêer-uitleg

- `src/lib.rs`: Moduulverklarings, crate-vlak dokumentasie, globale lint-beperkings en crate-woortel herbegs.
- `src/error.rs`: Mislukkingstakke van `NetError`, die `Result<T>`-alias en omsetting na `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` en alle adresbronne-implementasies.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` en `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` en `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, algemene `ReuniteError<R, W>`, asook die twee makros `forward_half!` en `split_io!`; die leen/eienaarskap-halfdele en lees-skrif-trait-implementasies vir TCP en UDS word deur hulle hergebruik.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` en `DEFAULT_BACKLOG`, gemeenskaplik vir TCP- en UDS-luisteraars. Die seriële lus eindig slegs by 'n aanvaarding-mislukking; 'n verwerker-mislukking beïnvloed slegs sy eie verbindings; `serve_with` hand elke verwerker-mislukking oor aan die terugoproep.
- `examples/net_base.rs`: Volledige demotranskripsie van adres-ontsyfering, lui bufferpoele en ongebondde sokkiet.

## Gebruik en koppelvlak

Die volgende volledig uitvoerbare voorbeeld stem ooreen met `examples/net_base.rs`:

```rust
//! Ontleed sokkie-adresse op die plek, leen lui aangemaakte pool-buffers, en neem op 'n enkele kern 'n lineêre ongebonde sokkie oor.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Ontleed teks- en waardebronne, raak nie die stapel nie.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Teks-litterale word op die plek ontleed: geen DNS-navrae nie, en geen tussenstringe nie. IPv4 en IPv6
  // litterale deel dieselfde ingangspunt.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Die adreswaarde plus poort bestaan reeds in geheue; die tupel-bron omsluit dit slegs na `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Skep twee poele by eerste gebruik en neem 'n ongebonde sokkie oor.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` omsluit 'n nie-geïnisialiseerde poel: beide oorspoel-poele bestaan nog nie, dus skep konstruksie van die kern
  // nie enige buffer-opslag nie.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Eerstelike plaaslike leen skep die arena-pool. Aangesien dit binne 'n betree kernkonteks is, registreer die pool ook sy
  // 1 Hz-herwinningshuik.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` kies die kleinste grootheidklas wat die versoekgrootte kan akkommodeer.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Die dryf-geherstelde ontvangpoel word deur die agterkant by eerste leen geskep en daarna gedenkiesbord; 'n skepping-faal word nie gedenkiesbord nie.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Opsies is 'n kopieerbare bouer, wat die kontrak se `SockCfg` omsluit.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` is 'n lineêre handvat: oorname verbruik dit en registreer dit op die huidige kern, dus kan dieselfde deskriptor nie
  // twee keer oorgeneem word nie.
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

## Ontwerpagtergrond

Die standaardbibliotek se `ToSocketAddrs` gee teks oor aan domeinnaam-ontleed, kan allokasie hê, kan blokkeer, en bind numeriese ontleed en naam-ontleed aan dieselfde pad. `hio_net` handel slegs met numeriese adresse: teks word op die plek aan `SocketAddr::parse` gegee, domeinnaam-stringe word vir die hoërvlak `hio_dns` gelos. `ToSockAddr` gebruik 'n trait om teks, `SocketAddr`, adres-en-poort-tupels en skikale ens. te verenig; die protokolkode hoef nie te onderskei watter bron die oproeper gee nie; `SingleAddrIter` laat 'n enkele resultaat ook as 'n iterasieer teruggee, sonder om te doos of 'n `Vec` te allokeer.

Die keuse van bufferpoel hang af of verbindings werklik bestuurde ontvang gebruik. Programme wat gewone sokkiet verstuur en ontvang, benodig nie 'n drywerpoel nie; programme wat net 'n bietjie protokolonboarding doen, benodig ook geen groot arenas nie. Die twee `OnceCell`s skuif die skepingstyd tot die eerste leen; `NetBufPool::new` produseer self nie stak-toewysing nie, en `NetCore::new` toewys slegs 'n `Rc` vir die gedeelde handvat; die mislukking van `driver_pool` word nie in die skakel geskryf nie, om te voorkom dat 'n tydelike fout die poel permanent onbruikbaar maak. Die drywerpoel word deur die agterliggaam per vaste blokgetal toegewys; die plaaslike poel koppel arenas per grootteklas – hul doeleindes verskil, dus aktiveer hulle mekaar nie.

Arenas vergroot tydens verkeersbuities, maar nadat die buite verby is, beslaan vrye blokke steeds gekoppelde bladsye. Elke kern het reeds 'n herwin-tik in die uitvoerder; die poel hoef slegs as 'n `ReclaimHook` te registreer, geen eie timer of agtergronddraad nodig nie; 'n sekonde se korrelgrootte is voldoende om vrye geheue te herwin sonder dat die herwin self 'n las word. Herwin hang aan die uitvoerder, nie die poel nie: vryheid-bepaling het 'n eenvormige klokbron, en die poel hoef nie 'n timer te hou of aan te neem dat dit in 'n lopende siklus is nie.

Sokkiet-deskriptore kan slegs een keer geregistreer word; `Unbound` skryf hierdie beperking in die tipesisteem via 'n verbruikstipe `adopt`: die handvat word per waarde oorgegee, en na oorgang bestaan die oorspronklike waarde nie meer nie. Pooltoestand behort aan 'n enkele kern; die `!Send + !Sync` van `NetBufPool` maak draad-oor-deling 'n kompilleerfout; tussen kerne word slegs `Unbound` se eieskap oorgeplaas – die grondleggende handvat wat dit hou, is `Send`. Op hierdie wyse is geen atomiese tellers of sperslae nodig nie; korrekheid word deur eieskap en nie deur sinchronisasie-primitives nie waarborg.

## Porseveringstesting-fyning

${ ./bench/detail.md }
