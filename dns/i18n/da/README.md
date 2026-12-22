# hio_dns

hios DNS-resolutionslag. Det udfører domainnavnsforespørgsler i en single-core asynkron runtime uden at lægge synkrone blokerende kald som `getaddrinfo` ud i en trådpulje. Sockets leveres af [hio_net](https://docs.rs/hio_net), og send/modtag-driverkontrakten af [hio_trait](https://docs.rs/hio_trait).

Spørgselsbeskeder skrives til en fast stakkobuffer, og svarene parse's på den oprindelige besked; de parsete resultater cache's efter TTL i kerne, og samtidige opslag med samme navn udsender kun én netværksbesked. Dual-stack-domæner løses parallel efter RFC 8305 for `A` og `AAAA`, hvorefter en skiftende adresseliste bruges til konkurrence ved opbygning af forbindelse.

Som standard bruges kun UDP. Når `tcp`-featuret aktiveres, tilføjes `resolve_auto`, `connect_happy` og `connect_happy_with`, og afklippede svar skiftes automatisk til TCP-spørgsmål.

## Ydeevneevaluering

${ ./bench.md }

## Kærnemæssige egenskaber

- Kodning/dkodning uden heap: `encode_query` skriver spørgsmålet til et 1232-bytes stakarray og inkluderer en EDNS0 OPT-record, der erklærer 1232 bytes UDP-payload; `decode_reply` læser responsen in-place og springer OPT over. Kompressionspegepeger tillader kun strengt baglæns spring; springantal, målgrenser og navnelængde er alle begrænset, og onde cirkulære pegepeger giver `PointerLoop` eller `MalformedPkt`.
- Kompakt TTL-cache: Dobbeltlænket LRU med fast grænse, hvor pladser genbruges fra en ledig list; cache'ns stør fastes når grænsen er nået. Hver post registrerer et absolut udløbetidspunkt, og en 1 Hz genopvindingskrog fjerner forældede poster.
- Samling af igangværende opslag: Samtidige opslag for samme `(domæne, type)` deler én `Notify`; kun den første kalder tilgår netværket, mens de øvrige kalder læser samme resultat efter opvågning. Hvis lederen afbrydes, offentliggøres et timeout-resultat, så senere kalder ikke hænger evigt.
- Dual-stack race: `AAAA` og `A` forespørges samtidigt. Hvis `A` lykkes først, får `AAAA` 50 millisekunders grace-tid; hvis `AAAA` lykkes først, fortsætter `A` med at forespørge, da kun IPv4-listen kan bruges som fallback efter at alle IPv6-forsøg er fejlet. Hvis en familie fejler eller er tom, fortsætter den anden familie med at vente indtil sin egen forespørgselstid udløber, i stedet for at opgive for tidligt på grund af en enkelt families fejl. Ved oprettelse af forbindelse sorteres IPv6 og IPv4 skiftevis, og forsøg initieres med 250 millisekunders interval; hvis det eneste pågående forsøg fejler, initieres næste adresse umiddelbart, og den første vellykkede forbindelse annullerer alle tabende opgaver og frigiver deres sockets.
- To stier: UDP og TCP. Almindelige svar går over UDP; navneservers' sockets og modtagebuffere genbruges pr. server; når `tcp`-feature er aktiveret og driveren implementerer `TcpDriver`, oversættes svar med truncation-flag automatisk til TCP-forespørgsler med to bytes længdepræfiks.
- Systemkonfiguration: `load_system_cfg` læser `/etc/resolv.conf` og `/etc/hosts` på Unix; på Windows læses `%SystemRoot%\System32\drivers\etc\hosts`, og loopback-adressen for `localhost` tilføjes altid. Hvis filer mangler, falder systemet tilbage til `127.0.0.1:53` og en tom hostmap; adfærden er konsistent i sandbox- og Miri-miljøer.

## Filstruktur

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` og beskyttelse mod komprimerede pointer.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` og `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU-pladsetabel og samling af igangværende opslag.
- `src/resolver/`: `Resolver` ansvarlig for hostmap, cache, UDP-forespørgsler og TCP-fallback; `mod.rs` indeholder delte tilstande og en enkelt forespørgselsindgang, `future.rs` er returntypen for enten klar eller ubesvaret, `udp.rs` og `tcp.rs` er henholdsvis de to transmissionsveje.
- `src/eyeball.rs`: Adresseskiftning, dual-stack opløsningskonkurrence og forbindelseskonkurrence.
- `examples/dns_resolve.rs`: Fulldemonstration af opløsning, adresseskiftning og konkurrence.

## Brug og interface

Følgende fuldt kørbart eksempel svarer til `examples/dns_resolve.rs`:

```rust
//! Resolvent en dual-stack-domain og initier racet på de modtagne adresser.
//!
//! Programmet kører på en deterministisk hukommelsesbagende: en opgave optræder som navneserver, og resolveren sender/modtager
//! virkelige datagrammer over den simulerede netværksforbindelse, mens eksekventoren fremrykker den simulerede clock. Derfor er rækkefølgen af udskrevne adresser konsistent på alle
//! platforme.
//!
//! Når `--features tcp` er aktiveret, bruger eksemplet også [`hio_dns::connect_happy`] til at
//! resolve og oprette forbindelse: den genforespørger først truncerede UDP-svar over TCP og anvender derefter samme forbindelsesrace.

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

/// Porten for eksempel-forbindelsen.
const PORT: u16 = 8080;
/// TTL for hvert svar returneret af eksemplets server.
const TTL: u32 = 60;

/// Åbn og overtage en ubunden streaming-socket.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Bind et datagram-socket på en midlertidig loopback-port.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Konstruer svar-flagordet med valgfrit truncation-flag.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Echo `query`s spørgsmål med en loopback-adresse som svar.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT i slutningen af forespørgslen echoes ikke i svaret.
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

/// Svar `127.0.0.1` på `A` og `::1` på `AAAA`, indtil loopet droppes.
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

## Opløsningsgrænseflade

`Resolver::resolve` henter værdier i rækkefølgen hostmap, TTL-cache, in-flight konsolidering og UDP-forespørgsel, og returnerer en adresseliste af den anmodede type `AddrList` (`SmallVec<[IpAddr; 4]>`, almindelige 1-4 adresser optager ikke heap). Domainnavne normaliseres til små bogstaver, og en afsluttende prik fjernes; IP-litteraler returneres som sig selv.

`Resolver::resolve_one` er en synkron enkeltadresseprobe på samme hostmap: hvis navnet er normaliseret og posten kun mapper én adresse fra den anmodede familie, returneres `IpAddr` direkte uden at konstruere en future — velegnet til kaldere, der kun behøver én adresse; ellers returneres `None`, og `resolve` fortsætter med at tjekke cache og netværk.

Den returnerer `ResolveFuture`: et single-addresse-hostmap-hit springer navne-normalisering over, gemmer kun den enkelte adresse og samler den ved første poll — både opslaget og denne samling inlines i kalderen; cache- eller andre hostmap-hits giver ligeså resultatet direkte ved første poll; kun en reel forespørgsel medfører boxing- og transmissionsomkostninger, og netværksstatemaskinen er boxed som trait-object, så den fremtidige type bærer ikke længere dens konkrete typeparameter.

`Resolver::resolve_auto` er tilgængelig, når `tcp`-feature er aktiveret. Den følger først samme UDP-sti og skifter ved modtagelse af truncation-flag automatisk til TCP-forespørgsel og skriver det fulde resultat i den samme cache; datagrammer, som kernelen har beskåret til sin egen buffer og som derfor ikke bærer truncation-flag men ikke kan parses, skifter også til TCP.

`connect_happy` bruger også `Resolver::resolve_auto` til dual-stack opløsning, så trunkeerede UDP-svar først udfyldes via TCP, før forbindelseskonkurrence påbegyndes.

`connect_happy_with` er den generelle form af samme proces: ud over resolver, domænenavn og port accepteres også `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, hvor kalleren bestemmer, hvordan forbindelsen oprettes; vinderen returneres sammen med sin adresse. `connect_happy` er blot den indbyggede `dial`, der bruger `NetCore` til at åbne og overtage TCP-streamen.

Uret i `Resolver<D, C = SystemClock>` kan udskiftes. `Resolver::new` bruger systemuret og standardcachen; `Resolver::with_cache` accepterer `Rc<DnsCache<C>>` med et brugerdefineret ur, hvilket letter test eller deling af eksisterende resultater; `core`, `cfg` og `cache` låner henholdsvis netværkernen, konfigurationen og cachen.

## Kodekgrænseflade

`QType` repræsenterer `A`, `AAAA` eller `TXT`. `encode_query` skriver en rekursiv forespørgsel med EDNS0 OPT i kalderens 1232-bytes array og returnerer længden; `decode_reply` validerer transaktionsnummer, responsbit og kompressionspegepeger, og ekstraherer truncation-flag, minimum TTL og adresse-records. `decode_txt_li` parser TXT-records i samme datagram.

## Konfigurationsgrænseflade

`DnsCfg` gemmer listen over navneservere, hosttabellen, enkelt timeout og antal gentagsrunder. Standardtimeout er 2 sekunder, med to gentagsrunder. `with_host_map` accepterer enhver værdi, der kan konverteres til `AddrList`. Både `HashMap<String, Vec<IpAddr>>` og resultatet fra `parse_host_file` kan indstilles direkte.

`parse_resolv_conf` og `parse_host_file` er rene tekstparsefunktioner, der ikke tilgår filsystemet. `load_system_cfg` læser platformfiler og udfylder konfigurationen; ved manglende filer bevares loopback-server og tom værteliste.

## Cachegrænseflade

`DnsCache<C = SystemClock>` gemmer adresselister med `QueryKey` som nøgle. `new` bruger systemuret, `with_clock` accepterer et brugerdefineret ur; begge kalder `enable_reclaim` for at registrere en 1 Hz reclamationshook, når de allerede befinder sig i en kernecontext. Hook'en holder en svag reference via `hio_exec::WeakReclaim` og forlænger ikke cacheens levetid; den afregistreres ved `Drop`. `insert` skriver med sekunds-TTL, `get` læser og opdaterer LRU-ordningen, `evict_expired` rydder forældede poster øjeblikkeligt; `now_ns`, `len` og `is_empty` bruges til observation.

## Konkurrencegrænseflade

`interleave_addr_li` genererer en skiftende liste over måladresser, alternerende IPv6 og IPv4.

`race_resolve` opløser begge adressefamilier parallelt. Hvis `A` kommer først, får `AAAA` 50 millisekunders opstyrke-tid; hvis `AAAA` kommer først, fortsætter `A` med at køre, og den IPv4-baserede fallback-liste bevares. Når `tcp`-featuret er aktiveret, er `race_resolve_auto` også tilgængelig og falder automatisk tilbage til TCP-query ved UDP-trunkering.

`race_connect` starter forbindelsesforsøg én ad gangen med givet interval; når det første vellykkede resultat returneres, afbrydes de øvrige opgaver.

`connect_happy_with` er tilgængelig, når `tcp`-featuret er aktiveret, og samler opsløsning, adresseinterleaving og forbindelsesrace i ét kald, hvor kalleren stiller `dial` til rådighed; den vinnende forbindelse samt modpartens adresse returneres. `connect_happy` er den indbyggede TCP-udgave, der direkte returnerer `D::Sock`.

## Detaljeret ydeevneevaluering

${ ./bench/detail.md }
