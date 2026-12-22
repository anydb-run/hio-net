# hio_dns

hios DNS-resolverlager. Det sköter domännamnsupplösning i en enkärn-asynkron runtime utan att slänga synkrona, blockerande anrop som `getaddrinfo` till en trådpool. Strumpor hämtas från [hio_net](https://docs.rs/hio_net) och skick-/mottagsdrivrutinavtalet från [hio_trait](https://docs.rs/hio_trait).

Förfrågningspaketen skrivs till en fast stackbuffert och svarierna tolkas på det ursprungliga paketet; tolkningsresultat cachas i kärnan enligt TTL och parallella förfrågningar med samma namn skickar endast ett nätverkspaket. Dubbla-stack-domäner slås parallellt enligt RFC 8305 för `A` och `AAAA`, varefter en växelvis adresslista används för kapplöpande anslutning.

Standard enbart via UDP. När featuren `tcp` aktiveras tillkommer `resolve_auto`, `connect_happy` och `connect_happy_with`, och avklippta svar växlas automatiskt till TCP-frågor.

## Prestandautvärdering

${ ./bench.md }

## Centrala egenskaper

- Kodning/avkodning utan heap: `encode_query` skriver frågan i en 1232 bytes stor stackarray och bifogar en EDNS0 OPT-post som deklarerar 1232 bytes UDP-payload; `decode_reply` läser svaret på plats och hoppar över OPT-posten. Komprimerade pekare tillåter endast strikt baklängesjump; jumpantal, målgrens och namnlängd har alla övre gränser. En ondsint loop-pekare ger `PointerLoop` eller `MalformedPkt`.
- Kompakt TTL-cache: dubbelkopplad LRU med fast tak, platser återanvänds från ledigkedjan och cachen växer inte längre efter taket. Varje post registrerar absolut utgångstid och en 1 Hz-reklamationshook rensar utgångna poster.
- Pågående förfrågningsfusion: parallella förfrågningar för samma `(domän, typ)` delar en `Notify`, endast den första anroparen åtkommer nätverket och övriga väckes och läser samma resultat. Vid ledarens avbrott publiceras ett timeoutresultat så att senare anroparen inte hänger kvar permanent.
- Dual-stack-tävling: parallella frågor till både `AAAA` och `A`. När `A` lyckas först får `AAAA` 50 millisekunders inhämtningstid; när `AAAA` lyckas först fortsätter `A` att fråga, eftersom endast IPv4-listan finns som fallback efter att alla IPv6-försök misslyckats. När en familj misslyckas eller är tom fortsätter den andra familjen till dess att sin egen tidtagning löper ut – ingen tidig avbokning vid enstaka familjmisslyckande. Vid anslutning sorteras IPv6 och IPv4 varannan och försök startas med 250 millisekunders intervall; när det enda pågående försöket misslyckas startas nästa adress omedelbart, och den första lyckade anslutningen avbryter alla förlorande uppgifter och frigör deras strumpor.
- Två vägar: UDP och TCP. Vanliga svar går via UDP, och namnserverstrumpan samt mottagningsbuffern återanvänds per server. När `tcp`-egenskapen är aktiverad och drivrutinen implementerar `TcpDriver` växlas svar med avklippningsflagga automatiskt till TCP-fråga med tvåbytes längdprefix.
- Systemkonfiguration: `load_system_cfg` läser `/etc/resolv.conf` och `/etc/hosts` på Unix; på Windows läser den `%SystemRoot%\System32\drivers\etc\hosts` och lägger alltid till loopback-adressen för `localhost`. När filer saknas faller den tillbaka till `127.0.0.1:53` och en tom värdtabell; beteendet är konsekvent i både sandbox- och Miri-miljöer.

## Filstruktur

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` och komprimeringspekarskydd.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` och `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU-platstabell och pågående förfrågningsfusion.
- `src/resolver/`: `Resolver` sköter värdtabell, cache, UDP-frågor och TCP-fallback; `mod.rs` för delat tillstånd och en enskild frågeingång, `future.rs` för redo- eller pågående returtyp, `udp.rs` respektive `tcp.rs` för de två transportvägarna.
- `src/eyeball.rs`: adressväxling, dubbel-stack-släkningskapplöpning och anslutningskapplöpning.
- `examples/dns_resolve.rs`: komplett demo av läsning, adressväxling och kapplöpning.

## Användning och gränssnitt

Följande fullt körbart exempel motsvarar `examples/dns_resolve.rs`:

```rust
//! Löser upp ett dual-stack-domännamn och startar tävlan för de erhållna adresserna.
//!
//! Programmet körs på en deterministisk minnesbackend: en uppgift agerar namnserver, resolvern skickar/mottar
//! riktiga datagram via simulerat nätverk och exekveraren driver simulerade klockan framåt. Adressordningen
//! som skrivs ut är därför identisk på alla plattformar.
//!
//! Med `--features tcp` aktivt löser exemplet även upp och ansluter via [`hio_dns::connect_happy`]: det
//! börjar med TCP för att ompröva avklippta UDP-svar och tillämpar därefter samma anslutningstävling.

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

/// Port för exempelförbindelsen.
const PORT: u16 = 8080;
/// TTL för varje svar som exempeltjänstern returnerar.
const TTL: u32 = 60;

/// Öppna och ta över en obunden strömstrumpa.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Binda en datagramstrumpa på en tillfällig loopbackport.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Konstruera svarsflaggordet, med valfri avklippningsflagga.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Speglar `query` fråga och bifogar ett loopbackadressesvar.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT i frågans slut speglas inte i svaret.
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

/// Svarar `127.0.0.1` för `A` och `::1` för `AAAA`, tills loopen kastas.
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

## Läsgränssnitt

`Resolver::resolve` följer ordningen värdtabell, TTL-cache, löpande samlings (coalescing) och UDP-fråga, och returnerar en adresslista `AddrList` (`SmallVec<[IpAddr; 4]>`, vanliga 1–4 adresser kräver ingen heap). Domännamn normaliseras till gemener och avslutande punkt tas bort; IP-adresser som literaler returneras som de är.

`Resolver::resolve_one` är en synkron enskild-adresssond mot samma värdtabell: om namnet redan är normaliserat och posten endast motsvarar en adress i den begärda familjen returneras `IpAddr` direkt utan att en future skapas – lämpligt för anropare som vet att de bara behöver en adress; annars returneras `None` och `resolve` fortsätter att söka i cachen och på nätet.

Den returnerar `ResolveFuture`: en träff i enskild-adress värdtabell hoppar över namnnormalisering, lagrar endast den enskilda adressen och sätter ihop svaret vid första pollingen – tabellsökning och sammansättning är inlinade i anroparen; cache- eller övriga värdtabellträffar ger likaså resultat direkt vid första pollingen; först vid en faktisk fråga betalas förpacknings- och överföringskostnaden, och nätverksstatmaskinen förpackas som trait-object så att future-typen inte längre bär dess konkreta typparameter.

`Resolver::resolve_auto` är tillgänglig med `tcp`-egenskapen. Den går först samma UDP-väg, växlar automatiskt till TCP-fråga vid avklippningsflagga och skriver det fullständiga resultatet till samma cache; svar som kärnan avklippt till sin egen buffert utan avklippningsflagga men som inte går att parsa växlas likaså till TCP.

`connect_happy` använder också `Resolver::resolve_auto` för dubbel-stack-adressläsning, så att avskurna UDP-svar först kompletteras via TCP innan de går in i anslutningskapplöpningen.

`connect_happy_with` är den generella formen av samma flöde: utöver resolvar, domän och port accepterar den även `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, anroparen bestämmer hur anslutningen upprättas, vinnaren returneras tillsammans med sin adress. `connect_happy` är enbart den inbyggda `dial` som via `NetCore` öppnar och tar över TCP-flödet.

Klockan i `Resolver<D, C = SystemClock>` är ersättbar. `Resolver::new` använder systemklockan och standardcachén; `Resolver::with_cache` accepterar `Rc<DnsCache<C>>` med anpassad klocka, för enkel testning eller delning av befintliga resultat; `core`, `cfg` och `cache` lånar respektive nätverkskärna, konfiguration och caché.

## Kod/Avkodningsgränssnitt

`QType` representerar `A`, `AAAA` eller `TXT`. `encode_query` skriver en rekursiv fråga med EDNS0 OPT i anroparens 1232-bytes array och returnerar längden; `decode_reply` validerar transaktionsnummer, svarsbit och komprimerade pekare samt extraherar avklippningsflagga, minsta TTL och adressposter. `decode_txt_li` parser TXT-posterna i samma paket.

## Konfigurationsgränssnitt

`DnsCfg` lagrar namnserverlista, värdtabell, enskild tidsgräns och antal upprepningsrundor. Standardtidsgräns är 2 sekunder med två upprepningsrundor. `with_host_map` accepterar varje värde som kan konverteras till `AddrList`; både `HashMap<String, Vec<IpAddr>>` och resultatet från `parse_host_file` kan skickas in direkt.

`parse_resolv_conf` och `parse_host_file` är ren textparserfunktioner som inte åtkommer filsystemet. `load_system_cfg` läser plattformens filer och fyller i konfigurationen; vid saknade filer behålls loopback-server och tom värdtabell.

## Cachesgränssnitt

`DnsCache<C = SystemClock>` sparar adresslistor med `QueryKey` som nyckel. `new` använder systemklockan, `with_clock` accepterar anpassad klocka; båda anropar `enable_reclaim` för att registrera en 1 Hz-återvinningshak när de redan är i kärnkontext. Haket håller en svag referens via `hio_exec::WeakReclaim`, förlänger inte cachéns livslängd, avregistreras vid `Drop`. `insert` skriver med sekundbaserad TTL, `get` läser och uppdaterar LRU-ordningen, `evict_expired` rensar omedelbart utgångna poster; `now_ns`, `len` och `is_empty` används för observation.

## Kapplöpningsgränssnitt

`interleave_addr_li` genererar en växelvis IPv6/IPv4-måladresslista.

`race_resolve` löser parallellt adresser för två familjer. När `A` anländer först får `AAAA` 50 millisekunders uppföljningstid; när `AAAA` anländer först fortsätter `A` att köras och IPv4-fallbacklistan behålls. När funktionen `tcp` är aktiverad finns även `race_resolve_auto`, som automatiskt faller tillbaka till TCP-förfrågan vid UDP-avskärning.

`race_connect` startar anslutningsförsök ett i taget med angivet mellanrum; när första lyckade resultatet returneras avbryts övriga uppgifter.

`connect_happy_with` är tillgänglig när featuren `tcp` är aktiverad, sammanfattar resolution, adressväxel och anslutningslopp i ett enda anrop där anroparen tillhandahåller `dial`, och returnerar den vinnande anslutningen samt motpartens adress. `connect_happy` är dess inbyggda TCP-version och returnerar direkt `D::Sock`.

## Detaljer för prestandautvärdering

${ ./bench/detail.md }
