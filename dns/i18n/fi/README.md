# hio_dns

hio:n DNS-resoluutiotaso. Se suorittaa domain-kyselyt yksiydissä asynkronisessa runtime-ajamoympäristössä eikä synkronisia blokkaavia kutsuja kuten `getaddrinfo` enää siirretä lankapooliin. Pistorasiat peräistävät [hio_net](https://docs.rs/hio_net)-kirjastosta ja lähetys- ja vastaanottoajurien sopimus [hio_trait](https://docs.rs/hio_trait)-kirjastosta.

Kyselyviestit kirjoitetaan kiinteään stack-muistiin, vastaukset parseerataan alkuperäisviestin päälle; tulokset cacheoitetaan TTL:n perusteella ydinmuistiin, ja saman nimen samanaikaisissa kyselyissä verkkoviesti lähetetään vain kerran. Dual-stack-domain-nimien `A`- ja `AAAA`-osoitteet parseerataan samanaikaisesti RFC 8305:n mukaisesti, ja yhteyden muodostus suoritetaan kilpailuna vaihtelullisella osoiteluettelolla.

Oletuksena käytetään vain UDP:tä. Kun `tcp`-ominaisuus on otettu käyttöön, lisätään `resolve_auto`, `connect_happy` ja `connect_happy_with`, ja katkaistut vastaukset muutetaan automaattisesti TCP-kyselyiksi.

## Suorituskykytestaus

${ ./bench.md }

## Keskeiset ominaisuudet

- Koodaus ja merkitys ilman muistialueita: `encode_query` kirjoittaa kysymyksen 1232 tavun pinoon tauluun ja liittää EDNS0 OPT-tallenteen, joka ilmoittaa 1232 tavun UDP-kuormituksen; `decode_reply` lukee vastauksen samassa paikassa ja ohittaa OPT-tallenteen. Pakkauksen viittaukset sallitaan vain tiukasti taaksepäin, ja siirtojen määrä, kohdealueen rajat sekä nimen pituus ovat rajattuja; paha-aloitteen kierrosviittaukset tuottavat `PointerLoop`- tai `MalformedPkt`-virheen.
- Tiivis TTL-cache: kaksinkertainen LRU-jono kiinteällä ylärajalla, lokein uudelleenkäyttöä tapahtuu vapaata ketjua. Kun cache saavuttaa rajansa, se ei enää kasva. Jokainen kohde tallentaa absoluuttisen vanhentumisaian, ja 1 Hz:n kiertäjäpoiston kutsu siivoaa vanhentuneet kohteet.
- Kulkemissa olevien kyselyiden yhdistäminen: samaa `(domain, tyyppi)`-yhdistelmää koskevat samanaikaiset kyselyt jakavat saman `Notify`-objekti. Vain ensimmäinen kutsuja käyttää verkkoa, ja loput kutsujat lukevat saman tuloksen herättyään. Kun johtaja peruutetaan, aikakatkaisutulos julkaistaan, joten myöhemmät kutsujat eivät jää odottamaan loputtomiin.
- Kaksiprotokollainen kilpailu: `AAAA` ja `A` kysellään samanaikaisesti. Kun `A` onnistuu ensin, `AAAA` saa 50 millisekunnin kiinnipääsyajan; kun `AAAA` onnistuu ensin, `A` jatkaa kyselyä, koska kaikkien IPv6-yrittöjen epäonnistuessa vain IPv4-lista on jäljellä vaihtoehdoksi. Kun IP-perhe epäonnistuu tai on tyhjä, toinen perhe jatkaa omaan aikakatkaisuunsa asti eikä luopu varhaiseksi yhden perheen epäonnistumisen vuoksi. Yhteyden luonnissa osoitteet järjestetään vaihtelevasti IPv6/IPv4-järjestykseen, ja yritykset käynnistetään 250 millisekunnin välein; ainoan käynnissä olevan yrityksen epäonnistuessa seuraava osoite käynnistetään välittömästi, ja ensimmäinen onnistunut yhteys peruu kaikki häviäneet tehtävät ja palauttaa niiden pistorasiat.
- UDP- ja TCP-reitit: tavalliset vastaukset kulkevat UDP:n, nimipalvelimen pistorasiat ja vastaanottopuskurit jaetaan palvelinta kohti; kun `tcp`-ominaisuus on käytössä ja ajuri toteuttaa `TcpDriver`-liittymän, katkaisu-lipun sisältävä vastaus siirretään automaattisesti kahden tavun pituusalkun TCP-kyselyyn.
- Järjestelmäasetukset: `load_system_cfg` lukee Unix-järjestelmissä tiedostot `/etc/resolv.conf` ja `/etc/hosts`; Windowsissa `%SystemRoot%\System32\drivers\etc\hosts`, ja lisätään aina `localhost`:n loopback-osoite. Tiedostojen puuttuessa palataan varavaluina `127.0.0.1:53`-osoitteeseen ja tyhjään isäntätauluun, ja käyttäytyminen säilyy samana sandbox- ja Miri-ympäristöissä.

## Tiedostojen rakenne

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` ja puristettujen osoittimien suojaukset.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` ja `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU-lokkataulukko ja kulkemissa olevien kyselyiden yhdistäminen.
- `src/resolver/`: `Resolver` hoitaa isäntätaulun, välimuistin, UDP-kyselyt ja TCP-varareitin; `mod.rs` sisältää yhteistä tilaa ja yksittäisen kyselyn tulppan, `future.rs` valmiin tai vireessä olevan palautustyypin, ja `udp.rs` sekä `tcp.rs` edustavat kahden siirto- reitin.
- `src/eyeball.rs`: osoitteiden vaihtelu, dual-stack-kyselykilpailu ja yhteyden muodostuksen kilpailu.
- `examples/dns_resolve.rs`: täysi esittely kyselystä, osoitteiden vaihtelusta ja kilpailusta.

## Käyttö ja liittymä

Seuraava täysi ja suoritettava esimerkki vastaa tiedostoa `examples/dns_resolve.rs`:

```rust
//! Resoluuta kaksiprotokollainen domain-nimi ja käynnistä kilpailu saaduille osoitteille.
//!
//! Ohjelma ajaa deterministisellä muistitakana: yksi tehtävä toimii nimipalvelimena, resoluutri kulkee simuloidun
//! verkon lähetysten ja vastaanottojen kautta, ja suoritin etenee simuloitua kelloa. Niinpä tulostettujen osoitteiden järjestys on
//! alustalta riippumaton.
//!
//! Kun `--features tcp` on käytössä, esimerkki resoluuttaa ja luottaa yhteyden myös [`hio_dns::connect_happy`]:n kautta:
//! Se kokeilee ensin katkaistuja UDP-vastauksia uudelleen TCP:llä ja käyttää sen jälkeen samaa yhteyden luonti kilpailevaa.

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

/// Esimerkin yhteyden portti.
const PORT: u16 = 8080;
/// Esimerkin palvelimen palauttaman vastauksen TTL.
const TTL: u32 = 60;

/// Avaa ja ottaa haltuunsidottoman virtauspistorasian.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Liittää datagrammipistorasian loopback-tilaan.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Luo vastauslipputavun, valinnaisesti asettaen katkaisu-lipun.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Toista `query`:n kysymys ja liitä yksi loopback-osoitteen vastaus.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Kyselyn lopun EDNS0 OPT:tä ei toisteta vastaukseen.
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

/// Vastaa `A`-kyselyyn osoitteella `127.0.0.1` ja `AAAA`-kyselyyn osoitteella `::1`, kunnes silmukka hylätään.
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

## Kyselyrajapinta

`Resolver::resolve` noudattaa isäntätaulun, TTL-välimuistin, käynnissä olevien kyselyjen yhdistämisen ja UDP-kyselyn järjestyksen; palauttaa kysytyn tyyppinen osoitelistan `AddrList` (`SmallVec<[IpAddr; 4]>`, tavalliset 1–4 osoitetta eivät vie muistialuetta). Domain-nimet normalisoitaa alaspainotetuiksi ja peruspiste poistetaan; IP-literalipalautetaan sellaisenaan.

`Resolver::resolve_one` on samana isäntätaulun synkroninen yksittäisen osoitteen tutkija: kun nimi on jo normalisoitu ja taulutallenne kuvaa vain yhden kysytyn IP-perheen osoitteen, se palauttaa `IpAddr`-tyypin suoraan ilman future-tyypin rakentamista, sopii kutsuville jotka tietävät tarvitsevansa vain yhden osoitteen; muissa tapauksissa palauttaa `None`, ja `resolve` jatkaa välimuistin ja verkosta hakemalla.

Se palauttaa `ResolveFuture`: yksittäisen osoitteen isäntätaulun osuma ohittaa nimen normalisoinnin, tallentaa vain yhden osoitteen ja kokoaa vastauksen ensimmäisessä pyynnössä; taulun haku ja tämä kokoelu ovat kutsujan koodiin inlinöityjä; välimuistin tai muiden isäntätaulun osumat palauttavat tuloksen suoraan ensimmäisessä pyynnössä; vain varsinaisesti aloitettu kysely maksaa pakkauskulut ja siirtokulut, ja verkon tilakone on trait-object-pakattuna, jolloin tulevaisuuden tyyppi ei enää kulje sen konkreettista tyyppiparametria.

`Resolver::resolve_auto` on käytettävissä kun `tcp`-ominaisuus on käytössä. Se kokeilee ensin samaa UDP-reittiä, ja kun se saa katkaisu-lipun, siirryy automaattisesti TCP-kyselyyn ja kirjoittaa täyden tuloksen samaan välimuistiin; ydin katkaisee liian pitkät datagrammit omaan puskuriinsa, jolloin vastaus ei sisällä katkaisu-lippua mutta sitä ei voida purkaa, siirryy samoin TCP:hen.

`connect_happy` parseerakin dual-stack-osotteet `Resolver::resolve_auto`-metodia, joten katkos UDP-vastaukset täydennetään ensin TCP:llä, ja sen jälkeen siirrytään yhteyden muodostuksen kilpailuun.

`connect_happy_with` on saman prosessin yleismuoto: resolvin, domain-nimen ja portin lisäksi se hyväksyy argumentin `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, jolloin kutsuja päättää, miten yhteys luodaan, ja voittaja palautetaan sen osoitteen kera. `connect_happy` on sisäänrakennettu `dial`-toteutus, joka avaa ja ottaa hallintaansa TCP-virran `NetCore`:n avulla.

`Resolver<D, C = SystemClock>`-luokassa kello on vaihdettavissa. `Resolver::new` käyttää järjestelmäkelloa ja oletusvälimuistia; `Resolver::with_cache` hyväksyy kustomoidun kellon kanssa varustetun `Rc<DnsCache<C>>`-instanssin, mikä helpottaa testaamista tai olemassa olevien tulosten jakamista; `core`, `cfg` ja `cache` lainaavat verkkoydintä, konfiguraation ja välimuistin vastaavasti.

## Koodausrajapinta

`QType` edustaa `A`, `AAAA` tai `TXT`. `encode_query` kirjoittaa kutsujan 1232 tavun tauluun rekursiivisen kyselyn EDNS0 OPT-tallenteen kanssa ja palauttaa pituden; `decode_reply` tarkistaa transaktiotun, vastauslipun ja pakkausviittaukset, ja poimii katkaisu-lipun, pienimmän TTL:n ja osoitetallenteet. `decode_txt_li` purkee saman viestin TXT-tallenteet.

## Asetusrajapinta

`DnsCfg` tallentaa nimipalvelinlistan, isäntätietueen, aikakatkaisun ja uudelleenyrityskierrosten määrän. Oletusaikakatkaisu on 2 sekuntia, uudelleenyrityksiä kaksi kierrosta. `with_host_map` hyväksyy minkä tahansa arvon, joka voidaan muuntaa `AddrList`-tyyppiin; sekä `HashMap<String, Vec<IpAddr>>`-tyyppinen arvo että `parse_host_file`-funktion tulos voidaan siirtää suoraan.

`parse_resolv_conf` ja `parse_host_file` ovat puhtaan tekstin parseeraustietoka, jotka eivät käsittele tiedostojärjestelmää. `load_system_cfg` lukee alustan tiedostot ja täyttää asetukset; jos tiedostoja ei ole, käyttää oletuksena takaisinkytköspalvelintaa ja tyhjää isäntätietuehtoa.

## Cache-rajapinta

`DnsCache<C = SystemClock>` säilyttää osoiteluettelot avaimenaan `QueryKey`. `new` käyttää järjestelmäkelloa ja `with_clock` hyväksyy kustomoidun kellon; molemmat rekisteröivät 1 Hz:n poiston hookin kutsumalla `enable_reclaim`-metodia, kun ollaan jo ydinkontekstissa. Hooki pitää heikon viittauksen `hio_exec::WeakReclaim`:n kautta eikä pidennä välimuistin elinkaarta; hooki poistetaan rekisteristä `Drop`-ajonhetkellä. `insert` kirjoittaa sekutasoisen TTL:n mukaan, `get` lukee ja päivittää LRU-järjestyksen, `evict_expired` tyhjennää vanhentuneet kohdat välittömästi; `now_ns`, `len` ja `is_empty` toimivat seurantatarkoituksiin.

## Kilpailu-rajapinta

`interleave_addr_li` luo tavoitusosoitteiden luettelon IPv6- ja IPv4-vaihteluna.

`race_resolve` ratkaisee molempien osoitteperheiden osoitteet rinnakkaisesti. Kun `A`-tulos saapuu ensin, `AAAA`-tulokselle jää 50 ms kiinni-ajan. Kun `AAAA`-tulos saapuu ensin, `A`-ratkaisu jatkaa suoritusta ja IPv4-varalistaa säilytetään. Kun `tcp`-ominaisuus on käytössä, tarjotaan myös `race_resolve_auto`, joka palautuu automaattisesti TCP-kyselyihin, jos UDP-vastaus on katkaistu.

`race_connect` käynnistää yhteyden yrityksiä annetuilla välein yksi kerrallaan, ja ensimmäisen onnistuneen tuloksen palautuessa peruu loput tehtävät.

`connect_happy_with` on käytettävissä, kun `tcp`-ominaisuus on otettu käyttöön; se yhdistää resolutiolla, osoitteiden vuorottelun ja yhteyskilpailun yhdeksi kutsuksi, jossa kutsuja tarjoaa `dial`-argumentin, ja palauttaa voittaneen yhteyden sekä vastapuolen osoitteen. `connect_happy` on sen sisäänrakennettu TCP-versio, joka palauttaa suoraan `D::Sock`.

## Suorituskykytestauksen erittely

${ ./bench/detail.md }
