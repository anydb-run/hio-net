# hio_net

hio-netværksstackens fælles grundlag. Den placerer de dele, som transportbackendene har fælles, i samme lag: pladsbaseret parsing af adresse-literaler, bufferpools der oprettes lazy per kerne, socketoption-bygger samt lineære socket-håndterer, der endnu ikke er overtaget af nogen kerne.

Grænsefladerne er designet omkring en enkelt-kernel-eventloop. `NetCore<D>` holder på en driver og en bufferpool, `Unbound<D>` repræsenterer en konfigureret men ikke registreret socket, og `ToSockAddr` parser kun numeriske adresser uden DNS-opslagning.

## Ydelsestest

${ ./bench.md }

## Kerneegenskaber

- Allokationsfri adresse-parsing: `to_sock_addr` og `first_sock_addr` i `ToSockAddr` parser tekst på plads til `SocketAddr` uden DNS-opslagning. `SingleAddrIter` opbevarer resultatet i en `Option<SocketAddr>` på stacken; `size_hint`, `count` og `ExactSizeIterator::len` udledes alle fra dette eneste felt. Implementeret for `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` og `&T`; ugyldig tekst returnerer `NetError::InvalidAddr`, tom kilde returnerer `NetError::EmptyAddr`.
- Lazy bufferpool: `NetBufPool<D>` bruger to `OnceCell`-instanser til henholdsvis at opbevare driverversions pool og lokal arena-pool. `NetBufPool::new` og `NetCore::new` opretter kun tomme slot uden at allokere buffere; `driver_pool` anmoder først om `NetDriver::buf_pool_new` ved første kald, og fejl caches ikke – næste kald prøver igen; `local_pool` oprettes først ved første kald via `BufPool::with_cfg`. `alloc(size)` vælger den mindste `SizeClass`, der rummer `size`, mens `alloc_class(class)` henter direkte den angivne størrelsesklasse.
- 1 Hz-rekvieringskrog: Den lokale pool registreres som `ReclaimHook` via `hio_exec::try_register_reclaim`, hvis den oprettes, mens man allerede befinder sig i en `hio_exec::CoreContext`; eksekventens sekundsvis rekvieringstik kalder derefter `on_reclaim` for at frigøre inaktive arenaer. `is_reclaim_registered` rapporterer registreringsresultatet; befinder man sig uden for konteksten, forbliver poolen unregistreret, så den kan oprettes før opstartsloopet. `trim_idle_rss(now_ns)` udløser manuelt samme rekvieringsflow, når poolen allerede eksisterer; en pool, der ikke er oprettet, oprettes ikke som konsekvens heraf; `NetBufPool` afregistrerer kroge ved destruktions.
- Lineære socket-håndterer: `Unbound<D>` pakker `NetDriver::UnboundSock` og flyttes pr. værdi tværs over tråde; `adopt` forbruger håndtereren og kalder `NetDriver::sock_adopt` på målkernen, så samme deskriptor ikke kan registreres to gange. `OwnedSock<D>` er ejeren af en registreret håndterer, opbevaret i en `ManuallyDrop` med synkrond frigørelse ved destruktions, mens `close` og `into_parts` overdrager håndtereren pr. værdi til driverens færdigkalback eller en anden pakning. `SockOpt` er en kopierbar bygger for `SockCfg` med `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` og `with_v6_only`; to af de partielle opsætningsmetoder genbruger direkte `SockCfg`s implementation. `NetCore<D>` deler driver og pool med to `Rc`-objekter; `clone` øger kun referencetallet.
- Lav koblighed og trådløs synkronisering: Crate'et har kun afhængighed af `hio_trait`, `hio_buf` og `hio_exec` ud over `thiserror`, samt ingen afhængighed af `hio_sync`, `hio_dns` eller protokolecrate'er. `NetBufPool` bevarer `!Send + !Sync` med `PhantomData<*mut ()>`; `NetCore<D>` arver samme begrænsning via det indbyggede `Rc<NetBufPool<D>>`; tværs over tråde flyttes kun ejendelen af `Unbound<D>`. Poolens interne tilstand er organiseret med `Rc`, `Cell` og `RefCell` – uden atomare instruktioner eller låse.

## Filstruktur

