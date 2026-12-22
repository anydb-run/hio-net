# hio_dns

DNS-parsingslaget i hio. Det fullfører domenenavnssøk i en enkjernet asynkron kjørhetstid og legger lengerre synkron blockerende kall som `getaddrinfo` i et tråd-pool. Sokkene hentes fra [hio_net](https://docs.rs/hio_net), og kontraktene for send- og mottadriverne hentes fra [hio_trait](https://docs.rs/hio_trait).

Forspørselspakker skrives til en fast stakkpuffert, og responsen tolkes i originalpakken; resultater oppbevares i en kjerneintern caché etter TTL, og samtidige oppslag med samme navn sender kun én nettopakke. Dual-stack-domener løses parallelt for `A` og `AAAA` i henhold til RFC 8305, deretter konkurreres om tilkobling ved hjelp av en vekslevis addresseliste.

Som standard brukes kun UDP. Når `tcp`-egenskapen er aktivert, legges `resolve_auto`, `connect_happy` og `connect_happy_with` til, og avbrutte svar skiftes automatisk til TCP-sporinger.

## Ytelsesvurdering

${ ./bench.md }

## Hovedfunksjoner

- Stabel-fri kodning/avkodning: `encode_query` skriver spørsmålet inn i en stakkarray på 1232 byte og inkluderer en EDNS0 OPT-post som erklærer en UDP-pålastning på 1232 byte; `decode_reply` leser svaret på plass og spripter OPT. Komprimerte pekere tillater kun strengt bakoverhopp; antall hopp, målområde og navnelengde har alle øvre grenser. Malisiøse sirkulære pekere gir `PointerLoop` eller `MalformedPkt`.
- Kompakt TTL-caché: dobbeltlenket LRU med fast øvre gren, slott gjenvinnes fra en ledig liste, og cachéen stopper å vokse når grenen er nådd. Hvert element registrerer et absolutt utløpstidspunkt, og en 1 Hz-ryddingshak fjerner utgåtte elementer.
- Sammenstilling av løpende spørringer: Samtidige spørringer med samme `(domene, type)` deler én `Notify`; kun den første kalleren aksesserer nettverket, de andre leser samme resultat etter å være våknet. Hvis lederen oppheves, publiseres et timeout-resultat, og sent ankomne henger ikke fast permanent.
- To-stakksjø: spørre etter `AAAA` og `A` samtidig. Når `A` lykkes først, får `AAAA` 50 millisekunders oppkjøpingstid; når `AAAA` lykkes først, fortsetter `A` med spørringen fordi kun IPv4-listen kan brukes som tilbakefall når alle IPv6-forsøk har mislykkes. Når én familie mislykkes eller er tom, fortsetter den andre frem til egen spørringstidskutt, uten å gi opp tidlig pga. én familiens feil. Ved tilkobling sorteres IPv6 og IPv4 vekslende, og forsøkene startes med 250 millisekunders mellomrom; når det eneste løpende forsøket mislykkes, startes neste adresse umiddelbart, og den første vellykkede tilkoblingen avbryter alle tapt oppgaver og henter inn sokkene deres.
- To veier, UDP og TCP: vanlige svar sendes via UDP, og navneserversokket og mottaksbufferen gjenbrukes per server; når `tcp`-funksjonen er aktivert og driveren implementerer `TcpDriver`, endres svar med avbruddsflag automatisk til en TCP-spørring med foranstilt av to bytes lengdeprefiks.
- Systemkonfigurasjon: `load_system_cfg` leser `/etc/resolv.conf` og `/etc/hosts` på Unix; på Windows leses `%SystemRoot%\System32\drivers\etc\hosts`, og loopback-adressen for `localhost` settes alltid. Ved mangel på filer tilbakestilles til `127.0.0.1:53` og tom vertstabell, og atferden er konsistent i sandbox- og Miri-miljøer.

## Filstruktur

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` og beskyttelse mot kompreserte pekere.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` og `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU-slottetabell og sammenstilling av løpende spørringer.
- `src/resolver/`: `Resolver`, ansvarlig for vertstabell, cache, UDP-spørringer og TCP-tilbakefall; `mod.rs` for delt tilstand og enkelt spørringsinngangspunkt, `future.rs` for returntype ved klar eller pågående, `udp.rs` og `tcp.rs` for henholdsvis to transportveier.
- `src/eyeball.rs`: veksling av adresser, dual-stack-løpsløsning og tilkoblingsløp.
- `examples/dns_resolve.rs`: full demonstrasjon av løsing, veksling av adresser og løp.

## Bruk og grensesnitt

Følgende fullt kjørbar eksempel tilsvarer `examples/dns_resolve.rs`:

```rust
//! Pars en to-stakks domenenavn og start sjø på de mottatte adressene.
//!
//! Programmet kjører på en deterministisk minnebakgrunn: en oppgave spiller navneserver, parseren via simulert
//! nettverk sender/mottar ekte datagram, kjøremotoren framskrider det simulerte ur. Derfor er den utskrevne adresserekkefølgen på alle
//! plattformer identisk.
//!
//! Når `--features tcp` er aktivert, parser eksemplet også via [`hio_dns::connect_happy`]
//! og etablerer tilkobling: den forsøker først med TCP de avbrutte UDP-svarene, før den pålegger samme tilkoblingssjø.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  rc::Rc,
  time::Duration,
};

