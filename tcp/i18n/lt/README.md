[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio TCP sluoksnis. Remiantis [hio_net](https://docs.rs/hio_net) lizdo pagrindu, pateikiami tiesioginiai lizdo statytojai, stebėtojai, sujungti srautai ir išskaidyti pusėliai, sujungiant prisijungimą, ryšio kūrimą, gavimą ir siuntimą į vieno branduolio įvykio sluansą.

Sąsaja projektuojama pagal nuosavybės principą: konfigūracijos metodai sunaudoja ir grąžina statytoją, `bind`, `listen`, `connect` perduoda rankenles pagal reikšmę, išskaidyti du pusėliai bendrina tą patį deskryptorių ir ryšis uždaromas, kai sunaikinamas paskutinis pusėlis. Tas pats lizdas todėl negali būti registruojamas du kartus, o tarp pusėlių nereikia atominių skaitiklių ar užraktų.

Uždarymas vyksta dviem kryptimis: eksplicitinis `close().await` laukia, kol driveris baigs darbą, ir grąžina uždarymo klaidą, o destruktorius per `sock_drop` pagrindinėje gijoje nulinio skirstymo būdu sinkroniškai paleidžia rankenėlę, neblokuodamas įvykių ciklo.

## Pagrindinės savybės

- Angos gręžimo kartojimo rišimas: `TcpSock` per `set_reuse_addr` ir `set_reuse_port` nustato kartojimo parinktis, `bind` atidaro ir riša vietinį adresą, `connect` tiesiogiai jungiasi prie jau susieto rankenėlio, o vietinis portas iki ir po jungimosi lieka nepakitęs. Nesusetus atveju `connect` pagal kandidatinius adresus viena po kito atidaro naujus rankenėlius – nesėkmingas bandymas pirmiausia sinkroniškai paleidžiamas, o tada bandomas kitas; `connect_with` leidžia pirmajam duomenų srautui išeiti kartu su susijungimo ranka, o visose nesėkmės keliuose grąžina buferį.
- Dvigubo režimo stebėjimas: `TcpListener::bind_reused` vienu metu įgalina adreso ir porto persinaudojimą, keli branduoliai gali prisijungti prie to paties adreso, branduolys naujus sujungimus skirsto į atitinkamas eilutes; `TcpListener::bind` įgalina tik adreso persinaudojimą, kad perleidžiantis serveris galėtų tiesiogiai atgauti pradinį portą. `accept_unbound` grąžina neregistruotą rankenlę, `accept` perima šiame branduolyje, `serve` vietoje apdoroja sekvencingai, `serve_concurrent` kiekvienam sujungimui sukuria uždavinį šiame branduolyje. Įgalijus `mesh` savybę, `serve_dispatch` perduoda neprijungtas rankenles `SockCorePort`, o išdėstymo strategija nukreipia į mažiausią apkrovą turintį darbinį branduolį.
- Kompaktiškas srautas ir valdomas gavimas: `TcpStream` būdamas laisvai neturi branduolio buferių, rankenlė, bendrinamas variklis ir base savininkas bei neprivalomas gavimo langas tilpa mažiau nei 128 baitų būsenoje. `recv_managed` iš variklio base išsinuomoja bloką, `AsyncReadManaged::fill_buf` ir `consume` skaito tiesiogiai iš to bloko, kai langas perskaitomas iki galo – grąžinamas į base.
- Perkėlimo neturintis rašymas pagal poreikį: `AsyncWriteRent::write` visada eina paprastu siuntimo keliu; `write_zc` eksplicitinai renkasi perkėlimo neturintį būdą – kai duomenų kiekis pasiekia `SEND_ZC_THRESHOLD` (4096 baitų), perduoda driveriui perkėlimo neturintį siuntimą, o mažesni duomenys vis tiek kopijuoja į branduolį, taip išvengiama registracijos ir užbaigimo atšaukiamosios funkcijos kaštų mažoms rėms.
- Be atominių dvigubų pusėlių pilnas duplexas: `split` paskolina `ReadHalf` ir `WriteHalf`, nealokuoja ir nepadidina nuorodų skaitiklio; `into_split` perduoda du nuosavybės pusėlius, kiekvienas turintis bendrinamą sargsą, skaitymas ir rašymas gali vykti vienu metu, rankenlė uždaroma, kai sunaikinamas paskutinis pusėlis. `OwnedReadHalf::reunite` sugrąžina to paties srauto du pusėlius į `TcpStream` ir perneša nepanaudotą gavimo langą; tarp srautų poravimas grąžina `ReuniteError` su dviem pusėliais.

## Savybių vartai

| Savybė     | Būsena   | Veiksmas                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Numatyta surinktis | Be savybių | Vietinis prisijungimas, ryšys, stebėjimas, skaidymas ir siuntimas/gavimas, be priklausomybės nuo [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Ne numatyta | Prideda `TcpListener::serve_dispatch` ir `TcpError::Mesh`, įvedant [hio_mesh](https://docs.rs/hio_mesh) priklausomybę |

## Modulių struktūra

- `src/lib.rs`: modulio deklaracijos ir crate šaknies iš naujo eksportavimai.
- `src/error.rs`: `TcpError` nepaklusios šakos `Net`, `Io`, `Closed`, `ManagedPending` ir `Mesh`, taip pat konversija į `std::io::Error`.
- `src/sock.rs`: `TcpSock` statytojas ir prisijungimo, ryšio kūrimo eiga.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` ir trys priėmimo ciklai.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, valdomas gavimo langas ir adaptacinis siuntimas.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, vidinis bendrinamas sargas ir `ReuniteError`.
- `examples/tcp_echo.rs`: pilnas persinaudojamo stebėjimo, skylės grūdimų prisijungimo, išskaidytų pusėlių atšaukimo ir valdomo skaitymo demonstravimas.

## Naudojimo pavyzdys

Žemiau esantis pilnas veikiantis pavyzdys atitinka `examples/tcp_echo.rs`:

```rust
//! Echo one payload through a reused listener and a split, full-duplex stream.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, io, net::Ipv4Addr, rc::Rc};

use hio_buf::IoBufExt;
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_tcp::{OwnedReadHalf, OwnedWriteHalf, SEND_ZC_THRESHOLD, TcpListener, TcpSock};
use hio_trait::{AsyncReadManaged, AsyncReadRent, DriverCfg, TcpDriver};

/// Sends the whole initialized prefix through the shared write half.
///
/// A send may accept only part of the payload, so the unsent tail is retried as
/// a slice of the returned buffer.
async fn send<D: TcpDriver>(wr: &OwnedWriteHalf<D>, mut buf: Vec<u8>) -> io::Result<Vec<u8>> {
  let mut sent = 0;
  while sent < buf.len() {
    let (res, view) = wr.write_zc(buf.slice(sent..)).await;
    buf = view.into_inner();
    match res? {
      0 => return Err(io::Error::from(io::ErrorKind::WriteZero)),
      cnt => sent += cnt,
    }
  }
  Ok(buf)
}

/// Echoes every received byte back through the shared halves.
async fn echo<D: TcpDriver>(
  mut rd: &OwnedReadHalf<D>,
  wr: &OwnedWriteHalf<D>,
) -> io::Result<usize> {
  let mut total = 0;
  // One buffer is reused across iterations; a receive replaces its prefix.
  let mut buf = vec![0u8; SEND_ZC_THRESHOLD];
  loop {
    let (res, back) = rd.read(buf).await;
    let cnt = res?;
    buf = back;
    if cnt == 0 {
      return Ok(total);
    }
    total += cnt;
    // `write_zc` takes the zero-copy path at or above 4 KiB and copies below.
    buf = send(wr, buf).await?;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Address and port reuse lets several cores bind the same listening address.
  let listener = TcpListener::bind_reused(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let addr = listener.local_addr()?;

  exec.block_on(async move {
    // Reuse flags let the client pick its local port before connecting, so the
    // bound address survives the handshake.
    let bound = TcpSock::new_v4(core.clone())
      .set_reuse_addr(true)
      .set_reuse_port(true)
      .set_nodelay(true)
      .bind((Ipv4Addr::LOCALHOST, 0))?;
    let local = bound.local_addr()?;
    let client = bound.connect(addr).await?;

    let (server, peer) = listener.accept().await?;
    assert_eq!(peer, local);

    // The server halves run on their own task: one direction reads while the
    // other writes.
    let (rd, wr) = server.into_split();
    let echo_task = spawn_local(async move { echo(&rd, &wr).await });

    // The client writes from its own task while this task reads the echoes.
    let (mut crd, cwr) = client.into_split();
    let payload = vec![b'e'; SEND_ZC_THRESHOLD];
    let writer = spawn_local(async move {
      let buf = send(&cwr, payload).await?;
      Ok::<_, io::Error>((cwr, buf))
    });

    // Managed windows read the echo: fill, copy the bytes, then consume them.
    let mut got = Vec::with_capacity(SEND_ZC_THRESHOLD);
    while got.len() < SEND_ZC_THRESHOLD {
      let window = crd.fill_buf().await?;
      if window.is_empty() {
        return Err(io::Error::new(
          io::ErrorKind::UnexpectedEof,
          "echo ended before the payload came back",
        ));
      }
      let cnt = window.len().min(SEND_ZC_THRESHOLD - got.len());
      got.extend_from_slice(&window[..cnt]);
      crd.consume(cnt);
    }

    let (cwr, echoed) = writer.await??;
    assert_eq!(echoed, got);

    // Rejoining the halves restores one stream, which is closed explicitly.
    let stream = crd.reunite(cwr).expect("halves belong to the same stream");
    stream.close().await?;

    let total = echo_task.await??;
    assert_eq!(total, SEND_ZC_THRESHOLD);
    println!("echoed {total} bytes");

    // The same address stays reusable: a second live listener shares `addr`.
    let second = TcpListener::bind_reused(core, addr)?;
    assert_eq!(second.local_addr()?, addr);

    second.close().await?;
    listener.close().await?;
    Ok(())
  })?;
  Ok(())
}
```

## Projektavimo kontekstas

Deskryptoriu gali būti registruojamas tik viena kartą, šis apribojimas lemia sąsajos formą. `TcpSock` `bind` sunaudoja ir grąžina save, jau prisijungusioji reikšmė prisijungiant iš naujo gauna `InvalidInput`; `listen` ir `connect` pagal reikšmę perima rankenlę, kviestis negali jos toliau naudoti po perdavimo. Skylės grūdimui reikalingi trys žingsniai yra suformuoti kaip persinaudojimo pasirinkimai, vietinio adreso prisijungimas ir ryšio kūrimas su kita puse.

Kai stebėtojas prisijungia prie to paties adreso, branduolys paskirsto naujus sujungimus į atitinkamas eilutes, tarpbrandulinis paskirstymas nereikalauja nė vieno duomenų perkėlimo. `accept_unbound` grąžina neregistruotą rankenlę, todėl išdėstymo strategija matyti tikslinį adresą prieš bet kuriam branduoliui perimant; `serve_dispatch` perduoda rankenlę tiesiogiai darbiniam branduoliui, pašalindama grįžtamąjį kelią, kai pirmiausia registruota priėmime branduolyje, o paskui migruota.

Srautas branduolio buferį atideda tik tada, kai jis tikrai reikalingas. Valdomas priėmimas pusės bloką naudoja vienam skaitymui – kai langas vartojamas, blokas iškart grąžinamas, o neveikiantis ryšys bloko neužima; paprastas skaitymas toliau skolina paskyrėjo buferį. Perkėlimo neturintis siuntimas reikalauja užregistruoti atmintį ir palaukti užbaigimo, todėl fiksuoti kaštai mažam duomenų kiekiui neprotingi – `write_zc` dėl to `SEND_ZC_THRESHOLD` riba persijungia tarp perkėlimo neturinio ir kopijavimo; `AsyncWriteRent::write` į šį persijungimą neįsijungia ir visada eina paprastu siuntimu.

Skalavimas vyksta tik vienoje gijoje. Paskolintoji pusė referencijos skaičiuoklės neturi; nuosavybės pusė per `Rc` bendrinami vieną sargą – kai destruktojuoja paskutinė pusė, rankenėlė sinkroniškai paleidžiama. Skaitymo ir rašymo kryptys nesutampa, bet būvio sluoksnis kiekvienoje kryptyje laiko tik vieną laukėją – du uždaviniai negali vienu metu laukti to paties krypsnio. Sargas per `sock_drop` skambinantiojoje gijoje sinkroniškai paleidžia rankenėlę: neužduoda uždavinių, nepriklauso vykdytojui ir neteikia nuostolių.
