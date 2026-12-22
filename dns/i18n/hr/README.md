# hio_dns

DNS sloj rješavanja za hio. U jednokernom asinkronom izvršnom okruženju dovršava upite domena, bez bacanja sinkronih blokirajućih poziva poput `getaddrinfo` u bazen nitki. Soketi potječu iz [hio_net](https://docs.rs/hio_net), a ugovor za vozače slanja i primalja iz [hio_trait](https://docs.rs/hio_trait).

Upitne poruke upisuju se u fiksni stogovni buffer, a odgovori se dekodiraju na istoj poruci; rezultati dekodiranja predmemoravaju se prema TTL-u unutar jezgre, paralelni upiti iste domene šalju samo jednu mrežnu poruku. Dvojni stog domeni dekodiraju se paralelno za `A` i `AAAA` prema RFC 8305, nakon čega se isprepletenim popisom adresa izvodi trka povezivanja.

Zasnano samo na UDP. Nakon uključivanja značajke `tcp` dodaju se `resolve_auto`, `connect_happy` i `connect_happy_with`, a odsječeni odgovori automatski se prebacuju na TCP upite.

## Procjena performansi

${ ./bench.md }

## Ključne značajke

- Kodiranje i dekodiranje bez dodjele na zbiju: `encode_query` upisuje pitanje u 1232-bajtuni stackski niz i pritom prilaže EDNS0 OPT zapis koji deklarira 1232-bajtuno UDP opterećenje; `decode_reply` čita odgovor in loco i preskače OPT. Kompresijski pokazivači dopuštaju isključivo stroge skokove unazad, pri čemu broj skokova, granice cilja i duljina imena imaju gornja ograničenja; zlonamjerni ciklički pokazivači rezultirat će s `PointerLoop` ili `MalformedPkt`.
- Kompaktna TTL predmemorija: dvokruna LRU s fiksnim gornjim ograničenjem, utori se ponovno koriste iz liste slobodnih položaja, predmemorija ne raste nakon dostizanja limita. Svaki zapis bilježi apsolutni trenutak isteka; hook za oporavak na 1 Hz uklanja istekle zapise.
- Spajanje upita u tijeku: paralelni upiti iste `(domene, tipa)` dijele jedan `Notify`; samo prvi pozivatelj pristupa mreži, ostali nakon buđenja čitaju isti rezultat. Kada se voditelj otkaže, objaviti se i rezultat isteka vremena, kasniji pozivatelji se neće trajno zaglaviti.
- Natjecanje dual-stack: istovremeni upiti za `AAAA` i `A`. Kad `A` prvo uspije, `AAAA` dobiva 50 ms vremena za nadoknadu; kad `AAAA` prvo uspije, `A` nastavlja s upitom, jer nakon neuspjeha svih IPv6 pokušaja jedina dostupna rezervna lista je IPv4. Kada jedna obitelj adresa ne uspije ili bude prazna, druga obitelj nastavlja čekati do isteka vlastitog vremena za upit, a ne odustaje unaprijed zbog neuspjeha samo jedne obitelji. Pri uspostavi veze adrese se sortiraju naizmjenično po IPv6 i IPv4, a pokušaji se pokreću na svakih 250 ms; kad jedini u-toku pokušaj ne uspije, odmah se pokreće sljedeća adresa, a prvi uspješan spoj otkazuje sve preostale zadatke i oslobađa njihove sokete.
- Dvije staze: UDP i TCP. Obični odgovori idu putem UDP-a, a soketi imenovača i primački međusporovi ponovno se koriste po imenovaču. Kad je uključen `tcp` sustav i vozač implementira `TcpDriver`, odgovori s oznakom odsijecanja automatski se preusmjeravaju u TCP upit s dvobajtnim prefiksom duljine.
- Postavke sustava: `load_system_cfg` na Unixu čita `/etc/resolv.conf` i `/etc/hosts`; na Windowsu čita `%SystemRoot%\System32\drivers\etc\hosts` i uvijek nadopunjava petlinsku adresu za `localhost`. Kad datoteka nedostaje, kao rezervno se koristi `127.0.0.1:53` i prazna tablica domaćina; ponašanje ostaje istovjetno u sandbox i Miri okruženjima.

## Raspored datoteka

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` i zaštita od kompresijskih pokazivača.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` i `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU tablica utora i spajanje upita u tijeku.
- `src/resolver/`: `Resolver`, zadužen za tablicu domaćina, keš, UDP upite i TCP rezervnu stazu; `mod.rs` dijeljeno stanje i jedinstvena upitna ulazna točka, `future.rs` tip povratka u spremnom ili nezaoključenom stanju, `udp.rs` i `tcp.rs` za dvije prijenosne staze.
- `src/eyeball.rs`: isprepletanje adresa, dvojni stog trka dekodiranja i trka povezivanja.
- `examples/dns_resolve.rs`: potpuna demonstracija dekodiranja, isprepletanja adresa i trke.

## Upotreba i sučelje

Sljedeći potpuni pokretan primjer odgovara `examples/dns_resolve.rs`:

```rust
//! Razrješi dual-stack domenu i pokreni natjecanje s dobivenim adresama.
//!
//! Program se izvodi na determinističnom memorijalnom pozadinskom sloju: jedan zadatak igra ulogu imenovača, a rješalac kroz simuliranu
//! mrežu prima i šalje stvarne datograme, a izvršitelj pomiče simulirani sat. Stoga je redoslijed ispisanih adresa na bilo kojoj
//! platformi identičan.
//!
//! Uz uključen `--features tcp`, primjer će i pomoću [`hio_dns::connect_happy`] razriješiti
//! i uspostaviti vezu: prvo TCP-om ponovno pokuša odsječene UDP odgovore, zatim primijeni isto natjecanje spajanja.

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

/// Port primjerna spajanja.
const PORT: u16 = 8080;
/// TTL svakog odgovora koje vraća primjerna poslužnička strana.
const TTL: u32 = 60;

/// Otvori i preuzmi nepovezani strujni socket.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Veži datagramski socket na privremeni port na petlini.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Izgradi riječ oznaka odgovora s opcionalnim postavljanjem oznake odsijecanja.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Odrazi pitanje iz `query`-ja s jednim odgovorom petlinske adrese.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT na kraju upita neće se odraziti u odgovoru.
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

/// Za `A` odgovara s `127.0.0.1`, za `AAAA` s `::1`, dok se petlja ne odbaci.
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

## Sučelje za dekodiranje

`Resolver::resolve` uzima vrijednosti redom: tablica domaćina, TTL keš, spajanje u-toku, UDP upit, i vraća listu adresa traženog tipa `AddrList` (`SmallVec<[IpAddr; 4]>`, uobičajene jedne do četiri adrese ne zauzimaju zbiju). Imena domena ujednačeno se pretvaraju u mala slova i uklanja se završna točka; IP literali direktno se vraćaju nepromijenjeni.

`Resolver::resolve_one` je sinkroni jednodomaćinski sonder na istoj tablici domaćina: kad je naziv već normaliziran, a stavka mapira samo jednu adresu tražene obitelji, direktno vraća `IpAddr` bez izgradnje futurea — prikladno za pozivare kojima je poznato da im treba samo jedna adresa; u ostalim slučajevima vraća `None`, a `resolve` nastavlja s kešom i mrežom.

Vraća `ResolveFuture`: pogodak jednodomaćinske tablice preskače normalizaciju naziva, sprema samo jednu adresu i sastavlja rezultat pri prvom upitu (poll), pri čemu se pretraga tablice i ovo sastavljanje inliniraju u pozivatelja; pogodak keša ili ostale tablice domaćina također daje rezultat direktno pri prvom upitu; samo stvarno pokretanje upita nosi trošak pakiranja i prijenosa, a mrežna konačna automa pakira se kao trait objekt, pa budući tipovi više ne nose njegov konkretan parametar tipa.

`Resolver::resolve_auto` dostupan je kad je uključen `tcp` sustav. Prvo prati istu UDP stazu; nakon primanja oznake odsijecanja automatski prelazi na TCP upit i puni rezultat u isti keš; odgovore koje jezgra skratila na vlastiti međuspor i koji stoga nemaju oznaku odsijecanja, a ipak se ne mogu razriješiti, također se preusmjeravaju na TCP.

`connect_happy` također dekodira dvojni stog adresa putem `Resolver::resolve_auto`, pa pretrčani UDP odgovor prvo nadopuni TCP-om, tek onda uđe u trku povezivanja.

`connect_happy_with` je opći oblik istog procesa: osim rješavatelja, domene i porta, prima i `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, pri čemu pozivnik određuje način uspostave povezivanja, a pobjednik se vraća zajedno sa svojom adresom. `connect_happy` je samo ugrađeni `dial` kojim `NetCore` otvara i preuzima TCP tok.

Sats u `Resolver<D, C = SystemClock>` zamjenjiv je. `Resolver::new` koristi sustavski sat i zadani keš; `Resolver::with_cache` prihvaća `Rc<DnsCache<C>>` s prilagođenim satom, što olakšava testiranje ili dijeljenje postojećih rezultata; `core`, `cfg` i `cache` pozajmljuju mrežni core, konfiguraciju i keš, redom.

## Sučelje za kôdec

`QType` označava `A`, `AAAA` ili `TXT`. `encode_query` upisuje u pozivačev 1232-bajtuni niz rekurzivni upit s EDNS0 OPT i vraća duljinu; `decode_reply` provjerava transakcijski broj, odgovorni bit i kompresijske pokazivače, izvlači oznaku odsijecanja, minimalni TTL i zapise adresa. `decode_txt_li` analizira TXT zapise u istom paketu.

## Sučelje za konfiguraciju

`DnsCfg` sprema popis poslužitelja imena, tablicu domaćina, vremensko ograničenje za pojedini pokušaj i broj krugova ponovnih pokušaja. Zadano je vremensko ograničenje 2 sekunde, uz dva kruga ponovnih pokušaja. `with_host_map` prihvaća svaku vrijednost koja se može pretvoriti u `AddrList`; izravno se mogu proslijediti i `HashMap<String, Vec<IpAddr>>` i rezultat funkcije `parse_host_file`。

`parse_resolv_conf` i `parse_host_file` su funkcije za čisti tekstualni parsi, ne pristupaju datotekačkom sustavu. `load_system_cfg` čita platformene datoteke i ispuni konfiguraciju; kada datoteka ne postoji, zadržava se poslužitelj za petlju i prazna tablica domaćina.

## Sučelje za predmemoriju

`DnsCache<C = SystemClock>` pohranjuje popise adresa s ključem `QueryKey`. `new` koristi sustavski sat, `with_clock` prihvaća prilagođeni sat; oba pozivaju `enable_reclaim` za registriranje hooka za oslobađanje s 1 Hz kada su već u core kontekstu. Hook drži slabu referencu putem `hio_exec::WeakReclaim`, ne produžuje trajanje keša, a poništava se pri `Drop`. `insert` upisuje s TTL-om u sekundama, `get` čita i osvježava LRU redoslijed, `evict_expired` odmah čisti istekle unose; `now_ns`, `len` i `is_empty` služe za promatranje.

## Sučelje za trku

`interleave_addr_li` generira ciljani popis adresa u alternaciji IPv6 i IPv4.

`race_resolve` istodobno razrješuje adrese obje obitelji. Ako `A` stigne prvi, `AAAA` dobiva 50 milisekundi da ga dostigne; ako `AAAA` stigne prvi, `A` nastavlja s radom, čime se zadržava popis IPv4 adresa kao pričuva. Uz omogućenu značajku `tcp` dostupan je i `race_resolve_auto`, koji pri odsječenju UDP odgovora automatski prelazi na TCP upit。

`race_connect` pokreće pokušaje povezivanja jedan po jedan na zadani interval; nakon povratka prvog uspješnog rezultata otkaže se ostali zadatci.

`connect_happy_with` dostupan je pri uključenoj značajci `tcp`; spaja rješavanje, prepletanje adresa i utrku povezivanja u jedan poziv, pri čemu pozivnik daje `dial`, a vraća se pobjednička veza i adresa suprotnog kraja. `connect_happy` je ugrađena TCP verzija koja izravno vraća `D::Sock`.

## Detalji procjene performansi

${ ./bench/detail.md }