use hio_buf::{LocalBuf, LocalBufMut};
#[cfg(feature = "tcp")]
use hio_dns::connect_happy;
use hio_dns::{
  DnsCfg, EDNS_OPT_LEN, MAX_PKT_LEN, QType, Resolver, interleave_addr_li, race_connect,
};
use hio_exec::Executor;
use hio_mock::{MockDriver, MockSock};
use hio_net::{NetCore, SockOpt};
use hio_trait::{Domain, DriverCfg, IoResult, SockType, TcpDriver, UdpDriver};

/// Port for eksemplens tilkobling.
const PORT: u16 = 8080;
/// TTL for hvert svar fra eksemplens server.
const TTL: u32 = 60;

/// Åpne og overtak ett ubundet strøm-sokk.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Binde et datagram-sokk på en midlertidig loopback-port.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Konstruer et svar-flaggord, med valgfri avbruddsbit.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Ekko spørsmålet fra `query` med en loopback-adresse som svar.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT i slutten av spørringen ekkes ikke i svaret.
  let question = &query[..query.len() - EDNS_OPT_LEN];
  let mut out = question.to_vec();
  out[2..4].copy_from_slice(&reply_flag(false, 0).to_be_bytes());
  out[6..8].copy_from_slice(&1u16.to_be_bytes());
  out[8..12].fill(0);
  let qtype_off = question.len() - 4;
  let qtype = u16::from_be_bytes([question[qtype_off], question[qtype_off + 1]]);
  out.extend_from_slice(&[0xC0, 0x0C]);
  out.extend_from_slice(&qtype.to_be_bytes());
  out.extend_from_slice(&1u16.to_be_bytes());
  out.extend_from_slice(&TTL.to_be_bytes());
  match ip {
    IpAddr::V4(v4) => {
      out.extend_from_slice(&4u16.to_be_bytes());
      out.extend_from_slice(&v4.octets());
    }
    IpAddr::V6(v6) => {
      out.extend_from_slice(&16u16.to_be_bytes());
      out.extend_from_slice(&v6.octets());
    }
  }
  out
}

