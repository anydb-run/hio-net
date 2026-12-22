[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Die UDP-Schicht von hio. Aufbauend auf der Socket-Basis von [hio_net](https://docs.rs/hio_net) und dem Datagramm-Treibervertrag von [hio_trait](https://docs.rs/hio_trait) bietet sie Portpool-Bindungen, verbundene Sockets, Batch-Versand und -Empfang mit 64 Paketen, Tuning für Segmentierungs- und Aggregations-Offloads sowie einen nicht blockierenden Fast Path, der auch bei hoher Burst-Last ohne Koroutinenwechsel auskommt.

Der Datagramm-Stack arbeitet in zwei Geschwindigkeiten. Die asynchronen Schnittstellen suspendieren den Task und wecken ihn wieder auf, sobald der Kernel Fortschritte erzielt; die `try_`-Familie führt nur einen einzigen Systemaufruf aus und gibt sofort `None` zurück, wenn der Socket leer ist. Dieselben Handles bieten beides: Der Reaktor kann zunächst mehrere Dutzend `try_`-Aufrufe hintereinander ausführen, um die Warteschlange zu leeren, und erst auf asynchrones Warten zurückgreifen, wenn sie wirklich leer ist.

## Kernfunktionen

- Kontinuierlicher Portpool: `UdpSock::bind_pool` bindet `cnt` aufeinanderfolgende Ports. Bei einem angegebenen Port `P` werden nacheinander `P, P+1, …` gebunden; ist der Port 0, wird zunächst ein temporärer Port gebunden und anschließend mit dem vom Kernel zugewiesenen Port die nachfolgenden Slots fortgeführt, sodass die Ports im Pool stets aufeinanderfolgend bleiben. Sind die Ports aufgebraucht oder schlägt ein Slot fehlerhaft aus, werden alle bereits gebundenen Sockets synchron freigegeben, ohne dass Deskriptoren zurückbleiben.
- Handle-Übernahme und Hole Punching: `UdpSock::from_std` übernimmt einen bereits gebundenen Standardsocket direkt, ohne den Deskriptor erneut zu öffnen; der beim Hole Punching ausgewählte Port und der Kernelzustand bleiben unverändert erhalten. `from_unbound` übernimmt ein noch nicht registriertes Handle. `connect` legt den Standard-Peer fest, `into_connected` gibt ein `ConnectedUdp` heraus, das dasselbe Handle besitzt; dieses speichert die Peer-Adresse, sodass bei späteren Sende- und Empfangsvorgängen keine Adresse mehr übergeben werden muss.
- Stapelverarbeitung mit einem einzigen Systemaufruf: `UdpSendBatch` speichert Paare aus Nutzdaten und Zieladresse, begrenzt durch `BATCH_CAP` (64), während `UdpRecvBatch` für jeden Slot einen beschreibbaren Puffer und einen Metadateneintrag bereitstellt. Beide implementieren jeweils die Ownership-Verträge von `UdpBatch` bzw. `UdpBatchMut`; der Batch-Container kann sicher zurückgegeben werden, während der Kernel die Nutzdaten besitzt. Der zurückgegebene Zähler gibt die Anzahl der vom Kernel angenommenen Pakete an und kann kleiner als die Warteschlangenlänge sein. Nachdem `drain_front` dieses bereits gesendete Präfix entfernt hat, kann der Rest weiter gesendet werden; ein Batch-Sendevorgang mit leerer Warteschlange wird mit `EmptyBatch` abgelehnt und nicht an den Treiber weitergereicht.
- Gepoolte Empfangsslots: `UdpRecvBatch::from_net_pool` entlehnt Blöcke der Größenklasse `SizeClass::K2` (2 KB, ein Ethernet-Frame zuzüglich Protokollheader) aus dem `NetBufPool` im Laufzeitkern. Im stationären Burst-Betrieb werden lediglich Poolblöcke recycelt; es erfolgen keine weiteren Allokationen. Jeder Slot wird beim Einrichten einmal mit Nullen gefüllt, sodass `try_recv_batch` dem Kernel sicher die gesamte Kapazität des Blocks übergeben kann.
- Offload-Tuning: `set_gro` aktiviert bzw. deaktiviert die Zusammenführung beim Empfang, `gso_max_seg` meldet die maximale Nutzlast eines einzelnen Segments (1 bedeutet keine Unterstützung), und `set_tos_ecn` setzt das Traffic-Class-Byte, das die ECN-Bits enthält. Auf Plattformen ohne Unterstützung wird die Anfrage akzeptiert, ohne das bisherige Verhalten zu ändern; Aufrufer müssen die Plattform daher nicht gesondert abfragen.
- Nicht blockierendes Entleeren: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch` und `try_send_gso` geben genau dann `None` zurück, wenn `WouldBlock` oder `EAGAIN` vorliegt; alle übrigen Ergebnisse (einschließlich harter Fehler) werden in `Some` gekapselt, sodass der Reaktor harte Fehler nicht für „vorübergehend keine Daten“ hält und den Vorgang nicht wiederholt. `send_gso` und `try_send_gso` lehnen eine Segmentlänge von 0 mit `InvalidSegSize` ab und geben den Puffer zurück; ein Aufruf von `try_send_gso` umfasst höchstens `BATCH_CAP` Segmente, bei längeren Puffern wird anhand der zurückgegebenen Bytezahl weitergesendet.

## Modulstruktur

- `src/lib.rs`: Moduldeklarationen und flache Re-Exporte an der Crate-Wurzel.
- `src/error.rs`: Die Fehlervarianten `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull` und `PortOverflow` von `UdpError` sowie die Konvertierung in `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` und die beiden Batch-Ownership-Implementierungen.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, der Guard zum Schließen sowie sämtliche Sende- und Empfangspfade.
- `examples/udp_batch.rs`: Vollständige Demonstration des Batch-Versands von 64 Paketen, des Entleerens von Batches und des segmentierten Versands.

## Verwendungsbeispiel

Das folgende vollständige und lauffähige Beispiel entspricht `examples/udp_batch.rs`:

```rust
//! Moves a burst of datagrams through one batched system call and drains the
//! replies through the non-blocking path.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, net::Ipv4Addr, rc::Rc};

use hio_buf::{PooledBuf, SizeClass};
use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{DriverCfg, IoBufMut};
use hio_udp::{BATCH_CAP, UdpRecvBatch, UdpSendBatch, UdpSock};

/// Datagrams one burst moves.
const PKT_CNT: usize = BATCH_CAP;

/// Payload length of one datagram.
const PKT_LEN: usize = 64;

/// Segment payload size of the coalesced send.
const SEG_LEN: u16 = 256;

/// Bytes the coalesced send carries, spread over several segments.
const GSO_LEN: usize = SEG_LEN as usize * 4;

/// Rents one 2 KB pool block holding `len` bytes of `seq`.
fn payload_block(core: &NetCore<MockDriver>, seq: u8, len: usize) -> PooledBuf {
  let mut buf = core.pool().alloc_class(SizeClass::K2);
  for slot in &mut buf.as_uninit()[..len] {
    slot.write(seq);
  }
  // SAFETY: the loop above initialized exactly the first `len` bytes, which never
  // exceeds the block capacity.
  unsafe { buf.set_len(len) };
  buf
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Both sockets bind an ephemeral loopback port.
  let sender = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let receiver = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let peer = receiver.local_addr()?;

  exec.block_on(async move {
    // One batch queues one datagram per block rented from the core pool, and the
    // whole queue goes out in a single system call.
    let mut batch = UdpSendBatch::new();
    for seq in 0..PKT_CNT {
      batch.push(payload_block(&core, seq as u8, PKT_LEN), peer)?;
    }
    let (res, _batch) = sender.send_batch(batch).await;
    assert_eq!(res?, PKT_CNT);

    // The receiver drains the burst with one batched receive, then reads the
    // metadata of every datagram it published.
    let mut burst = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP);
    let cnt = receiver
      .try_recv_batch(&mut burst)
      .expect("a queued burst never waits")
      .expect("batched receive");
    assert_eq!(cnt, PKT_CNT);
    for idx in 0..cnt {
      let (payload, meta) = burst.pkt(idx).expect("published datagram");
      assert_eq!(payload.len(), meta.len);
      assert_eq!(meta.addr, sender.local_addr()?);
    }

    // A coalesced send splits one buffer into fixed segments, and the receiver
    // reports one metadata entry per datagram the kernel delivered.
    let payload = payload_block(&core, 0xA5, GSO_LEN);
    let (res, _buf) = sender.send_gso(payload, peer, SEG_LEN).await;
    assert_eq!(res?, GSO_LEN);
    let mut got = 0;
    while got < GSO_LEN {
      match receiver.try_recv_batch(&mut burst) {
        Some(Ok(seg_cnt)) => {
          for idx in 0..seg_cnt {
            let (part, _meta) = burst.pkt(idx).expect("published datagram");
            got += part.len();
          }
        }
        Some(Err(err)) => return Err(err.into()),
        None => break,
      }
    }
    assert_eq!(got, GSO_LEN);

    sender.close().await?;
    receiver.close().await?;
    println!("moved {PKT_CNT} datagrams in one batch and drained {got} segmented bytes");
    Ok::<_, Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## Designhintergrund

Der Durchsatz einer Multipath-Aggregation hängt von zwei Dingen ab: wie viele Datagramme pro Aufweckvorgang abtransportiert und wie viele pro Systemaufruf übermittelt werden können. Beim paketweisen asynchronen Senden und Empfangen kostet jedes Paket unter hoher Burst-Last ein Aufwecken des Zustandsautomaten; die Batch-Schnittstellen packen 64 Datagramme in einen einzigen Systemaufruf. Zusammen mit Hardware-Segmentierung (GSO unter Linux, USO unter Windows, `sendmsg_x` unter macOS) und Empfangsaggregation (GRO/URO/`recvmsg_x`) vervielfacht sich die Zahl der pro Aufweckvorgang transportierten Bytes.

Die Batch-Container sind daher auf eine feste Obergrenze ausgelegt. `BATCH_CAP` ist eine Konstante zur Kompilierzeit; die Tabellen beider Container sind höchstens so lang, und die Burst-Größe wird nur an einer Stelle begrenzt. Der Sendebatch speichert Nutzdaten und Zieladressen in zwei parallelen Tabellen und ruft Adressen per Index ab, ohne zwischen Strukturen springen zu müssen; der Empfangsbatch ordnet jedem Slot einen Metadateneintrag zu, sodass Quelladresse, Nutzdatenlänge, Offload-Segmentlänge und ECN-Bits gemeinsam zurückgeliefert werden.

Die Empfangsslots stammen direkt aus der 2-KB-Klasse des Pools im Laufzeitkern. Eine MTU von 1500 Byte samt Protokollheader passt genau in einen Block; die Poolblöcke werden zwischen den Bursts immer wieder recycelt, sodass der Empfang im stationären Betrieb keine Heap-Allokationen verursacht. Die Slots werden beim Einrichten mit Nullen gefüllt, sodass die gesamte Blockkapazität aus initialisierten Bytes besteht und der nicht blockierende Batch-Empfang dem Kernel rohe Slices übergeben kann, ohne nicht initialisierten Speicher zu lesen.

Nicht blockierende und asynchrone Vorgänge verwenden dieselben Handles und unterscheiden sich lediglich semantisch. Die `try_`-Familie hält sich strikt an die Regel „nur `WouldBlock`/`EAGAIN` ergibt `None`“; bei tatsächlichen Fehlern wird der Reaktor nicht zu Wiederholungsversuchen verleitet, während die asynchronen Schnittstellen weiterhin das Suspendieren und Aufwecken übernehmen. Aufrufer können zunächst entleeren und erst dann warten, wodurch sich die Anzahl der Aufweckvorgänge auf dieselbe Größenordnung wie die Anzahl der Bursts reduzieren lässt.

Handles sind linear. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` und `from_unbound` übergeben den einzigen Eigentümer, `close` und `into_connected` nehmen per Wert in Besitz; die Destruktion erfolgt über `sock_drop` im aufrufenden Thread ohne Allokationen und synchron, während ein explizites `close().await` auf die asynchrone Schließung durch den Treiber wartet und einen Fehler zurückgibt – keiner der beiden Pfade führt zu einem Deskriptor-Leck.
