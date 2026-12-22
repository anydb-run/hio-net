# hio_dns

Razreševalna plast DNS-ja za hio. V enojedrnu asinčnem okolju izvede poizvedbe po domenskih imenih in preneha prepuščati sinhrono blokirajoče klice, kot je `getaddrinfo`, v ThreadPool. Socketi izhajajo iz [hio_net](https://docs.rs/hio_net), pogodba gonilnikov za prenos in sprejem pa iz [hio_trait](https://docs.rs/hio_trait).

Poizvedbeni paketi se zapišejo v fiksne kockovske pomnilnike, odzivi pa se razčlenijo v izvornem paketu; rezultati razčlenitve se po TTL predpomnijo v jedrnem kontekstu, sočasne poizvedbe z istim imenom pa po omrežju pošljejo le en paket. Dvojni-protokol domeni se po RFC 8305 vzporedno razrešita za `A` in `AAAA`, nato pa se prepleten seznami naslovov tekmovalno vzpostavlja povezavo.

Po privzeto se uporablja izključno UDP. Po omogočitvi lastnosti `tcp` se dodajo `resolve_auto`, `connect_happy` in `connect_happy_with`; odrezani odgovori se samodejno preklopijo na TCP poizkose.

## Ocena zmogljivosti

${ ./bench.md }

## Ključne lastnosti

- Kodiranje in dekodiranje brez zbirniških razdelitev: `encode_query` zapiše vprašanje v 1232-bajtno mizo na steblu in doda EDNS0 OPT zapisnik, ki deklarira 1232-bajtno UDP obremenitev; `decode_reply` na licu prebere odgovor in preskoči OPT. Stisni kazalniki dovoljujejo le strogo nazaj skok; število skokov, ciljni mejniki in dolžina imen imajo zgornje meje, zlonamerni ciklijski kazalniki pa privedejo do `PointerLoop` ali `MalformedPkt`.
- Kompaktni TTL predpomnilnik: dvojno povezan LRU s fiksno mejo, prostori se ponovno uporabijo iz verige prostih mest, ob doseganju meje predpomnilnik ne raste več. Vsaka postavka zapiše absolutni čas izteka, ponovno-poraba klešče ob 1 Hz pa počisti iztekle postavke.
- Združevanje poizvedb v teku: sočasne poizvedbe z istim `(gostitelj, vrsta)` delijo isti `Notify`, samo prvi klicatelj dostopa do omrežja, preostali klicatelji pa po prebujanju preberejo isti rezultat. Če se vodilni prekliči, se objavi tudi rezultat ob izteku, kasnejši klicatelji pa ne ostanejo trajno zavrtjeni.
- Tekmovanje dvojnega protokola: sočasna poizvedba za `AAAA` in `A`. Ko `A` uspe najprej, dobi `AAAA` 50 milisekund za ujetje; ko `AAAA` uspe najprej, `A` nadaljuje poizvedbo, ker po neuspehu vseh IPv6 poskusov ostane samo seznam IPv4 kot rezervna rešitev. Če ena naslovna družina ne uspe ali je prazna, druga družina nadaljuje do svojega časa izteka in ne odstopi predčasno zaradi neuspeha ene družine. Ob vzpostavitvi povezave se naslovi razvrstijo v izmeničnem vrstnem redu IPv6, IPv4; poskusi se zagnajo na intervalu 250 milisekund. Ko edini aktivni poskus ne uspe, se takoj zažene naslednji naslov; prva uspešna povezava prekliče vse neuspešne naloge in sprosti njihove sokete.
- Dve poti, UDP in TCP: navadni odgovori potujejo po UDP, soketi imenskih strežnikov in sprejemni buferji se ponovno uporabljajo po strežnikih; ko je značka `tcp` omogočena in gonilnik implementira `TcpDriver`, odgovori s trteznim znakom samodejno preklopijo na TCP poizvedbo z dvobajtnim dolžinskim predponom.
- Konfiguracija sistema: `load_system_cfg` na Unixu prebere `/etc/resolv.conf` in `/etc/hosts`; na Windowsu prebere `%SystemRoot%\System32\drivers\etc\hosts` in vedno doda zanka naslova za `localhost`. Ko datoteke manjkajo, se povrne na `127.0.0.1:53` in prazen seznam gostov; vedenje ostane enako v peskovniku in okolju Miri.

## Razporeditev datotek

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` in zaščita pred stisjenimi kazalniki.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` in `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU tablica mest in združevanje poizvedb v teku.
- `src/resolver/`: `Resolver`, odgovoren za seznam gostov, predpomnišče, UDP poizvedbe in TCP rezervno pot; `mod.rs` skupno stanje in edinstven vhod za poizvedbo, `future.rs` vrstni tip za pripravljen ali čaka stanje, `udp.rs` in `tcp.rs` sta oba prenosna pota.
- `src/eyeball.rs`: prepletanje naslovov, tekmovanje razreševanja dvojnega protokola in tekmovanje vzpostavljanja povezave.
- `examples/dns_resolve.rs`: celoten prikaz razreševanja, prepletanja naslovov in tekmovanja.

## Uporaba in vmesnik

Naslednji celoten zagon primer ustreza datoteki `examples/dns_resolve.rs`:

```rust
//! Razreši dvojni domenski naslov in za dobite naslove zažene tekmovalni postopek.
//!
//! Program deluje na določljivi pomnilniški strežni strani: ena naloga prevzame vlogo imenskega strežnika, razreševalec pa prek simulirane
//! omrežji pošilja in prejemajo prave datograme, izvrševalnik pa premika simulirano uro. Zato je vrstni red natisnjenih naslovov na kateri koli
//! platformi enak.
//!
//! Ko omogočimo `--features tcp`, vzorec prav tako prek [`hio_dns::connect_happy`] razreši
//! in vzpostavi povezavo: najprej po TCP ponovi odrezane UDP odgovore, nato pa uporabi enako tekmovalno vzpostavljanje povezav.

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

/// Port vzorčne povezave.
const PORT: u16 = 8080;
/// Življenjska doba (TTL) vsakega odgovora, ki ga vrne vzorčni strežnik.
const TTL: u32 = 60;

/// Odpre in prevzame netvezani tokovni socket.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Poveže datagramski socket na začasni portu zanke.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Zgradi besedo zastavic odgovora, po izbiri postavi zastavo odrezanja.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Osemeži vprašanje `query` in doda odgovor z naslovom zanke.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT na koncu poizvedbe se ne osemeži v odgovoru.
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

/// Na `A` odgovori z `127.0.0.1`, na `AAAA` pa z `::1`, dokler se zanka ne sprosti.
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

## Vmesnik za razreševanje

`Resolver::resolve` vrednosti čita po vrstnem redu: seznam gostov, predpomnišče TTL, združevanje aktivnih poizvedb, UDP poizvedba. Vrne seznam naslovov zahtevanega tipa `AddrList` (`SmallVec<[IpAddr; 4]>`; navadnih en do štiri naslovi ne porabijo zbirnega pomnilnika). Imena domen se usklajeno pretvorijo v male črke in odstrani se končna pika; IP doslovni izrazi se vrnejo neposredno.

`Resolver::resolve_one` je sinhroni enonadlovni preizkus na istem seznamu gostov: če je ime že normalizirano in postavka v tablici povezuje samo en naslov zahtevane družine, neposredno vrne `IpAddr` brez gradnje future, kar je primerno za klicatelje, ki vedo, da potrebujejo samo en naslov; v drugih primerih vrne `None`, nato pa `resolve` nadaljuje z iskanjem v predpomnišču in omrežju.

Vrne `ResolveFuture`: zadetek v seznamu gostov z enim naslovom preskoči normalizacijo imena, shrani samo en naslov in ga sestavi ter vrne ob prvem opoznanju; tako iskanje po tablici kot sestava sta vgrajena v kličočo stran. Zadetek v predpomnišču ali drugih seznamih gostov prav tako neposredno vrne rezultat ob prvem opoznanju; šele dejanska poizvedba nosi strošek pakiranja in prenosa, omrežna stanja stropija pa je pakirana kot trait object, prihodnji tip pa ne nosi več konkretnih tipnih parametrov.

`Resolver::resolve_auto` je na voljo, ko je značka `tcp` omogočena. Najprej sledi isti UDP poti, po prejemu zastave odrezanja pa samodejno preklopi na TCP poizvedbo in popoln rezultat zapiše v isti predpomnišče; odgovore, ki jih jedro odreže prekoračene datograme na svojem buferju in zato nimajo zastave odrezanja, a jih ni mogoče razrešiti, prav tako usmeri na TCP.

`connect_happy` prav tako z `Resolver::resolve_auto` razreši naslove dvojnega protokola, zato se prekinjen UDP odziv najprej dopolni s TCP, nato pa vstopi v tekmovanje za vzpostavljanje povezave.

`connect_happy_with` je splošna oblika istega postopka: poleg reševalnika, imena domene in vrat sprejme tudi `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, pri čemer klicevalec odloči, kako vzpostaviti povezavo; zmagovalna povezava se vrne skupaj s svojim naslovom. `connect_happy` je le vgrajen `dial`, ki prek `NetCore` odpre in prevzame TCP tok.

Urnik v `Resolver<D, C = SystemClock>` je zamenljiv. `Resolver::new` uporabi sistemski urnik in privzeti predpomnilnik; `Resolver::with_cache` sprejme `Rc<DnsCache<C>>` s prilagojenim urnikom, kar olajša testiranje ali deljenje obstoječih rezultatov; `core`, `cfg` in `cache` posami izposojajo mrežno jedro, konfiguracijo in predpomnilnik.

## Vmesnik za kodiranje in razkodiranje

`QType` predstavlja `A`, `AAAA` ali `TXT`. `encode_query` v 1232-bajtno polje kličoče strani zapiše rekurzivno poizvedbo z EDNS0 OPT in vrne dolžino; `decode_reply` preveri transakcijsko številko, odgovorne zastavice in stisnjene kazalnike ter izloči zastavo odrezanja, najmanjši TTL in naslovne zapise. `decode_txt_li` razčita TXT zapise v isti sporočilu.

## Vmesnik za nastavitev

`DnsCfg` shranjuje seznam strežnikov imen, gostiteljsko tabelo, enkratni čas čakanja in število krogov ponovitev. Privzeti čas čakanja je 2 sekundi, ponovitev v dveh krogih. `with_host_map` sprejme poljubno vrednost, ki se da pretvoriti v `AddrList`; `HashMap<String, Vec<IpAddr>>` in rezultat funkcije `parse_host_file` lahko neposredno prenesemo.

`parse_resolv_conf` in `parse_host_file` sta čisti tekstualni funkciji za razčlenjevanje, ne dostopata do datotečnega sistema. `load_system_cfg` prebere platformsko datoteko in zapolni nastavitev; če datoteke ne obstajajo, ostaneta strežnik v kroženju in prazen seznam gostiteljev.

## Vmesnik predpomnilnika

`DnsCache<C = SystemClock>` shrani sezname naslovov z ključem `QueryKey`. `new` uporabi sistemski urnik, `with_clock` sprejme prilagojen urnik; oba v že aktivnem jedrnem kontekstu pokličeta `enable_reclaim` in registrirata povrnitveno sponko z frekvenco 1 Hz. Sponka prek `hio_exec::WeakReclaim` drži šibko referenco, ne podaljša življenjske dobe predpomnilnika; odjaví se ob `Drop`. `insert` zapiše z TTL v sekundah, `get` prebere in osveži LRU vrstni red, `evict_expired` takoj odstrani potekle vnosov; `now_ns`, `len` in `is_empty` služijo opazovanju.

## Vmesnik tekmovanja

`interleave_addr_li` izmenično po IPv6 in IPv4 generira seznam ciljnih naslovov.

`race_resolve` vzporejeno rešuje naslove dveh družin. Ko `A` prispe prvo, `AAAA` dobi 50 milisekund za doganjanje; ko `AAAA` prispe prvo, `A` nadaljuje delovanje in ohranja rezervni seznam za IPv4. Ko je omogočena funkcija `tcp`, je na voljo tudi `race_resolve_auto`, ki pri prekinjanju UDP samodejno preklopi na TCP poizvedbe.

`race_connect` s podanim presledkom posamezno zagnava poskuse povezave; po vrnitvi prvega uspešnega rezultata prekliče preostale naloge.

`connect_happy_with` je na voljo po omogočitvi lastnosti `tcp`; reševanje, prepletanje naslovov in tekma pri vzpostavitvi povezave združi v en sam klic, klicevalec pa zagotovi `dial`; vrne zmagovalno povezavo skupaj z naslovom nasprotnika. `connect_happy` je njena vgrajena TCP različica in neposredno vrne `D::Sock`.

## Podrobnosti ocene zmogljivosti

${ ./bench/detail.md }
