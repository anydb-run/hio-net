[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

De TCP-laag van hio. Deze biedt bovenop de socketbasis van [hio_net](https://docs.rs/hio_net) een lineaire socketbuilder, een listener, verbonden streams en gesplitste helften, en brengt binden, verbinden, ontvangen en verzenden samen in een eventloop op één core.

De interface is rond eigendom ontworpen: configuratiemethoden consumeren de builder en retourneren deze, `bind`, `listen` en `connect` nemen handles op waarde over, en de twee gesplitste helften delen dezelfde descriptor en sluiten de verbinding wanneer de laatste helft wordt vernietigd. Dezelfde socket wordt daardoor nooit twee keer geregistreerd en tussen de helften zijn geen atomaire tellers of locks nodig.

Sluiten verloopt via twee paden: expliciet `close().await` wacht op voltooiing van de driver en geeft een sluitfout terug; de destructor geloopt via `sock_drop` en bevrijdt de handle synchroon op de hoofdthread met nul allocaties, zonder de eventloop te blokkeren.

## Kernkenmerken

- Herbruikbinding via hole-punching: `TcpSock` zet de hergebruikopties in via `set_reuse_addr` en `set_reuse_port`. `bind` opent en bindt een lokaal adres; `connect` maakt direct een verbinding op de reeds gebonden handle, waarbij het lokale portnummer vóór en ná de verbinding ongewijzigd blijft. Zonder binding opent `connect` per kandidaatadres een nieuwe handle; een mislukte poging wordt eerst synchroon bevrijd alvorens de volgende te proberen. `connect_with` zorgt dat de eerste payload samen met de handshake wordt verzonden, en op alle mislukte paden wordt de buffer teruggegeven.
- Luisteren in twee modi: `TcpListener::bind_reused` schakelt zowel adres- als poorthergebruik in, zodat meerdere cores hetzelfde adres kunnen binden en de kernel nieuwe verbindingen over hun respectieve wachtrijen verdeelt. `TcpListener::bind` schakelt alleen adreshergebruik in, zodat een opnieuw gestarte server de oorspronkelijke poort direct kan terugnemen. `accept_unbound` retourneert een nog niet geregistreerde handle, `accept` neemt deze op de huidige core over, `serve` verwerkt verbindingen ter plaatse serieel en `serve_concurrent` start voor elke verbinding een taak op de huidige core. Met de feature `mesh` geeft `serve_dispatch` niet-gebonden handles door aan `SockCorePort`, waarna het plaatsingsbeleid ze naar de minst belaste werkcore stuurt.
- Compacte streams en beheerd ontvangen: een inactieve `TcpStream` bevat geen kernelbuffer. De handle, de gedeelde driver en pooleigenaar en een optioneel ontvangstvenster passen samen in minder dan 128 bytes aan status. `recv_managed` leent een blok uit de driverpool, `AsyncReadManaged::fill_buf` en `consume` lezen rechtstreeks uit dat blok en zodra het venster leeg is, wordt het blok teruggegeven.
- Zero-copy schrijven op aanvraag: `AsyncWriteRent::write` gebruikt altijd de gewone verzendroute. `write_zc` kiest expliciet voor zero-copy; zodra de payload de `SEND_ZC_THRESHOLD` (4096 bytes) bereikt, wordt hij overgedragen aan de zero-copy-verzending van de driver. Kleinere payloads worden nog steeds gekopieerd naar de kernel, om de overhead van registratie en voltooiingscallback voor kleine frames te vermijden.
- Full duplex met twee helften zonder atomics: `split` leent `ReadHalf` en `WriteHalf` uit, zonder geheugen toe te wijzen of een referentieteller te verhogen. `into_split` levert twee helften met volledig eigendom die elk een gedeelde guard bezitten, zodat tegelijk kan worden gelezen en geschreven; de handle wordt gesloten wanneer de laatste helft wordt vernietigd. `OwnedReadHalf::reunite` voegt de twee helften van dezelfde stream weer samen tot een `TcpStream` en neemt het nog niet geconsumeerde ontvangstvenster mee. Bij het paren van helften uit verschillende streams wordt een `ReuniteError` met beide helften geretourneerd.

## Feature-gating

| Feature | Status | Functie |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Standaardbuild | Geen features | Lokaal binden, verbinden, luisteren, splitsen en zenden/ontvangen, zonder afhankelijkheid van [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh` | Niet standaard | Voegt `TcpListener::serve_dispatch` en `TcpError::Mesh` toe en introduceert een afhankelijkheid van [hio_mesh](https://docs.rs/hio_mesh) |

## Modulestructuur

- `src/lib.rs`: moduledeclaraties en re-exports van de crate-root.
- `src/error.rs`: de foutvarianten `Net`, `Io`, `Closed`, `ManagedPending` en `Mesh` van `TcpError`, evenals de conversie naar `std::io::Error`.
- `src/sock.rs`: de `TcpSock`-builder en de processen voor binden en verbinden.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` en drie accept-lussen.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, het beheerde ontvangstvenster en adaptief verzenden.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, de interne gedeelde guard en `ReuniteError`.
- `examples/tcp_echo.rs`: een volledige demonstratie van luisteren met hergebruik, binden voor hole punching, echo's met gesplitste helften en beheerd lezen.

## Gebruiksvoorbeeld

Het volgende volledige, uitvoerbare voorbeeld komt overeen met `examples/tcp_echo.rs`:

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

## Ontwerpachtergrond

Een descriptor kan slechts één keer worden geregistreerd en die beperking bepaalt de vorm van de interface. `bind` van `TcpSock` consumeert en retourneert zichzelf; een gebonden waarde opnieuw binden levert `InvalidInput` op. `listen` en `connect` nemen de handle op waarde over, zodat de aanroeper deze na de overdracht niet meer kan gebruiken. De drie stappen die voor hole punching nodig zijn, zijn vastgelegd: hergebruikopties instellen, een lokaal adres binden en met de peer verbinden.

Wanneer listeners hetzelfde adres binden, verdeelt de kernel nieuwe verbindingen over verschillende wachtrijen, zodat de belasting over cores wordt verdeeld zonder dat gegevens hoeven te worden verplaatst. `accept_unbound` retourneert een nog niet geregistreerde handle, zodat het plaatsingsbeleid het doeladres kan zien voordat een core de handle overneemt. `serve_dispatch` geeft de handle rechtstreeks aan een werkcore en vermijdt daarmee de omweg waarbij deze eerst op de ontvangende core wordt geregistreerd en daarna wordt gemigreerd.

De stroom deferret de kernelbuffers tot ze daadwerkelijk nodig zijn. Gemanagede ontvangst gebruikt poolblokken voor een enkele lezing; zodra het venster is verbruikt, wordt het blok onmiddellijk teruggegeven; inactieve verbindingen bezetten geen blokken. Gewone lezingen lenen nog steeds de buffer van de aanroeper. Zero-copy verzending vereist geheugenregistratie en het afwachten van voltooiing — de vaste overhead is onrendabel voor kleine payloads. Daarom schakelt `write_zc` op basis van `SEND_ZC_THRESHOLD` tussen zero-copy en kopieeren; `AsyncWriteRent::write` participeert niet in deze schakeling en gebruikt altijd de gewone verzending.

De spliting vindt uitsluitend binnen één core plaats. Het geleende halfdeel houdt geen referentietelling vast; het eigenaarschapshalfdeel deelt via `Rc` één guard, die synchroon wordt bevrijd bij destructie van het laatste halfdeel. Lezen en schrijven verlopen onafhankelijk van elkaar, maar de readiness-laag houdt per richting slechts één wachtende vast: twee taken kunnen niet tegelijk op dezelfde richting wachten. De guard bevrijdt de handle synchroon via `sock_drop` op de aanroeptread, zonder taallocaties, zonder afhankelijkheid van een executor en zonder lekken.
