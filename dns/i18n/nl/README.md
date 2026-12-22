# hio_dns

De DNS-resolutielayer van hio. Deze voert domeinnaamopvragingen uit in een single-core asynchrone runtime en gooit synchrone blokkerende aanroepen zoals `getaddrinfo` niet meer in een threadpool. Sockets komen van [hio_net](https://docs.rs/hio_net), de stuurcontracten voor verzenden en ontvangen van [hio_trait](https://docs.rs/hio_trait).

Query-pakketten worden in een vaste stackbuffer geschreven; antwoorden worden in het oorspronkelijke pakket geparsed. Geparste resultaten worden per TTL in de kernel gecached; concurrente queries met dezelfde naam zorgen voor slechts één netwerkbericht. Dual-stack domeinen worden parallel opgelost als `A` en `AAAA` volgens RFC 8305, waarna de connectiewedstrijd met een geïntervallen adreslijst plaatsvindt.

Standaard wordt uitsluitend UDP gebruikt. Na het inschakelen van de `tcp`-feature worden `resolve_auto`, `connect_happy` en `connect_happy_with` toegevoegd; ingekorte antwoorden schakelen automatisch over naar een TCP-query.

## Prestatie-evaluatie

${ ./bench.md }

## Kernfuncties

- Allocatievrije codering en decodering: `encode_query` schrijft de vraag in een 1232-byte stakarray en voegt een EDNS0 OPT-record toe dat een UDP-payload van 1232 byte declareert; `decode_reply` leest het antwoord op zijn plek en slaat OPT over. Compressiepointers mogen uitsluitend strikt naar achteren springen; het aantal sprongen, de doelgrenzen en de naamlengte zijn beperkt, kwaadaardige cirkelpointers resulteren in `PointerLoop` of `MalformedPkt`.
- Compacte TTL-cache: een dubbelgelinkte LRU met vaste limiet, waarbij slots uit een vrijelijst hergebruikt worden; de cache groeit niet meer nadat het maximum is bereikt. Elke entry bevat een absolute vervaltijd; een ophaalhaak met 1 Hz ruimt verlopen entries op.
- Merging van lopende queries: concurrente queries met hetzelfde `(domein, type)` delen één `Notify`; alleen de eerste aanroeper gaat naar het netwerk, de overige aanroeperen lezen na het wakker worden hetzelfde resultaat. Als de leader geannuleerd wordt, wordt een time-out-resultaat gepubliceerd zodat laterkomende aanroeperen niet permanent hangen.
- Dual-stack race: gelijktijdig `AAAA` en `A` opvragen. Als `A` eerst slaagt, krijgt `AAAA` 50 milliseconden opvangtijd; als `AAAA` eerst slaagt, gaat `A` verder met opvragen, want na het mislukken van alle IPv6-pogingen is alleen de IPv4-lijst als terugval beschikbaar. Wanneer één gezin mislukt of leeg is, wacht het andere gezin door tot de eigen timeout en geeft het niet vroegtijdig op bij een mislukking van één gezin. Bij het opzetten van verbindingen worden adressen afwisselend per IPv6 en IPv4 gesorteerd, met een interval van 250 milliseconden tussen pogingen; wanneer de enige lopende poging mislukt, start het volgende adres direct; de eerst geslaagde verbinding annuleert alle overige taken en herroept hun sockets.
- Twee paden, UDP en TCP: gewone antwoorden verlopen via UDP; de nameserver-socket en ontvangstbuffer worden per server hergebruikt. Als de `tcp`-feature is ingeschakeld en de driver `TcpDriver` implementeert, wordt een antwoord met een truncatievlag automatisch omgezet in een TCP-opvraag met een twee-byte lengtevoorvoegsel.
- Systeemconfiguratie: `load_system_cfg` leest op Unix `/etc/resolv.conf` en `/etc/hosts`; op Windows leest het `%SystemRoot%\System32\drivers\etc\hosts` en voegt altijd het loopback-adres van `localhost` toe. Ontbrekende bestanden vallen terug op `127.0.0.1:53` en een lege hosttabel; in sandbox- en Miri-omgevingen blijft het gedrag consistent.

## Bestandsindeling

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` en compressievijzer-bescherming.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` en `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU-sloten en merging van lopende queries.
- `src/resolver/`: `Resolver`, verantwoordelijk voor de hosttabel, cache, UDP-opvragingen en TCP-terugval; `mod.rs` gedeelde status en ingangspunt voor één opvraag, `future.rs` het retourntype voor gereed of onuitgevoerd, `udp.rs` en `tcp.rs` respectievelijk de twee transportpaden.
- `src/eyeball.rs`: adresintervallen, dual-stack resolutiewedstrijd en connectiewedstrijd.
- `examples/dns_resolve.rs`: volledige demonstratie van resolutie, adresintervallen en wedstrijd.

## Gebruik en interface

Onderstaand volledig draaibaar voorbeeld komt overeen met `examples/dns_resolve.rs`:

```rust
//! Los een dual-stack domein op en start een race met de verkregen adressen.
//!
//! Het programma draait op een deterministische geheugenbackend: één taak doet dienst als nameserver, de resolver via gesimuleerd
//! netwerk verstuurt en ontvangt echte datagrammen, de executor stuurt de gesimuleerde klok vooruit. Daarom is de geprinte adresvolgorde op elk
//! platform identiek.
//!
//! Met `--features tcp` ingeschakeld lost het voorbeeld ook via [`hio_dns::connect_happy`] op en
//! maakt verbinding: het probeert eerst het afgekapte UDP-antwoord via TCP, en past daarna dezelfde verbindingrace toe.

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

/// De poort van de voorbeeldverbinding.
const PORT: u16 = 8080;
/// De TTL van elk antwoord dat door de voorbeeldserver wordt teruggegeven.
const TTL: u32 = 60;

/// Open en neem een ongebonden streamsocket over.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Bind een datagramsocket op een tijdelijke loopbackpoort.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Bouw het antwoordflagwoord op, met optionele truncatievlag.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Echo de vraag van `query` terug en voeg een loopback-adres als antwoord toe.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Het EDNS0 OPT-record aan het einde van de opvraag wordt niet geëcht in het antwoord.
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

/// Antwoord op `A` met `127.0.0.1` en op `AAAA` met `::1`, totdat de lus wordt afgebroken.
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

## Resolutie-interface

`Resolver::resolve` haalt waarden op in de volgorde: hosttabel, TTL-cache, lopende samenvoeging, UDP-opvraag, en geeft de adreslijst `AddrList` van het aangevraagde type terug (`SmallVec<[IpAddr; 4]>`, gewoonlijk één tot vier adressen kost geen heap). Domeinnamen worden uniform naar kleine letters omgezet en het achterste punt wordt verwijderd; IP-literals worden ongewijzigd teruggegeven.

`Resolver::resolve_one` is een synchrone enkel-adresprobe op dezelfde hosttabel: als de naam al genormaliseerd is en de tabelentry slechts één adres van het aangevraagde gezin mapt, wordt direct een `IpAddr` teruggegeven zonder een future aan te maken, geschikt voor aanroepers die weten dat ze maar één adres nodig hebben; overige gevallen geven `None` terug, waarna `resolve` de cache en het netwerk verder afvraagt.

Het geeft een `ResolveFuture` terug: een hosttabelfit met één adres slaat namenormalisatie over, bewaart het enkele adres en monteert het bij de eerste poll; zowel de tabellijst als deze montage worden inline in de aanroeper gedaan. Een cache- of overige hosttabelfit geeft eveneens direct het resultaat bij de eerste poll. Pas bij het daadwerkelijk starten van een opvraag worden de kosten van boxing en transport betaald, en de netwerkstaatsmachine wordt als trait object geboxed; het future-type draagt de concrete typeparameter niet meer mee.

`Resolver::resolve_auto` is beschikbaar met de `tcp`-feature ingeschakeld. Het volgt eerst hetzelfde UDP-pad; bij een truncatievlag wordt automatisch overgeschakeld naar TCP-opvraag en wordt het volledige resultaat in dezelfde cache geschreven. Antwoorden die de kernel zelf afkapte tot de eigen buffer en daardoor geen truncatievlag dragen maar niet ontleedbaar zijn, gaan eveneens via TCP.

`connect_happy` resoluteert eveneens via `Resolver::resolve_auto` voor dual-stack adressen, dus een getrunceerd UDP-antwoord wordt eerst via TCP aangevuld alvorens in de connectiewedstrijd te stappen.

`connect_happy_with` is de generieke vorm van dezelfde workflow: naast de resolver, domeinnaam en poort accepteert deze ook `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, zodat de aanroeper bepaalt hoe de verbinding wordt opgebouwd; de winnaar wordt samen met het betreffende adres teruggegeven. `connect_happy` is slechts de ingebouwde `dial` die met `NetCore` een TCP-stroom opent en overneemt.

De klok in `Resolver<D, C = SystemClock>` is vervangbaar. `Resolver::new` gebruikt de systeemklok en de standaardcache; `Resolver::with_cache` accepteert een `Rc<DnsCache<C>>` met een aangepaste klok, wat handig is voor tests of om bestaande resultaten te delen; `core`, `cfg` en `cache` lenen respectievelijk de netwerkcore, de configuratie en de cache.

## Codec-interface

`QType` staat voor `A`, `AAAA` of `TXT`. `encode_query` schrijft een recursive query met EDNS0 OPT in de 1232-byte array van de aanroeper en geeft de lengte terug; `decode_reply` valideert het transactienummer, de antwoordvlag en compressiepointers, en extraheert de truncatievlag, de minimale TTL en de adresrecords. `decode_txt_li` parst de TXT-records in hetzelfde pakket.

## Config-interface

`DnsCfg` slaat de namenweergiverlijst, de hosttabel, de timeout per aanvrage en het aantal herhaalrondes op. Standaardtimeout is 2 seconden, met twee herhaalrondes. `with_host_map` accepteert elke waarde die naar `AddrList` kan worden geconverteerd; zowel `HashMap<String, Vec<IpAddr>>` als het resultaat van `parse_host_file` kunnen rechtstreeks worden doorgegeven.

`parse_resolv_conf` en `parse_host_file` zijn puur tekstparsfuncties zonder bestandssysteem-toegang. `load_system_cfg` leest platformbestanden en vult de configuratie; bij ontbrekende bestanden blijft de loopback-server en de lege hosttabel behouden.

## Cache-interface

`DnsCache<C = SystemClock>` bewaart adressenlijsten met `QueryKey` als sleutel. `new` gebruikt de systeemklok, `with_clock` accepteert een aangepaste klok; beide roepen `enable_reclaim` aan om een 1 Hz-opruimhaak te registreren zodra zich in een corecontext bevindt. De haak houdt een zwakke referentie via `hio_exec::WeakReclaim` en verlengt de levensduur van de cache niet; bij `Drop` wordt de registratie ingetrokken. `insert` schrijft op basis van een TTL in seconden, `get` leest en ververs de LRU-volgorde, `evict_expired` ruimt verlopen vermeldingen direct op; `now_ns`, `len` en `is_empty` dienen ter observatie.

## Wedstrijd-interface

`interleave_addr_li` genereert in wisselende IPv6- en IPv4-volgorde de doeladreslijst.

`race_resolve` lost beide adresfamilies parallel op. Als `A` het eerst binnenkomt, krijgt `AAAA` 50 milliseconden vangtijd; als `AAAA` het eerst binnenkomt, blijft `A` doorgaan en wordt de IPv4-fallbacklijst behouden. Nadat het `tcp`-feature is ingeschakeld, wordt ook `race_resolve_auto` aangeboden, die bij UDP-truncatie automatisch terugvalt op TCP-query's.

`race_connect` start connectiepogingen één voor één op het opgegeven interval; na het eerste succesvolle resultaat worden de resterende taken geannuleerd.

`connect_happy_with` is beschikbaar bij inschakeling van de `tcp`-feature en combineert resolutie, adressen-afwisseling en verbijkingswedstrijd in één aanroep, waarbij de aanroeper de `dial` levert; het resultaat is de winnende verbinding met het tegenpartijadres. `connect_happy` is de ingebouwde TCP-versie ervan en geeft rechtstreeks `D::Sock` terug.

## Details van de prestatie-evaluatie

${ ./bench/detail.md }