/// Svar `127.0.0.1` på `A` og `::1` på `AAAA`, til loopen forkastes.
async fn serve(driver: Rc<MockDriver>, sock: MockSock) {
  loop {
    let (res, buf) = driver
      .udp_recv_from(&sock, LocalBufMut::with_cap(MAX_PKT_LEN))
      .await;
    let Ok((n, src)) = res else {
      continue;
    };
    let query = &buf.as_slice()[..n];
    let qtype_off = query.len() - 4 - EDNS_OPT_LEN;
    let qtype = u16::from_be_bytes([query[qtype_off], query[qtype_off + 1]]);
    let ip = if qtype == QType::Aaaa.code() {
      IpAddr::V6(Ipv6Addr::LOCALHOST)
    } else {
      IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let pkt = reply_pkt(query, ip);
    let _ = driver
      .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
      .await;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let (server, nameserver) = bind_udp(&core)?;
  let _server_task = exec.spawn(serve(Rc::clone(&driver), server));

  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(1);
  let resolver = Resolver::new(core.clone(), cfg);

  let listener = open_stream(&core)?;
  core
    .driver()
    .tcp_bind(&listener, SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)))?;
  core.driver().tcp_listen(&listener, 16)?;

  exec.block_on(async {
    let v4_li = resolver.resolve("example.com", QType::A).await?;
    let v6_li = resolver.resolve("example.com", QType::Aaaa).await?;
    println!("A    {v4_li:?}");
    println!("AAAA {v6_li:?}");

    let addr_li = interleave_addr_li(&v6_li, &v4_li, PORT);
    println!("race {addr_li:?}");
    let dial_core = core.clone();
    let sock = race_connect(addr_li, Duration::from_millis(250), move |addr| {
      let core = dial_core.clone();
      async move {
        let unbound =
          core.open_unbound(Domain::from_addr(addr), SockType::Stream, &SockOpt::new())?;
        let sock = unbound.adopt(core.driver())?;
        core.driver().tcp_connect(&sock, addr).await?;
        Ok(sock)
      }
    })
    .await?;
    println!("connected {:?}", core.driver().tcp_peer_addr(&sock)?);
    drop(sock);

    #[cfg(feature = "tcp")]
    {
      let (sock, peer) = connect_happy(&resolver, "example.com", PORT).await?;
      println!("happy {peer:?}");
      drop(sock);
    }
    Ok::<(), Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## Oppslagsgrensesnitt

`Resolver::resolve` henter verdier i rekkefølgen vertstabell, TTL-cache, samling av likeverdige, UDP-spørring, og returnerer adresselisten for forespurte type som `AddrList` (`SmallVec<[IpAddr; 4]>`, vanlige ett til fire adresser benytter ikke stabel). Domenenavn normaliseres til små bokstaver og avsluttende punktum fjernes; IP-literaler returneres ubehandlede.

`Resolver::resolve_one` er en synkron enkeltadresse-probe mot samme vertstabell: når navnet er normalisert og oppføringen kartlegges kun til én adresse i forespurte familien, returneres `IpAddr` direkte uten å konstruere en fremtid, egnet for kallere som kun trenger én adresse; ellers returneres `None`, og `resolve` fortsetter med cache og nettverk.

Den returnerer `ResolveFuture`: treff i vertstabell med enkeltadresse spripper navnenormalisering, lagrer kun den enkelte adressen og monterer resultatet ved første poll – oppslag og montering inlines i kalleren; treff i cache eller i øvrige vertstabeller gir også resultatet direkte ved første poll; kun ved faktisk initiering av en spørring pådras boksings- og overføringskostnad, og nettverkstilstandsmaskinen boks som trait-objekt, slik at fremtidstypen lengerre bærer sin konkrete typeparameter.

`Resolver::resolve_auto` er tilgjengelig når `tcp`-funksjonen er aktivert. Den går først gjennom samme UDP-vei, og bytter automatisk til TCP-spørring ved mottak av avbruddsflag, og skriver det komplette resultatet inn i samme cache; når kjernen kuttrer overdimensjerte datagram til sin egen buffer – slik at svaret mangler avbruddsflag likevel ikke kan tolkes – byttes dette også til TCP.

`connect_happy` løser også dual-stack-adresser via `Resolver::resolve_auto`, så avklippede UDP-svar fullføres først via TCP før de går inn i tilkoblingsløpet.

`connect_happy_with` er den generelle formen av samme prosess: i tillegg til resolver, domene og port, tar den imot `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, hvor kalleren bestemmer hvordan tilkoblingen etableres. Vinneren returneres sammen med sin adresse. `connect_happy` er bare den innebygde `dial` som bruker `NetCore` til å åpne og ta over TCP-strømmen.

Klokken i `Resolver<D, C = SystemClock>` kan byttes ut. `Resolver::new` bruker systemklokken og standardmellomlagring. `Resolver::with_cache` tar imot `Rc<DnsCache<C>>` med en tilpasset klokke, noe som letter testing eller deling av eksisterende resultater. `core`, `cfg` og `cache` låner henholdsvis nettverkskjernen, konfigurasjonen og mellomlagringen.

## Kodekgrensesnitt

`QType` representerer `A`, `AAAA` eller `TXT`. `encode_query` skriver en rekursiv spørring med EDNS0 OPT inn i kallerens stakkarray på 1232 byte og returnerer lengden; `decode_reply` validerer transaksjonsnummer, svari-bit og komprimerte pekere, og uttrekker avbruddsflag, minste TTL og adresseposter. `decode_txt_li` tolker TXT-postene i samme pakke.

## Konfigurasjonsgrensesnitt

`DnsCfg` lagrer listen over navneservere, vertstabellen, enkelttimeouten og antall gjentaksrunder. Standard timeout er 2 sekunder, med to runder med gjentakelser. `with_host_map` aksepterer enhver verdi som kan konverteres til `AddrList`; både `HashMap<String, Vec<IpAddr>>` og resultatet fra `parse_host_file` kan overleveres direkte.

`parse_resolv_conf` og `parse_host_file` er rene tekstparsing-funksjoner og aksesserer ikke filsystemet. `load_system_cfg` leser plattformfiler og fyller inn konfigurasjonen; når filer ikke eksisterer, beholtes loopback-serveren og tom verdtavle.

## Cache-grensesnitt

`DnsCache<C = SystemClock>` lagrer adresselister med `QueryKey` som nøkkel. `new` bruker systemklokken, mens `with_clock` tar imot en tilpasset klokke. Begge kaller `enable_reclaim` for å registrere en 1 Hz-gjenbrukskrokk når de allerede befinner seg i en kjernekontekst. Krokken holder en svak referanse via `hio_exec::WeakReclaim` og forlenger ikke levetiden til mellomlagringen. Den avregistreres ved `Drop`. `insert` skriver med sekundnøyaktig TTL, `get` leser og oppdaterer LRU-rekkefølgen, og `evict_expired` fjerner utløpte poster umiddelbart. `now_ns`, `len` og `is_empty` brukes til observasjon.

## Løpsgrensesnitt

`interleave_addr_li` genererer en vekslevis IPv6 og IPv4 addresseliste.

`race_resolve` løser to adressefamilier parallelt. Når `A` kommer først, får `AAAA` 50 millisekunder med innhentingsbuffer; når `AAAA` kommer først, fortsetter `A` å kjøre, og beholdes som IPv4-reserveliste. Når egenskapen `tcp` er aktivert, tilbys også `race_resolve_auto`, som automatisk faller tilbake til TCP-spørringer ved UDP-avklipping.

`race_connect` starter tilkoblingsforsøk én for én med gitt intervall, og når det første vellykkede resultatet returneres, oppheves de gjenstående oppgavene.

`connect_happy_with` er tilgjengelig når `tcp`-egenskapen er aktivert. Den kombinerer oppslag, adresseinterlass og tilkoblingsløp i ett enkelt kall, hvor kalleren leverer `dial`. Den returnerer den vunne tilkoblingen og motpartens adresse. `connect_happy` er den innebygde TCP-versjonen, som direkte returnerer `D::Sock`.

## Ytelsesvurdering – detaljer

${ ./bench/detail.md }
