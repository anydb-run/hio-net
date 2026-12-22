# hio_dns

DNS-løysingslaget i hio. Det fullfører domeneoppslag i eit enkeltkjerna asynkront kjøreemne og legg ikkje lenger synkrone blokkerande tilkallingar som `getaddrinfo` inn i trådpuljen. Sokklar kjem frå [hio_net](https://docs.rs/hio_net), og drivkontrakten for sending og mottak kjem frå [hio_trait](https://docs.rs/hio_trait).

Spørjepakken vert skriven til ein fast stakkbuffer, og svaret vert parsa i den opphavlege pakken; oppløysingsresultata vert hurtiglagra i kjernen etter TTL, og samtidige spørjingar om same namn sender berre éi nettverkspakke. Dobbeltstakk-domenenamn vert oppløyste parallelt for `A` og `AAAA` etter RFC 8305, og deretter vert det starta eit tilkoplingskappløp med ei fletta adresseliste.

Standard er berre UDP. Når `tcp`-egenskapen er slått på, vert `resolve_auto`, `connect_happy` og `connect_happy_with` tilførde, og avklippede svar vert automatisk endra til TCP-spøyrslar.

## Yttingstest

${ ./bench.md }

## Kjerneeigenskapar

- Heapfri kode- og dekode: `encode_query` skriv spørsmålet inn i ein 1232 bytes stack-array og vedlegg ei EDNS0 OPT-oppføring som erklærer 1232 byte UDP-payload; `decode_reply` les responsen på staden og hoppa over OPT. Komprimerte peikarar tillèt berre strengt bakover-hoppar; hoppetal, målgränsar og namnslengder har alle øvre grenser, og ondsakslege løypepeikarar gjev `PointerLoop` eller `MalformedPkt`.
- Kompakt TTL-hurtiglager: Ei dobbeltlenka LRU med fast øvre grense, der plassane vert gjenbrukte frå lista over ledige plassar, og hurtiglageret ikkje veks vidare etter at grensa er nådd. Kvar oppføring lagrar eit absolutt utløpstidspunkt, og ein oppryddingskrok på 1 Hz fjernar utløpne oppføringar.
- Samanslåing av pågåande spørjingar: Samtidige spørjingar om same `(domenenamn, type)` deler éin `Notify`; berre den fyrste kallaren går på nettverket, og resten les same resultatet etter at dei er vekte. Når leiaren vert kansellert, vert det òg publisert eit tidsavbrotsresultat, slik at seinare kallarar ikkje heng for alltid.
- To-stack-racing: spørji samstundes om `AAAA` og `A`. Når `A` lykkast fyrst, får `AAAA` 50 millisekunder sinkeid; når `AAAA` lykkast fyrst, fortset `A` med spørjinga, sidan berre IPv4-lista er att som reserve etter at alle IPv6-prøvene har slått feil. Når ei adresseklasse slår feil eller er tom, fortset den andre til eiga spørjetid går ut, og gjev ikkje tidleg opp berre fordi ei klasse slår feil. Ved oppretting av tilkopling sorterer ein med IPv6 og IPv4 vekslande, og startar forsøk med 250 millisekunders intervall; når det einaste pågåande forsøket slår feil, startar ein umiddelbart neste adresse, og den fyrste vellykka tilkoplinga avbrot alle taper-oppgåver og tek attende sokkla deira.
- To vegar, UDP og TCP: vanlege responsar går over UDP, og namneserver-sokklar og mottaksbufferar blir gjentekna per server; når `tcp`-eigenskapen er aktivert og drivaren implementerer `TcpDriver`, endrast responsar med avhogg-merke automatisk til TCP-sporing med to bytes lengdeprefiks.
- Systemkonfigurasjon: `load_system_cfg` les `/etc/resolv.conf` og `/etc/hosts` på Unix; på Windows les ein `%SystemRoot%\System32\drivers\etc\hosts`, og legg alltid til loopback-adressen for `localhost`. Når filer manglar, fell ein tilbake til `127.0.0.1:53` og ein tom vertstabell; atferda er den same i sandbox- og Miri-miljø.

## Filstruktur

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` og vern mot komprimeringspekarar.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` og `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU-plasstabellen og samanslåing av pågåande spørjingar.
- `src/resolver/`: `Resolver`, ansvarleg for vertstabell, cache, UDP-sporing og TCP-fallback; `mod.rs` delt tilstand og enkel spørjetilgang, `future.rs` tilbaketype som er klar eller ventande, `udp.rs` og `tcp.rs` er to overføringsvegar.
- `src/eyeball.rs`: Adressefletting, kappløp ved dobbeltstakk-oppløysing og tilkoplingskappløp.
- `examples/dns_resolve.rs`: Full demonstrasjon av oppløysing, adressefletting og kappløp.

## Bruk og grensesnitt

Det fullstendige, køyrbare dømet under svarar til `examples/dns_resolve.rs`:

```rust
//! Løyse eitt to-stack-domene og starte racing mot dei mottatte adressene.
//!
//! Programmet kjører på ein deterministisk minnebakende: ei oppgåve spelar rolla som namneserver, og løysaren via simulert
//! nettverk mottar og sender ekte datagram, og kjøraren drivar den simulerte klokka fram. Dermed er adresseseriane som vert printa
//! like på alle plattformer.
//!
//! Med `--features tcp` aktivert, vil eksempelet òg løyse via [`hio_dns::connect_happy`]
//! og kople: det bruker fyrst TCP til å prøve att avhoggde UDP-responsar, og deretter brukar det same tilkoplings-racing.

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

/// Porten for eksempel-tilkoplinga.
const PORT: u16 = 8080;
/// TTL for kvar respons som eksemplet sin server returnerer.
const TTL: u32 = 60;

/// Opne og tek over ein ubunden stream-sokkel.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Binde ein datagram-sokkel på ein loopback-temporær port.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Bygge respons-flagget, med moglegheit for å sette avhogg-merket.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Gje att spørsmålet i `query` og vedlegg eit loopback-adressesvar.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT i slutten av spørjinga vert ikkje spegla i responsen.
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

/// Svar `127.0.0.1` for `A`, `::1` for `AAAA`, til løypa vert forkasta.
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

## Oppløysingsgrensesnitt

`Resolver::resolve` hentar verdiar i rekkjefølgje: vertstabell, TTL-cache, samanslåing av pågåande, UDP-sporing, og returnerer adresselista `AddrList` for den etterspørte typen (`SmallVec<[IpAddr; 4]>`, éin til fire adresser i vanlege tilfelle ocupere ikkje heap). Domenenamn vert samla gjorda til lavaliters og det siste punktummet vert fjerna; IP-literal returnerer seg sjølv direkte.

`Resolver::resolve_one` er ein synkron ein-adresse-prøve for same vertstabell: når namnet allereie er normalisert og oppføringa berre mottar éin adresse frå den etterspurte familien, returnerer han `IpAddr` direkte utan å byggje ein future, egna for oppkallingar som veit dei berre treng éin adresse; i andre tilfelle returnerer han `None`, og `resolve` fortset med cache og nettverk.

Han returnerer `ResolveFuture`: treff i vertstabell for éin adresse hoppar over namnormalisering, lagrar berre éin adresse og set saman returneringsverdien ved fyrste polling; både oppsletting og denne samansetninga vert inlinja i oppkallar. Cache- eller andre treff i vertstabell gjev òg resultat direkte ved fyrste polling; berre når ein faktisk startar ei spørjing betaler ein for pakking og overføringskostnad, og nettverkstatmaskinen vert pakka som ein trait-object, slik at futuritypen ikkje lenger bærer den konkrete typeparameteren.

`Resolver::resolve_auto` er tilgjengeleg når `tcp`-eigenskapen er aktivert. Han går fyrst gjennom same UDP-veg, og ved mottak av avhogg-merket bytjar automatisk til TCP-sporing, og skriv det fullstendige resultatet inn i same cache; responsar der kjernen kortar av overstore datagram til eigen buffer, og som dermed manglar avhogg-merke men ikkje kan løyse, byttar òg til TCP.

`connect_happy` oppløyser òg dobbeltstakk-adresser via `Resolver::resolve_auto`, så ved avkorta UDP-svar vert det fyrst gjort eit TCP-oppslag før tilkoplingskappløpet startar.

`connect_happy_with` er den generelle forma av samsamme prosessen: i tillegg til løysaren, domenamnet og porten, tek den òg imot `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, der kalleren avgjer korleis ein etablerer forbininga; vinnaren vert returnert saman med adressa si. `connect_happy` er berre den innebygde `dial`-funksjonen som opnar og tek over TCP-strøymen via `NetCore`.

Klokka i `Resolver<D, C = SystemClock>` kan erstattast. `Resolver::new` brukar systemklokka og standardmellomlageren; `Resolver::with_cache` tek imot ei tilpassa klokke for `Rc<DnsCache<C>>`, noko som underletter testing eller deling av allereie tilgjengelege resultat; `core`, `cfg` og `cache` lener respektive nettkjernen, konfigurasjonen og mellomlageren.

## Grensesnitt for koding og dekoding

`QType` representerer `A`, `AAAA` eller `TXT`. `encode_query` skriv eitt rekursivt spørsmål med EDNS0 OPT inn i det 1232 bytes-arrayet til oppkallar og returnerer lengda; `decode_reply` validerer transaksjonsnummer, responsbit og komprimeringspeikar, og trekkjer ut avhogg-merke, minimum TTL og adresse-oppføringer. `decode_txt_li` parser TXT-oppføringane i same melding.

## Konfigurasjonsgrensesnitt

`DnsCfg` lagrar DNS-tjenarar, vertsaviser, engangs tidsgrense og tal på gjentakingsrundar. Forvalta tidsgrense er 2 sekund og to gjentakingsrundar. `with_host_map` tek imot kva som helst som kan konverterast til `AddrList`; både `HashMap<String, Vec<IpAddr>>` og resultatet frå `parse_host_file` kan leverast direkte.

`parse_resolv_conf` og `parse_host_file` er reine tekstparsingsfunksjonar som ikkje går på filsystemet. `load_system_cfg` les plattformfilene og fyller inn konfigurasjonen; når filene ikkje finst, vert loopback-serveren og den tomme vertstabellen behaldne.

## Hurtiglagergrensesnitt

`DnsCache<C = SystemClock>` lagrar adresselistar med `QueryKey` som nøkkel. `new` brukar systemklokka, og `with_clock` tek imot ei tilpassa klokke; begge kallar `enable_reclaim` for å registrere ein 1 Hz-ryddehook når dei allereie er i kjernekonteksten. Hopen held ei svak referans via `hio_exec::WeakReclaim`, forlengjer ikkje levetida til mellomlageren og vert avregistrert ved `Drop`. `insert` skriv med sekundbasert TTL, `get` les og oppdaterer LRU-rekkjefølgja, og `evict_expired` ryddar utgåtte postar med ein gong; `now_ns`, `len` og `is_empty` er tilgjengelege for overvakingsformål.

## Kappløpsgrensesnitt

`interleave_addr_li` lagar ei måladresseliste som vekslar mellom IPv6 og IPv4.

`race_resolve` løyser parallel to adressefamiliar. Når `A` kjem fyrst, får `AAAA` 50 millisekund sinntid; når `AAAA` kjem fyrst, held `A` fram og bevarar IPv4-fallbake-lista. Med `tcp`-funksjonen aktivert finst det òg `race_resolve_auto`, som fell automatisk tilbake til TCP-spøyringar ved UDP-avkapping.

`race_connect` startar tilkoplingsforsøk eit etter eit med det oppgjevne mellomrommet, og når det fyrste vellukka resultatet er returnert, vert resten av oppgåvene kansellerte.

`connect_happy_with` er tilgjengeleg når `tcp`-egenskapen er slått på, og samlar DNS-løysing, adressefeitt og forbingskapptak i eitt kall. Kalleren leverer `dial`, og den vinnande forbininga saman med den motsetjande adressa vert returnert. `connect_happy` er den innebygde TCP-versjonen og returnerer direkte `D::Sock`.

## Yttingstest i detalj

${ ./bench/detail.md }
