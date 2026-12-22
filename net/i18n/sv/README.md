# hio_net

hio-nätverksstackens gemensamma grundpelare. Den placerar de delar som alla transportbakändar delar i ett och samma lager: in-place-parsning av adresslitteraler, bufferpoolar som skapas latenta per kärna, byggare för socketalternativ samt linjära socket-hantlar som ännu inte har tagits över av någon kärna.

Gränssnittet är utformat kring en enkärnig evenemangsslinga. `NetCore<D>` håller en drivrutin och en buffertpool, `Unbound<D>` representerar en konfigurerad men ej registrerad socket, och `ToSockAddr` parser endast numeriska adresser utan att utföra DNS-lökningar.

## Prestandautvärdering

${ ./bench.md }

## Huvuddrag

- Nolltilldelningsadressparsning: `ToSockAddr` metoder `to_sock_addr` och `first_sock_addr` parser text på plats till `SocketAddr` utan DNS-klösning. `SingleAddrIter` lagrar resultatet i ett `Option<SocketAddr>` på stacken; `size_hint`, `count` och `ExactSizeIterator::len` härleds alla ur detta enda fält. Implementerat för `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` och `&T`; ogiltig text ger `NetError::InvalidAddr`, tom källa ger `NetError::EmptyAddr`.
- Trög buffertpool: `NetBufPool<D>` använder två `OnceCell` för att separat lagra drivrutinshanterad pool och lokal arena-pool. `NetBufPool::new` och `NetCore::new` skapar endast tomma slot utan att tilldela buffertar; `driver_pool` begär från `NetDriver::buf_pool_new` först vid anrop – misslyckande cachas inte, nästa anrop försöker igen; `local_pool` bygger poolen via `BufPool::with_cfg` först vid anrop. `alloc(size)` väljer den minsta `SizeClass` som rymmer `size`, och `alloc_class(class)` hämtar direkt angiven storlekssklass.
- 1 Hz-återvinningskrok: Lokala poolen registreras vid skapandet som `ReclaimHook` via `hio_exec::try_register_reclaim` om `hio_exec::CoreContext` redan har angetts. Exekuterarens återvinningsklick per sekund kallar sedan `on_reclaim` för att frigöra inaktiva arenaer. `is_reclaim_registered` rapporterar registreringsresultatet; utan kontext förblir poolen oregistrerad, så den kan skapas innan startloopen. `trim_idle_rss(now_ns)` utlöser manuellt samma återvinningsflöde när poolen redan finns; pooler som inte har skapats skapas inte av detta; `NetBufPool` avregistrerar krokern vid destruktion.
- Linjära socket-hantlar: `Unbound<D>` kapslar in `NetDriver::UnboundSock` och flyttas med värdet över trådar; `adopt` konsumerar hanteln och kallar `NetDriver::sock_adopt` på målkärnan, så samma deskriptor kan inte registreras två gånger. `OwnedSock<D>` är ägaren till en registrerad hantel, lagrar den i `ManuallyDrop` och frigör den synkront vid destruktion; `close` och `into_parts` överför hanteln med värdet till drivarens slutförandekallback eller en annan kapsling. `SockOpt` är en kopierbar byggare för `SockCfg` som tillhandahåller `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` och `with_v6_only`; två av bulkinställningsmetoderna återanvänder direkt `SockCfg`:s implementation. `NetCore<D>` delar drivare och pool via två `Rc`-instanser; `clone` ökar endast referensräknaren.
- Låg koppling och ingen trådsynkronisering: kriteriet beror utöver `thiserror` bara på `hio_trait`, `hio_buf` och `hio_exec`, inte på `hio_sync`, `hio_dns` eller protokollkriterier. `NetBufPool` använder `PhantomData<*mut ()>` för att bibehålla `!Send + !Sync`; `NetCore<D>` ärver samma begränsning via sin `Rc<NetBufPool<D>>`; över trådar flyttas endast ägandet av `Unbound<D>`. Tillståndet i poolen organiseras med `Rc`, `Cell` och `RefCell`, utan atomara instruktioner eller lås.

## Filstruktur

