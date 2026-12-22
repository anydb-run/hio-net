[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Unix-domene-socket-lag for hio. Det tilbyr tilkopla strømar, lyttarar og les-/skrivhalvdelar ovanfor stibasert interfacet til `UdsDriver` i [hio_trait](https://docs.rs/hio_trait), og samlar lokal IPC, SSH-agentar og annan kommunikasjon i same maskin inn i éin enkelkjern hendingsløkke.

Interfettet tek berre mot `Path` og røypar ikkje ut deskriptortypar, adressestructurar eller plattformkonstantar. Heile den underliggjande funksjonaliteten er delegera til drivaren. Paka inneheld ingen plattformvilkombasert kompilering og har ingen avhengigheit av TCP, UDP, DNS, filar eller synkroniseringspakkar.

Handtak administrerast etter eigedom: `connect`, `accept` og `accept_unbound` overlever handtak som er registrerte eller enno ikkje registrerte. `close().await` ventar på at drivaren fullfør stenginga og gjev tilbake ein feil, medan destruksjon via `sock_drop` slappar handtak synkront utan tildeling i kalletråden. Dei to halvdelane som blir delt, delar same vakt, og tilkoplinga vert stengd først når den siste halvdelene blir destruert – difor trengst ingen atomiserte teljarar eller lås.

## Kjerneegenskapar

- Stibinding og forfatna stiar: `UnixListener::bind` og `bind_with_backlog` overlever berre stia til `UdsDriver::uds_bind`. Drivaren avgjer om forfatna oppføringer kan gjenvinnast. Paka slettar aldri blindt filar og vil difor ikkje overskrive aktive sokklar eller uavhengige filar.
- To mottaksløkker: `accept_unbound` gjev tilbake eit handtak som enno ikkje er registrert; kalleren kan ta over i denne kjernen, eller først gje det til ein plasseringsstrategi. `accept` tek over i denne kjernen. `serve` handlar tilkoplingar serielt på staden. `serve_concurrent` startar ein task i kjernen for kvar tilkopling, slik at treig handtering ikkje bremsar mottaksløkka.
- Lån og eigedomsoverføring: `split` lener ut `ReadHalf` og `WriteHalf` utan tildeling og utan auke i referansar. `into_split` overlever to eigedomshalvdelar som kvar ber ein delte vakt, slik at lesing og skriving kan gå samstundes i to taskar. Handtak vert stengd når den siste halvdelene blir destruert. `OwnedReadHalf::reunite` set dei to halvdelane av same straum saman att til ein `UnixStream`; kross-par over striamar gjev `ReuniteError` med to halvdelar.
- Valfri handtaksoverføring: Når drivaren implementerer `UdsHandlePassDriver`, sender og mottar `send_with_handle` og `recv_with_handle` innfødte deskriptorar atomisk i éin melding, for å overlevere opne filar eller sokklar til prosessar i same maskin.

## Modullstruktur

- `src/lib.rs`: Moduldeklarasjonar og omeksport frå pakkeroten.
- `src/error.rs`: Mislukksgrener i `UdsError` – `Net`, `Io`, `Closed` – samt konvertering til `std::io::Error`.
- `src/stream.rs`: `UnixStream`, tilkopling og overtaking, stenging, handtaksoverføring, og synkron frigjering av handtak ved destruksjon.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` og dei to mottaksløkkene.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, intern delt vakt og `ReuniteError`.
- `examples/uds_agent.rs`: Simulert SSH-agent med lengdepreffas-rammar – eit demonstrasjonsdøme med spørsmål og svar.

## Bruksempel

Følgjande fullstendig køyrbare døme samsvarer med `examples/uds_agent.rs` og køyrer på ein deterministisk minnebakgrunn. Oppførsla er den same på alle plattformer:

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

## Bakgrunnsstoff for designet

Lokale strømar har ingen nettverkadresse, berre éin sti. Når adressa er samlagra til `Path`, treng ikkje kalleren kjenne deskriptortypar, kodinga av `sockaddr_un` eller plattformkonstantar. Binding, lytting, mottak og tilkopling er heilt delegera til `UdsDriver`, og difor finst det ingen plattformvilkombasert kompilering i paka.

Semantikken for forfatna stiar er overlata til drivaren, fordi berre drivaren kjenner årsaka til bindingsfeil på respektive plattform. macOS og Linux kan først nytte éin provtekopling for å skilje «ingen lyttar» frå «fila er enno i bruk», medan reglane for `AF_UNIX` på Windows er andre. Hadde `hio_uds` sjølv sletta filar via `remove_file`, kunne det slette stiar som er i bruk av aktive lyttarar eller uavhengige filar.

Stenging er lineær. Eksplisitt `close().await` ventar på at drivaren fullfør og gjev tilbake ein feil; destruksjon via `sock_drop` slappar handtak synkront utan tildeling i kalletråden, utan å avhenge av ein køyrar – ingen av dei to veiene lekk deskriptorar. Splitting skjer berre innanfor éin kjerne: lånehalvdelar er berre to delte referansar, medan eigedomshalvdelar brukar `Rc` for å dele éin vakt, som slappar handtak synkront når den siste halvdelene blir destruert. Lesing og skriving er uavhengige retningar, men klarlaget held berre éin ventande per retning; to taskar kan ikkje vente på same retning samstundes.
