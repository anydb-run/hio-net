[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Das TCP-Modul von hio. Es bietet auf der Sockel-Basis von [hio_net](https://docs.rs/hio_net) einen linearen Sockel-Builder, Listener, verbundene Ströme und aufgeteilte Hälften und fasst Binden, Verbinden, Empfangen und Senden in einen Single-Core-Eventloop zusammen.

Die Schnittstellen sind nach Ownership-Prinzipien gestaltet: Konfigurationsmethoden konsumieren und geben den Builder zurück, `bind`, `listen` und `connect` übergeben Handles per Wert, die beiden aufgeteilten Hälften teilen denselben Descriptor und schließen die Verbindung bei Destruktion der letzten Hälfte. Ein Sockel wird dadurch nie zweimal registriert, und zwischen den Hälften sind weder atomare Zähler noch Locks nötig.

Das Schließen erfolgt über zwei Wege: Explizites `close().await` wartet auf die Abschlussbestätigung des Treibers und gibt den Schließfehler zurück; der Destruktor gibt den Handle über `sock_drop` synchron und ohne Allokationen auf dem Hauptthread frei, ohne den Event-Loop zu blockieren.

## Kernmerkmale

- Reuse-Bindung im Punch-Style: `TcpSock` setzt die Reuse-Optionen über `set_reuse_addr` und `set_reuse_port`, `bind` öffnet und bindet die lokale Adresse, `connect` verbindet direkt auf dem bereits gebundenen Handle – der lokale Port bleibt vor und nach der Verbindung unverändert. Ohne vorabige Bindung öffnet `connect` für jede Kandidatenadresse nacheinander einen neuen Handle; ein fehlgeschlagener Versuch wird zunächst synchron freigegeben, bevor der nächste anliegt. `connect_with` überträgt die erste Nutzlast bereits im Handschake und gibt den Puffer auf allen Fehlpfaden zurück.
- Doppelmodus-Listening: `TcpListener::bind_reused` aktiviert sowohl Adress- als auch Port-Reuse, mehrere Kerne können dieselbe Adresse binden, der Kernel verteilt neue Verbindungen auf die jeweiligen Queues; `TcpListener::bind` aktiviert nur Adress-Reuse, damit neu startende Server den ursprünglichen Port direkt zurückbekommen. `accept_unbound` liefert einen noch nicht registrierten Handle zurück, `accept` übernimmt auf dem aktuellen Kern, `serve` verarbeitet sequenziell am Ort, `serve_concurrent` leitet für jede Verbindung eine Task auf dem aktuellen Kern ab. Nach Aktivierung des `mesh`-Features übergibt `serve_dispatch` den ungebundenen Handle an `SockCorePort`, und das Placement-Verfahren schickt ihn zum am wenigsten belasteten Worker-Kern.
- Kompakte Ströme und Managed Receive: `TcpStream` hält in idle-Zustand keine Kernel-Puffer; Handle, geteilter Driver- und Pool-Owner sowie ein optionales Receive-Fenster passen in einen Zustand von unter 128 Byte. `recv_managed` leiht Blöcke aus dem Driver-Pool, `AsyncReadManaged::fill_buf` und `consume` lesen direkt in diesen Block, das Fenster wird beim Leeren zurückgegeben.
- Zero-Copy-Write auf Anfrage: `AsyncWriteRent::write` geht stets über den regulären Sendepfad; `write_zc` wählt explizit Zero Copy und übergibt die Nutzlast an den Zero-Copy-Sendepfad des Treibers, sobald sie `SEND_ZC_THRESHOLD` (4096 Byte) erreicht – kleinere Nutzlasten werden weiterhin in den Kernel kopiert, um den Overhead für Speicher-Registrierung und Completion-Callback bei kleinen Frames zu vermeiden.
- Null-atomare bidirektionale Voll-Duplex: `split` leiht `ReadHalf` und `WriteHalf` aus, ohne Allokation oder Referenzzähler-Erhöhung; `into_split` übergibt zwei Ownership-Hälften, die jeweils einen geteilten Guard halten, Lesen und Schreiben können parallel ablaufen, der Handle wird bei Destruktion der letzten Hälfte geschlossen. `OwnedReadHalf::reunite` vereinigt beide Hälften desselben Stroms wieder zu `TcpStream` und nimmt das noch nicht konsumierte Receive-Fenster mit; ein Paar aus verschiedenen Strömen liefert `ReuniteError` mit beiden Hälften.

## Feature-Gates

| Feature    | Status  | Funktion                                                                                               |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Default-Build | Kein Feature | Lokales Binden, Verbinden, Listening, Aufteilen und Senden/Empfangen, ohne Abhängigkeit von [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh`   | Nicht-Default | Fügt `TcpListener::serve_dispatch` und `TcpError::Mesh` hinzu, führt die Abhängigkeit [hio_mesh](https://docs.rs/hio_mesh) ein |

## Modulstruktur

- `src/lib.rs`: Modulk_declaration und Re-Export an der Crate-Wurzel.
- `src/error.rs`: Fehlzweige `Net`, `Io`, `Closed`, `ManagedPending` und `Mesh` von `TcpError` sowie die Konvertierung nach `std::io::Error`.
- `src/sock.rs`: `TcpSock`-Builder sowie Bind- und Connect-Ablauf.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` und drei Accept-Schleifen.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, Managed-Receive-Fenster und adaptiver Sendepfad.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, interner geteilter Guard und `ReuniteError`.
- `examples/tcp_echo.rs`: Vollständiges Demo mit Reuse-Listening, Punch-Hole-Bind, Aufteilen-und-Echo sowie Managed-Read.

## Verwendungbeispiel

Folgendes lauffähiges vollständiges Beispiel entspricht `examples/tcp_echo.rs`:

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

## Design-Kontext

Ein Descriptor kann nur einmal registriert werden – diese Einschränkung bestimmt die Form der Schnittstellen. `bind` von `TcpSock` konsumiert und gibt sich selbst zurück; ein bereits gebundener Wert liefert bei erneutem Bindeversuch `InvalidInput`. `listen` und `connect` nehmen den Handle per Wert, der Aufrufer kann ihn nach der Übergabe nicht weiterverwenden. Die drei Schritte für Punch-Hole sind festgelegt als Reuse-Optionen, Bind der lokalen Adresse und Connect zum Gegenort.

Wenn mehrere Listener dieselbe Adresse binden, verteilt der Kernel neue Verbindungen auf verschiedene Queues; das Load-Balancing über Kerne erzeugt keinen einzelnen Daten-Transfer. `accept_unbound` liefert einen noch nicht registrierten Handle zurück, das Placement-Verfahren kann daher die Zieladresse sehen, bevor ein Kern sie übernimmt; `serve_dispatch` übergibt den Handle direkt an den Worker-Kern, was den Umweg über Registrierung am Empfangskern und anschließender Migration erspart.

Der Stream verschiebt die Allokation des Kernel-Puffers bis zum tatsächlichen Bedarf. Managed-Receive bedient eine einzelne Leseoperation mit einem Poolsblock; wird das Fenster verbraucht, wird der Block sofort freigegeben – inaktive Verbindungen belegen keine Blöcke. Regelmäßige Leseoperationen nutzen weiterhin den Puffer des Aufrufers. Zero-Copy-Senden erfordert Speicher-Registrierung und das Warten auf die Abschlussbestätigung; die Fixkosten lohnen sich bei kleinen Nutzlasten nicht. `write_zc` wechselt daher je nach `SEND_ZC_THRESHOLD` zwischen Zero Copy und Kopieren; `AsyncWriteRent::write` nimmt an dieser Umschaltung nicht teil und verwendet stets den regulären Sendepfad.

Die Aufteilung erfolgt ausschließlich innerhalb eines Single-Core. Die ausgeliehene Halbe hält keine Referenzzählung; die Ownership-Halbe teilt einen Guard über `Rc`, und beim Destruieren der letzten Halbe wird dieser synchron freigegeben. Lese- und Schreibrichtung sind unabhängig voneinander, doch die Ready-Schicht hält pro Richtung nur einen Awaiter – zwei Tasks können nicht gleichzeitig auf dieselbe Richtung warten. Der Guard gibt den Handle über `sock_drop` synchron auf dem aufrufenden Thread frei, ohne Tasks zu allozieren, ohne einen Executor zu benötigen und ohne Leaks zu verursachen.
