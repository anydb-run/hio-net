# hio_net

Společný základ síťového stacku hio. Umisťuje na stejnou úroveň části sdílené jednotlivými transportními back-endy: in-place interpretaci adresních literálů, po jádru lenivě inicializované pooly bufferů, builder socketových možností a lineární socketové handley, které ještě žádné jádro nezvítalo.

Rozhraní je navrženo kolem jednojádrového událostního cyklu. `NetCore<D>` drží jeden driver a jeden pool bufferů, `Unbound<D>` označuje nakonfigurovaný, ale neregistrovaný socket, `ToSockAddr` parsuje pouze číselné adresy a nedělá dotazy na doménové názvy.

## Hodnocení výkonu

${ ./bench.md }

## Klíčové vlastnosti

- Parsování adres bez alokace: `to_sock_addr` a `first_sock_addr` u `ToSockAddr` parsuje text in-place do `SocketAddr`, nedělá resolve doménových jmen. `SingleAddrIter` ukládá výsledek do `Option<SocketAddr>` na stacku; `size_hint`, `count` i `ExactSizeIterator::len` jsou odvozeny z tohoto jedného pole. Implementováno pro `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` i `&T`; neplatný text vrací `NetError::InvalidAddr`, prázdný zdroj `NetError::EmptyAddr`.
- Líné pooly bufferů: `NetBufPool<D>` používá dva `OnceCell` – jeden pro driver pool pod správou, druhý pro lokální arena pool. `NetBufPool::new` a `NetCore::new` vytvoří jen prázdná sloupce a nealokují buffery; `driver_pool` požádá `NetDriver::buf_pool_new` až při prvním zavolání, při selhání výsledek neschovává a při dalším zavolání zkouší znovu; `local_pool` pool vytvoří pomocí `BufPool::with_cfg` až při prvním zavolání. `alloc(size)` vybere nejmenší `SizeClass`, který pojme `size`; `alloc_class(class)` vyzvedne přímo danou velikostní třídu.
- Reclaim hook s frekvencí 1 Hz: lokální pool se při tvorbě, pokud již došlo k vstupu do `hio_exec::CoreContext`, registruje přes `hio_exec::try_register_reclaim` jako `ReclaimHook`; následně každosekundový reclaim tick v executoru volá `on_reclaim` a uvolní volné areály. `is_reclaim_registered` hlásí výsledek registrace; pokud do kontextu nebylo vstupeno, pool zůstává neregistrovaný a lze ho vytvořit ještě před spuštěním hlavní smyčky. `trim_idle_rss(now_ns)` ručně spustí tentýž reclaim proces, ale pouze u již existujícího poolu; nevytvořený pool se tímto nevytvoří; destruktor `NetBufPool` hook odregistrová.
- Lineární socketové handley: `Unbound<D>` obaluje `NetDriver::UnboundSock` a přenáší se po hodnotě mezi vlákny; `adopt` spotřebuje handle a na cílovém jádru volá `NetDriver::sock_adopt`, takže tentýž deskriptor nelze zaregistrovat dvakrát. `OwnedSock<D>` je vlastník registrovaného handle; handle uchovává v `ManuallyDrop` a při destrukci ho synchronně uvolní. `close` a `into_parts` předávají handle po hodnotě dokonávacímu callbacku driveru nebo jinému obalu. `SockOpt` je kopírovatelný builder pro `SockCfg` a nabízí `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` a `with_v6_only`; dvě z nich, metody pro hromadné nastavení, přímo využívají implementaci z `SockCfg`. `NetCore<D>` sdílí driver i pool přes dva `Rc`; `clone` pouze zvýší počítadlo referencí.
- Nízká vazba a absence synchronizace vláken: crate mimo `thiserror` závisí pouze na `hio_trait`, `hio_buf` a `hio_exec`; nezávisí na `hio_sync`, `hio_dns` ani na protokolárních cratech. `NetBufPool` pomocí `PhantomData<*mut ()>` udržuje `!Send + !Sync`; `NetCore<D>` zdědí stejnou restrikti přes obsažený `Rc<NetBufPool<D>>`; mezi vlákny se pouze přenáší vlastnictví `Unbound<D>`. Stav v poolu je organizován přes `Rc`, `Cell` a `RefCell` – žádné atomické instrukce ani zámky.

## Struktura souborů

