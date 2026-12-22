[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

TCP sloj biblioteke hio. Na osnovu socket temelja iz [hio_net](https://docs.rs/hio_net), nudi linearne socket graditelje, slušalice, povezane tokove i razdeljene polovine, te obuhvata vezivanje, povezivanje, primitak i slanje u jednojezgreni događajni ciklus.

Interfejs je dizajniran po principu vlasništva: metode konfiguracije troše i vraćaju graditelj, `bind`, `listen` i `connect` prenose ručke po vrednosti, a dve razdeljene polovine dele isti deskriptor i zatvaraju povezivanje sleganjem zadnje polovine. Zbog toga isti socket ne može biti registrovan dva puta, niti je između polovina potreban atomski brojač ili zaključavanje.

Zatvaranje ima dva mehanizma: eksplicitni `close().await` čeka da drajver završi i vraća grešku pri zatvaranju, dok destruktor preko `sock_drop` sinkhrono oslobađa handle na glavnoj niti, bez alokacija i bez blokiranja petlje događaja.

## Ključne karakteristike

- Vezivanje uz ponovnu upotrebu za hole punching: `TcpSock` pomoću `set_reuse_addr` i `set_reuse_port` postavlja opcije ponovne upotrebe, `bind` otvara handle i vezuje lokalnu adresu, a `connect` se direktno povezuje preko već vezanog handle-a, pri čemu lokalni port ostaje nepromenjen pre i posle povezivanja. Ako handle nije vezan, `connect` redom otvara novi handle za svaku kandidatsku adresu; kada pokušaj ne uspe, prvo ga sinkhrono oslobađa, a zatim pokušava sledeću adresu; `connect_with` omogućava da prvi korisni podaci budu poslati zajedno sa handshake-om i vraća bafer na svim putanjama neuspeha.
- Dvoliki način slušanja: `TcpListener::bind_reused` istovremeno uključuje ponovnu upotrebu adrese i porta, pa više jezgara može vezati istu adresu, pri čemu jezgro raspodeljuje nova povezivanja u odgovarajuće redove; `TcpListener::bind` uključuje samo ponovnu upotrebu adrese, kako server nakon ponovnog pokretanja direktno preuzme originalni port. `accept_unbound` vraća još neregistrovanu ručku, `accept` preuzima na ovom jezgru, `serve` obrađuje sekvencijalno na licu mesta, a `serve_concurrent` za svako povezivanje stvara zadatak na ovom jezgru. Kada je uključena osobina `mesh`, `serve_dispatch` prepada nevezanu ručku na `SockCorePort`, gde strategija raspoređivanja šalje na radno jezgro sa najmanjim opterećenjem.
- Kompaktan tok i upravljanje primitkom: `TcpStream` u slobodnom stanju ne drži jezrova bafera; ručka, deljeni vozač i vlasnik poola, kao i opcioni prozor primitka, smeštaju se u stanje od manje od 128 bajtova. `recv_managed` iznajmljuje blok iz poola vozača, `AsyncReadManaged::fill_buf` i `consume` direktno čitaju na tom bloku, a čim se prozor isprazni, blok se vraća.
- Pisanje bez kopiranja po potrebi: `AsyncWriteRent::write` uvek koristi uobičajenu putanju slanja; `write_zc` izričito bira slanje bez kopiranja i, kada veličina podataka dostigne `SEND_ZC_THRESHOLD` (4096 bajtova), prosleđuje ih drajverovoj operaciji slanja bez kopiranja; manji podaci se i dalje kopiraju u kernel, čime se izbegavaju troškovi registracije i povratnih poziva po završetku kod malih okvira.
- Bez atomskih operacija, dvostruka polovina za punu dvoliku komunikaciju: `split` pozajmljuje `ReadHalf` i `WriteHalf` bez alokacije i bez povećanja brojača referenci; `into_split` predaje dve polovine sa vlasništvom, gde svaka drži deljeni čuvar — čitanje i pisanje mogu ići paralelno, a ručka se zatvara sleganjem zadnje polovine. `OwnedReadHalf::reunite` spaja obe polovine istog toka nazad u `TcpStream` i preuzima nepotrošeni prozor primitka; uparivanje iz različitih tokova vraća `ReuniteError` sa dve polovine.

## Upravljanje osobinama

| Osobina | Status | Upotreba                                                                                               |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Defaultni build | Bez osobina | Lokalno vezivanje, povezivanje, slušanje, razdvajanje i slanje/primanje, bez zavisnosti od [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh`  | Nedefault | Dodaje `TcpListener::serve_dispatch` i `TcpError::Mesh`, uvodi zavisnost [hio_mesh](https://docs.rs/hio_mesh) |

## Struktura modula

- `src/lib.rs`: deklaracije modula i ponovni izvoz sa korena crate-a.
- `src/error.rs`: grane greške `TcpError` — `Net`, `Io`, `Closed`, `ManagedPending` i `Mesh` — kao i konverzija u `std::io::Error`.
- `src/sock.rs`: graditelj `TcpSock` i tok vezivanja i povezivanja.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` i tri vrste petlji za prihvaćanje.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, upravljani prozor primitka i adaptivno slanje.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, unutrašnji deljeni čuvar i `ReuniteError`.
- `examples/tcp_echo.rs`: kompletna demonstracija reuse-slušanja, vezivanja sa probijanjem, eha preko razdeljenih polovina i upravljanog čitanja.

## Primer korišćenja

Sledeći kompletan pokretan primer odgovara `examples/tcp_echo.rs`:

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

## Pozadina dizajna

Deskriptor može biti registrovan samo jednom — ovo ograničenje određuje oblik interfejsa. `bind` na `TcpSock` troši i vraća sebe; pokušaj ponovnog vezivanja već vezane vrednosti vraća `InvalidInput`. `listen` i `connect` preuzimaju ručku po vrednosti, pa pozivaonica ne može nastaviti korišćenje posle predaje. Tri koraka potrebna za probijanje fiksirana su: opcije za ponovnu upotrebu, vezivanje lokalne adrese, povezivanje sa drugom stranom.

Kada slušalica vezuje istu adresu, jezgro raspodeljuje nova povezivanja u različite redove, pa međujezgretno opterećenje ne zahteva nijedno kretanje podataka. `accept_unbound` vraća još neregistrovanu ručku, te strategija raspoređivanja može da uoči ciljnu adresu pre nego što bilo koje jezgro preuzme; `serve_dispatch` direktno prepada ručku radnom jezgru, uštedevši na putanju prve registracije na jezgru primitka pa migracije.

Stream odlaže dodelu kernel bafera dok ne postanu stvarno potrebni. Upravljani prijem koristi blok iz pool-a za jednu operaciju čitanja; čim se prozor potroši, blok se odmah vraća, a veze u mirovanju ne zadržavaju blokove. Uobičajeno čitanje i dalje pozajmljuje bafer pozivaoca. Slanje bez kopiranja zahteva registraciju memorije i čekanje završetka, pa se stalni trošak ne isplati kod malih količina podataka; zato `write_zc` prema `SEND_ZC_THRESHOLD` prelazi između slanja bez kopiranja i kopiranja. `AsyncWriteRent::write` ne učestvuje u tom prebacivanju i uvek koristi uobičajeno slanje.

Podela se vrši samo unutar jednog jezgra. Pozajmljena polovina ne drži brojač referenci; vlasnička polovina putem `Rc` deli jednog čuvara, a pri uništavanju poslednje polovine vrši se sinkhrono oslobađanje. Smerovi čitanja i pisanja su nezavisni, ali sloj spremnosti zadržava samo jednog čekaoca po smeru, pa dva zadatka ne mogu istovremeno čekati na isti smer. Čuvar preko `sock_drop` sinkhrono oslobađa handle na niti pozivaoca, ne stvara zadatke, ne zavisi od izvršioča i ne dovodi do curenja resursa.
