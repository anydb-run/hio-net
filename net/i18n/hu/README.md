# hio_net

A hio hálózati verem közös alapja. Egyetlen rétegben foglalja össze az átviteli háttérkomponensek közös elemeit: a címliterálok helyben történő elemzését, a magonként lustán létrehozott pufferpoolokat, a socketbeállítások építőjét, valamint azokat a lineáris socketkezelőket, amelyeket még egyetlen mag sem vett át.

Az interfész egyetlen magra tervezett eseménykörforgás körül épül. A `NetCore<D>` egy meghajtót és egy puffertárhelyet tartalmaz, a `Unbound<D>` beállított, de még nem regisztrált socketet jelöl, a `ToSockAddr` csak numerikus címeket elemez, névmez-feloldást nem végez.

## Teljesítménymérések

${ ./bench.md }

## Főbb jellemzők

- Nullaallokációs cím-feldolgozás: a `ToSockAddr` `to_sock_addr` és `first_sock_addr` metódusai a szöveget helyben alakítják `SocketAddr`-ré, névmez-feloldás nélkül. A `SingleAddrIter` az eredményt a veremen tárolt `Option<SocketAddr>` mezőben tartja, a `size_hint`, a `count` és az `ExactSizeIterator::len` mind ebből az egyetlen mezőből vezethető ki. Megvalósítva: `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` és `&T`; érvénytelen szöveg esetén `NetError::InvalidAddr`-t ad vissza, üres forrás esetén `NetError::EmptyAddr`-t.
- Lazy puffertárhely: a `NetBufPool<D>` két `OnceCell`-t használ, amelyből az egyik a meghajtó-kezelte puffertárhelyt, a másik a helyi aréna-puffertárhelyt tárolja. A `NetBufPool::new` és a `NetCore::new` csak üres helyfoglalást hoz létre, puffert nem allokál; a `driver_pool` első hívásakor kér a `NetDriver::buf_pool_new`-t, hiba esetén nem gyorsítótárazza, a következő hívásnál újra megpróbálja; a `local_pool` első hívásakor `BufPool::with_cfg`-vel hozza létre a tárhelyet. Az `alloc(size)` a `size`-t el tud fogadni legkisebb `SizeClass`-t választja, az `alloc_class(class)` a megadott méretosztályt veszi közvetlenül.
- 1 Hz-es visszanyerési hook: a helyi pool létrehozásakor, ha már `hio_exec::CoreContext` környezetben van, a `hio_exec::try_register_reclaim` segítségével `ReclaimHook`-ként regisztrálja magát, ezután a végrehajtó másodpercenkénti visszanyerési tickje az `on_reclaim` meghívásával felszabadítja az üres arenákat. Az `is_reclaim_registered` a regisztráció eredményét jelzi; környezeten kívül a pool regisztrálatlan marad, így már a futtatási ciklus elindítása előtt létrehozható. A `trim_idle_rss(now_ns)` meglévő pool esetén kézileg indítja el ugyanezt a visszanyerési folyamatot, a még létre nem hozott poolok ettől nem jönnek létre; a `NetBufPool` megsemmisülésekor kiregisztrálja a hookot.
- Lineáris socketkezelő: az `Unbound<D>` a `NetDriver::UnboundSock` típust burkolja, és érték szerint mozgatható szálak között; az `adopt` elfogyasztja a kezelőt, és a célmagon meghívja a `NetDriver::sock_adopt` metódust, így ugyanaz a leíró nem regisztrálható kétszer. Az `OwnedSock<D>` a regisztrált kezelő tulajdonosa, a kezelőt `ManuallyDrop`-ben tárolja, destruktorában szinkron módon felszabadítja, a `close` és az `into_parts` viszont érték szerint átadják a kezelőt a meghajtó befejezési visszahívásának vagy egy másik burkolónak. A `SockOpt` a `SockCfg` másolható építője, amely a `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` és `with_v6_only` metódusokat kínálja; két csoportos beállítást végző metódusa közvetlenül a `SockCfg` implementációját használja újra. A `NetCore<D>` két `Rc`-vel osztja meg a meghajtót és a poolt, a `clone` csak a referenciaszámlálót növeli.
- Alacsony csatolás, szálszinkronizáció nélkül: a crate a `thiserror` kivételével csak a `hio_trait`, `hio_buf` és `hio_exec` csomagokra támaszkodik, a `hio_sync`-től, a `hio_dns`-től és a protokoll-crate-ektől független. A `NetBufPool` a `PhantomData<*mut ()>` segítségével biztosítja a `!Send + !Sync` tulajdonságot, a `NetCore<D>` pedig a benne lévő `Rc<NetBufPool<D>>` révén örökli ugyanezt a megkötést; szálak között csak az `Unbound<D>` tulajdonjoga mozog. A pool belső állapota `Rc`, `Cell` és `RefCell` típusokkal van szervezve, atomi utasítások és zárak nélkül.

## Fájlszerkezet

- `src/lib.rs`: moduldeklarációk, crate-szintű dokumentáció, globális lint-korlátozások és a crate gyökére re-export.
- `src/error.rs`: a `NetError` hiba-ágai, a `Result<T>` álnév és a `std::io::Error`-re való konverzió.
- `src/addr.rs`: a `ToSockAddr`, a `SingleAddrIter` és az összes cím-forrás megvalósítása.
- `src/pool.rs`: a `NetBufPool`, a `NetBufPoolCfg`, a `DEFAULT_DRIVER_BUF_CAP` és a `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` és `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, a generikus `ReuniteError<R, W>`, valamint a `forward_half!` és `split_io!` makrók; a TCP- és UDS-socketek kölcsönzött illetve birtokolt felei, valamint az olvasási és írási trait-implementációik ezeket használják újra.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` és `DEFAULT_BACKLOG`, amelyeket a TCP- és UDS-figyelők közösen használnak. A soros ciklus csak elfogadási hiba esetén ér véget, a kezelő hibája csak a saját kapcsolatát érinti; a `serve_with` minden kezelőhibát átad a visszahívásnak.
- `examples/net_base.rs`: teljes demo a cím-feldolgozásról, a lazy puffertárhelyről és a nem kötött socketekről.

