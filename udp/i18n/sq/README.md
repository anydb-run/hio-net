[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Shtresa UDP e hio. Mbi bazën e soketeve të [hio_net](https://docs.rs/hio_net) dhe marrëveshjen e driverit të datagramave të [hio_trait](https://docs.rs/hio_trait), ofron lidhjen e rezervuarit të porteve, soketa të lidhur, dërgim-marrje në parti prej 64 pakesh, optimizim të segmentimit dhe bashkimit offload, si dhe një shteg jo-blokokant të shpejtë që nuk ndërron koroutine gjatë prurjeve intensive.

Staki i datagramave ka dy shpejtësi. Interfasi asinkron suspendon detyrën dhe e zgjon kur bërthama para progreson; seriali `try_` lëshon vetëm një thirrje sistemi dhe kthen `None` menjëherë kur soketi është bosh. E njëjta koleksion dorezash ofron të dyja; reaktori mund të dërgojë dhjetëra `try_` me radhë për ta zbrazur radhën, duke u rikthyer në pritje asinkrone vetëm kur është realisht bosh.

## Karakteristika kryesore

- Pishina e porteve të njëpasnjëshme: `UdpSock::bind_pool` lidh porte të njëpasnjëshme sipas `cnt`. Kur specifikohet porta `P`, lidhen radhazi `P, P+1, …`; kur porta është 0, fillimisht lidhet një port i përkohshëm, pastaj, duke përdorur portin e zgjedhur nga kerneli, lidhen vendet pasuese, prandaj portet në pishinë janë gjithmonë të njëpasnjëshme. Kur mbarojnë portet ose dështon ndonjë vend, të gjitha socket-et e lidhura lirohen sinkronisht dhe nuk mbetet asnjë deskriptor.
- Marrja e dorezave dhe hapja e vrimës NAT: `UdpSock::from_std` merr direkt soketin standard të lidhur pa e ribërë deskriptorin; porti i zgjedhur në fazën e hapjes së vrimës dhe gjendja e bërthamës ruhen ashtu siç janë; `from_unbound` merr doreza që nuk janë regjistruar akoma. `connect` fik përballin e parazitet, `into_connected` dorëzon `ConnectedUdp` që mbart të njëjtën dorezë; ky e ruan adresën e përballit, kështu që dërgim-marrjet e mëvonshme nuk e kalojnë më adresën.
- Procesim i partis me një thirrje sistemi: `UdpSendBatch` ruaj çiftet e ngarkesës dhe adresave të destinacionit me kufi `BATCH_CAP` (64); `UdpRecvBatch` përgatet një buffer shkrues dhe një metadate për secilin vend. Të dytët zbatojnë marrëveshjet e pronësisë `UdpBatch` dhe `UdpBatchMut`; eni e partis mund të kthehet me siguri ndërsa bërthama mbart ngarkesën. Numri i kthyer është numri i pakethe të pranuara nga bërthama, i cili mund të jetë më i vogël se gjatësia e radhës; `drain_front` heq prefiksën e dërguar dhe vazhdon dërgimin e pjesës së mbetur, dërgimet e partis me radhë bosh refuzohen me `EmptyBatch` pa u kaluar te driveri.
- Vendet e marrjes me rezervuar: `UdpRecvBatch::from_net_pool` merr blloqe të kategoria `SizeClass::K2` (2KB, një kornizë Ethernet plus kryet e protokollit) nga `NetBufPool` e brendshme e bërthamës; gjatë prurjeve të qëndrueshme vetëm blloqet e rezervuarit riciklohen, pa alokim të ri. Secili vend zerohet një herë në ngarkim, kështu që `try_recv_batch` mund të dorëzojë me siguri kapacitetin e plotë të bllokut te bërthama.
- Optimizim offload: `set_gro` aktivizon/çaktivizon bashkimin e marrjes, `gso_max_seg` raporton ngarkesën maksimale për segment të vetëm (1 do të thotë jo-të mbështetur), `set_tos_ecn` configuron byte-in e klasës së trafikut që mbart bit-et ECN. Platformat që nuk e mbështetin pranojnë kërkesën dhe ruajnë sjelljen origjinale; thirrësi nuk ka nevojë të eksplorojë platformën.
- Zbrazje jo-blokokante: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` kthejnë `None` vetëm rreptësisht në `WouldBlock` ose `EAGAIN`; të gjitha rezultatet e tjera (përfshirë gabimet e forta) janë të inkapsuluara në `Some`, kështu që reaktori nuk do të marrë gabim të fortë për „të përkohshëm pa të dhëna" dhe të ripërsërisë. `send_gso` dhe `try_send_gso` refuzojnë me `InvalidSegSize` dhe kthejnë bufferin kur gjatësia e segmentit është 0; një `try_send_gso` mbulon maksimum `BATCH_CAP` segmente, bufferët më të gjatë vazhdojnë dërgimin sipas numrit të byte-ve të kthyer.

## Struktura e modulit

- `src/lib.rs`: Deklarime modulesh dhe re-eksporte të pjathme në rrënjën e crate.
- `src/error.rs`: Variantet e dështimit të `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` — dhe konversionet te `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` dhe dy zbatime të pronësisë së partis.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, ruajtësit e mbylljes dhe të gjitha shtegjet e dërgim-marrjes.
- `examples/udp_batch.rs`: Shfaqje e plotë e dërgimit në parti prej 64 pakesh, zbrazjes së partis dhe dërgimit të segmentuar.

## Shembuj përdorimi

Shembulli i plotë ekzekutues më poshtë korrespondon me `examples/udp_batch.rs`:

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

## Konteksti i dizajnit

Përjashtimi i agregimit multipath varet nga dy gjëra: sa datagrame mund të mbajë një zgjim dhe sa mund të dërgojë një thirrje sistemi. Dërgim-marrja asinkrone pakë për pakë gjatë prurjeve intensive paguan një zgjim të makinerisë së gjendjeve për çdo paketë; interfasi i partis shtyn 64 datagrame në një thirrje sistemi, dhe me segmentimin e harduerit (GSO në Linux, USO në Windows, `sendmsg_x` në macOS) dhe bashkimin e marrjes (GRO/URO/`recvmsg_x`), numri i byte-ve të lëvizur për çdo zgjim rritet shumëfish.

Enët e partis janë prandaj të dizajnuara me kufi të fiks. `BATCH_CAP` është konstante në kohën e kompilimit; gjatësia e tavolanëve të të dy enëve nuk e tejkalon atë, kështu që madhësia e prurjes konstrohet vetëm në një vend. Partia e dërgimit vendos ngarkesat dhe adresat e destinacionit në dy tabela paralele, adreson sipas indekosit, pa kërkuar kalim midis strukturave; partia e marrjes i cjon një metadate për secilin vend, duke kthyer adresën burim, gjatësinë e ngarkesës, gjatësinë e segmentit offload dhe bit-et ECN të gjitha njëherësh.

Vendet e marrjes vijnë direkt nga kategoria 2KB e rezervuarit të brendshëm të bërthamës. MTU-ja prej 1500 byte plus kryet e protokollit bilet saktësisht një bllok; blloqet e rezervuarit riciklohen ndërmjet prurjeve, kështu që marrja në gjendje të qëndrueshme nuk prodhon alokim stohi. Vendet zerohen në ngarkim, prandaj kapaciteti i plotë i bllokut përbëhet nga byte-e të inicializuara; marrja jo-blokokante në parti mund të dorëzojë një copë të palës te bërthama pa lexime të pa-inicializuara.

Jo-blokokantja dhe asinkronia pjesëtojnë të njëjtat doreza; dallimi është vetëm semantik. Seriali `try_` respekton rreptësisht „vetëm `WouldBlock`/`EAGAIN` kthen `None`", kështu që reaktori nuk mashrollohet të ripërsërisë kur has gabim real; interfasi asinkron vazhdon të mbahet përgjegjëse për suspendim dhe zgjim. Thirrësi mund të zbrazë së pari pastaj të presë, duke ulur numrin e zgjimeve në të njëjtën rend me numrin e prurjeve.

Dorezat janë lineare. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` dhe `from_unbound` dorëzojnë pronarin e vetëm, ndërsa `close` dhe `into_connected` e marrin dorezën sipas vlerës; destruktori, përmes `sock_drop`, e liron sinkronisht në fijen thirrëse pa asnjë alokim. Vetëm thirrja eksplicite `close().await` pret që drajveri ta mbyllë në mënyrë asinkrone dhe kthen gabimet; asnjëri nga dy shtigjet nuk shkakton rrjedhje deskriptorësh.
