# hio_dns

hio DNS lahutuskiht. Ühesüdame asünkroonnemajandises viib see domeenipäringud lõpule, mitte ei viska `getaddrinfo` sarnaseid sünkroonseid blokeerivaid väljakutseid lõimingute pooli. Soketid saadakse [hio_net](https://docs.rs/hio_net)'st, andmeedastuse juhtri leping [hio_trait](https://docs.rs/hio_trait)'st.

Päringupakett kirjutatakse fikseeritud paaklubasse, vastus dekodeeritakse originaalpakettis; dekodeerimistulemus salvestatakse TTL-puhvris tuues ja samaaegsed samanimelised päringud saadetakse ainult ühe võrgupakettina. Kahepaakne domeniin dekodeeritakse RFC 8305 järgi paralleelselt `A` ja `AAAA`-na ning seejärel luuakse ühendus vahelduva järjekorra aadressilistiga konkureerival teel.

Vaikimisi kasutatakse ainult UDP-d. Kui `tcp` funktsioon on lubatud, lisatakse `resolve_auto`, `connect_happy` ja `connect_happy_with`, ning katkestatud vastused suunatakse automaatselt TCP-uurimistele.

## Jõudluse hindamine

${ ./bench.md }

## Põhitunnused

- Pangivaba kodeerimine/dekodeerimine: `encode_query` kirjutab küsimuse 1232-baidtsesse stacki massiivi ja lisab EDNS0 OPT kirje, mis deklareerib 1232-baidtse UDP koormuse; `decode_reply` loeb vastuse kohapeal ja vaheleb OPT-i. Kompressioonilised viited lubavad ainult rangeid tagasilükeid – hüppe arv, sihtpiirangud ja nime pikkus on piiratud; pahatahtlikud tsüklilised viited annavad `PointerLoop` või `MalformedPkt`.
- Kompaktne TTL-puhver: fikseeritud piiriga kahepoolselt seotud LRU, kohad taaskasutatakse vabade elementide ahelalt, puhver täitumisel enam ei kasva. Iga kirje sisaldab absoluutset aegumise hetke; 1 Hz kogumiskood eemaldab aegunud kirjed.
- Teel olevate päringute liitmine: sama `(domeeniin, tüüp)` korral konkureerivad päringud jagavad ühte `Notify`-t; ainult esimene kutseja ligipäseb võrku, ülejäänud kutsejad loevad sama tulemust äratamisel. Kui juht tühistatakse, avaldatakse aegumistulemus – hilisemad kutsejad ei jää püsivalt ootusesse.
- Kahe paari võistlus: küsib samaaegselt `AAAA` ja `A`. Kui `A` jõuab esimesena, saab `AAAA` 50 millisekundit järeltööks; kui `AAAA` jõuab esimesena, jätkab `A` päringut, sest kõigi IPv6 katsete ebaõnnestumisel on tagasi jääda vaid IPv4 loend. Kui üks aadressipere ebaõnnestub või on tühi, jätkab teine pere kuni oma päringu aegumiseni, mitte ei loobu ühe pere ebaõnnestumisel varasemalt. Ühenduse loomisel sorteeritakse IPv6 ja IPv4 vaheldumisi, proove käivitatakse 250-millisekundise intervalliga; kui ainus teel olev katse ebaõnnestub, käivitatakse kohe järgmine aadress, esimene edukas ühendus tühistab kõik kaotanud ülesanded ja taastab nende soketid.
- UDP ja TCP – kaks teed: tavalised vastused käivad UDP kaudu, nimeserveri soket ja vastuvõttu puhver taaskasutatakse serveri kohta; kui `tcp` funktsionaalsus on sisse lülitatud ja juhtri realiseerib `TcpDriver`i, lülitatakse lõikamismärgiga vastused automaatselt kahesümboolse pikkuseprefiksega TCP päringule.
- Süsteemi seadistus: `load_system_cfg` loeb Unix'is `/etc/resolv.conf` ja `/etc/hosts`; Windowsis loeb `%SystemRoot%\System32\drivers\etc\hosts` ja lisab alati `localhost` ringlühendi aadressid. Faili puudumisel tagasituleb `127.0.0.1:53`-le ja tühjele hosti tabelile; sandbiksjõu ja Miri keskkonnas käitumine jääb samaks.

## Failide paigutus

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` ja kompressiooninäitajate kaitse.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` ja `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU kohade tabel ja teel olevate päringute liitmine.
- `src/resolver/`: `Resolver` haldab hosti tabelit, puhvrit, UDP päringuid ja TCP tagasitulekuid; `mod.rs` jagatud olek ja üksik päringusissekäik, `future.rs` valmis või ootel tagastustüüp, `udp.rs` ja `tcp.rs` – vastavalt kaks edastusteed.
- `src/eyeball.rs`: aadresside vaheldumine, kahepaakne dekodeerimise konkureerimine ja ühenduse loomise konkureerimine.
- `examples/dns_resolve.rs`: täielik demonstreeriv näidis – dekodeerimine, aadresside vaheldumine ja konkureerimine.

## Kasutus ja liides

Allpool on täielik täituvatav näidis, mis vastab failile `examples/dns_resolve.rs`:

```rust
//! Lahutab ühe kahe paari domeeni ja algatab saadud aadresside võistluse.
//!
//! Programm töötab deterministlikul mälu tagalal: üks ülesanne mängib nimeserverit, lahutaja
//! edastab simuleeritud võrgus reaalsete andmekettidega, teostaja liigutab simuleeritud kella. Seega trükitud aadresside järjestus
//! on iga platvormil identne.
//!
//! `--features tcp` sisselülitamisel lisab näidis veel [`hio_dns::connect_happy`] kaudu
//! lahutamist ja ühenduse loomist: see proovib enne UDP katkestatud vastust TCP-ga uuesti, seejäli rakendab sama ühenduse võistlust.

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

/// Näidisühenduse port.
const PORT: u16 = 8080;
/// Näidisserveri vastuse iga kirje TTL.
const TTL: u32 = 60;

/// Avab ja üle võtab sidumata voog-soketi.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Sidub datagrammi soketi loopbacki ajutisel portil.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Konstrueerib vastuse lipusõna, valikulise lõikamismärgiga.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Korrab `query` küsimust ja lisab ühe loopbacki aadressi vastuse.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Küsimuse lõpus olev EDNS0 OPT ei korrata vastuses.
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

/// Vastab `A`-le `127.0.0.1`-ga ja `AAAA`-le `::1`-ga, kuni tsükkel tühistatakse.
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

## Resolvents-liides

`Resolver::resolve` järgib hosti tabeli, TTL puhvri, lennulise liitmise ja UDP päringu järjekorda ning tagastab päringutüüpi aadressiloendu `AddrList` (`SmallVec<[IpAddr; 4]>`, tavalikud üks kuni neli aadressi ei kasuta panga). Domeeninimed normaliseeritakse väiketähtedesse ja eemaldatakse lõpp-punkt; IP-lihtkirjed tagastatakse iseenda.

`Resolver::resolve_one` on sama hosti tabeli sünkroonne üksik-aadressi otsing: kui nimi on juba normaliseeritud ja kirje kaardistab vaid ühe küsitud aadressipere aadressi, tagastatakse `IpAddr` kohe, ilma future konstrueerimata – sobib kutsetele, kes teavad, et vajavad vaid ühte aadressi; ülejäänud juhtudel tagastatakse `None` ja `resolve` jätkab puhvri ja võrguga.

Tagastab `ResolveFuture`: üksik-aadressi hosti tabeli kohalolek jätab vahele nime normaliseerimise, salvestab vaid ühe aadressi ja koostab tagastuse esimesel küsijal – nii otsing kui ka koostamine on kutsuba inliningitud; puhvri või muu hosti tabeli kohalolek annab samuti tulemuse esimesel küsijal; vaid tegelik päring maksab kastimise ja edastuse kulud ning võrgu olekumasina kastitakse traiti objektina, tuleviku tüüp ei kanneta enam konkreetset tüüpiparameetrit.

`Resolver::resolve_auto` on saadaval `tcp` funktsionaalsusega. See läheb kõigepealt sama UDP teed, lõikamismärgi saamisel lülitab automaatselt TCP päringule ja kirjutab täieliku tulemuse samasse puhvri; tuum, mis lõikab liiga suured andmeketid oma puhvrile ja seetõttu ei too lõikamismärki, kuid vastust ei saa lahutada, lülitatakse samuti TCP-le.

`connect_happy` dekodeerib samuti kahepaakse aadressi `Resolver::resolve_auto` kaudu, seega lõikatud UDP-vastus täidub esmalt TCP-teega enne ühenduse loomise konkureerimisse sisenemist.

`connect_happy_with` on sama protsessi üldine vorm: lisaks lahendajale, domeeninimele ja pordile aktsepteerib ta ka `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, kus kutsuja otsustab, kuidas ühendus luuakse, ning võitja tagastatakse koos oma aadressiga. `connect_happy` on lihtsalt sisse ehitatud `dial`, mis kasutab `NetCore`-i TCP-voolu avamiseks ja üle võtmiseks.

`Resolver<D, C = SystemClock>` kell on asendatav. `Resolver::new` kasutab süsteemikella ja vaikimisi cache'i; `Resolver::with_cache` aktsepteerib `Rc<DnsCache<C>>` kohandatud kellaga, mis sobib testimiseks või olemasolevate tulemuste jagamiseks; `core`, `cfg` ja `cache` laenutavad vastavalt võrgu tuum, seadistuse ja cache.

## Kodeerimis- ja dekodeerimiseliiides

`QType` tähistab `A`, `AAAA` või `TXT`. `encode_query` kirjutab kutsuba 1232-baidtsesse massiivi rekussiivse päringu EDNS0 OPT-ga ja tagastab pikkuse; `decode_reply` valideerib tehinguidentifieri, vastuse bitti ja kompressioonilisi viiteid, eraldab lõikamismärgi, minimaalse TTL-i ja aadressikirjeid. `decode_txt_li` lahutab sama paketi TXT kirjeid.

## Konfiguratsiooni liides

`DnsCfg` talletab nimeserverite loendi, hostide laua, üksikpäringu aegumisaega ja kordustrippude arvu. Vaikimisi aegumisaeg on 2 sekundit, kaks kordustrippi. `with_host_map` aktsepteerib iga väärtuse, mida saab teisendada `AddrList`iks; `HashMap<String, Vec<IpAddr>>` ja `parse_host_file` tulemus on võimalik edastada otse.

`parse_resolv_conf` ja `parse_host_file` on puhtad teksti tõlgendusfunktsioonid, mis ei ligipääse failisüsteemile. `load_system_cfg` loeb platvormifailid ja täidab konfiguratsiooni; failide puudumisel jäävad silmusserver ja tühj perenime nimekiri alles.

## Puhvri liides

`DnsCache<C = SystemClock>` salvestab aadressilistad `QueryKey` võtmega. `new` kasutab süsteemikella, `with_clock` aktsepteerib kohandatud kella; mõlemad kutsub `enable_reclaim`-i tagasivanumise hüppiku registreerimiseks sagedusega 1 Hz, kui juba tuu kontekstis. Hüppik hoiab nõrga viitena `hio_exec::WeakReclaim` kaudu, ei toota cache eluiga, `Drop`-il tühistab. `insert` kirjutab sekunditasemelise TTL-i, `get` loeb ja uuendab LRU järjekorda, `evict_expired` puhastab aegunud kirjed kohe; `now_ns`, `len` ja `is_empty` on jälgimiseks.

## Konkureerimise liides

`interleave_addr_li` genereerib eesmärgi aadressilisti IPv6 ja IPv4 vahelduva järjekorras.

`race_resolve` lahendab kahte aadressiperekonda paralleelselt. Kui `A` saabub esmalt, saab `AAAA` 50 millisekundi järeldamisaega; kui `AAAA` saabub esmalt, jätkab `A` töötamist, säilitades IPv4 tagasijäämise loendi. `tcp` funktsiooni lubamisel on saadaval ka `race_resolve_auto`, mis UDP lõikamisel lülitub automaatselt üle TCP päringule.

`race_connect` käivitab ühenduseproove määratud vahelite kaupa üksteise järel; esimese edukalt tagasitulemi järel tühistatakse ülejäänud ülesanded.

`connect_happy_with` on kättesaadav, kui `tcp` funktsioon on lubatud; see ühendab lahendamise, aadresside vaheldumise ja ühenduse luumise võidu üheks kutsuks, kus kutsuja pakub `dial`-i, ning tagastab võitnud ühenduse ja vastaspoola aadressi. `connect_happy` on selle sisse ehitatud TCP-versioon, mis tagastab otse `D::Sock`.

## Jõudluse hindamise üksikasjad

${ ./bench/detail.md }
