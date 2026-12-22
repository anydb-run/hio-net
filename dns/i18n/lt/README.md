# hio_dns

hio DNS skaidymo sluoksnis. Vienbrandukio asinchroninėje vykdymo aplinkoje jis atlieka domeno vardų užklausas, nebe perduodamas sinchroninius blokuojamus `getaddrinfo` kvietimus į gijų baseiną. Socket'ai atkeliauja iš [hio_net](https://docs.rs/hio_net), o siuntimo ir gavimo variklio sąjunga – iš [hio_trait](https://docs.rs/hio_trait).

Užklausų paketai rašomi į fiksuotą stack'e esantį buferį, atsakymas skaičiuojamas tame pačiame pakete; sprendimo rezultatai pagal TTL talpinami branduolio viduje, to paties pavadinimo lygiagretūs užklausos tinklo paketą siunčia tik vieną kartą. Dvigubo stiklo domenas pagal RFC 8305 išsprendžiamas `A` ir `AAAA` lygiagrečiai, toliau persipynusiu adresų sąrašo vykdomas varžybinis ryšio įkūrimas.

Numatytiškai naudojamas tik `UDP`. Įjungus `tcp` savybę pridedami `resolve_auto`, `connect_happy` ir `connect_happy_with`, nukirpti atsakymai automatiškai pakeičiami TCP užklausomis.

## Našumo vertinimas

${ ./bench.md }

## Pagrindinės savybės

- Kodavimas ir dekodavimas be mainio sujungimo: `encode_query` klausimą įrašo į 1232 baitų stebelio masyvą, prideda EDNS0 OPT įrašą ir deklaruoja 1232 baitų UDP našmeną; `decode_reply` atsakymą skaito vietoje ir praleidžia OPT. Suspaustais rodikliais leidžiama tik griežtai nurodyti atgal; šuolių skaičius, tikslų ribos ir vardų ilgis yra suvaržyti – piktybiški cikliniai rodikliai grąžina `PointerLoop` arba `MalformedPkt`.
- Kompaktiška TTL talpykla: fiksuoto viršutinio apribojimo dvigubos grandinės LRU, pozicijos perima iš laisvų elementų grandinės, pasiekus talpyklos ribą ji nebedidėja. Kiekvienas įrašas fiksuoja absoliutų pasibaigimo laiką, 1 Hz atkūrimo kabliukas išvalo pasenusius įrašus.
- Lėtesnių užklausų konsolidavimas: to paties `(domenas, tipas)` lygiagretūs užklausos dalijasi vienu `Notify`, tik pirmasis kvietimo atlikėjas kreipiasi į tinklą, kiti, išbudinti, perskaito tą patį rezultatą. Kai lyderis atšaukiamas, taip pat paskelbiamas baigto laiko rezultatas, vėlesnieji nebus amžinai pakabinti.
- Dviejų staklenų lenktynės: vienu metu užklaunami `AAAA` ir `A`. Kai `A` sėkminga pirmiausia, `AAAA` gauna 50 ms pavidulėjimo laiką; kai `AAAA` sėkminga pirmiausia, `A` tęsia užklausą, nes išnaudojus visus IPv6 bandymus galima atsitraukti tik prie IPv4 sąrašo. Kai viena adreso šeima pralaimi ar yra tuščia, kita šeima toliau laukia, kol baigsis jos pačios užklausos laikas – vienos šeimos nesėkmė nereiškia ankstyvo atsisakymo. Prijungiant adresai surūšiuojami kintama tvarka: IPv6, IPv4, 250 ms intervalais paleidžiami bandymai; jei vienintelis vykstantis bandymas nepavyksta, iškart paleidžiamas kitas adresas – pirmas sėkmingas ryšis atšaukia visas pralaimėjusias užduotis ir atiduoda jų socket'us.
- Dvi keliai – UDP ir TCP: įprasti atsakymai eina per UDP, vardų serverio socket'ai ir gavimo buferiai kartotinai naudojami pagal serverį; įjungus `tcp` savybę, kai variklis įgyvendina `TcpDriver`, atsakymai su pertrūkimo ženklu automatiškai pakeičiami TCP užklausomis su dviejų baitų ilgio prefiksu.
- Sistemos konfigūracija: `load_system_cfg` „Unix" sistemoje skaito `/etc/resolv.conf` ir `/etc/hosts`; „Windows" – `%SystemRoot%\System32\drivers\etc\hosts`, visada prideda `localhost` atgalinio ryšio adresą. Kai failo nėra, pritaikomas atsarginis `127.0.0.1:53` ir tuščia hostų lentelė – elgesys smėlio dėžėje ir „Miri" aplinkoje išlieka identiškas.

