[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Die Unix-Domain-Socket-Ebene von hio. Sie baut auf der `UdsDriver`-Pfad-Schnittstelle aus [hio_trait](https://docs.rs/hio_trait) auf und stellt verbundene Ströme, Listener sowie Lese- und Schreibhälfen bereit – damit wird die Kommunikation innerhalb derselben Maschine, etwa lokales IPC oder ein SSH-Agent, in eine Single-Core-Event-Loop eingebunden.

Die Schnittstelle erkennt ausschließlich `Path`; sie exponiert keine Deskriptortypen, Adressstrukturen oder Plattformkonstanten. Alle Basisfähigkeiten werden vollständig an den Driver delegiert – im Crate fehlt eine einzige Zeile bedingter Plattform-Kompilierung, und es bestehen keine Abhängigkeiten von TCP, UDP, DNS, Dateisystem oder synchronen Paketen.

Handles werden ownership-basiert verwaltet: `connect`, `accept` und `accept_unbound` übergeben registrierte oder noch nicht registrierte Handles, `close().await` wartet, bis der Driver das Schließen abgeschlossen hat, und gibt den Fehler zurück; der Destruktor gibt über `sock_drop` den Handle ohne Allokation synchron im aufrufenden Thread frei. Die beiden aufgeteilten Hälften teilen sich dieselbe Guard; erst beim Destruktor der letzten Hälfte wird die Verbindung geschlossen, sodass weder ein atomarer Zähler noch ein Lock erforderlich ist.

## Kernerigenschaften

- Pfadbindung und verwaiste Pfade: `UnixListener::bind` und `bind_with_backlog` geben den Pfad lediglich an `UdsDriver::uds_bind` weiter. Ob ein verwaister Eintrag wiederaufbereitet werden kann, entscheidet der Driver. Dieses Paket löscht niemals ungefragt Dateien und überdeckt daher weder einen aktiven Listener noch eine fremde Datei.
- Zwei Accept-Loops: `accept_unbound` liefert einen noch nicht registrierten Handle zurück – der Aufrufer kann ihn auf dem aktuellen Kern übernehmen oder zunächst an eine Placement-Strategie weiterreichen. `accept` übernimmt direkt auf dem aktuellen Kern; `serve` verarbeitet Verbindungen sequentiell am Ort; `serve_concurrent` erzeugt für jede Verbindung einen Kern-Task, sodass langsame Handler den Accept-Loop nicht blockieren.
- Borrowed- und owned-Splits: `split` leihweise `ReadHalf` und `WriteHalf` aus – ohne Allokation, ohne Erhöhung der Referenzzählung. `into_split` übergibt zwei Ownership-Hälften, die jeweils einen geteilten Guard halten; Lesen und Schreiben können parallel in zwei Tasks ablaufen, der Handle wird erst bei der Destruktion der letzten Hälfte geschlossen. `OwnedReadHalf::reunite` fügt die beiden Hälften desselben Streams zu einem `UnixStream` zusammen; eine Paarung über verschiedene Streams liefert einen `ReuniteError` mit beiden Hälften.
- Optionale Handle-Übermittlung: Realisiert der Driver `UdsHandlePassDriver`, senden und empfangen `send_with_handle` bzw. `recv_with_handle` native Deskriptoren atomar innerhalb einer einzigen Nachricht – so lassen sich bereits geöffnete Dateien oder Sockets an Prozesse auf derselben Maschine übergeben.

## Modulstruktur

- `src/lib.rs`: Moduldeklarationen und Re-Exporte auf Crate-Wurzelebene.
- `src/error.rs`: Fehlzweige `Net`, `Io` und `Closed` von `UdsError` sowie die Konvertierung nach `std::io::Error`.
- `src/stream.rs`: `UnixStream`, Verbindung und Übernahme, Schließen, Handle-Passing sowie synchroner Handle-Release beim Destruktor.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` und die beiden Accept-Loops.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, interner geteilter Guard und `ReuniteError`.
- `examples/uds_agent.rs`: Simulierte SSH-Agent-Request-Response-Demo mit Längenprefix-Frames.

## Verwendungbeispiel

Das folgende vollständig ausführbare Beispiel entspricht `examples/uds_agent.rs`. Es läuft auf einem deterministischen Speicher-Backend und zeigt auf allen Plattformen identisches Verhalten:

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

## Hintergrund des Designs

Lokale Ströme besitzen keine Netzwerkadresse, nur einen Pfad. Sobald die Adresse auf `Path` vereinheitlicht ist, muss der Aufrufer weder Deskriptortypen, das Encoding von `sockaddr_un` noch Plattformkonstanten kennen; Binden, Lauschen, Akzeptieren und Verbinden liegen vollständig beim `UdsDriver` – in diesem Crate existiert daher keine bedingte Plattform-Kompilierung.

Die Semantik verwaister Pfade liegt beim Driver, weil nur er die Ursachen eines Bind-Fehlers auf der jeweiligen Plattform kennt. macOS und Linux können per Sondierung eine Probeverbindung aufbauen, um »niemand lauscht« von »Datei noch in Benutzung« zu unterscheiden; die `AF_UNIX`-Regeln unter Windows sind wiederum anders. Würde `hio_uds` eigenständig `remove_file` aufrufen, könnte es den Pfad eines aktiven Listeners oder eine fremde Datei löschen.

Das Schließen ist linear. Ein explizites `close().await` wartet, bis der Driver den Abschluss erreicht hat, und gibt den Fehler zurück; der Destruktor gibt über `sock_drop` den Handle ohne Allokation synchron im aufrufenden Thread frei – unabhängig vom Executor – und kein Pfad führt zu einem Deskriptor-Leak. Die Aufteilung erfolgt nur innerhalb eines einzelnen Cores: Eine Halfte per Borrow ist lediglich zwei gemeinsame Referenzen; eine Halfte mit Ownership verwendet `Rc`, um eine Guard zu teilen, und der Destruktor der letzten Hälfte gibt synchron frei. Lese- und Schreibrichtung sind jeweils unabhängig, aber die Readiness-Schicht hält pro Richtung nur einen Waiter, zwei Tasks können nicht gleichzeitig auf dieselbe Richtung warten.
