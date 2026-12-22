[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

De Unix-domain-socketlaag van hio. Deze biedt boven op de padinterface `UdsDriver` van [hio_trait](https://docs.rs/hio_trait) verbonden streams, listeners en lees- en schrijfhelften, en brengt lokale IPC en communicatie binnen dezelfde machine, zoals met een SSH-agent, samen in een eventloop op één core.

De interface accepteert uitsluitend `Path` en legt geen descriptortypen, adresstructuren of platformconstanten bloot; alle onderliggende functionaliteit wordt aan de driver gedelegeerd. De crate bevat geen enkele regel platformafhankelijke conditionele compilatie en is ook niet afhankelijk van pakketten voor TCP, UDP, DNS, bestanden of synchronisatie.

Handvaten worden op eigendom beheerd: `connect`, `accept` en `accept_unbound` leveren geregistreerde of nog niet geregistreerde handvaten af; `close().await` wacht tot de driver de sluiting heeft voltooid en geeft een fout terug; destructie vrijgeeft handvaten via `sock_drop` synchroon en zonder allocaties op de roependen thread. De twee afgesplitste helften delen dezelfde guard; de verbinding wordt pas gesloten bij destructie van de laatste helft, dus zijn er geen atoomtellers of slots nodig.

## Kernkenmerken

- Padbinding en verouderde paden: `UnixListener::bind` en `bind_with_backlog` geven het pad uitsluitend door aan `UdsDriver::uds_bind`. De driver bepaalt of een verouderde vermelding kan worden opgeruimd; deze crate verwijdert nooit zonder meer bestanden en overschrijft daarom geen sockets waarop nog wordt geluisterd of ongerelateerde bestanden.
- Twee acceptatielussen: `accept_unbound` retourneert een nog niet geregistreerde handle; de aanroeper kan deze op de huidige core overnemen of eerst aan een plaatsingsstrategie overdragen. `accept` neemt de handle op de huidige core over; `serve` verwerkt verbindingen ter plaatse sequentieel; `serve_concurrent` start voor elke verbinding een taak op dezelfde core, zodat een trage handler de acceptatielus niet ophoudt.
- Splitsen via leningen en eigendom: `split` geeft een geleende `ReadHalf` en `WriteHalf` terug, zonder allocaties en zonder de referentietelling te verhogen; `into_split` levert twee owned helften die elk een gedeelde guard bezitten, zodat lezen en schrijven gelijktijdig in twee taken kunnen plaatsvinden en de handle wordt gesloten wanneer de laatste helft wordt vernietigd. `OwnedReadHalf::reunite` voegt de twee helften van dezelfde stream weer samen tot een `UnixStream`; bij het koppelen van helften van verschillende streams wordt een `ReuniteError` met beide helften geretourneerd.
- Optionele handle-doorgave: wanneer de driver `UdsHandlePassDriver` implementeert, verzenden en ontvangen `send_with_handle` en `recv_with_handle` in één bericht atomisch native descriptors, zodat geopende bestanden of sockets aan processen op dezelfde machine kunnen worden doorgegeven.

## Modulestructuur

- `src/lib.rs`: moduledeclaraties en herexports van de crate-root.
- `src/error.rs`: de foutvarianten `Net`, `Io` en `Closed` van `UdsError`, plus de conversie naar `std::io::Error`.
- `src/stream.rs`: `UnixStream`, verbindingen en overname, sluiten, overdracht van handvaten, en synchrone vrijgave van handvaten bij destructie.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` en de twee acceptatielussen.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, de interne gedeelde guard en `ReuniteError`.
- `examples/uds_agent.rs`: een demonstratie van gesimuleerde SSH-agent-verzoeken en -antwoorden met lengteprefixframes.

## Gebruiksvoorbeeld

Het volgende volledige, uitvoerbare voorbeeld komt overeen met `examples/uds_agent.rs`, draait op een deterministische in-memory-backend en gedraagt zich op alle platforms hetzelfde:

```rust
//! Simulated SSH agent request and response over a Unix domain socket.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform. Every message is a `u32` big-endian length followed by
//! that many payload bytes, the framing a real agent uses.

use std::{error::Error, io, path::Path, rc::Rc};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{AsyncReadRent, AsyncWriteRent, DriverCfg};
use hio_uds::{UnixListener, UnixStream};

/// Length of the big-endian frame prefix.
const HEAD_LEN: usize = 4;

/// Payload of one simulated `SSH_AGENTC_SIGN_REQUEST`.
const REQUEST: &[u8] = b"sign this payload";

/// Local path of the simulated agent socket.
const AGENT_PATH: &str = "/tmp/hio_uds_agent_demo.sock";

/// Writes one length-prefixed frame.
async fn write_frame<S: AsyncWriteRent>(sink: &mut S, payload: &[u8]) -> io::Result<()> {
  let len = u32::try_from(payload.len()).expect("frame length fits u32");
  let mut framed = Vec::with_capacity(HEAD_LEN + payload.len());
  framed.extend_from_slice(&len.to_be_bytes());
  framed.extend_from_slice(payload);
  let (res, _buf) = sink.write_all(framed).await;
  res
}

/// Reads one length-prefixed frame.
async fn read_frame<S: AsyncReadRent>(src: &mut S) -> io::Result<Vec<u8>> {
  let (res, head) = src.read_exact(vec![0u8; HEAD_LEN]).await;
  res?;
  let len = usize::try_from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]))
    .expect("frame length fits usize");
  let (res, body) = src.read_exact(vec![0u8; len]).await;
  res?;
  Ok(body)
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // The path is bound once; the driver decides whether a stale entry may be
  // reclaimed, so a live agent is never replaced.
  let listener = UnixListener::bind(core.clone(), Path::new(AGENT_PATH))?;

  exec.block_on(async move {
    // The agent accepts one connection, answers the request and closes.
    let agent_task = spawn_local(async move {
      let mut agent = listener.accept().await?;
      let request = read_frame(&mut agent).await?;
      let mut response = vec![0x0e];
      response.extend_from_slice(&[0x42; 256]);
      write_frame(&mut agent, &response).await?;
      Ok::<_, io::Error>(request)
    });

    // The client connects and splits, so one direction writes while the other
    // reads the reply through the shared half.
    let client = UnixStream::connect(core, Path::new(AGENT_PATH)).await?;
    let (rd, wr) = client.into_split();
    let mut out = &wr;
    write_frame(&mut out, REQUEST).await?;
    let mut src = &rd;
    let response = read_frame(&mut src).await?;

    let request = agent_task.await??;
    assert_eq!(request, REQUEST);
    assert_eq!(response.len(), 257);
    println!("agent answered {} bytes", response.len());
    Ok::<(), io::Error>(())
  })?;
  Ok(())
}
```

## Achtergrond van het ontwerp

Lokale streams hebben geen netwerkadres, maar alleen een pad. Doordat adressen uniform als `Path` worden behandeld, hoeft de aanroeper niets te weten over descriptortypen, de codering van `sockaddr_un` of platformconstanten; binden, luisteren, accepteren en verbinden worden volledig door `UdsDriver` afgehandeld, zodat de crate geen platformafhankelijke conditionele compilatie bevat.

De semantiek van verouderde paden wordt aan de driver overgelaten, omdat alleen de driver weet waarom een binding op het betreffende platform mislukt. macOS en Linux kunnen eerst een testverbinding gebruiken om onderscheid te maken tussen “niemand luistert” en “het bestand is nog in gebruik”; de regels voor `AF_UNIX` onder Windows zijn weer anders. Als `hio_uds` zelf `remove_file` zou aanroepen, zou het een pad waarop nog wordt geluisterd of een ongerelateerd bestand kunnen verwijderen.

Sluiten is lineair. Een expliciete `close().await` wacht tot de driver is voltooid en geeft een fout terug; destructie vrijgeeft handvaten via `sock_drop` synchroon en zonder allocaties op de roependen thread, onafhankelijk van de executor — geen van beide paden lekt bestandenbeschrijvingen. Splitsing gebeurt alleen binnen één core: de geleende helft is slechts twee gedeelde verwijzingen; de eigendoms-helft deelt één guard via `Rc`, en de laatste helft vrijgeeft synchroon bij destructie. Lezen en schrijven zijn elk onafhankelijk, maar de readiness-laag houdt per richting slechts één wachters; twee taken kunnen niet tegelijk op dezelfde richting wachten.
