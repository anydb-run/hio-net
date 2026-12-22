# hio_dns

hio se DNS-ontleedlaag. Dit voltooi domeinnaamopslae binne 'n enkerk-asinkrone stelseltyd en plaas nie meer so 'n sinkrone, blokkerende aanroep soos `getaddrinfo` in 'n draadpoel nie. Sokkels kom van [hio_net](https://docs.rs/hio_net), en in/uit-a-drywerkontrakte kom van [hio_trait](https://docs.rs/hio_trait).

Navraagbekke word in 'n vaste stelselgrootte geskrif, en antwoorde word op die oorspronklike bepek ontleed; ontledingsresultate word volgens TTL in-kern gebu, en concurrente navrae met dieselfde naam stuur slegs een netwerkbepek. Dubbelstapel domeine word parallel as `A` en `AAAA` ontled volgens RFC 8305, waarna 'n afwisselende adreslys vir 'n verbindingwedloop gebruik word.

By verstek word slegs UDP gebruik. Sodra die `tcp`-eieenskap geaktiveer is, word `resolve_auto`, `connect_happy` en `connect_happy_with` bygevoeg; afgekapte antwoorde word outomaties na 'n TCP-vraag omgeskakel.

## Prestasie-evaluasie

${ ./bench.md }

## Kernkenmerke

- Geen-geheue-alokasie kodering en ontkodering: `encode_query` skryf die vrae in 'n 1232-bait-stapelarray en sluit 'n EDNS0 OPT-opname in wat 'n 1232-bait UDP-aflewering verklaar; `decode_reply` lees die antwoord in plaas en slaan OPT op. Gekrompde wysers toelaat slegs streng agterwaartse spronge; sprongtal, teikenperke en naamlengte het alle 'n bo-perk. Kwade luswysers kry `PointerLoop` of `MalformedPkt`.
- Kompakte TTL-bu: 'n dubbelgekoppelde LRU met 'n vaste limiet, waar slote van 'n vrye-lys hergebruik word en die bu na die limiet toe nie verder groei nie. Elke item registreer 'n absolute vervaldagtyd, en 'n 1 Hz-opruimhaak verwyder oorgeleë items.
- Samervlegting van uitstaande navrae: concurrente navrae met dieselfde `(domein, tipe)` deel 'n `Notify`; slegs die eerste aanroeper bereik die netwerk, terwyl ander aanroeper na wekkering dieselfde resultaat lees. Wanneer die leier opgehef word, word 'n timeout-resultaat ook vrygestel, sodat laterkomende nie permanent opgehang bly nie.
- Dubbelsta-ras: `AAAA` en `A` word gelyktydig opgevlaag. As `A` eers sukses hê, kry `AAAA` 50 millisekondes inhaal-tyd; as `AAAA` eers sukses hê, gaan `A` voort met opvrag, aangesien slegs die IPv4-llys as terugval beskikbaar is ná alle IPv6-pogings misluk het. As een familie misluk of leeg is, gaan die ander familie voort tot sy eie opvrag-tydsverval en gee nie vroegtydig op nie. Tydens verbinding word adresse wisselend volgens IPv6, IPv4 gerangskik en pogings met 'n 250-millisekonde-interval gestart; wanneer die enigste lopende poging misluk, word die volgende adres onmiddellik gestart; die eerste suksesvolle verbinding kanselleer alle verloorene take en herwin hul sokkels.
- UDP- en TCP-pad: gewone antwoorde gaan oor UDP; naamdieners sokkels en ontvangsbuffers word per bediener hergebruik; wanneer die `tcp`-kenmerk aangeskakel is en die drywer `TcpDriver` implementeer, word antwoorde met 'n afkap-vlag outomaties omgeskakel na 'n TCP-opvrag met 'n twee-baite-lengtevoorvoegsel.
- Stelselkonfigurasie: `load_system_cfg` lees op Unix `/etc/resolv.conf` en `/etc/hosts`; op Windows word `%SystemRoot%\System32\drivers\etc\hosts` gelees, en word altyd die lusadres van `localhost` bygevoeg. As lêers afwesig is, val dit terug na `127.0.0.1:53` en 'n leë gaellys; gedrag bly konsekwent in sandboks- en Miri-omgewings.

