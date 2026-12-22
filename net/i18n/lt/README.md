# hio_net

Bendra hio tinklo staklo pamata. Ji visuose pernešio galuose bendrąsias dalis sutalpina tame pačiame sluoksnyje: adresų literališkų reikšmių vietoje skaičiavimas, branduoliui priskirta atidėta buferių eilių kūrima, skelinių parinkčių generuotojas ir dar nė kurio branduolio nepriimtos tiesinės skelinių rankenėlės.

Intefasas projektuotas aplink vienbranduolį įvykių ciklą. `NetCore<D>` laiko vieną variklį ir vieną buferių base, `Unbound<D>` reiškia sukonfigūruotą, bet neužregistruotą padą, `ToSockAddr` aiškina tik skaitmeninius adresus, nevykdo domeno užklausų.

## Našumo vertinimas

${ ./bench.md }

## Pagrindinės savybės

- Nulinio priskyrimo adreso aiškinimas: `ToSockAddr` metodai `to_sock_addr` ir `first_sock_addr` tiesiogiai aiškina tekstą į `SocketAddr`, nevykdo domeno aiškinimo. `SingleAddrIter` rezultatą saugo stative esančiame `Option<SocketAddr>` lauke, `size_hint`, `count` ir `ExactSizeIterator::len` išvedami iš to vieno lauko. Įgyvendinta `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` ir `&T`; neteisingas tekstas grąžina `NetError::InvalidAddr`, tuščias šaltinis grąžina `NetError::EmptyAddr`.
- Vėluotas buferių base: `NetBufPool<D>` du `OnceCell` atskirai saugo variklio valdomą base ir vietinę arenos base. `NetBufPool::new` ir `NetCore::new` sukuria tik tuščias vietas, nepriskiria buferių; `driver_pool` pirmą kartą kreipiasi į `NetDriver::buf_pool_new`, nesėkmė nekšuojama, kitas šaukimas bando iš naujo; `local_pool` pirmą kartą sukuriamas per `BufPool::with_cfg`. `alloc(size)` pasirenka mažiausią `SizeClass`, talpinantį `size`, `alloc_class(class)` tiesiog paima nurodytą dydžio klasę.
- 1 Hz atkūrimo kabliukai: vietinė buferių eilė sukūrus ją, jei jau įeita į `hio_exec::CoreContext`, per `hio_exec::try_register_reclaim` registruojama kaip `ReclaimHook`, o vykdytojo kas sekundę atliekamas atkūrimo žingsnis tada kviečia `on_reclaim`, kad išlaisvintų laisvas arenas. `is_reclaim_registered` praneša registracijos rezultatą; kai konteksto nėra, eilė lieka neregistruota, todėl ją galima sukurti prieš paleidimo ciklą. `trim_idle_rss(now_ns)` rankiniu būdu paleidžia tą patį atkūrimo procesą, kai eilė jau egzistuoja; nesukurtos eilės dėl to neskaito; `NetBufPool` demontavimo metu kabliukas atregistruojamas.
- Tiesinės skelinių rankenėlės: `Unbound<D>` apgaubia `NetDriver::UnboundSock` ir perkeliama pagal reikšmę tarp gijų; `adopt` suvartoja rankenėlę ir tiksliniame branduolyje kviečia `NetDriver::sock_adopt`, todėl tas pats deskriptoriaus negalima registruoti du kartus. `OwnedSock<D>` yra registroto rankenėlės savininkas, rankenėlę saugo `ManuallyDrop` struktūroje, demontavimo metu išlaisvina sinchroniškai, o `close` ir `into_parts` pagal reikšmę perduoda rankenėlę valdiklio užbaigimo atgaliniam kvietimui ar kitam apvalkalui. `SockOpt` yra `SockCfg` kopijojamas generuotojas, siūlantis `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` ir `with_v6_only`; du masinio nustatymo metodai tiesiogiai naudoja `SockCfg` implementaciją. `NetCore<D>` dviem `Rc` dalijasi valdikliu ir eile, `clone` tik didina nuorodų skaičių.
- Mažas derinimas ir be gijų sinchronizacijos: pakraštinė be `thiserror` priklauso tik nuo `hio_trait`, `hio_buf` ir `hio_exec`, nepriklauso nuo `hio_sync`, `hio_dns` ar protokolo pakraštinių. `NetBufPool` per `PhantomData<*mut ()>` išlaiko `!Send + !Sync`, `NetCore<D>` per ten esantį `Rc<NetBufPool<D>>` paveldi tą patį apribojimą; tarp gijų perkeliamas tik `Unbound<D>` savininkas. Eilės vidinė būsena organizuojama per `Rc`, `Cell` ir `RefCell`, be atominių instrukcijų ir rakto.

## Failų išdėstymas