- `src/lib.rs`: moduldeklarationer, crate-dokumentation, globala lint-begränsningar och rot-omexporter.
- `src/error.rs`: `NetError` felgränar, `Result<T>`-alias och konvertering till `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` och alla adresskällimplementeringar.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` och `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` och `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, generisk `ReuniteError<R, W>`, samt makrorna `forward_half!` och `split_io!`; TCP:s och UDS: låneläge-/ägande-hälftor och läs/skriv-trait-implementeringar återanvänds genom dem.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` och `DEFAULT_BACKLOG`, delade av TCP- och UDS-lyssnare. Den seriella loopen avslutas endast vid accepteringsmisslyckande; ett misslyckande i en processor påverkar bara dess egen anslutning; `serve_with` skickar varje processormisslyckande till kallbacken.
- `examples/net_base.rs`: fullständig demonstration av adressparsning, trög buffertpool och obundna socketar.

## Användning och gränssnitt

Följande fullt körbara exempel motsvarar `examples/net_base.rs`:

```rust
//! Parsa socketadresser in-place, låna bufferar från latenta poolar och ta över en linjär obunden socket på en enda kärna.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Parsa text- och värdekällor utan att röra heapen.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Textlitteraler paras in-place: inga DNS-frågeställningar och inga mellanliggande strängar. IPv4 och IPv6
  // litteraler delar samma ingångspunkt.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Adressvärde med port finns redan i minnet; tupelkällan kapslar det bara in som `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Skapa två poolar vid första användningen och ta över en obunden socket.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` kapslar en oinitierad pool: de två reserverade poolerna finns inte ännu, så kärnans
  // konstruktion allokerar inget buffertlager.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Arena-poolen skapas först vid det första lokala lånet. Eftersom vi nu befinner oss i en ansluten kärnkontext registrerar poolen dessutom
  // sin 1 Hz-återvinningskrok.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` väljer den minsta storleksklass som rymmer den begärda storleken.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Drivarens förvaltade mottagspool skapas av backenden vid första lånet och cachelagras därefter; misslyckade skapningar cachas inte.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Alternativ är en kopierbar byggare som kapslar kontraktets `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` är en linjär hantel: att ta över den konsumerar den och registrerar den på den aktuella kärnan, därför kan samma deskriptor inte
  // tas över två gånger.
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

## Designbakgrund

Standardbibliotekets `ToSocketAddrs` skickar text till domännamnslösning, kan alloka och kan blockera, och binder ihop numerisk parsning med namnlösning i samma väg. `hio_net` hanterar endast numeriska adresser: text skickas in-place till `SocketAddr::parse` och domänsträngar lämnas till `hio_dns` på överliggande nivå. `ToSockAddr` använder ett trait för att enhetligt hantera text, `SocketAddr`, adress- och porttupler samt arrayer som källor; protokollkoden behöver inte skilja på vilken typ anroparen lämnar; `SingleAddrIter` gör att enskilda resultat kan returneras som iteratör utan boxing eller `Vec`-allokering.

Val av buffertpool beror på om anslutningen faktiskt använder förvalt mottagande. Program som endast skickar/mottar via vanliga socketar behöver ingen drivrutinspool, och program som bara utför lite protokollanalys behöver ingen stor arena. Två `OnceCell` skjut upp skapandet till första lånet; `NetBufPool::new` självt producerar ingen heap-tilldelning, och `NetCore::new` tilldelar bara en `Rc` för det delade handtaget. `driver_pool` misslyckade resultat skrivs inte in i sloten, så att ett tillfälligt fel inte gör poolen permanent otillgänglig. Drivrutinspoolen allokeras i fasta block av bakändet, lokalpoolen mappar arena per storlekssklass – de har olika ändamål och utlöser inte varandra.

Arenan expanderar vid trafiktoppar; efter toppen upptar fria block fortfarande mappade sidor. Varje kärna har redan executorns återvinnings-tick, så poolen behöver bara registreras som `ReclaimHook` utan att själv ha en timer eller bakgrundstråd. En sekunds granularitet räcker för att återvinna ledigt minne utan att själv bli en belastning. Återvinningen sitter på executorn, inte poolen: frihetsbedömningen har en enhetlig klocka, poolen behöver inte ha en timer eller anta att den är i en körande slinga.

En socket-deskriptor kan endast registreras en gång; `Unbound` skriver in denna begränsning i typsystemet genom konsumtionsbaserad `adopt`: handtaget skickas per värde och existerar inte längre efter övertagande. Pooltillståndet tillhör en kärna, och `NetBufPool` `!Send + !Sync` gör delning mellan trådar till ett kompileringsfel. Mellan kärnor flyttas endast `Unbound`, vars råa handtag är `Send`. Ingen atomär counter eller lock behövs – korrektheten säkerställs av ägande snarare än synkroniseringsprimitiver.

## Prestandautvärdering – detaljer

${ ./bench/detail.md }