## Failų struktūra

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` ir suspaustų nuorodų apsauga.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` ir `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU pozicijų lentelė ir lėtesnių užklausų konsolidavimas.
- `src/resolver/`: `Resolver` – atsakingas už hostų lentelę, kešą, UDP užklausas ir TCP atsitraukimą; `mod.rs` – bendroji būsena ir viena užklausos įėjimo taška, `future.rs` – paruoštas arba nepabaigtas grąžinamasis tipas, `udp.rs` ir `tcp.rs` – atitinkamai du perdavimo keliai.
- `src/eyeball.rs`: adresų persipynimas, dvigubo stiklo sprendimo varžyba ir ryšio varžyba.
- `examples/dns_resolve.rs`: pilnas demonstracinis sprendimo, adresų persipynimo ir varžybos pavyzdys.

## Naudojimas ir sąsaja

Toliau pateikiamas pilnas paleidžiamas pavyzdys atitinka `examples/dns_resolve.rs`:

```rust
//! Skaičiuoti dviejų staklenų domeną ir gautų adresų lenktynių paleidimas.
//!
//! Programa vykdoma deterministinėje atminties galinėje: viena užduotis imituoja vardų serverį, skaitiklis per simuliuotą
//! tinklą perduoda tikrus duomenų paketus, vykdytojas stumia simuliuotą laikrodį. Todėl spausdinama adresų tvarka bet
//! kurioje platformoje yra identiška.
//!
//! Įjungus `--features tcp`, pavyzdys dar skaidys per [`hio_dns::connect_happy`]
//! ir prijungia: pirmiausia TCP pakartotinai bando pertrauktus UDP atsakymus, tada taiko tuos pačius lenktynių mechanizmus.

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

/// Pavyzdžio ryšio portas.
const PORT: u16 = 8080;
/// Pavyzdžio serverio grąžinto kiekvieno atsakymo TTL.
const TTL: u32 = 60;

/// Atidaryti ir perimti nepriglusdintą srautinį socket'ą.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Priglusti duomenų paketų socket'ą laikinam atgalinio ryšio portui.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Sudaryti atsakymo ženklo žodį, pasirenkamai nustatyti pertrūkimo ženklu.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Atspindėti `query` klausimą ir pridėti vieną atgalinio ryšio adreso atsakymą.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Užklausos pabaigoje esantis EDNS0 OPT nėra atspindimas atsakyme.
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

/// „A" atsakyti „127.0.0.1", „AAAA" – „::1", kol ciklas bus atmestas.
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

## Sprendimo sąsaja

`Resolver::resolve` verčia pagal eilę: hostų lentelė, TTL kešas, vykstančių užklausų sujungimas, UDP užklausa, ir grąžina užklausos tipo adresų sąrašą `AddrList` (`SmallVec<[IpAddr; 4]>`, įprastiniai vieno–keturi adresai neužima mainio). Domeno vardas suvienodina į mažąsias ir pašalina paskutinį tašką; IP reikšmė grąžinama tiesiog pati.

`Resolver::resolve_one` – tos pačios hostų lentelės sinchroninis vieno adreso tyrimas: kai vardas jau suvienodintas ir lentelės įrašas atitinka tik vieną užklausos šeimos adresą, tiesiog grąžinamas `IpAddr`, be futuro sudarymo – tinkama kviečiančioms šalims, žinomam, kad reikalingas tik vienas adresas; kitais atvejais grąžinamas `None`, o `resolve` toliau ieško kaše ir tinkle.

Ji grąžina `ResolveFuture`: vieno adreso hostų lentelės hitas praleidžia vardo suvienodinimą, išsaugo tik vieną adresą ir sudaro grąžinamą reikšmę pirmojo polinkio metu; lentelės paieška ir šis sudarymas inlinuojami į kviečiančią šalį; kašo ar kitų hostų lentelės hitai taip pat tiesiogiai pateikia rezultatą pirmojo polinkio metu; tik tikrasis užklausos paleidimas kainuoja pakavimo ir perdavimo kaina, o tinklo būsenos mašina pakamuojama kaip trait objektas, todėl ateities tipas nebeatneša konkrečios tipo parametru.

`Resolver::resolve_auto` prieinamas, kai įjungta `tcp` savybė. Pirmiausia eina tuo pačiu UDP keliu, gavus pertrūkimo ženklu automatiškai perjungia į TCP užklausą ir pilną rezultatą įrašo į tą patį kešą; kai branduolys per ilgą duomenų paketą apkarpyja į savo buferį, todėl pertrūkimo ženklu nėra, bet atsakymo negalima išskaičiuoti – taip pat perkeltas į TCP.

