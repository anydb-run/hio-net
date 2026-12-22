[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio se Unix-domeinsokkellag. Bo die `UdsDriver`-paaad-oppelvlak van [hio_trait](https://docs.rs/hio_trait) bied dit gekoppelde strome, luisteraars en lees/skryf-halwe, en vou plaaslike IPC, SSH Agent en soortgelyke kommunikasie binne dieselfde masien in 'n enkelkern-gebeurtenissiklus.

Die oppervlak herken slegs `Path`; deskriptortipes, adresstrukture en platformkonstantes word nie gebloot nie. Onderliggende vermoëns word heeltemal aan die stuurprogram toekom; daar is geen lyn platform-kondisionele kompilering in die crate nie, en geen afhanklikheid van TCP, UDP, DNS, lêers of sinkrone pakkette nie.

Handvatsels word deur eienaarskap bestuur: `connect`, `accept` en `accept_unbound` lewer geregistreerde of nog ongeregistreerde handvatsels uit; `close().await` wag totdat die driver die sluiting voltooi en verslaan die fout; ontbinding word via `sock_drop` op die roepende draad outomaties en sonder toewysings vrygestel. Die twee helftes deel dieselfde wagter, en die verbinding word slegs gesluit wanneer die laaste helfte ontbind, dus is geen atoomteller of slot nodig nie.

## Kernkenmerke

- Paaadbinding en verouderde paaie: `UnixListener::bind` en `bind_with_backlog` gee slegs die paaad aan `UdsDriver::uds_bind` oor. Die stuurprogram bepaal of verouderde items herwin kan word; hierdie pakket verwyder nooit blindelings lêers nie, en sal dus nie 'n luisterende sokkel of onverwante lêers oorskryf nie.
- Twee aanvaar-siklusse: `accept_unbound` gee 'n nog nie-geregistreerde handvatsel terug; die aanroeper kan dit in die huidige kern oopneem, of eers aan 'n plaasingsbeleid oorggee; `accept` neem in die huidige kern op; `serve` verwerk verbindings reeksagtig in plaas; `serve_concurrent` skep 'n taak per verbinding in die huidige kern, sodat stadige hanteerders die aanvaar-siklus nie agterhou nie.
- Leen en eierskapsplitsing: `split` leen `ReadHalf` en `WriteHalf` uit, sonder geheue-toewysing of verwysingstellingsverhoging; `into_split` gee twee eierskaphalwe oor, elkeen met 'n gedeelde hoeder, sodat lees en skryf gelyktydig in twee take kan plaasvind; die handvatsel word geslaan wanneer die laaste helfte genadeer word. `OwnedReadHalf::reunite` herenig die twee halwe van dieselfde stroom tot 'n `UnixStream`; oorstroom-parring gee 'n `ReuniteError` met beide halwe terug.
- Opsionele handvatsel-oordrag: wanneer die stuurprogram `UdsHandlePassDriver` implementeer, stuur en ontvang `send_with_handle` en `recv_with_handle` atoomagtig inlegse deskriptore in een boodskap, om oop lêers of sokkels aan prosesse op dieselfde masien oor te dra.

## Modulstruktuur

- `src/lib.rs`: moduulverklaring en crate-wortel-heruitsendinge.
- `src/error.rs`: `UdsError`-falingstakke `Net`, `Io`, `Closed`, sowel as omsetting na `std::io::Error`.
- `src/stream.rs`: `UnixStream`, verbinding en oorneming, sluiting, handvat-oordrag, en outomatiese vrygawe van handvatsels by ontbinding.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` en die twee aanvaar-siklusse.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, interne gedeelde hoeder en `ReuniteError`.
- `examples/uds_agent.rs`: 'n gesimuleerde SSH Agent-versoek-reaksiedemonstrasie met lengte-voorafgeplaaste rame.

## Gebruik-voorbeeld

Die volgende volwaardige uitvoerbare voorbeeld stem ooreen met `examples/uds_agent.rs` en word op 'n deterministiese geheue-agterkant uitgevoer; gedrag is konsekwent oor alle platforms:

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

## Ontwerp-agtergrond

Plaaslike strome het geen netwerkadres nie, slegs 'n paaad. Nadat die adres tot `Path` eenvormig gemaak is, hoef aanroepers nie deskriptortipes, `sockaddr_un`-kodering of platformkonstantes te ken nie; binding, luistering, aanvaarding en verbinding rus heeltemal op `UdsDriver`, dus is daar geen platform-kondisionele kompilering in die crate nie.

Verouderde paaad-semantiek word aan die stuurprogram oorgelaat, omdat slegs die stuurprogram die oorsake van binding-faling op die platform ken. macOS en Linux kan een proefverbinding gebruik om "niemand luister" van "lêers is nog in gebruik" te onderskei; Windows se `AF_UNIX`-reëls verskil; as `hio_uds` self `remove_file` sou uitvoer, kon dit die paaad wat besig is om te luister, of onverwante lêers verwyder.

Sluiting is lineêr. Eksplisiete `close().await` wag totdat die driver voltooi en verslaan die fout; ontbinding vry die handvat outomaties via `sock_drop` op die roepende draad sonder toewysings, onafhanklik van die uitvoerder, en geen van die twee paaie lek deskriptors nie. Splitsing vind slegs binne 'n enkele kern plaas: die geleende helfte bestaan slegs uit twee gedeelde verwysings; die eienaarskap-helfte deel een wagter via `Rc`, en die laaste helfte vry dit outomaties by ontbinding. Lees- en skryf-rigtings is elk onafhanklik, maar die gereedheidslaag hou slegs een wagter per rigting; twee taake kan nie gelyktydig op dieselfde rigting wag nie.