## Lêerindeling

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` en gekomprimeerde wyserverdediging.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` en `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU-slotetabel en samervlegting van uitstaande navrae.
- `src/resolver/`: `Resolver`, verantwoordelik vir gaellys, kas, UDP-opvragings en TCP-terugval; `mod.rs` gedeelde toestand en 'n enkele opvrag-ingangspunt, `future.rs` gereed of uitstaande terugtipes, `udp.rs` en `tcp.rs` is die twee oordragpasse onderskeidelik.
- `src/eyeball.rs`: adresafwisseling, dubbelstapel-ontledingswedloop en verbindingwedloop.
- `examples/dns_resolve.rs`: Volledige demoonstraksie van ontleding, adresafwisseling en wedloop.

## Gebruik en koppelvlak

Die volgende volledig uitvoerbare voorbeeld korrespondeer met `examples/dns_resolve.rs`:

```rust
//! Ontleed 'n dubbelsta-domein en begin ras met die verkregen adresse.
//!
//! Die program loop op 'n deterministiese geheue-agterkant: een taak tree op as 'n naamdieners,
//! die ontleder stuur en ontvang werklike datagrams via 'n gesimuleerde netwerk, en die
//! uitvoerder skuif die gesimuleerde klok voort. Die gedrukte adresvolgorde is dus op enige platform konstant.
//!
//! Nadat `--features tcp` aangeskakel is, ontleed die voorbeeld ook via [`hio_dns::connect_happy`]
//! en vestig verbinding: dit herprobeer eers 'n afgekapte UDP-antwoord via TCP en pas dieselfde verbindingsras toe.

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

/// Voorbeeld-verbindingspoort.
const PORT: u16 = 8080;
/// TTL vir elke antwoord wat die voorbeeldbediener teruggee.
const TTL: u32 = 60;

/// Maak 'n ongebonde stroom-sokkel oop en neem dit in beslag.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Bind 'n datagram-sokkel op 'n lus-tydelike poort.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Konstrueer 'n antwoord-vlagwoorde, met opsionele afkap-vlag.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Weerspieël die `query`-vraag met 'n lusadres-antwoord.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Die EDNS0 OPT aan die einde van die opvrag word nie in die antwoord weerspieël nie.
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

/// Antwoord op `A` met `127.0.0.1` en op `AAAA` met `::1`, totdat die lus weggeworp word.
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

## Ontleedingskoppelvlak

