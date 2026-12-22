[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

UDP-laget i hio. Det bygger på sokkelsjiktet i [hio_net](https://docs.rs/hio_net) og datagramtriekkontraktane i [hio_trait](https://docs.rs/hio_trait), og gjev portpoolbinding, tilslutta sokklar, partvis innsending og mottak av 64 pakkar, avlastingsjustering for segmentering og samanslåing, og ikkje-blokerande raske vegar utan koroutinebytte under heite burstar.

Datagramstaket har to hastigheiter. Det asynkronte grensesnittet heng opp oppgåvene og vekkar dei når kjernen gjer framgang; `try_`-serien gjer berre éin systemkall og vender straks tilbake `None` når sokkelen er tom. Same handtak gjev begge, reaktoren kan sende fleire `try_`-kall etter kvarandre for å tømme køa, og berre falle tilbake til asynkront venting når den verkeleg er tom.

## Hovudtrekk

- Kontinuerleg portpool: `UdpSock::bind_pool` bindar samanhengande portar etter `cnt`. Når porten `P` er angitt, bindar han `P, P+1, …` etter kvarandre; når porten er 0, bindar han fyrst ein midlertidig port og tek deretter i bruk portar valde av kjernen for å halde fram med bindinga av dei etterfølgjande plassane, slik at portane i poken alltid er samanhengande. Når portane er forbrukt eller ein plass mislukkast, vert alle bundne sokkar synkront frigjevne, utan at nokon deskriptor står att.
- Handtaksovertaking og hulboring: `UdpSock::from_std` overtek direkte ein allereie bunden standard-sokkel utan å opne deskriptoren på nytt; portar og kjerne-tilstand valde under hulboringa er bevarte utan endring; `from_unbound` overtek eit handtak som ikkje er registrert enno. `connect` set det standardspeeret, `into_connected` gjev ut ein `ConnectedUdp` som held på same handtak, som lagrar sperraadressen, slik at seinare innsending og mottak ikkje lenger skildrar adressa.
- Partvis handtering med éin systemkall: `UdpSendBatch` lagrar last og måladresse i par med `BATCH_CAP` (64) som øvre grense, medan `UdpRecvBatch` tilseier ein skrivebar buffel og ein metadata-innslagspost for kvar slot. Dei implementerer høvesvis eigedomsavtalene til `UdpBatch` og `UdpBatchMut`, slik at partcontaineren trygt kan returnere medan kjernen held på lasten. Det returnerte talet er talet på pakkar kjernen har akseptert, som kan vere mindre enn kølengda; `drain_front` fjernar det sende forsteget slik at resten kan halde fram å sendast, og partsending med tom kø blir avvist med `EmptyBatch` utan å bli ført til trikken.
- Poola mottakslotar: `UdpRecvBatch::from_net_pool` lår `SizeClass::K2`-blokkar (2 KB, éin Ethernet-ramme pluss protokollhodar) frå kjernen sin `NetBufPool`, slik att under stabile burstar berre poolblokkar vert gjenvunne utan fleire alokeringar. Kvar slot vert nullstillt éin gong ved innstilling, slik at `try_recv_batch` trygt kan overlevere heile blokkkapasiteten til kjernen.
- Avlastingsjustering: `set_gro` slår på/av mottakssamanslåing, `gso_max_seg` rapporterer maksimal last per segment (1 tyder ikkje støtta), `set_tos_ecn` set trafikkklasseboret som bær ECN-bitar. Plattformar utan støtte tek imot forespurnaden og held fram med opphavleg atferd; kallar må ikkje probe plattformen.
- Ikkje-blokerande uttøming: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` gjev berre tilbake `None` ved `WouldBlock` eller `EAGAIN`; alle andre resultat (inkludert harde feil) er pakka i `Some`, slik at reaktoren ikkje feilaktig tolkar harde feil som «tidsvisare ingen data» og prøver igjen. `send_gso` og `try_send_gso` avviser med `InvalidSegSize` og gjev att buffelen når segmentlengda er 0; éin `try_send_gso` dekkjer til det høgste `BATCH_CAP` segment, lengre bufferar held fram med innsending basert på det returnerte talet på byte.

## Modulstruktur

- `src/lib.rs`: moduldeklarasjonar og flate vidareeksporteringar frå crate-roten.
- `src/error.rs`: feilgrenene i `UdpError`: `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, samt konversjon til `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` og dei to partvise eigedomsimplementeringane.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, stengjevakt og alle innsending- og mottaksvegar.
- `examples/udp_batch.rs`: fullstendig demonstrasjon av partsending av 64 pakkar, partvis uttøming og segmentsending.

## Døme på bruk

Føljande fullstendig køyrelege døme samsvarer med `examples/udp_batch.rs`:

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

## Designbakgrunn

Gjennomstrøminga i multipass-samansettinga heng på to ting: kor mykje data som kan halde med ved éin vekking, og kor mykje som kan bli sendt ved éin systemkall. Pakkevis asynkron innsending og mottak kostar ein tilstandsmaskinvikking per pakke under heite burstar; det partvise grensesnittet pressar 64 datagram inn i éin systemkall, saman med hardwaresegmentering (GSO på Linux, USO på Windows, `sendmsg_x` på macOS) og mottakssamanslåing (GRO/URO/`recvmsg_x`), slik at talet på byte per vekking aukar fleirgongars.

Partcontainera er designa med fast øvre grense. `BATCH_CAP` er ein kompileringstidskonstant; taflengda i begge containerar er ikkje større enn den, og burststorleiken er berre avgrensa på éin stad. Sende-parten legg last og måladresse i to parallelle tabellar, hentar adresse etter indeks utan hopp mellom strukturene; mottaks-parten gjev kvar slot ei metadata-innslagspost, med kjeldadresse, lastlengd, avlastingssegmentlengd og ECN-bitar som kome attende i éin køyring.

Mottakslotane kjem direkte frå 2 KB-klassen i den indre poolen. 1500 byte MTU pluss protokollhodar fell akkurat inn i éin blokk, poolblokkane vert gjenvunne mellom burstar, og i steady state gjev mottaket ingen hopaloeringar. Slotane vert nullstillte ved innstilling, slik at heile blokkkapasiteten er initialiserte byte, og ikkje-blokerande partvis mottak kan overlevere nakne skres til kjernen utan uinitialiserte lesingar.

Ikkje-blokerande og asynkront deler same partvise handtak; skilnaden er berre i semantikk. `try_`-serien følgjer strikt at «berre `WouldBlock`/`EAGAIN` gjev `None`», slik at reaktoren ikkje blir luredd til å prøve igjen ved verkelege feil; det asynkronte grensesnittet tek framleis ansvaret for henging og vekking. Kallar kan først tømme og deretter vente, slik at vekkinga held seg i same storleiksorden som burstane.

Handoval er lineære. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` og `from_unbound` handar over den éinaste eigaren; `close` og `into_connected` tek imot per verdi; destruktoren frigjev synkront utan noko allokering via `sock_drop` i den kallarade tråden, medan eksplisitt `close().await` ventar på at drivaren skal lukke asynkront og returnerar feil. Ikkje éin av dei to vegane leker nokon deskriptor.
