[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hios Unix-domän-sockellager. Det tillhandahåller anslutna strömmar, lyssnare samt läs- och skrivhalvor ovanför [hio_trait](https://docs.rs/hio_trait)s `UdsDriver`-sökvägsgränssnitt och samlar lokal IPC, SSH-agent och annan kommunikation inom samma maskin i en enkelkärnig händelslup.

Gränssnittet arbetar enbart med `Path` och exponerar varken deskriptortyper, adressstrukturer eller plattformskonstanter. Alla underliggande förmågor delegeras till drivrutinen; crate:n innehåller ingen rad med plattformspecifikt villkorad kompilation och har inget beroende av TCP, UDP, DNS, filer eller synkroniseringspaket.

Handledar hanteras via äganderätt: `connect`, `accept` och `accept_unbound` lämnar ut registrerade eller oregistrerade handledar, `close().await` väntar tills drivrutinen slutfört stängningen och returnerar felet, och destruktion frigör synkront med noll tilldelning i anropstråden via `sock_drop`. De två halvor som delats upp delar samma guard, och anslutningen stängs först när den sista halvan destrueras – varken atomär räknare eller sparris krävs.

## Huvudfunktioner

- Sökvägsbindning och föråldrade sökvägar: `UnixListener::bind` och `bind_with_backlog` lämnar sökvägen helt till `UdsDriver::uds_bind`. Drivrutinen avgör om föråldrade poster kan återskapas; paketet raderar aldrig filer okritiskt och kommer därför aldrig att skriva över en lyssnande socket eller en orelaterad fil.
- Två accept-loopar: `accept_unbound` returnerar ett oregistrerat handtag som kallelsen kan ta över i aktuell kärna eller först lämnar till en placeringsstrategi; `accept` tar över i aktuell kärna; `serve` hanterar anslutningar seriellt på plats; `serve_concurrent` derivar en uppgift i aktuell kärna per anslutning, så att långsamma hanterare inte drar ner accept-loopen.
- Bortlåning och äganderättssplitting: `split` låner ut `ReadHalf` och `WriteHalf` utan att allokera eller öka referensräknaren; `into_split` lämnar ut två ägarhalvor som var och en håller en delad vakt, så att läsning och skrivning kan ske samtidigt i två uppgifter, och handtaget stängs när den sista halven deallokeras. `OwnedReadHalf::reunite` slår ihop samma ströms två halvor tillbaka till en `UnixStream`; parning över strömar returnerar en `ReuniteError` som bär med sig båda halvor.
- Förutsatt handtagsöverföring: när drivrutinen implementerar `UdsHandlePassDriver` skickar och mottar `send_with_handle` respektive `recv_with_handle` nativbeskrivrare atomärt i ett meddelande, för att lämna öppna filer eller sockets till processer på samma maskin.

## Modulstruktur

- `src/lib.rs`: Moduldeklarationer och återexporter på crate-roten.
- `src/error.rs`: Felgrenarna `Net`, `Io` och `Closed` i `UdsError` samt konvertering till `std::io::Error`.
- `src/stream.rs`: `UnixStream`, anslutning och övertagande, stängning, överföring av handledar samt synkron frigöring av handledar vid destruktion.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` och de två accept-looparna.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, intern delad vakt samt `ReuniteError`.
- `examples/uds_agent.rs`: Demonstration av simulerade SSH-agent-förfrågningar/respons med längdprefix-ramar.

## Användningsexempel

Följande fullständiga, körbara exempel motsvarar `examples/uds_agent.rs` och körs på en deterministisk minnesbackend med identiskt beteende på alla plattformar:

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

## Designbakgrund

Lokala strömmar har ingen nätverksadress, bara en sökväg. När adressen samlas till `Path` behöver kallelsen inte känna till deskriptortyp, `sockaddr_un`-kodning eller plattformskonstanter; bindning, lyssnande, accept och anslutning lämnas helt till `UdsDriver`, och därmed finns ingen plattformspecifikt villkorad kompilation i crate:n.

Semantiken för föråldrade sökvägar lämnas till drivrutinen eftersom endast drivrutinen känner till anledningarna till bindningsmisslyckanden på den aktuella plattformen. macOS och Linux kan först använda en probe-anslutning för att skilja »ingen lyssnar« från »filen är fortfarande i bruk«, medan Windows `AF_UNIX`-regler skiljer sig; om `hio_uds` själv utför `remove_file` kan den radera en lyssnande sökväg eller en orelaterad fil.

Stängning är linjär. En explicit `close().await` väntar tills drivrutinen slutfört och returnerar felet; destruktion frigör handleden synkront med noll tilldelning i anropstråden via `sock_drop`, utan att bero på exekveraren – ingen av de två vägarna läcker deskriptorer. Uppsplittring sker enbart inom en enda kärna: lånda halvor är bara två delade referenser, och ägarhalvor använder `Rc` för att dela en guard; den sista halven frigör synkront vid destruktion. Läs- och skrivriktningar är var för sig oberoende, men redo-lagret behåller bara en väntare per riktning – två task kan inte vänta på samma riktning samtidigt.
