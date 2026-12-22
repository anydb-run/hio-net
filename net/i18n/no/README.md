# hio_net

Det felles grunnlaget for hio-nettverksstacken. Den samler de delene alle transportbakhender har felles i ett felles lag: parsing av adresselittaraler på plassen, per-kjerne late bufferpuler, sokkevalternativbygger, og lineære sokkelhåndtak som ennå ikke er overtatt av noen kjerne.

Grensesnittene er utformet rundt en enkjernet hendelsesløkke. `NetCore<D>` holder en driver og en bufferpool, `Unbound<D>` representerer en konfigurert men ikke registrert socket, og `ToSockAddr` parserer kun numeriske adresser uten domenenavnssøk.

## Ytelsesvurdering

${ ./bench.md }

## Sentrale egenskaper

- Null-allokerende adressparsning: `to_sock_addr` og `first_sock_addr` i `ToSockAddr` parserer tekst in place til `SocketAddr` uten domenenavnspes. `SingleAddrIter` lagrer resultatet i en på-stack `Option<SocketAddr>`, og `size_hint`, `count` og `ExactSizeIterator::len` utledes alle fra dette ene feltet. Implementert for `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` og `&T`; ugyldig tekst gir `NetError::InvalidAddr`, tom kilde gir `NetError::EmptyAddr`.
- Late bufferpooler: `NetBufPool<D>` bruker to `OnceCell`-instanser for henholdsvis driver-styrte pool og lokal arena-pool. `NetBufPool::new` og `NetCore::new` etablerer bare tomme plaser uten å allokere bufferer; `driver_pool` ber først `NetDriver::buf_pool_new` om en pool ved første kall, og feil lagres ikke—neste kall forsøkes på nytt; `local_pool` etablerer poolen med `BufPool::with_cfg` ved første kall. `alloc(size)` velger den minste `SizeClass` som rommer `size`, mens `alloc_class(class)` henter den angitte strelase direkte.
- 1 Hz gjenvinnskrok: Hvis den lokale pulen allerede er inne i `hio_exec::CoreContext` ved opprettelse, registreres den som `ReclaimHook` via `hio_exec::try_register_reclaim`, og utførelsens sekundvis gjenvinningstakt kaller deretter `on_reclaim` for å frigjøre ledige arenaer. `is_reclaim_registered` rapporterer registreringsresultatet; hvis pulen ikke er i konteksten, forblir den uregistrert, slik at man kan opprette pulen før startløkken. `trim_idle_rss(now_ns)` utløser manuelt samme gjenvinningsprosess hvis pulen allerede eksisterer; ikke-opprettede puler opprettes ikke av dette; `NetBufPool` avregistrerer kroka ved destruksjon.
- Lineære sokkelhåndtak: `Unbound<D>` kapsler inn `NetDriver::UnboundSock` og flyttes pr verdi tvers gjennom tråder; `adopt` forbruker håndtaket og kaller `NetDriver::sock_adopt` på målkjernen, slik at samme deskriptor ikke kan registreres to ganger. `OwnedSock<D>` er eieren av et registrert håndtak, lagrer håndtaket i `ManuallyDrop` og frigjør det synkront ved destruksjon; `close` og `into_parts` overgir håndtaket pr verdi til driverens fullføringskallebake eller en annen kapsling. `SockOpt` er en kopierbar bygger for `SockCfg` og tilbyr `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` og `with_v6_only`; de to bulk-setningsmetodene gjenbruker `SockCfg`s implementasjon direkte. `NetCore<D>` deler driver og pul gjennom to `Rc`, og `clone` øker bare referanseantallet.
- Lav kopling og ingen trådsynkronisering: crate'et avhenger bare av `hio_trait`, `hio_buf` og `hio_exec` i tillegg til `thiserror`, og er ikke avhengig av `hio_sync`, `hio_dns` eller protokoll-crate'er. `NetBufPool` bruker `PhantomData<*mut ()>` for å opprettholde `!Send + !Sync`; `NetCore<D>` arver den samme begrensningen via `Rc<NetBufPool<D>>` i den. Tvers gjennom tråder flyttes bare eierskapet til `Unbound<D>`. Tilstanden i pulen organiseres med `Rc`, `Cell` og `RefCell`, uten atomære instruksjoner eller låser.

## Filstruktur

