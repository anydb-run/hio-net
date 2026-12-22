[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio sitt UDP-lag. Det bygger på sokkelfundamentet i [hio_net](https://docs.rs/hio_net) og datagramdriverkontrakten i [hio_trait](https://docs.rs/hio_trait), og tilbyr portpoolbinding, tilkoblede sokler, sending og mottak av 64 pakker i partier, justering av segmentering og sammenslåingsavlastning, samt en blokkeringsfri hurtigbane som ikke bytter coroutine under hetebursts.

Datagramstacken har to hastigheter. De asynkrone grensesnittene suspenderer oppgaven og vekker den først når kjernen har gjort fremgang; `try_`-serien sender kun ett systemkall og returnerer umiddelbart `None` når sokkelen er tom. Samme sett med hendler tilbyr begge, og reaktoren kan først sende en rekke `try_`-kall for å tømme køen og falle tilbake til asynkron venting først når den faktisk er tom.

## Kjernfunksjoner

- Kontinuerlig portpool: `UdpSock::bind_pool` binder kontinuerlige porter iht. `cnt`. Når porten `P` er spesifisert, bindes `P, P+1, …` sekvensielt; når porten er 0, bindes først en midlertidig port, deretter fortsetter bindingen med den av kjernen valgte porten for etterfølgende slisser, slik at portene i poolen alltid er kontinuerlige. Når portene er uttømt eller en slitter feiler, frigis alle bundne sokkeler synkront uten å etterlate deskriptorer.
- Hendeltakover og hullboring: `UdpSock::from_std` tar over allerede bundne standard-sokler direkte, åpner ikke deskriptoren på nytt, og porten valgt under hullboring samt kjernens tilstand bevares uendret; `from_unbound` tar over hendler som ennå ikke er registrert. `connect` fastsetter standardmotparten, `into_connected` overleverer en `ConnectedUdp` som holder samme hendel; den lagrer motpartens adresse slik at senere sending og mottak ikke lenger overfører adresse.
- Partibehandling i ett systemkall: `UdpSendBatch` lagrer last og destinasjonsadresse i par med `BATCH_CAP` (64) som øvre grense, mens `UdpRecvBatch` forbereder en skrivbar buffer og en metadata for hver plass. Begge implementerer eierkontraktene til henholdsvis `UdpBatch` og `UdpBatchMut`, slik at partikonteneirene kan returneres trygt mens kjernen holder lasten. Det returnerte tallet er antall pakker kjernen godtok, som kan være mindre enn kølengden; `drain_front` fjerner dette sendte prefikset og fortsetter sending av resten, mens partsending på tom kø avslås med `EmptyBatch` og ikke sendes ned til driveren.
- Pulgsatte mottaksplater: `UdpRecvBatch::from_net_pool` låner blokker av størrelsen `SizeClass::K2` (2 KB, én Ethernet-ramme pluss protokollhoder) fra kjernens `NetBufPool`. Under stabile bursts gjenvinnes bare poolblokkene uten ny allokering. Hver plass nullstilles én gang ved innlasting, slik at `try_recv_batch` trygt kan levere hele kapasiteten til kjernen.
- Avlastningsjustering: `set_gro` slår mottakssammenslåing av/på, `gso_max_seg` rapporterer maks last per segment (1 betyr ikke støttet), `set_tos_ecn` angir trafikkklassens byte som bærer ECN-bitene. Plattform som ikke støtter funksjonene godtar forespørselen og beholder opprinnelig atferd; kallesiden behøver ikke å avdekke plattformen.
- Blokkeringsfri uttømming: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` returnerer strengt bare `None` ved `WouldBlock` eller `EAGAIN`; alle andre utfall (inkludert harde feil) returneres innkapslet i `Some`, slik at reaktoren ikke misforstår en hard feil som «midlertidig ingen data» og prøver på nytt. `send_gso` og `try_send_gso` avslår med `InvalidSegSize` og returnerer bufferen når segmentlengden er 0; én `try_send_gso` dekker som mest `BATCH_CAP` segmenter, og lengre buffere fortsettes basert på antall returnerte byte.

## Modullayout

- `src/lib.rs`: Modulliste og flate gjeneksporteringer fra crate-rotten.
- `src/error.rs`: Feilgrene for `UdpError`: `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, samt konvertering til `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` og de to partiel eierimplementasjonene.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, lukkevakt og alle sending- og mottaksbaner.
- `examples/udp_batch.rs`: Full demonstrasjon av partsending av 64 pakker, partiuuttømming og segmentsending.

## Brukseksempel

Følgende komplette kjørbar eksempel svarer til `examples/udp_batch.rs`:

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

Gjennomputten i multipath-aggregering avhenger av to ting: hvor mange datagram som kan hentes ut per vekking, og hvor mange som kan sendes i ett systemkall. Pakkevis asynkron sending og mottak koster én tilstandsmaskinvekking per pakke under hetebursts; partigrensesnittet presser 64 datagram inn i ett systemkall, i kombinasjon med hardwaresegmentering (GSO på Linux, USO på Windows, `sendmsg_x` på macOS) og mottakssammenslåing (GRO/URO/`recvmsg_x`), slik at antall byte per vekking øker flere ganger.

Partikonteneirene er derfor designet med fast øvre grense. `BATCH_CAP` er en kompilertidskonstant, og tabellene i begge konteneirene overstiger den ikke, slik at burststørrelsen bare begrenses på ett sted. Sendepartiet lagrer last og destinasjonsadresse i to parallelltabeller, og adressen hentes ut via indeks uten hopp mellom strukturer; mottakspartiet gir hver plass én metadata som bringer tilbake kildeadresse, lastlengde, avlastningssegmentlengde og ECN-biter i én drags.

Mottaksplatene hentes direkte fra 2KB-klassem i kjernepoolen. 1500 bytes MTU pluss protokollhoder passer akkurat i én blokk, og poolblokkene gjenvinnes gjentatte ganger mellom bursts slik at mottak i steady-state ikke genererer heapallokeringer. Platene nullstilles ved innlasting, slik at hele kapasiteten består av initialiserte byte; blokkeringsfri partsending kan levere rause slices til kjernen uten upassede leser.

Blokkeringsfri og asynkron deler de samme hendlene; forskjellen ligger bare i semantikken. `try_`-serien følger strengt regelen om at bare `WouldBlock`/`EAGAIN` gir `None`, slik at reaktoren ikke misforstår en ekte feil og prøver på nytt; de asynkrone grensesnittene fortsetter å håndtere suspendering og vekking. Kallesiden kan først tømme og deretter vente, slik at antall vekker presses ned til samme orden som antall bursts.

Håndtakene er lineære. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` og `from_unbound` overleverer den eneste eieren, mens `close` og `into_connected` mottar per verdi. Destruksjon skjer via `sock_drop` med synkron frigivelse uten allokering i kalltråden, mens eksplisitt `close().await` venter på at driveren lukker asynkront og returnerer en feil. Verken av disse to stiene lekker deskriptorer.