`connect_happy` taip pat per `Resolver::resolve_auto` išsprendžia dvigubo stiklo adresus, todėl nukirpimas UDP atsakymas pirmiausia papildomas TCP keliu, tada pereina prie ryšio varžybos.

`connect_happy_with` yra to paties proceso bendroji forma: be skeliksčiaus, domeną ir portą, taip pat priima `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, o kviestovas pats nuspręsta, kaip įrengti ryšį; laimėtojas kartu su jo adresu grąžinamas. `connect_happy` yra tik įsibūdintas `dial`, kuris per `NetCore` atidaro ir perima TCP srautą.

`Resolver<D, C = SystemClock>` laikrodį galima pakeisti. `Resolver::new` naudoja sistemos laikrodį ir numatytąją talpyklą; `Resolver::with_cache` priima `Rc<DnsCache<C>>` su tinkintu laikrodžiu, patogu testavimui ar esamų rezultatų dalijimuisi; `core`, `cfg` ir `cache` atitinkamai skolinasi tinklo branduolį, konfigūraciją ir talpyklą.

## Kodavimo ir dekodingo sąsaja

`QType` reiškia `A`, `AAAA` arba `TXT`. `encode_query` į kviečiančiosios šalies 1232 baitų masyvą įrašo rekursyvią užklausą su EDNS0 OPT ir grąžina ilgį; `decode_reply` patikrina sandorio numerį, atsakymo bitus ir suspaustus rodiklius, ištraukia pertrūkimo ženklą, mažiausią TTL ir adreso įrašus. `decode_txt_li` išskaičiuoja to paties paketo TXT įrašus.

## Konfigūracijos sąsaja

`DnsCfg` saugo vardų serverių sąrašą, šeimininkų lentelę, vienkartinį laukimo limitą ir pakartojimo ratų skaičių. Numatytasis laukimo limitas – 2 s., pakartojimo ratai – 2. `with_host_map` priima bet kokią reikšmę, kurią galima konvertuoti į `AddrList`; tiek `HashMap<String, Vec<IpAddr>>`, tiek `parse_host_file` rezultatus galima perduoti tiesiogiai.

`parse_resolv_conf` ir `parse_host_file` yra gryni teksto skaičiavimo funkcijos, nenaudoja failų sistemos. `load_system_cfg` skaityja platformos failus ir užpildo konfigūraciją; failo nebuvimo atveju išlaikomas ciklinis serveris ir tuščia namų lentelė.

## Talpyklos sąsaja

`DnsCache<C = SystemClock>` saugo adresų sąrašus, `QueryKey` naudojamas kaip raktas. `new` naudoja sistemos laikrodį, `with_clock` priima tinkintą laikrodį; abu, kai jau įėjus į branduolio kontekstą, pašaukia `enable_reclaim` ir registruoja 1 Hz grąžinimo hooką. Hookas per `hio_exec::WeakReclaim` laiko silpną nuorodą, neprailgina talpyklos gyvavimo trukmės, o `Drop` metu atregistruojamas. `insert` rašo pagal sekundžių lygio TTL, `get` skaito ir atnaujina LRU tvarką, `evict_expired` iškart išvalo pasenusius įrašus; `now_ns`, `len` ir `is_empty` naudojami stebėjimui.

## Varžybos sąsaja

`interleave_addr_li` pagal IPv6, IPv4 persipynusiu būdu generuoja tikslų adresų sąrašą.

`race_resolve` lygiagrečiai išverčia abiejų šeimų adresus. Kai `A` atsakymas gaunamas pirmas, `AAAA` suteikiama 50 ms papildomo laiko; kai `AAAA` gaunamas pirmas, `A` tęsia veikimą, išlaikant IPv4 atsarginį sąrašą. Įjungus `tcp` funkcionalumą, pateikiama ir `race_resolve_auto`, kuri, susidarius UDP trankavimui, automatiškai pereina prie TCP užklausų.

`race_connect` pagal duotą intervalą vienas po kito paleidžia ryšio bandymus, pirmam sėkmingam rezultatui grąžintam atšaukiami kiti uždaviniai.

`connect_happy_with` prieinama įjungus `tcp` savybę; skaidymą, adresų persipynimą ir ryšių varžybą suveda į vieną pašaukimą, kuriame kviestovas tiekia `dial`, o grąžinamas laimėjusis ryšys su partnerio adresu. `connect_happy` yra jo įsibūdinta TCP versija, tiesiogiai grąžinanti `D::Sock`.

## Našumo vertinimo detalės

${ ./bench/detail.md }
