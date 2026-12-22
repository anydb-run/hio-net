# hio_net

hio tīkla steka kopīgais pamats. Tas katra transporta backend kopīgo daļu izvieto vienā slānī: adrešu literālo tiešo izpēdi, katram kodolam lēni izveidotos bufera pulku, soketa opciju konstruktoru, kā arī lineārus soketa rokturus, kurus vēl neviens kodols nav pārņēmis.

Saskarne ir izstrādota ap vienkodola notikumu ciklu. `NetCore<D>` satur vienu dzinīti un vienu buferu pulku, `Unbound<D>` apzīmē iestatītu, bet vēl neregistrētu ligzdu, `ToSockAddr` izvirza tikai skaitliskās adreses, neveidojot domēna vārdu meklēšanu.

## Veiktspējas novērtēšana

${ ./bench.md }

## Pamatīpašības

- Nulles alokācijas adreses izvirzīšana: `ToSockAddr` metodes `to_sock_addr` un `first_sock_addr` vietejā pārvērš tekstu par `SocketAddr`, neveidojot domēna vārdu izvirzīšanu. `SingleAddrIter` saglabā rezultātu uz steka esošajā `Option<SocketAddr>` laukā; `size_hint`, `count` un `ExactSizeIterator::len` tiek izvesti no šī viena lauka. Implementēts `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` un `&T`; nederīgs teksts dod `NetError::InvalidAddr`, tukšs avots dod `NetError::EmptyAddr`.
- Atliktā buferu pulka: `NetBufPool<D>` ar diviem `OnceCell` atsevišķi saglabā dzinīti vadošo pulku un vietējo arena pulku. `NetBufPool::new` un `NetCore::new` tikai izveido tukšas vietas, nepiešķīruši buferi; `driver_pool` pirmreizējā izsaukumā pieprasa no `NetDriver::buf_pool_new`, kļūdas gadījumā nesaglabā kešos, un nākamajā izsaukumā mēģina vēlreiz; `local_pool` pirmreizējā izsaukumā izveido pulku ar `BufPool::with_cfg`. `alloc(size)` izvēla mazākais `SizeClass`, kas ietilpina `size`; `alloc_class(class)` tieši ņem norādīto lielumklassu.
- 1 Hz atgūšanas paklavs: ja lokālais pulks izveidojot ir nonācis `hio_exec::CoreContext`, tas ar `hio_exec::try_register_reclaim` tiek reģistrēts kā `ReclaimHook`, un izpildītāja katras sekundes atgūšanas tics pēc tam izsauc `on_reclaim`, lai atbrīvotu brīvu arenu. `is_reclaim_registered` ziņo par reģistrācijas rezultātu; ja kontekstā nav nonākts, pulks paliek nereģistrēts un pirms starta cikla var vispirms izveidot pulku. `trim_idle_rss(now_ns)` tad, kad pulks jau pastāv, manuāli aktivizē to pašu atgūšanas procesu; neizveidotais pulks netiktu izveidots tāpēc; destrukturējot `NetBufPool`, paklavs tiek atcelts
- Lineāri soketa rokturi: `Unbound<D>` ietin `NetDriver::UnboundSock`, pārvietojams pa šķīti pēc vērtības; `adopt` patērē rokturi un mērķa kodolā izsauc `NetDriver::sock_adopt`, tāpēc tas pats deskriptors nevar tikt reģistrēts divreiz. `OwnedSock<D>` ir reģistrēta roktura īpašnieks, rokturi saglabā `ManuallyDrop`, destrukturējot to sinhroni atbrīvo, `close` un `into_parts` pēc vērtības nodod rokturi drivera pabeigšanas atgriezeniskajam saukumam vai citam apvalkam. `SockOpt` ir `SockCfg` kopējams konstruktors, kas piedāvā `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` un `with_v6_only`; divas masveida iestatīšanas metodes tieši atkārtoti izmanto `SockCfg` implementāciju. `NetCore<D>` ar diviem `Rc` kopā lieto driveru un pulku, `clone` tikai palielina atsauces skaitītāju
- Zemss saistītums un bez šķītu sinhronizācijas: crate, izņemot `thiserror`, ir atkarīga tikai no `hio_trait`, `hio_buf` un `hio_exec`; nav atkarīga no `hio_sync`, `hio_dns` vai protokola crate. `NetBufPool` ar `PhantomData<*mut ()>` saglabā `!Send + !Sync`, `NetCore<D>` caur tā iekšā esošo `Rc<NetBufPool<D>>` manto to pašu ierobežojumu; pāri šķītiem pārvietojams tikai `Unbound<D>` īpašums. Pulka iekšējais stāvoklis organizēts ar `Rc`, `Cell` un `RefCell`, bez atomārām instrukcijām un slēdžiem

## Failu izkārtojums

- `src/lib.rs`: moduļu deklarācijas, krates līmeņa dokumentācija, globālie lint ierobežojumi un krates saknes pārizvirzīšana.
- `src/error.rs`: `NetError` kļūdu zarus, `Result<T>` pseidonīmi un pārvēršana uz `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` un visas adreses avotu implementācijas.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` un `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` un `NetCore<D>`
- `src/split.rs`: `SockDropGuard<D>`, universāls `ReuniteError<R, W>`, kā arī divas makros `forward_half!` un `split_io!`; TCP un UDS aizņēmuma/īpašuma puses un lasīšanas/rakstīšanas trait implementācijas tiek atkārtoti izmantotas no šīm makros
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` un `DEFAULT_BACKLOG`, kopīgs TCP un UDS klausītājiem. Secīgs cikls beidzas tikai tad, kad savienojuma pieņemšana kļūdās; apstrādātāja kļūda ietekmē tikai savu savienojumu; `serve_with` katru apstrādātāja kļūdu nodod atgriezeniskajam saukumam
- `examples/net_base.rs`: adreses izvirzīšanas, atliktā buferu pulkā un nesaistītas ligzdas pilns demonstrējums.