`Resolver::resolve` haal waardes in die volgorde gaellys, TTL-kas, lopende konsolidasie, UDP-opvrag, en gee die adreslys van die gevraarde tipe `AddrList` terug (`SmallVec<[IpAddr; 4]>`; 'n tipiese een tot vier adresse gebruik nie die vrye geheue nie). Domeinname word uniforme in kleinletters omgeskryf en die staartpunt word verwyder; IP-letterlikes gee hulself direk terug.

`Resolver::resolve_one` is 'n sinkrone enkel-adres-prikker vir dieselfde gaellys: wanneer die naam genormaliseer is en die item slegs een adres van die gevraarde familie karteer, word direk `IpAddr` teruggegee sonder 'n future te konsevier, geskik vir roepers wat weet hulle benodig slegs een adres; in ander gevalle word `None` teruggegee en `resolve` gaan voort met kas en netwerk.

Dit gee `ResolveFuture` terug: 'n enkel-adres gaellys-tref slaan naamnormalisasie oor, stoor slegs die een adres en versamel die terugkeer by die eerste poel; die lysopskaai en hierdie versameling word beide in die roeper ingebou; kas- of ander gaellys-treffers gee ook by die eerste poel direk resultaat; slegs 'n werklike opvrag dra die boks- en oordragkoste, en die netwerktoestandsmasjiene word as 'n trait-objek gebok, sodat die future-tipe nie meer sy konkrete tipesparameter dra nie.

`Resolver::resolve_auto` is beskikbaar wanneer die `tcp`-kenmerk aangeskakel is. Dit volg eers dieselfde UDP-pad, skakel outomaties oor na 'n TCP-opvrag na 'n afkap-vlag ontvang word, en skryf die volle resultaat in dieselfde kas; 'n kern wat oormatige datagrams na sy eie buffor afkap, met 'n antwoord sonder afkap-vlag maar wat nie ontleed kan word nie, skakel ook oor na TCP.

`connect_happy` ontled dubbelstapel adresse ook via `Resolver::resolve_auto`, dus volg 'n afgekapte UDP-antwoord eers die TCP-pad voordat dit in die verbindingwedloop binnedring.

`connect_happy_with` is die algemene vorm van dieselfde stroom: behalwe die ontleder, domein en poort, aanvaar dit ook `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, waardeur die aanroeper bepaal hoe die verbinding tot stand gebring word; die wenner word saam met sy adres teruggegee. `connect_happy` is bloot die ingeboude `dial` wat `NetCore` gebruik om 'n TCP-stroom oop te maak en te bestuur.

Die klok van `Resolver<D, C = SystemClock>` kan vervang word. `Resolver::new` gebruik die stelselklok en die verstekbuffer; `Resolver::with_cache` aanvaar 'n `Rc<DnsCache<C>>` met 'n aangepasde klok, wat toetse of die hergebruik van bestaande resultate vergemaklik; `core`, `cfg` en `cache` len die netwerkkerkern, konfigurasie en buffer onderskeidelik.

## Kodeer/ontkodeer-koppelvlak

`QType` verteenwoordig `A`, `AAAA` of `TXT`. `encode_query` skryf 'n rekursiewe opvrag met EDNS0 OPT in die roeper se 1232-bait-array en gee die lengte terug; `decode_reply` valideer transaksienommer, antwoordbit en gekrompde wysers, en ekstraheer afkap-vlag, minimum TTL en adresopnames. `decode_txt_li` ontleed TXT-opnames uit dieselfde pakket.

## Konfigurasiekoppelvlak

`DnsCfg` stoor die lys naamservers, die gastetabel, die enkele tydsein en die aantal herhaalrondes. Die standaardtydsein is 2 sekondes, met twee herhaalrondes. `with_host_map` aanvaar enige waarde wat na `AddrList` omskakel kan word; `HashMap<String, Vec<IpAddr>>` en die resultaat van `parse_host_file` kan direk oorgedra word.

`parse_resolv_conf` en `parse_host_file` is suiwer tekstonleedingsfunksies wat nie die lêerstelsel aanspreek nie. `load_system_cfg` lees platformlêers en vul die konfigurasie; as lêers nie bestaan nie, bly die lusnamebediener en 'n leë gasheerlys behoue.

## Bukoppelvlak

`DnsCache<C = SystemClock>` stoor adreslyste met `QueryKey` as sleutel. `new` gebruik die stelselklok; `with_clock` aanvaar 'n aangepasde klok; beide roep `enable_reclaim` aan om 'n 1 Hz-herwinningshaak te registreer wanneer hulle reeds in 'n kerkernkonteks is. Die haak hou 'n swak verwysing via `hio_exec::WeakReclaim` en verleng nie die lewensduur van die buffer nie; dit word by `Drop` opgehef. `insert` skryf met 'n sekonde-TTL, `get` lees en vernu die LRU-ordening, `evict_expired` skuif verouderde inskrywings onmiddellik uit; `now_ns`, `len` en `is_empty` word vir waarneming gebruik.

## Wedloopkoppelvlak

`interleave_addr_li` genereer 'n teikenadreslys in afwisselende IPv6, IPv4 volgorde.

`race_resolve` los twee adresfamilies parallel op. Wanneer `A` eerste aankom, kry `AAAA` 50 millisekondes om in te haal; wanneer `AAAA` eerste aankom, loop `A` voort en die IPv4-terugvallys word behou. Wanneer die `tcp`-eigenskap geaktiveer is, word ook `race_resolve_auto` verskaf, wat outomaties terugval na 'n TCP-vraag wanneer UDP afgeknip word.

`race_connect` begin verbindingpogings een vir een met 'n gespesifiseerde interval; nadat die eerste suksesvolle resultaat terugkeer, word die res van die taken opgehef.

`connect_happy_with` is beskikbaar wanneer die `tcp`-eieenskap geaktiveer is; dit kombineer ontleding, adresafwisseling en die verbindingsras tot 'n enkele aanroep, waar die aanroeper `dial` verskaf; die wenner se verbinding en die oorkantse adres word teruggegee. `connect_happy` is die ingeboude TCP-weergawe daarvan en gee direk `D::Sock` terug.

## Prestasie-evaluasiedetaille

${ ./bench/detail.md }
