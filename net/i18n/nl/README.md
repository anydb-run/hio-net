# hio_net

De gemeenschappelijke basis van de hio-netwerkstack. Het plaatst de gedeelde componenten van de diverse transportbackends op hetzelfde niveau: in-place parseren van adresliteralen, per kernel lazy gegenereerde bufferpools, socket-optiebouwers en lineaire socket-handels die nog door geen enkele kernel zijn overgenomen.

De interfaces zijn ontworpen rond een single-core event loop. `NetCore<D>` bevat een driver en een bufferpool, `Unbound<D>` staat voor een geconfigureerde maar nog niet geregistreerde socket en `ToSockAddr` parseert uitsluitend numerieke adressen, zonder domeinnaamopzoekingen.

## Prestatietest

${ ./bench.md }

## Kernkenmerken

- Adresparsing zonder allocaties: `to_sock_addr` en `first_sock_addr` van `ToSockAddr` parsen tekst in-place naar `SocketAddr`, zonder domeinnaamresolutie. `SingleAddrIter` slaat het resultaat op in een `Option<SocketAddr>` op de stack; `size_hint`, `count` en `ExactSizeIterator::len` worden allemaal uit dit ene veld afgeleid. Er zijn implementaties voor `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` en `&T`; ongeldige tekst retourneert `NetError::InvalidAddr` en een lege bron retourneert `NetError::EmptyAddr`.
- Lui aangemaakte bufferpool: `NetBufPool<D>` gebruikt twee `OnceCell`s om respectievelijk de door de driver beheerde pool en de lokale arena-pool in op te slaan. `NetBufPool::new` en `NetCore::new` maken alleen lege slots aan en alloceren geen buffers; `driver_pool` vraagt pas bij de eerste aanroep een pool aan bij `NetDriver::buf_pool_new`, waarbij een mislukte aanroep niet wordt gecachet en de volgende aanroep het opnieuw probeert; `local_pool` bouwt pas bij de eerste aanroep een pool met `BufPool::with_cfg`. `alloc(size)` kiest de kleinste `SizeClass` die `size` kan bevatten, terwijl `alloc_class(class)` rechtstreeks de opgegeven grootteklasse gebruikt.
- 1 Hz ophaakhaak: wanneer de lokale pool wordt aangemaakt terwijl de `hio_exec::CoreContext` al is betreden, wordt deze via `hio_exec::try_register_reclaim` geregistreerd als `ReclaimHook`; de per-second ophaaltick van de executor roept vervolgens `on_reclaim` aan om vrije arenas te vrijgeven. `is_reclaim_registered` rapporteert het registratieresultaat; wanneer de context niet is betreden blijft de pool onregistered, zodat de pool vóór de opstartlus kan worden opgebouwd. `trim_idle_rss(now_ns)` lokt handmatig hetzelfde ophaalproces uit wanneer de pool al bestaat; een nog niet gecreëerde pool wordt hierdoor niet aangemaakt. Bij de destructie van `NetBufPool` wordt de haak gederegistreerd.
- Lineaire socket-handels: `Unbound<D>` verpakt `NetDriver::UnboundSock`, per waarde tussen threads verplaatsbaar; `adopt` consumeert de handel en roept op de doelkernel `NetDriver::sock_adopt` aan, waardoor dezelfde descriptor niet tweemaal geregistreerd kan worden. `OwnedSock<D>` is de eigenaar van een geregistreerde handel, slaat deze op in `ManuallyDrop` en geeft hem bij destructie synchron vrij; `close` en `into_parts` geven de handel per waarde door aan de voltooiingscallback van de driver of aan een andere verpakking. `SockOpt` is een kopieerbare bouwer voor `SockCfg` die `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` en `with_v6_only` biedt; twee bulk-instelmethoden hergebruiken direct de implementatie van `SockCfg`. `NetCore<D>` deelt driver en pool via twee `Rc`-en; `clone` verhoogt alleen de referentietelling.
- Lage koppel en geen threadsynchronisatie: de crate is behalve `thiserror` uitsluitend afhankelijk van `hio_trait`, `hio_buf` en `hio_exec`, niet van `hio_sync`, `hio_dns` of protocolcrates. `NetBufPool` gebruikt `PhantomData<*mut ()>` om `!Send + !Sync` te behouden; `NetCore<D>` erft dezelfde restrictie via de `Rc<NetBufPool<D>>` daarin. Tussen threads wordt uitsluitend het eigendom van `Unbound<D>` verplaatst. De pooltoestand is georganiseerd met `Rc`, `Cell` en `RefCell`, zonder atomische instructies of sloten.

## Bestandindeling

- `src/lib.rs`: moduledeclaraties, documentatie op crate-niveau, globale lintbeperkingen en re-exports in de crate-root.
- `src/error.rs`: de foutvarianten van `NetError`, de alias `Result<T>` en de conversie naar `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` en alle implementaties voor adresbronnen.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` en `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` en `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, het generieke `ReuniteError<R, W>` en de macro's `forward_half!` en `split_io!`; de lenings-/eigendoms-helften van TCP en UDS evenals de lees-/schrijf-traitimplementaties worden hierdoor hergebruikt.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` en `DEFAULT_BACKLOG`, gedeeld door TCP- en UDS-listeners. De seriële lus eindigt uitsluitend bij een acceptatiefout; een processorfout beïnvloedt alleen de eigen connectie. `serve_with` geeft elke processorfout door aan een callback.
- `examples/net_base.rs`: een volledige demonstratie van adresparsing, de lui aangemaakte bufferpool en niet-gebonden sockets.