- `src/lib.rs`: Moduldeklarationer, crate-dokumentation, globale lint-begrænsninger og crate-rod-om-eksporteringer.
- `src/error.rs`: `NetError`-fejl-tilfælde, `Result<T>`-alias og konvertering til `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` og alle adressekilde-implementationer.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` og `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` og `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, det generiske `ReuniteError<R, W>` samt makroerne `forward_half!` og `split_io!`; lån-/ejendoms-halvdelen og læs/skriv-trait-implementationer for TCP og UDS genbruges fra dem.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` og `DEFAULT_BACKLOG`, fælles for TCP- og UDS-lyttere. Det serielle loop slutter kun ved accept-fejl; en handler-fejl påvirker kun dens egen forbindelse; `serve_with` overdrager hver handler-fejl til kalbacken.
- `examples/net_base.rs`: Fuld demonstrering af adresse-parsing, lazy bufferpool og ubundne sockets.

## Anvendelse og interface

Følgende fuldt eksekverbart eksempel svarer til `examples/net_base.rs`:

```rust
//! Pladsbaseret parsing af socket-adresser, lån af lazy oprettede poolbuffere samt overtagelse af en lineær ubundet socket på en enkelt kerne.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Parser tekst- og værdikilder uden at røre heapen.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Pladsbaseret parsing af tekst-literaler: ingen DNS-opslag, ingen mellemliggende strenge. IPv4 og IPv6
  // literaler deler samme indgang.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Adresseværdien og porten findes allerede i hukommelsen; en tuple-kilde pakker dem blot i en `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Opretter to pools ved første brug og overtager en ubundet socket.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` pakker en uinitialiseret pool: begge backup-pools eksisterer endnu ikke, så konstruktion af kernen
  // allokerer ikke nogen bufferlagring.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Arena-poolen oprettes først ved første lokale lån. Da man befinder sig i en indtrådt kerne-kontekst på dette tidspunkt, registrerer poolen også
  // sin 1 Hz-rekvieringskrog.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` vælger den mindste størrelsesklasse, der kan rumme den anmodede størrelse.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Driverstyringens modtagelsespools oprettes af backenden ved første lån og caches derefter; et mislykket oprettelsesresultat caches ikke.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Optioner er et kopierbart bygger, der pakker kontrakten `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` er en lineær håndterer: overtagelse forbruger den og registrerer den på den aktuelle kerne, så samme deskriptor ikke kan
  // overtages to gange.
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

## Designbaggrund

Standardbibliotekets `ToSocketAddrs` overdrager tekst til domænenavnsløsning, som muligvis allokerer eller blokerer, og binder numerisk parsing og navneløsning sammen i samme sti. `hio_net` håndterer kun numeriske adresser: tekst overdrages pladsbaseret til `SocketAddr::parse`, mens domænestrenge overlades til det øverste lag `hio_dns`. `ToSockAddr` unificerer med trait tekst, `SocketAddr`, adresse/port-tupler og arrayer som kilde; protokolecode skal ikke skelne mellem, hvilken kilde kaldende part har givet; `SingleAddrIter` gør det muligt at returnere et enkelt resultat som iterator uden at bokse eller allokere en `Vec`.

Valget af bufferpool afhænger af, om forbindelsen reelt bruger driver-styret modtagelse. Programmer, der kun sender/modtager almindelige sockets, behøver ingen driver-pool, og programmer, der kun gør let protokol-parsing, behøver ingen store arenaer. To `OnceCell`-instanser udsætter oprettelse til første lån; `NetBufPool::new` producerer ingen heap-allokeringer, og `NetCore::new` allokerer kun én `Rc` til de delte håndteringer. `driver_pool`-fejl skrives ikke i slot, så en transient fejl ikke gør poolen permanent uutilgængelig. Driver-poolen allokere af bagendet med faste blokantal, mens lokal pool mapper arenaer pr. størrelsesklasse – de har forskellige formål og udløser derfor ikke hinanden.

Arenaer udvider sig ved trafikspidser, men inaktive blokke bevarer stadig mappede sider efter spidsen. Hver kernel har allerede eksekutorens reklamerings-tick, så poolen blot skal registreres som `ReclaimHook` – ingen egen timer eller baggrundstråd nødvendig; et sekunds opløsning er tilstrækkelig til at frigøre inaktive minde uden at selve reklamerings bliver en belastning. Reklamering sidder på eksekutoren snarere end på poolen: inaktivitetsbedømmelse har en fælles tidskilde, poolen behøver ikke selv holde en timer, og den behøver ikke antage, at den befinder sig i et kørende loop.

Socket-descriptors kan kun registreres én gang, og `Unbound` kodser denne begrænsning ind i typesystemet via forbrugsbaseret `adopt`: håndteringen overføres pr. værdi, og den originale værdi eksisterer ikke længere efter adoption. Pool-tilstand hører til en enkelt kernel; `NetBufPool`'s `!Send + !Sync` gør tværts tråd-deling til en compile-fejl; tværts kernel flyttes kun `Unbound`, hvis urhåndtering er `Send`. Dermed kræves hverken atomære tal eller låse – korrektheden garanteres af ejerskab i stedet for synkronisationsurprimitiver.

## Ydelsestest – detaljer

${ ./bench/detail.md }