## Lietošana un interfeiss

Šis pilns izpildāms piemērs atbilst `examples/net_base.rs`:

```rust
//! Tieši izpēta soketa adresi, aizņemas lēni izveidoto pulka buferi un vienā kodolā pārņem lineāru neiesaitītu soketu

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Izpēta teksta un vērtības avotus, nesaraujot ar kaudzi
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Teksta literāli tiek tieši izpēti: neveic DNS vaicājumus un neizveido starpposma virknes. IPv4 un IPv6
  // literāli kopā lieto vienu ieejas punktu
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Adrešu vērtība ar portu jau pastāv atmiņā; tuples avots to tikai ietin par `SocketAddr`
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Pirmo reizi lietojot izveido divus pulkus un pārņem vienu neiesaitītu soketu
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` ietin neinitializētu pulku: abi rezerves pulki vēl nepastāv, tāpēc kodola
  // konstrukcija nepiešķir nevienu bufera uzglabāšanu
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Pirmā lokālā aizņēmuma laikā tiek izveidots arena pulks. Tā kā tajā brīdī ir nonākts kodola kontekstā, pulks arī reģistrē
  // savu 1 Hz atgūšanas paklavi
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` izvēlas mazāko lielumšķiru, kas satur pieprasījuma izmēru
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Drivera uzturēto saņemšanas pulku backend izveido pirmajā aizņēmumā un pēc tā kešatmiņā; neizdošanas rezultāts netiktu kešatmiņā
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Opcijas ir kopējams konstruktors, kas ietin līguma `SockCfg`
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` ir lineārs rokturis: pārņemšana to patērē un reģistrē pašreizējā kodolā, tāpēc tas pats deskriptors nevar tikt
  // pārņemts divreiz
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

## Projektēšanas pamatojums

Standarta bibliotēkas `ToSocketAddrs` tekstu nodod domēna vārda atrisināšanai, var piešķirt atmiņu, var bloķēt un saista skaitlisko un vārda atrisināšanu vienā ceļā. `hio_net` apstrādā tikai skaitliskās adreses: teksts tieši tiek dots `SocketAddr::parse`, bet domēna vārda virknes atstājas augšējā slānī esošajam `hio_dns`. `ToSockAddr` ar trait vieno teksta, `SocketAddr`, adreses un porta tuples, kā arī masīva un citus avotus, tāpēc protokola kodam nav jāatšķir, ko tieši izsaucejs sniedz; `SingleAddrIter` ļauj vienu rezultātu atgriezt iteraitora formā, neierīkojot box un nepiešķirot `Vec`

Buferu pulkas izvēle ir atkarīga no tā, vai savienojums patiešām izmanto vadošo saņemšanu. Programma, kas tikai nosūta un saņem parastas ligzdas, nepieciešams dzinīti pulks, un programma, kas veic tikai mazām protokola analīzēm, nepieciešama liela arena. Divi `OnceCell` atliek izveidošanas laiku līdz pirmajai aizpumpēšanai; `NetBufPool::new` pats nerada kaudes piešķiršanu, `NetCore::new` tikai koplietošanai rokturim piešķir vienu `Rc`; `driver_pool` kļūdu rezultātu nesaglabā vietā, lai viena pagaidu kļūda nepadara pulku pastāvīgi nederīgu. Dzinīti pulks backend piešķir ar fiksētu bloku skaitu, vietējais pulks kartē arena pēc lielumklassa — abu mērķi atšķiras, tāpēc tie nav savstarpēji izsaukami.

Arena paplašinās plūsmas plūsuma laikā, bet pēc plūnuma beigām brīvie bloki joprojām aiztur kartēšanas lapas. Katram kodolam jau ir izpildītāja atgūšanas tiklens, pulkam tikai jāreģistrējas kā `ReclaimHook`, nav nepieciešams savs laika mērs vai fona pavediens; sekundes precizitāte ir pietiekama brīvas atmiņas atgūšanai, un atgūšana pati nekļūst par brīdi. Atgūšana pielaista izpildītājam, nevis pulkam: brīvības noteikšanai ir vienots laika avots, pulkam nav jātur laika mērs, un nav jāpieņem, ka tas atrodas kādā darbojošā ciklā.

Ligzdas aprakstītājs var tikt reģistrēts tikai vienu reizi; `Unbound` ar patēra tipa `adopt` ievieto šo ierobežojumu tipu sistēmā: rokturis tiek nodots pēc vērtības, un pēc pārņemšanas sākotnējā vērtība vairs neeksistē. Pulkā stāvoklis pieder viena kodolam; `NetBufPool` `!Send + !Sync` pārvērš starppavedienu koplietošanu par kompilācijas kļūdu. Starpkodolu pārvieto tikai `Unbound`, kura iekšējais sākotnējais rokturis ir `Send`. Nav nepieciešama atomāra skaitītāja vai slēdzes — pareizību garantē īpašums, nevis sinhronizācijas primitīvi.

## Veiktspējas novērtēšanas detalizācija

${ ./bench/detail.md }
