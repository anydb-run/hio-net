# hio_net

Spoločná základňa sieťového stacku hio. Skupinuje časti, ktoré zdieľajú jednotlivé prenosové backendy, do jednej vrstvy: in-place analýzu adresových literálov, po jadre lenivo vytvárané buférne puly, buildera volieb socketov a lineárny handler socketu, ktorý ešte neprebralo žiadne jadro.

Rozhranie je navrhnuté okolo event loopu jedného jadra. `NetCore<D>` drží jeden driver a jeden pool buffrov, `Unbound<D>` reprezentuje skonfigurovaný, ale nezaregistrovaný socket a `ToSockAddr` analyzuje iba číselné adresy – bez hľadania domén.

## Vyhodnotenie výkonu

${ ./bench.md }

## Kľúčové vlastnosti

- Analýza adries bez alokácie: `to_sock_addr` a `first_sock_addr` v `ToSockAddr` analyzujú text in-place do `SocketAddr` bez rozlíčovania domén. `SingleAddrIter` ukladá výsledok v `Option<SocketAddr>` na zásobníku; `size_hint`, `count` aj `ExactSizeIterator::len` sú odvodené z tohto jedného poľa. Implementované pre `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` a `&T`; neplatný text vráti `NetError::InvalidAddr`, prázdny zdroj vráti `NetError::EmptyAddr`.
- Lenivý pool buffrov: `NetBufPool<D>` pomocou dvoch `OnceCell` ukladá pool spravovaný driverom a lokálny arena pool. `NetBufPool::new` a `NetCore::new` vytvoria iba prázdne sloty, nealokujú buffery; `driver_pool` po prvýkrát požaduje z `NetDriver::buf_pool_new` až pri prvom volaní – zlyhanie sa neukladá do cache, ďalšie volanie sa opäť skúša; `local_pool` vytvorí pool prostredníctvom `BufPool::with_cfg` až pri prvom volaní. `alloc(size)` vyberie najmenší `SizeClass`, ktorý zmestí `size`; `alloc_class(class)` priamo vezme zadanú triedu veľkosti.
- 1 Hz hook na uvoľňovanie: ak je lokálny pool vytvorený v kontexte `hio_exec::CoreContext`, registruje sa cez `hio_exec::try_register_reclaim` ako `ReclaimHook` a každýsekundový tick na uvoľňovanie spustiča potom zavolá `on_reclaim`, čím sa uvoľnia voľné areny. `is_reclaim_registered` hlási výsledok registrácie; ak sa do kontextu nevstúpilo, pool zostáva neregistrovaný a dá sa vytvoriť pred štartovacím cyklom. `trim_idle_rss(now_ns)` ručne spustí rovnaký proces uvoľňovania, ak pool už existuje; pool, ktorý sa ešte nevytvoril, sa tým nevytvorí; deštrukcia `NetBufPool` odregistruje hook.
- Lineárny handler socketu: `Unbound<D>` zabalí `NetDriver::UnboundSock` a presúva sa podľa hodnoty cez vlákna; `adopt` spotrebuje handler a v cieľovom jadre zavolá `NetDriver::sock_adopt`, takže rovnaký deskriptor sa nedá zaregistrovať dvakrát. `OwnedSock<D>` je vlastník zaregistrovaného handlera; drží ho v `ManuallyDrop` a deštrukcia ho synchronne uvoľní, `close` a `into_parts` ho potom podľa hodnoty odovzdajú callbacku na dokončenie drivera alebo inému zabaleniu. `SockOpt` je kopírovateľný builder na `SockCfg` a ponúka `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` a `with_v6_only`; dva batchovacie metódy nastavovania priamo zdieľajú implementáciu z `SockCfg`. `NetCore<D>` zdieľa driver a pool cez dva `Rc`, `clone` len zvýši referenčné počítadlo.
- Nízka prepojenosť a bez synchronizácie vlákien: crate okrem `thiserror` závisí iba od `hio_trait`, `hio_buf` a `hio_exec`, nie od `hio_sync`, `hio_dns` ani protokolárnych crate-ov. `NetBufPool` pomocou `PhantomData<*mut ()>` udrží `!Send + !Sync`, `NetCore<D>` cez `Rc<NetBufPool<D>>` v ňom dedí rovnaké obmedzenie; cez vlákna sa presúva iba vlastníctvo `Unbound<D>`. Stav v pooli organizujú `Rc`, `Cell` a `RefCell` – žiadne atomárne inštrukcie ani zámky.

## Uskladnenie súborov

