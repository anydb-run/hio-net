[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio se UDP-laag. Dit bied portepoel-binding, verbondene sokkels, 64-pak party-uitlewering en -ontvang, segmentering- en saamvoeging-ontlaaingsafstemming, en 'n nie-blokkerende vinnige pad wat onder hitte-uitbarstings nie koreutiens wissel nie, gebou op die sokkelbasis van [hio_net](https://docs.rs/hio_net) en die datagram-aangedrewe kontrak van [hio_trait](https://docs.rs/hio_trait).

Die datagramstak het twee tempo's. Die asimptetiese koppelvlak skors die taak en wag tot die kern vordering maak voordat dit weer ontwaak word; die `try_`-reeks doen slegs een stelselaanroep en keer onmiddellik `None` terug wanneer die sokkel leeg is. Dieselfde handvat bied albei; die reaktor kan dosende `try_`-aanroepe in een aanskot ontketen om die ry leeg te maak, en slegs terugval na asimptetiese wagting wanneer dit werklik leeg is.

## Kernkenmerke

- Aaneenlopende poortpoel: `UdpSock::bind_pool` bind `cnt` aaneenlopende poorte. As poort `P` gespesifiseer word, word `P, P+1, …` in volgorde gebind; as die poort 0 is, word eers 'n tydelike poort gebind, en word die oorblywende slots dan met die poorte wat die kern gekies het, verbond. Die poorte in die poel is dus altyd aaneenlopend. As poorte op is of enige slot misluk, word al die reeds gebinde sokkels sinkronies vrygestel sonder om beskrywers agter te laat.
- Handvat-oorgawing en NAT-pens: `UdpSock::from_std` neem 'n reeds-gebondene standaard-sokkel direk oor sonder die beskrywer te heropen; die port en kernstatus wat tydens die pensfase geselekteer is, word onveranderd behou; `from_unbound` neem 'n ongerigstrede handvat oor. `connect` bevestig die verstektegenstander, `into_connected` oorhandig 'n `ConnectedUdp` met dieselfde handvat, wat die teenstander se adres stoor, sodat verdere uitlewering en ontvang nie meer 'n adres oordra nie.
- Enkele-stelselaanroep partywerk: `UdpSendBatch` stoor belading en bestemmingsadres as pare tot 'n maksimum van `BATCH_CAP` (64); `UdpRecvBatch` bereed 'n skryfbare buffer en 'n metadatasrekord per slot. Die twee implementeer die eienaarskapkontrakke van `UdpBatch` en `UdpBatchMut` respektiewelik; die partyhouer kan veilig terugkeer terwyl die kern die belading hou. Die teruggegewe telling is die aantal pakkies wat die kern aanvaar het, wat minder as die rylengte kan wees; nadat `drain_front` hierdie gestuurde voorvoegsel verwyder het, kan die oorblywende deel voortgegaan word; 'n leë-ry party-uitlewering word met `EmptyBatch` afgeskik sonder om na die stuurder te stuur.
- Poel-ontvangslotte: `UdpRecvBatch::from_net_pool` leen `SizeClass::K2` (2KB, een Ethernet-raam plus protokolhoofs) klasblokke uit die binne-kern `NetBufPool`; onder stabiele uitbarstings word slegs poelblokke herwin, geen verdere toewysing nie. Elke slot word een keer geverg by laai, sodat `try_recv_batch` die volle blok-kapasiteit veilig aan die kern kan oordra.
- Ontlaaingsafstemming: `set_gro` aktiveer of deaktiveer ontvangsaamsmelt, `gso_max_seg` verslag die maksimum belading per segment (1 beteken nie-ondersteun), `set_tos_ecn` stel die verkeerklasbyte met die ECN-bit. Onondersteunde platforms aanvaar die versoek en behou die oorspronklike gedrag; die aanroper hoef nie die platform te toets nie.
- Nie-blokkerende leegmaak: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` keer streng slegs `None` terug op `WouldBlock` of `EAGAIN`; alle ander uitslae (insluitende hardefoutte) word in `Some` verpakk, sodat die reaktor hardefoutte nie as "tydelik geen data" ontklink en herprobeer nie. `send_gso` en `try_send_gso` skik met `InvalidSegSize` en gee die buffer terug wanneer segmentlengte 0 is; een `try_send_gso` dek maksimaal `BATCH_CAP` segmente, langer buffers gaan voort volgens die teruggegewe bytetal.

## Modulestructuur

- `src/lib.rs`: Modulverklaarde en krate-rotplaatse heruitsendings.
- `src/error.rs`: `UdpError` se mislukkingstakke `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, asook omskakeling na `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` en twee party-eienaarskap-implimentasies.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, sluitwagters en alle uitlewerings- en ontvangspaaie.
- `examples/udp_batch.rs`: Volledige demoes van 64-pak party-uitlewering, party-leegmaak en segment-uitlewering.

## Toepassingvoorbeelde

Die volgende volledig uitvoerbare voorbeeld ooreenstem met `examples/udp_batch.rs`:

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

## Ontwerpagtergrond

Meervoudige-pad-aggregasie se wentelstroom hang af aan twee dinge: hoeveel datagramme een ontwaak kan weghaan, en hoeveel een stelselaanroep kan toewy. Pak-per-pak asimptetiese uitlewering en ontvang betaal 'n toestandsmasjien-ontwaak per pak onder hitte-uitbarstings; die partykoppelvlak druk 64 datagramme in een stelselaanroep, in samewerking met hardeware-segmentering (Linux GSO, Windows USO, macOS `sendmsg_x`) en ontvangsaamsmelt (GRO/URO/`recvmsg_x`), verdubbel die byte per ontwaak.

Partyhouers is dus met 'n vaste maksimum ontwerp. `BATCH_CAP` is 'n kompiltietiedekonstante; beide houers se tabel lengte oorsteek dit nie, die uitbarstingsgrootte word op een plek belemmer. Die uitlewerings-party stoor belading en bestemmingsadres in twee parallelle tale, bereik die adres per indeks sonder om tussen strukture te spring; die ontvang-party toeken een metadatas per slot, bronadres, beladinglengte, ontlaaingssegmentlengte en ECN-bit word in een slag teruggegee.

Ontvangslotte kom direk uit die binne-kernpoel se 2KB-klas. 1500-byt MTU plus protokolhoofs pas presies in een blok; poelblokke word tussen uitbarstings herwin en hergebruik, in styde staat lewer ontvang geen stapeltoewysing nie. Slotte word by laai geverg, die volle blok-kapasiteit is dus geïnisiëerde byte; nie-blokkerende party-ontvang kan rou snitte aan die kern oorhandig sonder ongeïnisialiseerde lees.

Nie-blokkerend en asimpteties deel dieselfde party-handwate; die verskil is slegs semanties. Die `try_`-reeks hou streng vas dat "slegs `WouldBlock`/`EAGAIN` is `None`"; die reaktor word nie deur werklike foute mislei om te herprobeer nie; die asimptetiese koppelvlak bly op skorsing en ontwaak. Aanroper kan eers leegmaak en dan wag, die ontwaakkorting perdeur tot dieselfde orde as die uitbarstingsaantal pers.

Henkel is lineêr. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` lewer die enigste eienaar uit; `close` en `into_connected` word per waarde opgeneem. Destrukturering via `sock_drop` stel in die roeptread sinkronies vry sonder enige toewysing; slegs eksplisiete `close().await` wag vir asinkrone sluiting deur die drywer en gee 'n fout terug. Geen van die twee pade lek beskrywers nie.
