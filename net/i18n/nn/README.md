# hio_net

Den felles grunnstenen i hio-nettstaden. Han samlar dei delane som er felles for alle transportsbakeendar i eitt lag: på-sted-parsing av adresseliteralar, per-kjerne, på-krav oppretta bufferpussar, ein byggjar for sokkelalternativ, og lineære sokkelhendelar som en kjerne enno ikkje har tekke på.

Interfasset er bygd rundt ein hendingssyklus for ein enkelt kjerne. `NetCore<D>` inneheld ein drivar og eit bufferull, `Unbound<D>` står for ein konfigurert men ikkje registrert sokkel, og `ToSockAddr` tolkar berre numeriske adressar utan å slå opp domenenamn.

## Ytingsvurdering

${ ./bench.md }

## Sentrale eigenskapar

- Nullallokering-adressatolking: `to_sock_addr` og `first_sock_addr` hos `ToSockAddr` tolkar tekst in place til `SocketAddr` utan domenenamnsslag. `SingleAddrIter` lagrar resultatet i eit stakkbasert `Option<SocketAddr>`-felt, og `size_hint`, `count` og `ExactSizeIterator::len` blir alle utleda frå dette eitt felta. Implementert for `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` og `&T`; ugyldig tekst gir `NetError::InvalidAddr`, tom kjelde gir `NetError::EmptyAddr`.
- Tregt bufferull: `NetBufPool<D>` brukar to `OnceCell`-instansar til å halde drivarhandsame bufferull og eit lokalt arena-basert bufferull. `NetBufPool::new` og `NetCore::new` opprettyr berre tomme slotar, utan å allokkere buffer; `driver_pool` ber fyrste gong krev frå `NetDriver::buf_pool_new`, feil blir ikkje melda, og neste kall forsøkjer på nytt; `local_pool` ber fyrste gong opprettar rulla med `BufPool::with_cfg`. `alloc(size)` vel den minste `SizeClass` som rommer `size`, og `alloc_class(class)` tek direkte den oppgjevne storleiksclassen.
- 1 Hz-gjenviningskrok: Dersom lokalpussen vert oppretta medan ein allereie er inne i `hio_exec::CoreContext`, vert han registrert som `ReclaimHook` via `hio_exec::try_register_reclaim`, og kvar sekund gjenvinings-tick frå utføraren kallar deretter `on_reclaim` for å frigje ledige arenaer. `is_reclaim_registered` meldar registreringsresultatet; dersom ein ikkje er i konteksten, held pussen seg uregistrert, og ein kan opprette pussen før startløkkja. `trim_idle_rss(now_ns)` utløyser manuelt same gjenviningsprosess dersom pussen allereie finst; ein pust som ikkje er oppretta vert ikkje oppretta av dette. `NetBufPool` registrerer frå seg kroka ved destruksjon.
- Lineære sokkelhendelar: `Unbound<D>` kapslar `NetDriver::UnboundSock` og vert flytta over trådar per verdi; `adopt` forbrukar hendelen og kallar `NetDriver::sock_adopt` på målkjernen, slik at same deskriptor ikkje kan registrerast to gonger. `OwnedSock<D>` er eigaren av ein registrert hendale, lagar hendelen i ein `ManuallyDrop`, og frigjev han synkront ved destruksjon; `close` og `into_parts` overleverer hendelen per verdi til fullføringskallbacken til drivaren eller til ein annan kapsling. `SockOpt` er ein kopierteleg byggjar for `SockCfg`, og gir `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` og `with_v6_only`; to av dei bulksetjingsmetodene gjenbruker implementasjonen til `SockCfg`. `NetCore<D>` deler drivar og pust via to `Rc`, og `clone` aukar berre referansetalet.
- Lav kopling og ingen trådsynkronisering: Crate avheng berre av `hio_trait`, `hio_buf` og `hio_exec` i tillegg til `thiserror`, og er ikkje avhengig av `hio_sync`, `hio_dns` eller protokollcratear. `NetBufPool` brukar `PhantomData<*mut ()>` for å halde `!Send + !Sync`, og `NetCore<D>` arvar same avgrensing via `Rc<NetBufPool<D>>` i han; over tråd vert berre eigedomen til `Unbound<D>` flytta. Tilstand i pussen er organisert med `Rc`, `Cell` og `RefCell`, utan atomar instruksjonar og lås.

## Filstruktur

