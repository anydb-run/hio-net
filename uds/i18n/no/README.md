[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio sin Unix-domene-sokkellag. Den leverer tilkoblede strømmer, lyttere og les-/skriv-halvdeler over `UdsDriver`-stigegrensesnittet i [hio_trait](https://docs.rs/hio_trait), og samler lokal IPC, SSH Agent og annen kommunikasjon på samme maskin inn i en enkelt-kjerne-hendelsessyklus.

Grensesnittet aksepterer bare `Path`, og avslører ikke deskriptortyper, adressestrukturer eller plattformkonstanter; alle underliggende evner delegeres til driveren, pakka inneholder ingen plattform-betinget kompilering, og er ikke avhengig av TCP, UDP, DNS, filer eller synkroniseringspakker.

Håndtak administreres etter eierskap: `connect`, `accept` og `accept_unbound` overlever registrerte eller ennå ikke registrerte håndtak, `close().await` venter på at driveren fullfører lukkingen og returnerer en feil, og destruksjon frigjør via `sock_drop` synkront med null allokering i den kallende tråden. De to halvdelene som er delt ut deler den samme vakten, og tilkoblingen lukkes først når den siste halvdel destrueres, derfor trengs verken atomisk teller eller lås.

## Kjerneegenskaper

- Stikobling og utdatete stier: `UnixListener::bind` og `bind_with_backlog` leverer bare stien til `UdsDriver::uds_bind`. Om utdaterte poster kan gjenvinnes avgjøres av driveren; denne pakken sletter aldri filer ukritisk, og vil derfor ikke overskrive en aktiv lyttesokkel eller en uforbunden fil.
- To type aksept-sykler: `accept_unbound` returnerer et ennå ikke registrert håndtak; kalleren kan ta over på gjeldende kjerne eller først levere det til en plasseringsstrategi. `accept` tar over på gjeldende kjerne. `serve` behandler koblinger serielt på stedet. `serve_concurrent` avleder en kjernegjorte oppgave for hver kobling, så langsomme håndterere holder ikke opp aksept-sykelen.
- Lån og eierrett-oppdeling: `split` låner ut `ReadHalf` og `WriteHalf` uten allokering eller referansetalløkning. `into_split` leverer ut to eierrett-halvdeler som hver bærer en felles vakt, slik at lesing og skriving kan foregå samtidig i to oppgaver, og håndtaket lukkes når den siste halvdelen destrueres. `OwnedReadHalf::reunite` gjenforener de to halvene av samme strøm til en `UnixStream`; kryssstrøm-parring returnerer `ReuniteError` med de to halvene.
- Valgfri håndtakspassing: Når driveren implementerer `UdsHandlePassDriver`, sender og mottar `send_with_handle` og `recv_with_handle` native deskriptorer atomart i én melding, for å overlevere åpne filer eller sokkler til prosesser på samme maskin.

## Modulstruktur

- `src/lib.rs`: Moduldeklarasjoner og rot-gjeneksport for pakka.
- `src/error.rs`: Feilgrener `Net`, `Io` og `Closed` i `UdsError`, samt konvertering til `std::io::Error`.
- `src/stream.rs`: `UnixStream`, tilkobling og overtakelse, lukking, overlevering av håndtak, og synkron frigjøring av håndtak ved destruksjon.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` og de to aksept-syklene.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, intern felles vakt og `ReuniteError`.
- `examples/uds_agent.rs`: Simulert SSH Agent forespørsel-svar-demo med lengdeprefix-rammer.

## Brukseksempler

Følgende fullt kjørbar eksemple tilsvarer `examples/uds_agent.rs`, kjører på en deterministisk minnebakende, med konsistent oppførsel på alle plattformer:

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

## Designbakgrunn

Lokale strømmer har ingen nettverksadresse, bare en sti. Når adressen er enhetlig gjortsom `Path`, trenger kalleren ikke vite deskriptortyper, `sockaddr_un`-koding eller plattformkonstanter; binding, lytting, aksept og tilkobling ligger alle på `UdsDriver`, og pakka inneholder derfor ingen plattform-betinget kompilering.

Semantikk for utdatete stier overlates til driveren, fordi bare driveren kjenner binding-feilårsaker på plattformen. macOS og Linux kan bruke en probe-tilkobling til å skille «ingen lytter» fra «fila er fortsatt i bruk»; Windows' `AF_UNIX`-regler er andre; om `hio_uds` selv kjørte `remove_file`, kunne den slette en aktiv lyttesti eller en uforbunden fil.

Lukking er lineær. Eksplisitt `close().await` venter på at driveren fullfører og returnerer en feil; destruksjon frigjør via `sock_drop` synkront med null allokering i den kallende tråden, uavhengig av eksekvereren, og ingen av stiene leker deskriptorer. Splitting skjer kun innenfor en enkelt kjerne: en lånt halvdel er bare to delte referanser; en eierhalvdel bruker `Rc` for å dele én vakt, og den siste halvdel som destrueres frigjør synkront. Lese- og skrivedireksjoner er hver for seg uavhengige, men readiness-laget beholder bare én avventer pr. direksjon, og to oppgaver kan ikke vente på samme direksjon samtidig.