- `src/lib.rs`: modulių deklaracijos, crate lygio dokumentacija, globalūs tikrinimo apribojimai ir crate šaknies perkraipymai.
- `src/error.rs`: `NetError` klaidos šakos, `Result<T>` alias ir konversija į `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` ir visų adreso šaltinių įgyvendinimai.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` ir `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` ir `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, bendrasis `ReuniteError<R, W>`, bei `forward_half!` ir `split_io!` makros; TCP ir UDS paskolavimo/savininko pusės ir skaitymo/rašymo savybių implementacijos jomis iš naujo naudojamos.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` ir `DEFAULT_BACKLOG`, bendri TCP ir UDS klausytojams. Seklinis ciklas baigiasi tik priėmimo nepavykus, tvarkyklo nesėkmė paveikia tik savo sujungimą; `serve_with` kiekvieną tvarkyklo nesėkmę perduoda atgaliniam kvietimui.
- `examples/net_base.rs`: pilnas demonstravimas adreso aiškinimo, vėluotos buferių base ir neprijungto pado.

## Naudojimas ir sąsaja

Žemiau pateiktas pilnas veikiantis pavyzdys atitinka `examples/net_base.rs`:

```rust
//! Vetoje skaičiuoti skelinių adresus, paimti paskolą atidėtai sukurtus buferių eilės buferius ir viename branduolyje perimti tiesinį neprijungtą skeliną.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Skaičiuoti teksto ir reikšmių šaltinius, neliečiant krūvos.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Teksto literalai skaičiuojami vietoje: DNS užklausų nedaro ir tarpinių eilučių negeneruoja. IPv4 ir IPv6
  // literalai dalijasi ta pačia įėjimo tašku.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Adreso reikšmė su portas jau egzistuoja atmintyje, tuplexo šaltinys ją tik apgaubia į `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Pirmojo naudojimo metu sukurti dvi eiles ir perimti vieną neprijungtą skeliną.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` apgaubia neinicijuotą eilę: dvi atsargos eilės dar neegzistuoja, todėl branduolio
  // nepariskiria jokių buferių saugyklos.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Pirmojo vietinio paskolavimo metu sukuriama arena eilė. Kadangi šiuo metu esama įeito branduolio konteksto, eilė taip pat registruoja
  // savo 1 Hz atkūrimo kabliuką.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` renka mažiausią dydžio klasę, kuri telpa prašomą dydį.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Valdikliui pavaldė priėmimo eilė galo sukuriama pirmojo paskolavimo metu, tada kešuojama; kūrimo nesėkmės rezultatas nekešuojamas.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Parinktys yra kopijojamas generuotojas, apgaubiantis sutarties `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` yra tiesinė rankenėlė: perėmimas ją suvartoja ir registruoja dabartiniame branduolyje, todėl tas pats deskriptoriaus
  // negalima perimti du kartus.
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

## Projektavimo kontekstas

Standartinės bibliotekos `ToSocketAddrs` perduoda tekstą domenų vardų iššifravimui, gali skirstyti, gali blokuoti ir jungia skaitmeninį skaičiavimą bei vardų iššifravimą į tą patį kelią. `hio_net` atsidaro tik skaitminius adresus: tekstas vietoje perduodamas `SocketAddr::parse`, domenų vardų eilutės paliekamos aukštesnio sluoksnio `hio_dns`. `ToSockAddr` savybe vienkariauja teksto, `SocketAddr`, adreso ir porto tuplexo bei masyvų ir kitus šaltinius, protokolo kodui nereikia atskirti, kurią rūšį davė kviestis; `SingleAddrIter` leidžia vienintelį rezultatą grąžinti iteruoklio pavidalu, be dėžės ar `Vec` skirstymo.

Buferių base pasirinkimas priklauso nuo to, ar ryšys iš tikrųjų naudoja valdomą priėmimą. Programos, siunčiančios ir gaunančios tik per paprastus padus, neturi variklio base reikalo, o programos, atliekančios tik nedidelį protokolo aiškinimą, nereikia ir didelės arenos. Dvi `OnceCell` sukūrimo laiką atideda iki pirmojo skolinio, `NetBufPool::new` pats sukelia ne stotelės priskyrimo, `NetCore::new` priskiria tik vieną `Rc` bendram ženkliukui; `driver_pool` nesėkmingas rezultatas neįrašomas į vietą, kad vienas laikinas klaida neatimtų base amžinai. Variklio base backendas priskiria pagal fiksuotą blokų skaičių, vietinė base atvaizduoja areną pagal dydžio klases, jų paskirtys skiriasi, todėl viena kitos nesukelia.

Arena plečiasi srauto smūgio metu, o smūgiui pasibaigus laisvi blokinukai vis dar užima atvaizduotus puslapius. Kiekvienas branduolys turi vykdytojo atkūrimo tiką, base tereikia registruotis kaip `ReclaimHook`, nereikia savo laiko arba fone veikiančios gyslos; sekundės granuliavimas pakanka laisvai atmintinai atkurti, ir pats atkūrimas nebūna našta. Atkūrimas kabama ant vykdytojo, o ne ant base: laisvumo nustatymas turi vieną laiko šaltinį, pati base neturi turėti laiko ir neturi priimti, kad yra veikiančiame cikle.

Padų deskriptorius gali būti registruotas tik vieną kartą; `Unbound` per vartojamąjį `adopt` šį apribojimą įrašo į tipų sistemą: ženkliukas perduodamas pagal reikšmę, paimus – pradinė reikšmė nebebūna. Base būsena priklauso vienam branduoliui; `NetBufPool` `!Send + !Sync` paversia per gyslių bendrinimą kompiliavimo klaida; per branduolius tik perkeliamas `Unbound`, jo laikomas pirminis ženkliukas yra `Send`. Taip nereikia jokių atominių skaitiklių ar raktų – teisingumą garantuoja nuosavybė, o ne sinchronizavimo pirminiai dalykai.

## Našumo vertinimo detalės

${ ./bench/detail.md }
