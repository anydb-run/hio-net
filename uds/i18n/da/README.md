[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hios Unix-domænesoketlag. Det leverer tilsluttede streams, lyttere og læs-/skrivhalve oven på `UdsDriver`'s Path-interface i [hio_trait](https://docs.rs/hio_trait), og indkapsler lokal IPC, SSH Agent og anden kommunikation på samme maskine i en enkeltkerne-eventloop.

Interface modtager kun `Path` og udægger ikke deskriptortyper, adressestrukturer eller platformkonstanter; alle underliggende evner delegeres til driveren, crate indeholder ingen platformbetinget kompilering og har ingen afhængighed af TCP, UDP, DNS, filer eller synkroniseringspakker.

Håndteringer styres efter ejerskab: `connect`, `accept` og `accept_unbound` udleverer registrerede eller ikke-registrerede håndteringer, `close().await` venter på, at driveren fuldfører lukningen, og returnerer en fejl, mens destructor frigiver synkront med nulallokering i kaldetråden via `sock_drop`. De to opdelte halvdele deler samme vagt, og forbindelsen lukkes først, når den sidste halvdel destrueres, så der er ingen behov for atomære tællere eller låse.

## Kerneegenskaber

- Stibinding og forældede stier: `UnixListener::bind` og `bind_with_backlog` overfører kun stien til `UdsDriver::uds_bind`. Om forældede poster kan genindvindes afgøres af driveren; denne pakke fjerner aldrig blindt filer, og overskrider derfor aldrig en lyttende soket eller en urelateret fil.
- To accept-loops: `accept_unbound` returnerer en ikke-registreret handle; kalleren kan overtage i den aktuelle kerne eller først overlevere den til en placeringsstrategi; `accept` overtager i den aktuelle kerne; `serve` behandler tilslutninger serielt på stedet; `serve_concurrent` opretter en kerneopgave pr. tilslutning i den aktuelle kerne, så langsomme håndteringer ikke blokkerer accept-loop.
- Lån og ejerskabsopdeling: `split` låner ud `ReadHalf` og `WriteHalf` uden allokering eller forøgelse af referencetallet; `into_split` udlever to ejede halve, der hver især bærer en fælles vagf, så læsning og skrivning kan foregå samtidigt i to opgaver; handlen lukkes når den sidste halvdel destrueres. `OwnedReadHalf::reunite` gensamler de to halve af samme stream til en `UnixStream`; paring tværs over streams returnerer en `ReuniteError` med de to halve.
- Valgfri handle-overdragelse: Når driveren implementerer `UdsHandlePassDriver`, sender og modtager `send_with_handle` og `recv_with_handle` native deskriptorer atomistisk i én besked, til at overlevere en åben fil eller soket til en proces på samme maskine.

## Modulstruktur

- `src/lib.rs`: moduldeklerationer og geneksportering fra crate-rod.
- `src/error.rs`: `UdsError`'s fejlgrenene `Net`, `Io`, `Closed` samt konvertering til `std::io::Error`.
- `src/stream.rs`: `UnixStream`, forbindelse og overtagelse, lukning, håndteringsaflevering samt synkron frigivelse af håndtering ved destruering.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` og de to accept-loops.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, intern fælles vagf og `ReuniteError`.
- `examples/uds_agent.rs`: simulering af SSH Agent forespørg/svar-demo med længdeførst-rammer.

## Brugseksamples

Det følgende komplette kørbare eksempel svarer til `examples/uds_agent.rs` og kører på et deterministisk hukommelsesbackend med ensartet opførsel på tværs af platforme:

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

## Designbaggrund

Lokale streams har ingen netværksadresse, kun en sti. Når adressen er ensartet til `Path`, behøver kalleren ikke at kende deskriptortyper, `sockaddr_un`-kodning eller platformkonstanter; binding, lytning, accept og tilslutning ligger alle på `UdsDriver`, så crate indeholder ingen platformbetinget kompilering.

Semantikken for forældede stier delegres til driveren, fordi kun driveren kender platformens årsager til bindingsfejl. macOS og Linux kan først bruge en probe-tilslutning til at skelne mellem "ingen lytter" og "filen er stadig i brug"; Windows' `AF_UNIX`-regler er igen forskellige; skulle `hio_uds` selv foretage `remove_file`, kunne det slette en sti, der netop lyttes på, eller en urelateret fil.

Lukningen er lineær. En eksplicit `close().await` venter på, at driveren fuldfører, og returnerer en fejl; destructor frigiver håndteringen synkront med nulallokering i kaldetråden via `sock_drop`, uden afhængighed af eksekvereren, og ingen af de to stier lækker deskriptorer. Opdelingen foregår kun inden for en enkelt core: de lånte halvdele er blot to delte referencer, mens ejerskabs-halvdelene bruger `Rc` til at dele en vagt, og den sidste halvdel frigiver synkront ved destruering. Læs- og skrive-retningerne er uafhængige af hinanden, men klarhedslaget opretholder kun én venter pr. retning, så to opgaver ikke kan vente på samme retning samtidig.