- `src/lib.rs`: Modulliering, crate-nivå-dokumentasjon, globale lint-begrensninger og crate-rot-re-eksporteringer.
- `src/error.rs`: Feilgreiene til `NetError`, `Result<T>`-alias og konvertering til `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` og alle adresskildekjeldene.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` og `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` og `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, generisk `ReuniteError<R, W>`, og makroene `forward_half!` og `split_io!`; låne- og eierskapshalvdeler samt les/skriv-trait-implementasjoner for TCP og UDS gjenbrukes av dem.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` og `DEFAULT_BACKLOG`, felles for TCP- og UDS-lyttere. Den serielle løkken avsluttes bare ved mislykket mottak; behandlerfeil påvirker bare sin egen forbindelse; `serve_with` overgir hver behandlerfeil til kallebaken.
- `examples/net_base.rs`: Fullstendig demonstrasjon av adressparsning, late bufferpooler og ubundne sokker.

## Bruk og grensesnitt

Følgende fullt kjørbart eksempel samsvarer med `examples/net_base.rs`:

```rust
//!  Parser sokkeadresser på plassen, låner late opprettede pulebufferer, og overtar et lineært ubundet sokkel på én kjerne.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

///  Parser tekst- og verdikilder uten å røre hopen.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  //  Tekstlittaraler parse på plassen: ingen DNS-søk, ingen mellomliggende strenger. IPv4 og IPv6
  //  littaraler deler samme inngang.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  //  Adresseverdi med port eksisterer allerede i minnet; tupelkilden kapsler den bare inn i `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

///  Oppretter to puler ved første bruk og overtar ett ubundet sokkel.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  //  `NetCore::new` kapsler en uinitialisert pul: begge reservepuler finnes ikke ennå, så kjernens konstruksjon
  //  allokerer ingen bufferlagring.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  //  Arena-pulen opprettes først ved lokal låning. Siden vi da er inne i kjernens kontekst, registrerer pulen også
  //  sin 1 Hz gjenvinnskrok.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  //  `alloc` velger den minste størrelsesklasse som rommer den etterspurte størrelsen.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  //  Driverstyrte mottakspul opprettes av bakhenden ved første låning og caches deretter; et mislykket resultat blir ikke cachet.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  //  Alternativene er en kopierbar bygger som kapsler kontrakten `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  //  `Unbound` er et lineært håndtak: overtakelse forbruker det og registrerer det på gjeldende kjerne, slik at samme deskriptor ikke kan
  //  overtas to ganger.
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

Standardbibliotekets `ToSocketAddrs` gir teksten til domenenavnsopløsning, kan allokere, kan blokkere, og binder sammen tallparsing og navnopløsning i samme vei. `hio_net` behandler bare numeriske adresser: tekst sendes videre på plassen til `SocketAddr::parse`, mens domenenavnestrenger overlates til `hio_dns` i laget over. `ToSockAddr` unifiserer via trait tekst, `SocketAddr`, adresse- og porttupler og arrayer som kilder; protokollkoden trenger ikke skille hvilken kilde kalleren gir; `SingleAddrIter` lar et enkelt resultat returneres som iterator uten boxing eller `Vec`-allokering.

Valget av bufferpool avhenger av om forbindelsen faktisk bruker driver-styrt mottak. Programmer som kun sender og mottar vanlige sokker trenger ingen driver-pool, og programmer som kun utfører begrenset protokollanalyse trenger ingen store arenaer. To `OnceCell`-instanser utsetter etablering til første lån; `NetBufPool::new` selve skaper ingen heap-alloceringer, og `NetCore::new` allokerer kun én `Rc` for delt håndtak. `driver_pool`-feil lagres ikke i plassen, for å unngå at ett transient feilgjennomgang gjører poolen permanent utilgjengelig. Driver-poolen allokates i faste blokkstørrelser av bakkenden, mens lokal poolen mapper arenaer per størrelsesklasse—de to har ulike formål og utløser ikke hverandre.

Arenaer vokser under trafikk-topp, og idle blokker okkuperer fremdeles kartlagte sider etter toppen. Siden hver kjerne allerede har eksekutoras henvistningstikk, trenger poolen kun å registreres som `ReclaimHook`—ingen egen timer eller bakgrunnstråd. Ett sekunds oppløsning er tilstrekkelig for å hente tilbake idle minne uten at henvistningen i seg selv blir en belastning. Henvistning er koblet til eksekutoren, ikke poolen: idle-bestemmelse har en felles klokkekilde, poolen trenger ikke å inneha en timer, og den forutsetter ikke at den befinner seg i en kjørende løkke.

Socket-deskriptorer kan kun registreres én gang. `Unbound` bruker forbrukende `adopt` for å skrive denne begrensningen inn i typesystemet: håndtaket overgis som verdi, og etter overtakelse eksisterer originalverdien ikke lenger. Pooltilstand tilhører én kjerne; `!Send + !Sync` på `NetBufPool` gjør tverrtrådsdeling til en kompilasjonsfeil. Tverrtrådsflytting gjelder kun `Unbound`, hvis råe håndtak er `Send`. Dette krever ingen atomare tellere eller låser—korrekthet garanteres av eierskap, ikke synkroniseringsprimitiver.

## Ytelsesvurderingsdetaljer

${ ./bench/detail.md }