- `src/lib.rs`: moduldeklarasjonar, crate-nivå-dokumentasjon, globale lint-restriksjonar og omeksport på crate-rota.
- `src/error.rs`: feilgrenar for `NetError`, `Result<T>`-alias og konvertering til `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` og alle adressakjeld-implementationar.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` og `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` og `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, generisk `ReuniteError<R, W>`, og makroa `forward_half!` og `split_io!`; utlån- og eigedomsdelar for TCP og UDS samt les/skriv-trait-implementasjonar gjenbrukar dei.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` og `DEFAULT_BACKLOG`, felles for TCP- og UDS-lyttarar. Den serielle løkkja sluttar berre ved akseptfeil, og handsamarfeil påverkar berre den eigen tilknytinga; `serve_with` overleverer kvar handsamarfeil til kallbacken.
- `examples/net_base.rs`: fullstendig demonstrasjon av adressatolking, tregt bufferull og ubundne sokklar.

## Bruk og grensesnitt

Føljande fullt kjørbar døme samsvarar med `examples/net_base.rs`:

```rust
//! På-sted-parsing av sokkeladressar, utlån frå på-krav oppretta bufferpussar, og overtekking av ein lineær ubunden sokkelhendel på ein enkelt kjerne.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Parser tekst- og verdiføretakarar utan å røre hopen.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Tekstliteralar vert handsama på staden: ingen DNS-ettersøkje, og ingen mellomstreng. IPv4- og IPv6-
  // literalar deler same inngangspunkt.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Adresseverdi med port finst allereie i minne; tupelføretakararen kapslar berre han i ein `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Oppretter to pustar ved første bruk, og tek over ein ubunden sokkel.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` kapslar ein uinitialisert pust: to reservepustar finst enno ikkje, slik at
  // konstruksjon av kjernen ikkje allokerer nokon bufferplass.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Første lokale utlån oppretter arenapusten. Sidan ein då er inne i kjernen kontekst, registrerer
  // pussen òg sin 1 Hz-gjenviningskrok.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` vel den minste storleiksgraden som rommer etterspurd storleik.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Mottaksbuffertelen som heldes av drivaren vert oppretta av bakenden ved første utlån, og
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Alternativ er ein kopierteleg byggjar som kapslar kontrakten `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` er ein lineær hendale: overtekking forbrukar han og registrerer han på gjeldande
  // kjerne, slik at same deskriptor ikkje kan tekkes over to gonger.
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

## Designbakgrunn

Standardbiblioteket sitt `ToSocketAddrs` overlèt tekst til domeneoppløying, kan alloke og kan blokke, og binde taloppløying og namnopppløying saman i same sporet. `hio_net` tek berre på seg taladressar: tekst vert på staden handsama av `SocketAddr::parse`, og domenenamn vert overlatt til `hio_dns` i lag over. `ToSockAddr` brukar ein trait for å samle tekst, `SocketAddr`, adresse-og-port-tuplar, arrayar og andre føretakarar; protokkolkode treng ikkje skilje kva føretakararen er. `SingleAddrIter` gjer at eitt enkelt resultat òg kan leverast som iteratoren utan boksing eller allokering av `Vec`.

Val av bufferull avheng av om tilkoplinga faktisk brukar handsam mottak. Program som berre sender og mottar vanlege sokklar treng ikkje drivarrull, og program som berre gjer litt protokkoltolking treng ikkje store arenaar. To `OnceCell`-instansar sekkjer opprettinga til første gong det blir lånt, `NetBufPool::new` sjølv lagar ingen stakallokeringar, og `NetCore::new` allokkerer berre éin `Rc` for det delte handtalet; feilresultat frå `driver_pool` vert ikkje skriven inn i sloten, slik at éin tilfellevis feil ikkje gjer rulla varig ubrukeleg. Drivarrullen allokkerast av bakenden med fast antall blokkar, medan lokale rull mappar arenaar etter storleiksclass; dei har ulike formål og triggar ikkje kvarandre.

Arenaar vekst ved trafikkspikar, men inaktive blokkar held fram med å okkuppere mappede sider etter at spika er over. Kvar kjerne har allereie ein innhoggstikk hjå kjørarane, og rullar berre treng registrerast som `ReclaimHook` utan eigne tidtakarar eller bakgrunnstrådar; sekundvis nøydd er nok til å hente tilbake inaktivt minne utan at innhogginga i seg sjølv vert ei byrde. Innhogginga er hengd på kjørarane, ikkje på rulla: inaktivitestesten har ein samla klokkekjelde, og rulla treng ikkje halde ein tidtakar, eller forutsatte at den er i ein køyrande syklus.

Sokkeldeskriptorar kan berre registrerast éin gong, og `Unbound` skriv denne restriksjonen inn i typesystemet via eit konsumert `adopt`: handtalet vert overlevert på verdi, og etter overtakinga finst den opphavlege verdien ikkje lenger. Rulltilstand tilhøyrer ein enkelt kjerne, og `!Send + !Sync` på `NetBufPool` gjer deling mellom trådar til ein kompileringsfeil; mellom kjernar flyttar ein berre `Unbound`, og det råe handtalet den held på er `Send`. Dermed treng ein ikkje atomariske teljarar eller lås, og korrektheten garantteirast av eigedomsrett i staden for synkroniseringsprimalar.

## Ytingsdetaljar

${ ./bench/detail.md }
