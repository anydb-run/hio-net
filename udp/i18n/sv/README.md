[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hios UDP-lag. Byggt på [hio_net](https://docs.rs/hio_net) socketbas och [hio_trait](https://docs.rs/hio_trait) datagramdrivrutinskontrakt, tillhandahåller den portpoolbindning, anslutna socketar, sänd-/mottagning i batchar på 64 paket, segmenterings- och sammansättningsavlastningsoptimering samt en icke-blokerande snabbväg som inte byter ko-rutin vid heta burstar.

Datagramstacken har två hastigheter. Det asynkrona gränssnittet pausar uppgiften och väcker den först när kärnan gjort framsteg; `try_`-serien utför ett enda systemanrop och returnerar omedelbart `None` när socketen är tom. Samma handtag tillhandahåller båda samtidigt – en reaktor kan skicka en rad `try_`-anrop för att töja kön och först vid genuint tomt falla tillbaka på asynkron väntan.

## Huvudfunktioner

- Kontinuerlig portpool: `UdpSock::bind_pool` binder kontinuerliga portar enligt `cnt`. När porten `P` anges bindes `P, P+1, …` i ordning. Om porten är 0 bindes först en tillfällig port och kärnans valda port används sedan för att fylla de återstående slotarna, så portarna i poolen alltid är kontinuerliga. När porterna tar slut eller någon slot fecklar frigörs alla bundna socketer synkront – inga deskriptorer lämnas kvar.
- Handtagsovertagande och port-punching: `UdpSock::from_std` tar direkt över en bunden standard-socket utan att återöppna deskriptorn – porten och kärntillståndet från port-punching-fasen bevaras som de är; `from_unbound` tar över ett ej registrerat handtag. `connect` fixerar den förvalda motparten, `into_connected` överlämnar en `ConnectedUdp` som bär samma handtag, vilken lagrar motpartyadressen så att senare sänd-/mottagningsanrop inte längre behöver ange adress.
- Batchbearbetning med ett enda systemanrop: `UdpSendBatch` lagrar laddning och destinationsadress i par, med `BATCH_CAP` (64) som övre gräns; `UdpRecvBatch` förser varje plats med en skrivbar buffert och en metadata. De implementerar respektive `UdpBatch`- och `UdpBatchMut`-ägarkontrakt, vilket gör att batchbehållaren säkert kan returnera medan kärnan äger laddningen. Det returnerade antalet är det antal paket kärnan accepterades – kan vara mindre än köns längd. `drain_front` avlägsnar den skickade prefixen så att resten kan skickas vidare; batchsändning av tom kö avvisas med `EmptyBatch` och når aldrig drivrutinen.
- Poolade mottagningsplatser: `UdpRecvBatch::from_net_pool` lånar block i `SizeClass::K2` (2 KB, en Ethernetram plus protokollhuvud) klassen från kärninterna `NetBufPool`; vid stabil burst återvinns enbart poolblock utan ny allokering. Varje plats nollställs en gång vid inläsning, vilket gör att `try_recv_batch` säkert kan lämna hela blockets kapacitet till kärnan.
- Avlastningsoptimering: `set_gro` växlar mottagningssammansättning på/av, `gso_max_seg` rapporterar maximal laddning per segment (1 betyder ej supporterad), `set_tos_ecn` ställer in klassbyte med ECN-biten.Plattformar utan support accepterar anropet och bevarar ursprungsbeteendet – anroparen behöver inte upptäcka plattformen.
- Icke-blokerande tömning: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` returnerar strikt bara `None` vid `WouldBlock` eller `EAGAIN`; alla andra resultat (inklusive hårda fel) inläses i `Some`, så att reaktorn aldrig förväxlar ett hårdt fel med "inget data just nu" och försöker igen. `send_gso` och `try_send_gso` avvisar segmentlängd 0 med `InvalidSegSize` och återger bufferten; en `try_send_gso` täcker högst `BATCH_CAP` segment – längre buffertar fortsätter sändas baserat på antalet returnerade byte.

## Modulstruktur

- `src/lib.rs`: moduldeklarationer och platta omexporter från crate-roten.
- `src/error.rs`: `UdpError`-felgrener `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` samt konvertering till `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` samt de två batchäggenkontrakt-implementationerna.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, stängningsvakt samt alla sänd-/mottagningsvägar.
- `examples/udp_batch.rs`: komplett demo av 64-pakets batchsändning, batchtömning och segmenterad sändning.

## Användningsexempel

Följande fullständigt körbart exempel motsvarar `examples/udp_batch.rs`:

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

## Designbakgrund

Genomsnittshastigheten för multipath-aggregering beror på två saker: hur många datagram en väckning kan ta med sig och hur många ett systemanrop kan leverera. Pakethe-asynkron sändning/mottagning betalar en tillståndsmaskinväckning per paket vid het burst; batchgränssnittet pressar 64 datagram in i ett enda systemanrop. Kombinerat med hårdvarusegmentering (GSO på Linux, USO på Windows, `sendmsg_x` på macOS) och mottagningssammansättning (GRO/URO/`recvmsg_x`) ökar antalet byte per väckning flerdubbelt.

Batchbehållarna är därför designade med fast övre gräns. `BATCH_CAP` är en kompileringskonstant – varken sändnings- eller mottagningsbatchens tabelllängd överskrider den, och burststorleken begränsas på en enda ställe. Sändningsbatchen håller laddning och destinationsadress i två parallella tabeller och hämtar adress per index utan hopp mellan strukturer; mottagningsbatchen förser varje plats med en metadata som ett sammanhållande lämnar tillbaka källadress, laddningslängd, avlastningssegmentlängd och ECN-bitar i en gång.

Mottagningsplatserna hämtas direkt från kärninterna poolens 2 KB-klass. 1 500 byters MTU plus protokollhuvud rymms exakt i ett block; poolblocken återvinns upprepade gånger mellan burstar och mottagningen genererar ingen heap-allokering i jämvikt. Platserna nollställs vid inläsning, så hela blockets kapacitet består av initialiserade byte – icke-blokerande batchmottagning kan lämna en rå-slice till kärnan utan oinitiserade läsningar.

Icke-blokerande och asynkrona delar samma batch-handtag; skillnaden ligger enbart i semantiken. `try_`-serien följer strikt regeln att endast `WouldBlock`/`EAGAIN` ger `None`, så reaktorn vilser aldrig vilseledas till att försöka igen vid ett verkligt fel; det asynkrona gränssnittet fortsätter hantera paus och väckning. Anroparen kan först töja och sedan vänta, vilket pressar antalet väckningar till samma storleksordning som antalet burstar.

Handtaget är linjärt. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` och `from_unbound` överlåter en unik ägare; `close` och `into_connected` tar värdet. Destructorn frigör via `sock_drop` synkront i anropstråden utan minnesallokering, medan ett explicit `close().await` väntar på drivrutinens asynkrona stängning och returnerar fel. Inga deskriptorer läcker via någon av de två vägarna.
