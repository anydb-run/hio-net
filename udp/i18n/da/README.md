[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio's UDP-lag. Bygger på [hio_net](https://docs.rs/hio_net) socket-basis og [hio_trait](https://docs.rs/hio_trait) datagramdriverkontrakt, og leverer portpoolsbinding, forbundne sockets, batch-send og -modtag af 64 pakker, tuning af segmenterings- og samlingsoffload samt en ikke-blokerende hurtigsti under varme bursts uden coroutine-skift.

Datagramstacken har to farter. Den asynkrone grænseflade suspenderer opgaven og vågner, når kerlen har fremskridt; `try_`-serien udsender kun ét systemopkald og returnerer umiddelbart `None`, når socketen er tom. Samme sæt af handles tilbyder begge – reaktoren kan først afsted flere `try_` for at tømme køen og først falde tilbage på asynkron vent, når den reelt er tom.

## Hovedfunktioner

- Kontinuert portpulje: `UdpSock::bind_pool` binder kontinuerlige porte baseret på `cnt`. Hvis porten `P` angives, bindes portene `P, P+1, …` sekventielt; hvis porten er 0, bindes først en midlertidig port, hvorefter de efterfølgende pladser bindes med de porte, kernen har udvalgt, så portene i puljen er altid kontinuerlige. Hvis portene er opbrugt eller en plads fejler, frigives alle bounde sockets synkront, uden at efterlade deskriptorer.
- Handleovertagelse og hole punching: `UdpSock::from_std` overtager direkte en allerede bundet standardsocket uden at genåbne deskriptoren – porten og kerne-tilstanden valgt under hole punching bevarer som de er; `from_unbound` overtager en endnu ikke registreret handle. `connect` fastgør standard-peeren, `into_connected` udleverer `ConnectedUdp` der bærer samme handle – sidstnævnte gemmer peer-adressen, så efterfølgende send og modtag ikke længere overfører adressen.
- Batch i ét systemopkald: `UdpSendBatch` gemmer parvis payload og destinationsadresse med `BATCH_CAP` (64) som øvre grænse, `UdpRecvBatch` forbereder en skrivebar buffer og en metadata-post pr. slot. Begge implementerer henholdsvis `UdpBatch` og `UdpBatchMut` ejendomskontrakt, så batch-beholderen kan returneres sikkert, mens kerlen holder på payloadet. Det returnerede tal er antal pakker, kerlen accepterede – kan være mindre end køens længde; `drain_front` fjerner dette afsendte prefix, og resten kan sendes videre. Tom kø afvises som `EmptyBatch` uden at nedstille driveren.
- Poolet modtage-slots: `UdpRecvBatch::from_net_pool` låner fra kerne-intern `NetBufPool` – `SizeClass::K2` (2KB, én Ethernet-ramme plus protokolhoved) – og genbruger kun poolblokke under stabile bursts, uden at allokere nyt. Hvert slot nulstilles én gang ved indlæsning, så `try_recv_batch` kan trygt udlevere hele blokens kapacitet til kerlen.
- Offload-tuning: `set_gro` slår receptionssamling til/fra, `gso_max_seg` rapporterer maksimal payload pr. segment (1 betyder ikke understøttet), `set_tos_ecn` sætter trafikklassebyte med ECN-bits. Platforms der ikke understøtter det accepterer anmodningen og bevarer oprindelig opførsel – kallesiden skal ikke sondere platformen.
- Ikke-blokerende afledt: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` returnerer `None` udelukkende ved `WouldBlock` eller `EAGAIN` – alle andre udfald (herunder hårde fejl) pakkes i `Some`, så reaktoren ikke forveksler en hård fejl med "midlertidig ingen data" og genprøver. `send_gso` og `try_send_gso` afviser med `InvalidSegSize` og returnerer bufferen, når segmentlængde er 0; én `try_send_gso` dækker max `BATCH_CAP` segments – længere buffere forsendes fortsat efter antallet returnerede bytes.

## Modulstruktur

- `src/lib.rs`: Moduldeklarationer og flade gen-eksport af crate-rod.
- `src/error.rs`: Fejlgrene for `UdpError` – `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` – samt konvertering til `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` og de to batch-ejendomsimplementationer.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, lukningvagter og alle send- og modtage-stier.
- `examples/udp_batch.rs`: Fuld demonstration af batch-send med 64 pakker, batch-afledt og segmenteret sending.

## Brugs-eksempler

Følgende fuldt kørbart eksempel svarer til `examples/udp_batch.rs`:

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

## Designbaggrund

Gennemstrømning for multipath-aggregering afhænger af to ting: hvor mange datagrammer én vågen kan håndtere, og hvor mange der kan sendes pr. systemopkald. Pakkevis asynkron send og modtag betaler én statemaskine-vågen pr. pakke under varme bursts – batch-grænsefladen presser 64 datagram ind i ét systemopkald. Sammen med hardware-segmentering (Linux GSO, Windows USO, macOS `sendmsg_x`) og receptionssamling (GRO/URO/`recvmsg_x`) stiger antallet af bytes pr. vågen mange gange.

Batch-beholderne er derfor designet med fast øvre grænse. `BATCH_CAP` er en compile-time-konstant; begge beholderes tabel-længde overstiger ikke den – burst-størrelsen begrænes kun ét sted. Send-batch placerer payload og destinationsadresse i to parallelle tabeller, hvor adressen hentes via index – ingen hop mellem strukturer; modtag-batch får én metadata-post pr. slot, der bringer kildeadresse, payloadlængde, offload-segmentlængde og ECN-bits med tilbage i ét.

Modtage-slots hentes direkte fra kerne-intern pools 2KB-trin. 1500 bytes MTU plus protokolhoved passer netop i én blok; poolblokke genbruges mellem bursts, så der opstår ingen heap-allokering i steady-state. Slots nulstilles ved indlæsning, så hele blokens kapacitet er initialiserede bytes – ikke-blokerende batch-modtag kan udlevere rå slices til kerlen uden uinitialiserede læsninger.

Ikke-blokerende og asynkron deler samme batch-handles – forskellen er kun semantik. `try_`-serien overholder strengt: "kun `WouldBlock`/`EAGAIN` giver `None`", så reaktoren misforstår ikke en reelt fejl som en genprøv; asynkron-grænsefladen fortsætter med at bære suspension og vågen. Kallesiden kan først afledt og så vente, hvilket presser vågen-antal ned til samme orden som burst-antal.

Håndtaget er lineært. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` og `from_unbound` overdrager det unikke ejerskab, og `close` samt `into_connected` modtager det som værdi; destruktion sker via `sock_drop` i den kalde tråd med synkron frigivelse og nulallokering, mens en eksplicit `close().await` ventrer på, at driveren lukker asynkront og returnerer en fejl – ingen af de to stier lækker deskriptorer.