## Gebruik en interface

Het onderstaande volledige en uitvoerbare voorbeeld komt overeen met `examples/net_base.rs`:

```rust
//! In-place parseren van socket-adressen, lening van lazy gegenereerde poolbuffers en overnemen van een lineaire ongebonde socket op een enkele kernel.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Analyseer tekst- en waardenbronnen, zonder de heap aan te raken.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Tekstliteralen in-place geparsed: geen DNS-opvraging en geen tussentijdse strings. IPv4 en IPv6
  // literalen delen dezelfde ingang.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Adreswaarde met poort bestaat al in het geheugen; een tupelbron verpakt dit slechts tot een `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Creeert bij eerstgebruik twee pools en neemt een ongebonde socket over.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` verpakt een niet-geinitialiseerde pool: beide fallbackpools bestaan nog niet, dus de kernelconstructie
  // allokeert geen bufferopslag.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // De arena-pool wordt pas bij de eerste lokale lening gecreëerd. Omdat op dat moment in een betreden kernelcontext is, registreert de pool
  // ook haar 1 Hz ophaakhaak.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` kiest de kleinste grootteklasse die het gevraagde formaat kan huisvesten.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // De door de driver beheerde ontvangstpool wordt door de backend bij eerstelinging gecreëerd en daarna gecached; mislukte creatieresultaten worden niet gecached.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Opties zijn een kopieerbare bouwer die de contract-`SockCfg` verpakt.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` is een lineaire handel: overnemen consumeert deze en registreert hem op de huidige kernel, dus dezelfde descriptor kan niet
  // tweemaal worden overgenomen.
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

## Achtergrond van het ontwerp

De `ToSocketAddrs` van de standaardbibliotheek geeft tekst door aan dome-opvraging, wat geheugenallocatie en blokkeren kan opleveren, en koppelt numerieke parsing en naamopvraging aan hetzelfde codepad. `hio_net` behandelt uitsluitend numerieke adressen: tekst wordt in-place naar `SocketAddr::parse` doorgegeven en dome-stringen worden aan de hogere `hio_dns` overgelaten. `ToSockAddr` verenigt via een trait tekst, `SocketAddr`, adres-en-poort-tupels en arrays; protocolcode hoeft niet te onderscheiden welke bron de aanroeper levert. `SingleAddrIter` stelt een enkel resultaat ook in staat als iterator terug te keren, zonder boxing of een `Vec` te alloceren.

De keuze van bufferpools hangt ervan af of verbindingen daadwerkelijk door de driver beheerde ontvangst gebruiken. Programma's die alleen gewone sockets gebruiken om te zenden en te ontvangen, hebben geen driverpool nodig, en programma's die slechts een kleine hoeveelheid protocolparsing uitvoeren, hebben ook geen grote arena's nodig. De twee `OnceCell`s stellen het aanmaken uit tot de eerste keer dat een pool wordt geleend; `NetBufPool::new` veroorzaakt zelf geen heapallocaties en `NetCore::new` alloceert slechts één `Rc` voor de gedeelde handles. Het mislukte resultaat van `driver_pool` wordt niet in de slot geschreven, zodat een tijdelijke fout de pool niet definitief onbruikbaar maakt. De driverpool wordt door de back-end als een vast aantal blokken gealloceerd, terwijl de lokale pool arena's aan grootteklassen koppelt. Omdat beide verschillende doelen hebben, activeren ze elkaar niet.

Arena's groeien tijdens verkeerspieken, maar nadat de piek voorbij is, blijven vrije blokken gemapte pagina's vasthouden. Elke core heeft al een reclaim-tick van de executor; de pool hoeft zich dus alleen als `ReclaimHook` te registreren en heeft geen eigen timer of achtergrondthread nodig. Een granulariteit van één seconde volstaat om inactief geheugen vrij te maken, zonder dat het vrijmaken zelf een belasting wordt. Het vrijmaken is aan de executor gekoppeld in plaats van aan de pool: de beoordeling of iets inactief is, heeft een uniforme klokbron en de pool zelf hoeft geen timer vast te houden of aan te nemen dat deze zich in een actieve loop bevindt.

Een socketdescriptor kan slechts één keer worden geregistreerd; `Unbound` legt deze beperking met de consumerende `adopt` vast in het typesysteem: de handle wordt op waarde doorgegeven en na overname bestaat de oorspronkelijke waarde niet meer. De poolstatus behoort tot één core en `!Send + !Sync` van `NetBufPool` maakt delen tussen threads tot een compileerfout; tussen cores wordt alleen `Unbound` verplaatst en de onderliggende ruwe handle is `Send`. Zo zijn geen atomaire tellers of locks nodig en wordt correctheid gegarandeerd door eigendom in plaats van door synchronisatieprimitieven.

## Prestatietestdetails

${ ./bench/detail.md }
