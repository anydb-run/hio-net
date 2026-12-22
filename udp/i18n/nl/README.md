[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

De UDP-laag van hio. Gebouwd op de socketbasis van [hio_net](https://docs.rs/hio_net) en het datagramstuurcontract van [hio_trait](https://docs.rs/hio_trait), biedt deze laag poelbinding van poorten, verbonden sockets, batchverstuuring en -ontvangst van 64 pakketten, tuning van segmentering en merge-offload, en een niet-blokkerend snelpad zonder coroutinewisseling tijdens hittebursts.

De datagramstack kent twee snelheden. De asynchrone interface suspendeert taken tot de kernel vooruitgang heeft waarna ze wordt gewekt; de `try_`-reeks doet maar één systeemcall en levert onmiddellijk `None` als de socket leeg is. Dezelfde handle biedt beide tegelijk: de reactor kan een paar dozijn `try_`-calls afvuren om de wachtrij leeg te trekken en pas wanneer het daadwerkelijk leeg is terugvallen op asynchroon wachten.

## Kernkenmerken

- Continu portpools: `UdpSock::bind_pool` bindt `cnt` aaneengesloten poorten. Als poort `P` wordt opgegeven, worden `P, P+1, …` achtereenvolgens gebonden; is de poort 0, dan wordt eerst een tijdelijke poort gebonden en worden de resterende slots daarna gebonden met door de kernel toegewezen poorten, zodat de poorten in de pool altijd aaneengesloten blijven. Zijn de poorten op of faalt een slot, dan worden alle al-gebonden sockets synchroon vrijgegeven zonder dat er descriptors achterblijven.
- Handle-overname en hole-punching: `UdpSock::from_std` neemt een al-gebonden standaardsocket rechtstreeks over zonder de descriptor opnieuw te openen; de poort en kerneltoestand die tijdens de hole-punching-fase zijn geselecteerd blijven ongewijzigd. `from_unbound` neemt een nog niet geregistreerde handle over. `connect` fixt de standaardpeer, `into_connected` levert een `ConnectedUdp` uit die dezelfde handle behoudt; deze bewaart het peer-adres, zodat latere verzending en ontvangst geen adressen meer doorgeven.
- Batchverwerking met één systeemcall: `UdpSendBatch` bewaart met `BATCH_CAP` (64) als bovengrens paren van payload en bestemmingsadres; `UdpRecvBatch` bereidt per slot een schrijfbare buffer en één metadata-item voor. Beide implementeren de eigendomscontracten van `UdpBatch` en `UdpBatchMut`; zolang de kernel de payload bewaart, kan de batchcontainer veilig retourneren. Het geretourneerde aantal is het aantal pakketten dat de kernel heeft geaccepteerd, mogelijk minder dan de wachtrijlengte; `drain_front` verwijdert dit verzonden voorvoegsel zodat het resterende deel alsnog kan worden verzonden. Een batchverzending met lege wachtrij wordt geweigerd met `EmptyBatch` en niet aan de driver doorgegeven.
- Ge-poelde ontvangslots: `UdpRecvBatch::from_net_pool` leent blokken van de klasse `SizeClass::K2` (2KB, een Ethernet-frame plus protocolheaders) uit de in-kernel `NetBufPool`; bij stabiele bursts worden uitsluitend poelblokken teruggestuurd zonder nieuwe toewijzing. Elk slot wordt bij invoering één keer gereset, zodat `try_recv_batch` de volledige blockcapaciteit veilig aan de kernel kan overdragen.
- Offload-tuning: `set_gro` schakelt ontvangst-merge aan of uit, `gso_max_seg` rapporteert de maximale payload per segment (1 geeft niet-ondersteund aan), `set_tos_ecn` stelt de TOS-klassebyte met ECN-bits in. Niet-ondersteunde platforms accepteren het verzoek en behouden het oorspronkelijke gedrag; de aanroeper hoeft het platform niet te detecteren.
- Niet-blokkerend leegtrekken: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` leveren strikt alleen `None` bij `WouldBlock` of `EAGAIN`; alle overige resultaten (inclusief harde fouten) zijn ingepakt in `Some`, zodat de reactor harde fouten niet als "tijdelijk geen data" interpreteert en opnieuw probeert. `send_gso` en `try_send_gso` wijzen af met `InvalidSegSize` en retourneren de buffer wanneer de segmentlengte 0 is; één `try_send_gso` dekt hooguit `BATCH_CAP` segmenten, langere buffers worden doorgestuurd op basis van het geretourneerde aantal bytes.

## Modulestructuur

- `src/lib.rs`: moduleverklaringen en platte her-exporten op de crate-ruimte.
- `src/error.rs`: de faaltakken van `UdpError`: `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, plus de conversie naar `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` en de twee batch-eigendomsimplementaties.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, de sluitbewaakker en alle verzend- en ontvangstpaden.
- `examples/udp_batch.rs`: een complete demonstratie van batchverstuuring van 64 pakketten, batch leegtrekken en segmentverzending.

## Gebruiksvoorbeeld

Hieronder staat een volledig draaibaar voorbeeld dat overeenkomt met `examples/udp_batch.rs`:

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

## Ontwerpachtergrond

De doorvoer van multipath-aggregatie hangt af van twee factoren: hoeveel datagrams één wekking meeneemt en hoeveel er per systeemcall kunnen worden ingediend. Pakket-voor-pakket asynchrone verzending en ontvangst betaalt per pakket een toestatiemachine-wekking tijdens hittebursts; batchinterfaces duwen 64 datagrams in één systeemcall, in combinatie met hardwaresegmentering (GSO op Linux, USO op Windows, `sendmsg_x` op macOS) en ontvangst-merge (GRO/URO/`recvmsg_x`), waardoor het aantal bytes per wekking meervoudig toeneemt.

Batchcontainers zijn daarom ontworpen met een vaste bovengrens. `BATCH_CAP` is een compile-time constante; de tabel-lengte van beide containers overschrijdt deze nooit, en de burstschaal wordt slechts op één plaats beperkt. De verzendbatch plaatst payload en bestemmingsadres in twee parallelle tabellen, adressering per index zonder sprongen tussen structuren; de ontvangstbatch geeft per slot één metadata-item mee: bronadres, payloadlengte, offload-segmentlengte en ECN-bits in één keer.

Ontvangslots komen rechtstreeks uit de 2KB-klasse van de in-kernel poel. Een MTU van 1500 bytes plus protocolheaders valt precies in één blok; poelblokken worden tussen bursts hergebruikt, zodat de ontvangstrap in stationaire toestand geen heap-toewijzingen genereert. Slots worden bij invoering gereset, dus de volledige blockcapaciteit bestaat uit geïnitieerde bytes; niet-blokkerende batchontvangst kan een naakte slice aan de kernel overhandigen zonder ongeïnitieerde leest.

Niet-blokkerend en asynchroon delen dezelfde batchhandles, het verschil zit in de semantiek. De `try_`-reeks houdt strikt in dat "alleen `WouldBlock`/`EAGAIN` levert `None` op"; wanneer de reactor een echte fout tegenkomt, wordt ze niet misleid tot een hernieuwde poging. De asynchrone interface blijft de suspensie en wekking verzorgen. De aanroeper kan eerst leegtrekken en daarna wachten, zodat het aantal wekkingen evenredig is met het aantal bursts.

Handles zijn lineair. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` en `from_unbound` leveren de enige eigenaar op; `close` en `into_connected` nemen per waarde. Afsluiten via `sock_drop` geeft in de aanroepende thread synchroon vrij met nul geheugentoewijzingen; alleen een expliciet `close().await` wacht op de asynchrone sluiting door de driver en geeft een fout terug. Geen van beide paden lekt descriptors.