- `src/lib.rs`: deklarace modulů, dokumentace na úrovni crate, globální lint omezení a přeposlání z kořene crate.
- `src/error.rs`: větvě selhání `NetError`, alias `Result<T>` a konverze na `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` a všechny implementace adresních zdrojů.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` a `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` a `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, obecný `ReuniteError<R, W>` a makra `forward_half!` a `split_io!`; poloviny pro půjčku a vlastnictví TCP i UDS spolu s implementacemi read/write traitů jsou přes ně sdíleny.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` a `DEFAULT_BACKLOG`, společné pro TCP i UDS listenery. Sekvenční smyčka končí jen při selhání acceptu; selhání handleru ovlivní pouze dané spojení. `serve_with` předává každé selhání handleru do callbacku.
- `examples/net_base.rs`: kompletní ukázka parsování adres, líného poolu bufferů a nezvázaných socketů.

## Použití a rozhraní

Následující kompletně spustitelný příklad odpovídá `examples/net_base.rs`:

```rust
//! In-place interpretace socketové adresy, zapůjčení lenivě vytvářeného pool bufferu a převzetí lineárního neboundovaného socketu na jednom jádře.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Interpretace textových i hodnotových zdrojů bez kontaktu s heapem.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Textové literály se interpretují in-place: nedělá se DNS dotaz ani se nevytváří dočasný řetězec. IPv4 i IPv6
  // literály sdílí stejný vstup.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Adresní hodnota s portem již existuje v paměti; zdroj v podobě tuple ji jen zabalí do `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Při prvním použití vytvoří dva pooly a převzme jeden neboundovaný socket.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` zabalí neinitializovaný pool: žádný ze dvou záložních poolů ještě neexistuje,
  // proto konstruktor jádra nealokuje žádnou bufferovou úložiště.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Arena pool se vytvoří až při první lokální půjčce. Protože jsme nyní v již vstoupeném kontextu jádra, pool si
  // navíc zaregistruje svůj 1 Hz reclaim hook.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` vybere nejmenší velikostní třídu, která pojme požadovanou velikost.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Přijímací pool spravovaný driverem vytvoří back-end při první půjčce, poté se cachuje; selhání vytvoření se neukládá do cache.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Možnosti jsou kopírovatelný builder, obalující kontraktový `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` je lineární handle: převzetí ho spotřebuje a zaregistruje na aktuálním jádře, takže tentýž deskriptor
  // nelze převzít dvakrát.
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

## Kontext návrhu

Standardní knihovna: `ToSocketAddrs` předává text do resolve doménových jmen, může alokovat a blokovat a drží číselnou i jmenovou interpretaci na jedné cestě. `hio_net` se stará pouze o číselné adresy: text se in-place předá do `SocketAddr::parse`, doménové řetězce zůstávají vrstvě nahoře v `hio_dns`. `ToSockAddr` unifikuje přes trait text, `SocketAddr`, tuple adresa a port i pole a další zdroje – protokolární kód nemusí rozlišovat, jaký druh mu volající předal; `SingleAddrIter` umožňuje vrátit jediný výsledek jako iterator, aniž by bylo třeba boxovat nebo alokovat `Vec`.

Volba poolu bufferů závisí na tom, zda spojení skutečně využívá příjem pod správou. Programy, které jen odesílají a přijímají přes běžné sokety, nepotřebují driver pool; aplikace, která dělá jen malé množství protokolové analýzy, nepotřebuje velké arena. Dva `OnceCell` odloží vytvoření do prvního vypůjčení; samotné `NetBufPool::new` nevytvoří žádnou alokaci v heapu, `NetCore::new` alokuje jen jeden `Rc` pro sdílené desky; selhání `driver_pool` se neseje do sloupce, aby jednorázová dočasná chyba pool neudělala trvale nepoužitelným. Driver pool se backendem alokuje v pevných blocích, lokální pool mapuje arena podle velikostních tříd – liší se účelem, takže se navzájem nevyvolávají.

Arena roste při špičkách provozu; po skončení špičky volné bloky stále drží mapované stránky. Každé jádro už má tick úklidu executora, pool jen musí být registrován jako `ReclaimHook` – nepotřebuje vlastní timer ani pozadové vlákno. Sekundové rozlišení stačí na uvolnění volné paměti a úklid tím není přetěžován. Úklid visí na executoru, ne na poolu: určení volnosti má jednotný zdroj času, pool nedrží timer a nemusí předpokládat, že se nachází v běhající smyčce.

Deskriptor socketu lze registrovat jen jednou – `Unbound` to zapíše do typového systému spotřebním `adopt`: deska se předává by hodnotou, po adoptování originál neexistuje. Stav poolu patří jednomu jádru; `!Send + !Sync` na `NetBufPool` činí sdílení přes vlákna chybou překladu; přes jádra se jen přesouvá `Unbound`, jehož deska je `Send`. Bez atomických počítadel ani zámků – správnost zajišťuje vlastnictví, ne synchronizační primity.

## Detaily výkonového benchmarku

${ ./bench/detail.md }
