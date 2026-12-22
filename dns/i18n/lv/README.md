# hio_dns

hio DNS atrisināšanas slānis. Viencolu nesinhronajā izpildē tas veic domēna nosaukumu vaicājumus un vairs neizmet `getaddrinfo` šādu sinhrono bloķējošo izsaukumu vadu pulkam. Ligzdas nāk no [hio_net](https://docs.rs/hio_net), sūtīšanas un saņemšanas vadītāja līgums – no [hio_trait](https://docs.rs/hio_trait).

Izpētes ziņojums tiek rakstīts fiksētajā stosu buferī, atbildi izšifrē uz tā paša ziņojuma; izšifrēšanas rezultāti pēc TTL tiek kešoti kodolā, vienāda nosaukuma paralēlās izpētes nosūta tikai vienu tīkla ziņojumu. Dubultās kārtas domēni pēc RFC 8305 paralēli izpēta `A` un `AAAA`, pēc tam ar savītu adresu sarakstu sacenšas savienojuma izveidē.

Pēc noklusējuma tiek izmantots tikai UDP. Pēc `tcp` funkcijas ieslēgšanas tiek pievienots `resolve_auto`, `connect_happy` un `connect_happy_with`; nogrieztas atbildes automātiski tiek pārvērstas par TCP vaicājumiem.

## Veiktspējas novērtējums

${ ./bench.md }

## Galvenās īpašības

- Kodēšana un dekodēšana bez kaudzes piešķiršanas: `encode_query` raksta vaicājumu 1232 baītu kārta masīvā un iekļauj EDNS0 OPT ierakstu ar 1232 baītu UDP ielādes deklarāciju; `decode_reply` lasa atbildi uz vietas un izlaiž OPT. Saspiestajiem rādītājiem ir atļauts tikai stingri atpakaļ pārlēkt; pārlēcienu skaitam, mērķa robežām un nosaukuma garumam ir augšējās robežas, ļaunprātīgi cikliski rādītāji dod `PointerLoop` vai `MalformedPkt`.
- Kompakts TTL kešs: fiksēta robeža dubultā virknes LRU, vietnes tiek atkārtoti izmantotas no brīvo saraksta, kešs pie robežas vairs neaug. Katrs ieraksts fiksē absolūto derīguma beigu brīdi, 1 Hz atgūšanas āķis notīra nokalpušus ierakstus.
- Paralēlās izpētes apvienošana: viena un tā paša `(domēns, tips)` paralēlās izpētes koplieto vienu `Notify`, tikai pirmais izsaukējs apstrādā tīklu, pārējie izsaukēji pēc modināšanas lasa to pašu rezultātu. Ja līderis tiek atcelts, tiek publicēts laika limita rezultāts, vēlākie izsaukēji netiek pastāvīgi piekauti.
- Dubultsteka sacīksme: vienlaikus vaica `AAAA` un `A`. Ja `A` izdodas pirmais, `AAAA` saņem 50 ms pievilcības laiku; ja `AAAA` izdodas pirmais, `A` turpina vaicāt, jo pēc visu IPv6 mēģinājumu neizdošanās par atpakaļgaitu paliek tikai IPv4 saraksts. Ja viena protolu ģimene neizdodas vai ir tukša, otra ģimene gaida līdz sava vaicājuma noilpumam, neatteicoties agrāk pēc vienas ģimenes kļūdas. Savienojumu izveidē adreses tiek kārtotas mainīgā secībā – IPv6, IPv4 –, mēģinājumus sāk ar 250 ms intervālu; ja vienīgais darbībā esošais mēģinājums neizdodas, nākamā adrese tiek sākta nekavējoties, un pirmais veiksmīgais savienojums atceļ visus paliekamā uzdevumus, atgūstot to ligzdas.
- UDP un TCP divi ceļi: parastās atbildes iet pa UDP, nosaukumu servera ligzdu un saņemšanas buferi lieto atkal pēc servera; ar ieslēgtu `tcp` īpašumu un vadītāju, kas realizē `TcpDriver`, atbilžu ar saīsināšanas karodzienu automātiski pārvērš divu baītu garuma prefiksa TCP vaicājumā.
- Sistēmas konfigurācija: `load_system_cfg` Unix sistēmās lasa `/etc/resolv.conf` un `/etc/hosts`; Windows sistēmās lasa `%SystemRoot%\System32\drivers\etc\hosts` un vienmēr pievieno `localhost` cilpviļņa adresi. Ja faili nav, notiek atgriešanās pie `127.0.0.1:53` un tukša saimnieku saraksta; smilšu kastē un Miri vidē uzvedība ir vienāda.

## Failu struktūra

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` un saspiesto rādotāju aizsardzība.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` un `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU vietņu tabula un paralēlās izpētes apvienošana.
- `src/resolver/`: `Resolver` – saimnieku saraksts, kešatmiņa, UDP vaicājumi un TCP atpakaļgaita; `mod.rs` – kopīgā stāvokļa un viena vaicājuma ieejas punkta definīcija, `future.rs` – gatava vai neizšķirta atgrieves tips, `udp.rs` un `tcp.rs` – attiecīgi divi transporta ceļi.
- `src/eyeball.rs`: adreses savijšana, dubultās kārtas izpētes sacensība un savienojuma izveides sacensība.
- `examples/dns_resolve.rs`: pilns demonstrācijas paraugs izpētei, adreses savijšanai un sacensībai.

## Lietošana un saskarne

Šeit ir pilns izpildāms piemērs, kas atbilst `examples/dns_resolve.rs`:

```rust
//! Atrisināt duālā steka domēna nosaukumu un uzsākt sacīksmi ar iegūtajām adresēm.
//!
//! Programma darbojas deterministiskā atmiņas aizmugurē: viens uzdevums spēlē nosaukumu servera lomu, atrisinātājs caur simulētu
//! tīklu nosūta un saņem reālus datagrammus, izpildītājs virza simulēto pulksteni. Tāpēc izdrukāto adresu secība jebkurā
//! platformā ir vienāda.
//!
//! Ieslēdzot `--features tcp`, piemērs arī caur [`hio_dns::connect_happy`] atrisinās
//! un savieno: vispirms ar TCP atkārto saīsināto UDP atbildi, tad piemēro to pašu savienojuma sacīksmi.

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

/// Piemēra savienojuma ports.
const PORT: u16 = 8080;
/// Piemēra servera atgrieztās katras atbildes TTL.
const TTL: u32 = 60;

/// Atvērt un pārņemt ne saistītu straumes ligzdu.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Saistīt datagrammu ligzdu cilpviļņa pagaidu portā.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Izveidot atbildes karodzienu, pēc izvēles apgriezt saīsināšanas karodzienu.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Atspoguļot `query` jautājumu ar vienu cilpviļņa adreses atbildi.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Vaicājuma beigās esošais EDNS0 OPT netiek atspoguļots atbildē.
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

/// `A` atbild ar `127.0.0.1`, `AAAA` ar `::1`, līdz cikls tiek atlaists.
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

## Izpētes interfeiss

`Resolver::resolve` vērtības ņem šādā secībā: saimnieku saraksts, TTL kešatmiņa, darbībā esošo apvienošana, UDP vaicājums, un atgriež pieprasītā tipa adresu sarakstu `AddrList` (`SmallVec<[IpAddr; 4]>`, parasti viena–četras adreses nepiedzīvo kaudzi). Domēna nosaukums tiek vienādojams uz maziem burtiem un noņemts beigu punkts; IP literāle atgriež sevi tieši.

`Resolver::resolve_one` ir tā paša saimnieku saraksta sinhrona vienas adreses proba: ja nosaukums jau ir normalizēts un saraksta ieraksts atbilst tikai vienai pieprasītās ģimenes adresei, tieši atgriež `IpAddr`, neizveidojot future, piemērots izsauktājiem, kas zina, ka vajag tikai vienu adresi; pārējās situācijās atgriež `None`, un `resolve` turpina meklēt kešatminē un tīklā.

Tas atgriež `ResolveFuture`: vienas adreses saimnieku saraksta trāpiene izlaiž nosaukuma normalizāciju, saglabā tikai vienu adresi un to savelk un atgriež pirmajā apskatē; saraksta apskate un šī savilkšana ir iekļautas izsauktājā; kešatmiņas vai pārējā saimnieku saraksta trāpjene arī pirmajā apskatē tieši dod rezultātu; tikai reāli uzsāktā vaicājuma gadījumā rodas iepakojšanas un pārsūtīšanas izmaksas, un tīkla stāvokļa mašīna tiek iepakota kā trait object, future tips vairs nesēn to konkrēto tipa parametru.

`Resolver::resolve_auto` ir pieejams, kad ieslēgts `tcp` īpašums. Tas vispirms iet pa to pašu UDP ceļu, saņemot saīsināšanas karodzienu, automātiski pārslēdzas uz TCP vaicājumu un pilno rezultātu ieraksta tajā pašā kešatmiņā; atbildes, kurām kernel saīsinājis pārmērīgi garu datagrammu līdz savam buferim un tādējādi nav saīsināšanas karodzenes, bet ko nav iespējams izlasīt, arī pārgājās uz TCP.

`connect_happy` arī caur `Resolver::resolve_auto` izpēta dubultās kārtas adreses, tāpēc apgrieztās UDP atbildes vispirms papildina ar TCP, pēc tam ienāk savienojuma izveides sacensībā.

`connect_happy_with` ir tā paša procesa vispārīgā forma: papildus rezolventam, domēnam un portam tā pieņem arī `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, izsauces puse nosaka, kā izveidot savienojumu, un uzvarētājs tiek atgriezts kopā ar tā adresi. `connect_happy` ir tikai iebūvētais `dial`, kas ar `NetCore` atver un pārņem TCP plūsmu.

`Resolver<D, C = SystemClock>` laika zīme ir aizstājama. `Resolver::new` izmanto sistēmas laika zīmi un noklusējuma kešu; `Resolver::with_cache` pieņem `Rc<DnsCache<C>>` ar pielāgotu laika zīmi, kas atvieglo testēšanu vai esošo rezultātu kopīgošanu; `core`, `cfg` un `cache` atsevišķi aizņem tīkla kodolu, konfigurāciju un kešu.

## Kodēšanas un dekodēšanas interfeiss

`QType` apzīmē `A`, `AAAA` vai `TXT`. `encode_query` izsauktāja 1232 baītu masīvā iraksta rekursīvu vaicājumu ar EDNS0 OPT un atgriež garumu; `decode_reply` pārbauda transakcijas numuru, atbildes bitu un saspiestos rādītājus, izvelk saīsināšanas karodzienu, minimālo TTL un adreses ierakstus. `decode_txt_li` parsē tā paša datapaketes TXT ierakstus.

## Konfigurācijas interfeiss

`DnsCfg` saglabā nosaukuma serveru sarakstu, saimniekdatoru tabulu, laika limitu vienam mēģinājumam un atkārtoto mēģinājumu apli. Noklusētais laika limits ir 2 sekundes, atkārtotie mēģinājumi — divas aplis. `with_host_map` pieņem jebkuru vērtību, kuru var pārvērst par `AddrList`, — gan `HashMap<String, Vec<IpAddr>>`, gan `parse_host_file` rezultātu var tieši sniegt.

`parse_resolv_conf` un `parse_host_file` ir tīri teksta analizēšanas funkcijas, kas nenokļūst failu sistēmā. `load_system_cfg` lasa platformas failus un aizpilda konfigurāciju; faili neesot, saglabājas atgriezeniskā serveris un tukša saimnieku tabula.

## Keša interfeiss

`DnsCache<C = SystemClock>` ar `QueryKey` kā atslēgu saglabā adreses sarakstu. `new` izmanto sistēmas laika zīmi, `with_clock` pieņem pielāgotu laika zīmi; abi, atrodoties kodola kontekstā, izsauc `enable_reclaim`, reģistrējot 1 Hz atgūšanas āķi. Āķis caur `hio_exec::WeakReclaim` tur vāju atsauci, kas neizgaro keša mūžu, un `Drop` laikā tiek atreģistrēts. `insert` raksta ar sekundju līmeņa TTL, `get` lasa un atjaunina LRU secību, `evict_expired` nekavējoties notīra nobeigušos ierakstus; `now_ns`, `len` un `is_empty` lieto novērošanai.

## Sacensību interfeiss

`interleave_addr_li` pēc IPv6, IPv4 mijīguma ģenerē mērķa adresu sarakstu.

`race_resolve` paralēli rīcina divu ģimeņu adreses. Ja `A` tiek rīcināts pirmais, `AAAA` iegūst 50 milisekunju aizdzīšanas laiku; ja `AAAA` tiek rīcināts pirmais, `A` turpina darboties, saglabājot IPv4 rezerves sarakstu. Iespējojot `tcp` īpašību, ir pieejams arī `race_resolve_auto`, kas automātiski pāriet uz TCP vaicājumu, ja notiek UDP saīsināšana.

`race_connect` ar dotu intervālu secīgi sāk savienojuma mēģinājumus, pēc pirmā veiksmīgā rezultāta atgriešanas atceļ pārējos uzdevumus.

`connect_happy_with` ir pieejams, ieslēdzot `tcp` funkciju: tas apvieno rezolušanu, adreses sapīšanu un savienojumu sacensību vienā izsaukumā, kur `dial` nodrošina izsauces puse, un atgriež uzvarētā savienojumu kopā ar pretējās puses adresi. `connect_happy` ir tā iebūvētā TCP versija, kas tieši atgriež `D::Sock`.

## Veiktspējas novērtējuma detaļas

${ ./bench/detail.md }