## Használat és interfészek

Az alábbi teljes, futtatható példa a `examples/net_base.rs` fájlhoz tartozik:

```rust
//! Socket-címek helyben történő elemzése, lustán létrehozott poolpufferek kölcsönzése, valamint lineáris, kötetlen socketek átvétele egyetlen magon.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Szöveges és értékalapú források elemzése a heap érintése nélkül.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // A szöveges literálok elemzése helyben történik: nincs DNS-lekérdezés, és nem keletkeznek köztes karakterláncok. Az IPv4- és IPv6-
  // literálok közös belépési pontot használnak.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // A címérték és a port már a memóriában van, a tuple forrás ezt csupán `SocketAddr`-be csomagolja.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Első használatkor létrehoz két poolt, és átvesz egy kötetlen socketet.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // A `NetCore::new` egy inicializálatlan poolt burkol: a két mögöttes pool még nem létezik, ezért a mag
  // létrehozása nem foglal le semmilyen puffertárolót.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Az arenapoolok csak az első helyi kölcsönzéskor jönnek létre. Mivel ekkor már aktív magkörnyezetben vagyunk, a pool
  // regisztrálja az 1 Hz-es visszanyerési hookját is.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // Az `alloc` azt a legkisebb méretosztályt választja, amelyben a kért méret elfér.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // A meghajtó által felügyelt fogadási poolt a háttérkomponens hozza létre az első kölcsönzéskor, ezután gyorsítótárazza; a sikertelen létrehozás eredménye nem kerül gyorsítótárba.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // A beállításobjektum egy másolható építő, amely a szerződés `SockCfg` típusát burkolja.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // Az `Unbound` lineáris kezelő: az átvétel elfogyasztja, és az aktuális magon regisztrálja, ezért ugyanaz a leíró
  // nem vehető át kétszer.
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

## Tervezési háttér

A standard könyvtár `ToSocketAddrs` traitje a szöveget tartománynév-feloldásra bízza, ami memóriafoglalással járhat, blokkolhat, és ugyanazon a feldolgozási útvonalon kezeli a numerikus elemzést és a névfeloldást. A `hio_net` kizárólag numerikus címeket kezel: a szöveget helyben adja át a `SocketAddr::parse` metódusnak, a tartománynév-karakterláncokat pedig a magasabb szintű `hio_dns`-re bízza. A `ToSockAddr` egy trait segítségével egységes felületen kezeli a szöveges forrásokat, a `SocketAddr` értékeket, a cím–port tuple-öket, a tömböket és az egyéb forrásokat, így a protokollkódnak nem kell törődnie azzal, hogy a hívó melyiket adja meg; a `SingleAddrIter` révén egyetlen eredmény is iterátorként adható vissza, boxolás vagy `Vec`-foglalás nélkül.

A puffertárhely választása attól függ, hogy a kapcsolat valóban használ-e meghajtó-kezelte fogadást. A szokásos socket-eken keresztül adatot küldő-vedő programok nem igénylik a meghajtó-tárhelyet, és a kevés protokoll-feldolgozást végző programok sem igényelnek nagy arénákat. A két `OnceCell` a létrehozást az első kölcsönzésre halasztja, a `NetBufPool::new` önmagában nem heap-allokációt végez, a `NetCore::new` csak egy `Rc`-t allokál a megosztott kezelőhöz; a `driver_pool` hiba-eredménye nem kerül a helyfoglalásba, így egyetlen átmeneti hiba sem teszi a tárhelyet véglegesen használhatatlanná. A meghajtó-tárhelyt a backend rögzített blokk-számban allokálja, a helyi tárhely méretosztályonként arénákra árulja, a kettő funkciója eltérő, így nem indítják egymást.

Az aréna forgalom-csúcsok esetén tágul, a csúcs után az üres blokkok továbbra is foglalt lapokat tartanak. Minden mag már rendelkezik a végrehajtó visszatérítési tick-jével, a tárhelynek csak `ReclaimHook`-ként regisztrálnia kell, nem kell saját időzítője vagy háttérszála; másodperc szintű granularitás elegendő az üres memória felszabadításához, anélkül, hogy a visszatérítés önmagában terhet jelentene. A visszatérítés a végrehajtóra, nem a tárhelyre kapcsolódik: az üresség-meghatározás egységes óraforrásból származik, a tárhelynek nem kell időzítőt tartania, és nem feltételezhetni, hogy egy futó ciklusban van.

A socket-deszkriptor csak egyszer regisztrálható, az `Unbound` fogyasztó típusú `adopt`-tal beépíti ezt a korlátozást a típusrendszerbe: a kezelőt értékben adják át, az átvevő után az eredeti érték már nem létezik. A tárhely-állapot egy maghoz tartozik, a `NetBufPool` `!Send + !Sync` jellege a szálak közötti megosztást fordítási hibavá teszi; magok között csak az `Unbound` mozog, amely a nyers kezelőt `Send`. Így atomi számláló vagy zárszó nélkül, a helyesség a tulajdonjogon, nem szinkronizáló primíveken alapul.

## A teljesítménymérések részletei

${ ./bench/detail.md }
