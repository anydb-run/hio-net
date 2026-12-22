# hio_dns

DNS sloj za rešavanje u hio-u. Završava upite domenskih imena unutar jednojezgrenog asinhronog okruženja za izvršenje, više ne baca sinkrone blokade pozive poput `getaddrinfo` u bazen nitova. Soket potiče iz [hio_net](https://docs.rs/hio_net), ugovor o vozaču za slanje i primanje potiče iz [hio_trait](https://docs.rs/hio_trait).

Пакет упита се уписује у фиксни стоп буфер, одговор се парсира на месту оригиналног пакета; резултати парсирања се кеширају по TTL-у унутар кернела, а конкурентни упити истог назива шаљу само један мрежни пакет. Домени са двостанком се паралелно резолују за `A` и `AAAA` у складу са RFC 8305, затим се везе успостављају трком по наизменичној листи адреси.

Podrazumevano se koristi samo UDP. Nakon aktiviranja `tcp` funkcije dodaju se `resolve_auto`, `connect_happy` i `connect_happy_with`, a isprečani odgovori automatski prelaze na TCP upite.

## Procena performansi

${ ./bench.md }

## Основне особине

- Kodiranje i dekodiranje bez alokacije u prostoru: `encode_query` upisuje upit u stekovni niz od 1232 bajta, uz EDNS0 OPT zapis koji deklaratiše UDP opterećenje od 1232 bajta; `decode_reply` čita odgovor na licu mesta i preskače OPT. Kompresovani pokazivači dozvoljavaju isključivo strogo unazad skokove; broj skokova, granice odredišta i dužina imena su ograničeni; zlonamerni cirkularni pokazivači rezultiraju `PointerLoop` ili `MalformedPkt`.
- Компактан TTL кеш: двострано ланчана LRU фиксног капацитета, слотови се поново користе из слободне листе, кеш не расте након достизања границе. Сваки унос бележи апсолутни тренутак истека, хук за ослобађање од 1 Hz чисти истекле уносе.
- Уједињавање упита у току: конкурентни упити за исти `(домен, тип)` деле један `Notify`, само први позивалац приступа мрежи, остали читају исти резултат после буђења. Када се вођа поништи, објави се и резултат са истеком времена, да каснији позивалци не биху заглављени заувек.
- Race dva stacka: istovremeno se upituju `AAAA` i `A`. Kada `A` prvo uspe, `AAAA` dobija 50 ms vremena za nadoknadu; kada `AAAA` prvo uspe, `A` nastavlja upitovanje, jer tek nakon što svi IPv6 pokušaji ne uspeju IPv4 lista služi kao rezervni plan. Kada jedna porodica ne uspe ili je prazna, druga porodica nastavlja da čeka do isteka sopstvenog isteka, ne odustaje rano zbog neuspeha jedne porodice. Pri uspostavljanju veze adrese se naizmenično sortiraju po IPv6/IPv4, pokušaji se pokreću na intervalu od 250 ms; kada jedini pokušaj u toku ne uspe, sledeća adresa se odmah pokreće; prva uspešna veza otkazuje sve porazne zadatke i oslobađa njihove sokete.
- Dve putanje: UDP i TCP. Obični odgovori idu preko UDP-a, soket nazivnog servera i primaoca buffer se reuse po serveru; kada je `tcp` feature uključen i vozač implementira `TcpDriver`, odgovor sa oznakom isečenja automatski se menja u TCP upit sa dvobajtnim prednjim znakom dužine.
- Sistemsko podešavanje: `load_system_cfg` na Unix-u čita `/etc/resolv.conf` i `/etc/hosts`; na Windows-u čita `%SystemRoot%\System32\drivers\etc\hosts` i uvek dodaje petljnu adresu za `localhost`. Kada fajl ne postoji, pada na `127.0.0.1:53` i praznu tablicu domena; ponašanje je istovetno u sandbox i Miri okruženjima.

## Raspored fajlova

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` и заштита од компресованих показивача.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` и `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU табела слотова и уједињавање упита у току.
- `src/resolver/`: `Resolver` – zadužen za tablicu domena, keš, UDP upite i TCP rezervni plan; `mod.rs` – deljeno stanje i jedinstven ulaz za upite, `future.rs` – tip povratka za spremnost ili neodređenost, `udp.rs` i `tcp.rs` – dve transportne putanje.
- `src/eyeball.rs`: наизменица адреси, трка двостанке резолуције и трка успостављања везе.
- `examples/dns_resolve.rs`: комплетна демонстрација резолуције, наизменице адреси и трке.

## Korišćenje i interfejs

Следећи комплетан пример који се може извршити одговара `examples/dns_resolve.rs`:

```rust
//! Rešava dvostru-stack domensko ime i pokreće race za dobijene adrese.
//!
//! Program radi na determinističnom memorijskom backend-u: jedan zadatak glumi nazivni server,
//! rešal kroz simuliranu mrežu šalje i prima stvarne datagrame, izvršilac pomera simulirani sat.
//! Zbog toga redosled ispisanih adresa na svim platformama ostaje konzistentan.
//!
//! Kada je `--features tcp` uključen, primer dodatno kroz [`hio_dns::connect_happy`] rešava
//! i uspostavlja vezu: prvo koristi TCP za ponovno slanje isečenih UDP odgovora, zatim primenjuje istu logiku race za uspostavljanje veze.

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

/// Port za konekciju u primeru.
const PORT: u16 = 8080;
/// TTL za svaki odgovor koji vraća poslužilački primer.
const TTL: u32 = 60;

/// Otvori i preuzmi nevezan striminski soket.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Veži datagramski soket na petljinom privremenom portu.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Konstruiše reč oznaka odgovora, opciono postavlja oznaku isečenja.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Eho-ov upit `query` i prilaže odgovor sa petljinom adresom.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT na kraju upita se ne eho-uje u odgovoru.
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

/// Za `A` odgovara sa `127.0.0.1`, za `AAAA` sa `::1`, dok se petlja ne otkazuje.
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

## Интерфејс за резолуцију

`Resolver::resolve` uzima vrednost redom iz tablice domena, TTL keša, spajanja u toku i UDP upita, vraća listu adresa `AddrList` za traženi tip (`SmallVec<[IpAddr; 4]>`, redovnih 1–4 adrese ne zauzimaju prostor). Domenska imena se uniformno pretvaraju u mala slova i uklanja se završna tačka; IP literal se vraća kao takav.

`Resolver::resolve_one` je sinkrona sonda jedne adrese iz iste tablice domena: kada je ime već normalizovano i stavka tablice mapira samo jednu adresu tražene porodice, direktno se vraća `IpAddr` bez izrade future-a, pogodno za pozivače koji znaju da im treba samo jedna adresa; u ostalim slučajevima se vraća `None`, a `resolve` nastavlja sa kešom i mrežom.

Vraća `ResolveFuture`: hit u tablici domena sa jednom adresom preskače normalizaciju imena, čuva samo jednu adresu i sklapa rezultat pri prvom polenjenju; i hit i sklapanje inline-uju se u pozivaoca. Hit u kešu ili u tablici domena sa više adresa takođe daje rezultat direktno pri prvom polenjenju. Tek za stvarno pokrenute upite plaća se trošak pakovanja i prenosa, a mrežni automati stanja se pakuju kao trait object, tako da budući tipovi više ne nose njegov konkretni tip parametar.

`Resolver::resolve_auto` dostupan je kada je `tcp` feature uključen. Prvo ide istom UDP putanjom, nakon prijema oznake isečenja automatski prelazi na TCP upit i upisuje kompletan rezultat u isti keš; odgovor čije jezgro preseci preveliki datagram na sopstveni buffer, zbog čega nema oznaku isečenja ali se ne može dekodirati, takođe prelazi na TCP.

`connect_happy` такође резолује двостанке адресе преко `Resolver::resolve_auto`, па скраћени UDP одговори прво прелазе на TCP, затим улазе у трку успостављања везе.

`connect_happy_with` je opšti oblik istog toka: osim rešera, domena i porta, prihvata i `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, gde pozivač odlučuje kako se uspostavlja konekcija; pobednik se vraća zajedno sa svojom adresom. `connect_happy` je ugrađeni `dial` koji koristi `NetCore` za otvaranje i preuzimanje TCP protokola.

Sat kod `Resolver<D, C = SystemClock>` može se zameniti. `Resolver::new` koristi sistemski sat i podrazumevani keš; `Resolver::with_cache` prihvata `Rc<DnsCache<C>>` sa prilagođenim satom, pogodno za testiranje ili deljenje postojećih rezultata; `core`, `cfg` i `cache` pozajmljuju respektivno mrežno jezgro, konfiguraciju i keš.

## Интерфејс за кодирање/декодирање

`QType` predstavlja `A`, `AAAA` ili `TXT`. `encode_query` upisuje rekurentni upit sa EDNS0 OPT u stekovni niz od 1232 bajta pozivaoca i vraća dužinu; `decode_reply` validira transakijski broj, bit odgovora i kompresovane pokazivače, izvlači oznaku isečenja, minimalni TTL i adresne zapise. `decode_txt_li` dekoduje TXT zapise iz istog paketa.

## Интерфејс за конфигурацију

`DnsCfg` čuva listu imenskih servera, tabelu domaćina, tajmaut za jednu probu i broj kola ponavljanja. Podrazumevani tajmaut je 2 sekunde, sa dva kola ponavljanja. `with_host_map` prihvata bilo koju vrednost koja se može konvertovati u `AddrList`; `HashMap<String, Vec<IpAddr>>` i rezultat `parse_host_file` mogu se direktno preneti.

`parse_resolv_conf` и `parse_host_file` су чисто текстуалне парсирајуће функције, не приступају фасксистему. `load_system_cfg` чита платформске датотеке и попуњава конфигурацију; када датотеке не постоје, чува лупбек сервер и празну табелу домаћина.

## Интерфејс за кеш

`DnsCache<C = SystemClock>` čuva liste adresa sa ključem `QueryKey`. `new` koristi sistemski sat, `with_clock` prihvata prilagođeni sat; oba pozivaju `enable_reclaim` da registruju hook za oporavak na 1 Hz kada su već u kontekstu jezgra. Hook drži slabu referencu putem `hio_exec::WeakReclaim` i ne produžava vek trajanja keša; odjavljuje se u `Drop`. `insert` piše sa TTL-om u sekundama, `get` čita i osvežava LRU redosled, `evict_expired` odmah čisti istekle zapise; `now_ns`, `len` i `is_empty` služe za posmatranje.

## Интерфејс за трку

`interleave_addr_li` генерише листу циљних адреси наизменично IPv6, IPv4.

`race_resolve` paralelno rešava adrese oba tipa. Kada `A` stigne prvi, `AAAA` dobija 50 milisekundi za nadoknjanje; kada `AAAA` stigne prvi, `A` nastavlja sa radom, čuvajući IPv4 rezervni spisak. Kada je uključen `tcp`, dostupan je i `race_resolve_auto`, koji automatski prelazi na TCP upit pri sečenju UDP paketa.

`race_connect` покреће покушаје везе појединачно на датом интервалу, након повpа првог успешног резултата поништава остале задатке.

`connect_happy_with` je dostupan kada je `tcp` funkcija aktivna; spaja rešavanje, prepletanje adresa i trku konekcija u jedan poziv, gde pozivač obezbeđuje `dial`, a vraćaće pobedničku konekciju i adresu para. `connect_happy` je njegova ugrađena TCP verzija koja direktno vraća `D::Sock`.

## Detalji procene performansi

${ ./bench/detail.md }