- `src/lib.rs`: deklarácie modulov, dokumentácia na úrovni crate, globálne lint obmedzenia a re-exports na koreni crate.
- `src/error.rs`: zlyhané vetvy `NetError`, alias `Result<T>` a konverzia na `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` a všetky implementácie zdrojov adries.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` a `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` a `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, všeobecné `ReuniteError<R, W>` a dva makra `forward_half!`, `split_io!`; polovica požičania/vlastníctva a implementácie traitov pre čítanie a zápis pre TCP a UDS sa zdieľajú cez ne.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` a `DEFAULT_BACKLOG`, spoločné pre TCP a UDS listenery. Sériálny cyklus končí iba pri zlyhaní prijímania; zlyhanie procesora ovplyvní iba jeho vlastné spojenie; `serve_with` odovzdá každé zlyhanie procesora callbacku.
- `examples/net_base.rs`: kompletná ukážka analýzy adries, lenivých poolov buffrov a nezviazaných socketov.

## Použitie a rozhranie

Nasledujúci kompletný spustiteľý príklad zodpovedá `examples/net_base.rs`:

```rust
//! In-place analýza socketových adries, požičanie lenivo vytvorených buférov poola a prebranie lineárneho nezviazaného socketu na jednom jadre.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Analýza textových a hodnotových zdrojov bez dotyku s kôpkou.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Textové literály sa analyzujú in-place: bez DNS dopytov a bez vytvárania medzistaviacich reťazcov. Literály IPv4 a IPv6
  // zdieľajú rovnaký vstup.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Hodnota adresy spolu s portom už existuje v pamäti; zdroj v tvare dvojice ju iba zabalí do `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Pri prvom použití vytvorí dva puly a preberie jeden nezviazaný socket.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` zabali nainicializovaný pool: ani jeden zo záložných poolov ešte neexistuje, takže konštrukcia jadra
  // nealokuje žiadnu buffrovú pamäť.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Arena pool sa vytvorí až pri prvom lokálnom požičaní. Keďže v tomto bode sme už v kontexte jadra, pool sa tiež zaregistruje
  // ako 1 Hz hook na uvoľňovanie.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` vyberie najmenšiu veľkostnú triedu, ktorá zvládne požadovanú veľkosť.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Pool prijímacích buffrov riadený driverom vytvorí backend pri prvom požičaní, potom sa udržiava v cache; zlyhanie vytvorenia sa neukladá do cache.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Volby sú kopírovateľný builder, ktorý zabali kontraktový `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` je lineárny handler: prebratie ho spotrebuje a zaregistruje v aktuálnom jadre, takže rovnaký deskriptor sa
  // nedá prebrať dvakrát.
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

## Dizajnové pozadie

Trait `ToSocketAddrs` zo štandardnej knižnice odovzdáva text na rozklad doménového mena, čo môže alokovať, môže blokovanie a viaže numerickú analýzu s analýzou mien do rovnakej cesty. `hio_net` berie na seba iba číselné adresy: text sa analyzuje in-place cez `SocketAddr::parse`, reťazce s doménovým menom zostávajú pre vyššiu vrstvu `hio_dns`. `ToSockAddr` unifikuje text, `SocketAddr`, dvojicu adresa a port, pole a podobné zdroje cez trait – kód protokolu nemusí rozlišovať, aký zdroj volajúca strana poskytla; `SingleAddrIter` umožní vrátiť aj jediný výsledok v tvare iteratora bez boxovania alebo alokácie `Vec`.

Výber poolu buffrov závisí od toho, či spoje skutočne používajú spravované prijímanie. Programy, ktoré len posielajú a prijímajú cez bežné sockety, nepotrebujú driver pool; programy, ktoré robia iba malé množstvo analýzy protokolu, nepotrebujú veľké arena. Dva `OnceCell` odložia vytvorenie až do prvej požičania; `NetBufPool::new` samo o sebe nevytvorí heap alokáciu; `NetCore::new` alokuje iba jeden `Rc` pre zdieľanú referenciu. Zlyhanie `driver_pool` sa nepíše do slotu, aby jednorazová chyba nespôsobila trvalo nedostupný pool. Driver pool sa alokuje backendom v pevných počtoch blokov, lokálny pool mapuje arena podľa triedy veľkosti – slúžia rôznemu účelu, preto sa navzájom nespúšťajú.

Arena sa rozširuje pri záťaže; po skončení záťaže voľné bloky stále zaujímajú mapované stránky. Každé jadro už má tick na uvoľňovanie vykonávača; pool sa stačí zaregistrovať ako `ReclaimHook` – nepotrebuje vlastný časovač ani pozadie vlákno. Sekundová granularita stačí na zber voľnej pamäte, aby uvoľňovanie nebolo samo o sebe záťažou. Uvoľňovanie je pripojené k vykonávaču, nie k poolu: detekcia voľného stavu má jednotný zdroj času, pool sa nemusí držať časovača ani predpokladať, že sa nachádza v bežiacej slučke.

Popisovač socketu sa dá zaregistrovať iba raz; `Unbound` túto obmedzenie zakóduje do systému typov prostredníctvom spotrebujúceho `adopt`: deskriptor sa prenáša ako hodnota, po prevzatí sa pôvodná hodnota už neexistuje. Stav poolu patrí jedinému jadru; `!Send + !Sync` v `NetBufPool` urobí zdieľanie cez vlákna chybou kompilácie; cez jadrá sa presúva iba `Unbound`, ktorého raw deskriptor je `Send`. To nevyžaduje žiadne atomické počítadlá ani zámky; správnosť je garantovaná vlastníctvom, nie synchronizačnými prvkami.

## Podrobnosti hodnotenia výkonu

${ ./bench/detail.md }
