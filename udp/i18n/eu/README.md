[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio-aren UDP gerua. [hio_net](https://docs.rs/hio_net)ren sokete-oinarriz eta [hio_trait](https://docs.rs/hio_trait)ren datagrama-gidaren kontratuz oinarrituta, honako hauek eskaintzen ditu: portu-pilotaren lotura, konektatutako sokoak, 64 paketeen taldeka bidetu-jaso, segmentazio- eta agregazio-offload doikuntza, eta burst gogorretan korilina truka gabe doan ez-blokeanteko bide azkarra.

Datagrama-pila bi abiadatan doa. Asinkrono-interfazeak zereginak gelditzen ditu, nukleoa aurrera egiten duen arte piztea zain; `try_` serieak sistemak deitu bakarra egiten du, eta soketea hutsik dagoenean berehala `None` itzultzen du. Kontu berdinak biak eskaintzen ditu aldi berean: erreaktoreak `try_` deia hamaika jarraian eman ditzake koadroa husteko, benetan hutsik dagoenean bakarrik asinkrono-zainean erortzen da.

## Ezaugarri nagusiak

- Ataka jarraituen multzoa: `UdpSock::bind_pool`-ek `cnt` parametroaren arabera ataka jarraituak lotzen ditu. `P` ataka zehazten denean, `P, P+1, …` lotzen ditu ordenan; ataka 0 denean, lehenik aldi baterako ataka bat lotzen du eta, ondoren, nukleoak aukeratutako atakatik abiatuta gainerako zirrikituak lotzen ditu, horrela multzoko atakak beti jarraituak izan daitezen. Atakak agortzen badira edo edozein zirrikituk huts egiten badu, jada lotutako socket guztiak sinkronikoki askatzen dira, deskriptorerik utzi gabe.
- Kontu hartzea eta zulo-hartzea: `UdpSock::from_std` estandareko sokete lotua zuzenean hartzen du, deskriborea ez du berriro zabaltzen, zulo-fasean hautatutako portuak eta nukleoko egoera jatorriz moduan mantentzen dira; `from_unbound` izenapetu gabeko kontuak hartzen ditu. `connect` lehenetsitako kontrako aldea finkatzen du, `into_connected` kontu berebera duen `ConnectedUdp` ematen du, honek kontrako aldearen helbidea gordetzen du, ondoko bidetu-jasotan ez da helbiderik pasatzen.
- Sistemak deitu bakarreko talde-prozesaketa: `UdpSendBatch` `BATCH_CAP` (64) muga gisa kargaren eta helmuga-helbidearen bikoteak gordetzen ditu, `UdpRecvBatch` slotu bakoitzeko idazteko buffer bat eta metadatu bat prestatzen ditu. Biak `UdpBatch` eta `UdpBatchMut` jabetza-kontratuak betetzen dituzte, nukleoak karga mantentzen duen bitartean talde-kontainerak segurutzaz itzuli daiteke. Itzultzen den kopurua nukleoak onartutako pakete kopurua da, koadroaren luzeraren gaineko edo azpitikoa izan daiteke; `drain_front` bidalitako aurrea kendu eta gainerakoa bidetzen jarraitzeko erabil daiteke, koadro hutsen talde-bideta `EmptyBatch` errefusio bidez errefusatu eta gidariari pasatzen ez da.
- Pilotatutako jaso-slotuak: `UdpRecvBatch::from_net_pool` nuklo-`NetBufPool`-etik `SizeClass::K2` (2KB, ethernet-marka bat eta protokolo-izenburuak) tamainako blokeak mailegatan dituzte, burst egonkorretan pilotako blokeak berreskuratu besterik ez, ez da gehiago alokatzen. Slotu bakoitzak kargatzean behin zerotzen da, `try_recv_batch` beraz bloke osoaren gaitasuna nukleoari segurutzaz eman dezake.
- Offload doikuntza: `set_gro` jaso-agregazioa pizten edo itzten du, `gso_max_seg` segmentu bakoitzeko karga handiena txertatzen du (1 ez dena esan nahi), `set_tos_ecn` ECN bitak dituen trafi-klase byte-a ezartzen du. Ez oinarritutako plataformek eskaera onartzen dute eta jatorrizko portaera mantentzen dute, deitu-egileak platforma detektatzeko beharrik ez du.
- Ez-blokeante-hustura: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` `WouldBlock` edo `EAGAIN`-en kasuan bakarrik itzultzen dute `None`, gainerako emaitzak (erratak zuriak barne) `Some`-n bilduta daude, erreaktorea ezin du errata zuriak «denbora-txiketan datu ez daudela» bezala interpretatu eta saio berriak egiten saiatu. `send_gso` eta `try_send_gso` segmentu-luzera 0 denean `InvalidSegSize`-z errefusatu eta buffera itzultzen dute; `try_send_gso` bat `BATCH_CAP` segmentu gehienez estaltzen ditu, luzeagoen bufferak itzultzen diren byte kopuruarekin jarraitzeko aukera dute.

## Moduluen egitura

- `src/lib.rs`: moduluen adierazpenak eta crate-erootako berbiak karpatez.
- `src/error.rs`: `UdpError` huts-egiteko adarrak `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, eta `std::io::Error`-ra konbentsioak.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` eta bi talde-jabetza inplementazioak.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, itxiera-gordea eta bidetu-jaso bide guztiak.
- `examples/udp_batch.rs`: 64 paketen talde-bideta, talde-hustura eta segmentatu-bideta demo osatuak.

## Erabilera-adibidea

Hurrengo adibide osatua eta burutzen duena `examples/udp_batch.rs`-i dagokio:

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

## Diseinu-testigunea

Bide anitzak batzeko trafia bi gaiketan oinarritzen da: pizte batean zenbat datagrama eraman daitezkeen, eta sistemak deitu batean zenbat komit daitezkeen. Pakete asinkrono bideta-jasotek burst gogorretan pakete bakoitzeko egoera-makina pizte bat ordaintzen dute, talde-interfazeek 64 datagrama sistemak deitu batean sartzeko, eta hardware-segmentazioa (Linux GSO, Windows USO, macOS `sendmsg_x`) eta jaso-agregazioa (GRO/URO/`recvmsg_x`) laguntzarekin, pizte bakoitzeko eramanen byte kopurua bikoizten da.

Talde-kontainerak beraz muga finkoaren arabera diseinatuak daude. `BATCH_CAP` konpilazio-dun konstantea da, bi kontaineren taula-luzera ez da horren gainetik, burst tamaina leku batean mugatuta dago. Bideta-taldak karga eta helmuga-helbidea bi taula paraleloan jartzen ditu, indizez helbidea hartzen du, egitura artean jauzirik gabe; jaso-taldak slotu bakoitzari metadatu bat ematen dio, jatorri-helbidea, karga-luzera, offload segmentu-luzera eta ECN bitak dena batera itzultzen dira.

Jaso-slotuak zuzenean nuklo-pilotako 2KB mailatik datoz. 1500 byte MTU protokolo-izenburuekin batez-bate bloke batean sartzen da, pilotako blokeak burst artean berreskuratzen dira, egoera egonkorrean jasoak ez du pila-aloikurarik sortzen. Slotuak kargatzean zerotzen dira, bloke osoa beraz byte inizializatuekin, ez-blokeante talde-jangoa nukleoari zaku gordin eman dezake irakurketa inizializatu gabeke gabe.

Ez-blokeantea eta asinkronoa ezaugarri-talde berberak partekatzen dituzte, ezberdintasuna semantikan besterik ez. `try_` serieak zorrozki «izan `WouldBlock`/`EAGAIN` bakarrik emaitza `None`» jarraitzen du, erreaktorea errata benakinen aurka saio berrietan irrikiten ez du; asinkrono interfazeak geldiaraztea eta piztea jarraitzen du. Deitu-egileak lehenik hustu eta gero zain izan daiteke, pizte kopurua burst kopuruaren maila berean mantenduz.

Heldulekuak linealak dira. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` eta `from_unbound` funtzioek jabe bakarra ematen dute; `close` eta `into_connected` funtzioek, berriz, balioz hartzen dute. Suntsitzean, `sock_drop` bidez, deitzailearen harian sinkronikoki askatzen da, esleipenik egin gabe. `close().await` deia esplizituki egiten denean bakarrik itxaroten du gidariaren itxiera asinkronoaren amaiera eta itzultzen ditu erroreak; bi bideek deskriptoreen ihesa saihesten dute.
