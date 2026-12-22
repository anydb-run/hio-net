[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Qata UDP ya hio. Li ser bingeha socketên [hio_net](https://docs.rs/hio_net) û peyama deriwandina datagramên [hio_trait](https://docs.rs/hio_trait), girêdana koma pirtan, socketên girêdayî, şandin û werandina 64 pakê bi koma, rastkirina veguhastina parçebûn û hevkirinê, û rêya bilez a ne-blokker ji bo berêlêçûnên germ bê veguhandina ko-routine pêşkêş dike.

Du lez li stoka datagraman heye. Rûbeya asînxr karê asê dike, heta ku kornel pêşve bibe paşê wê dîsa dizive; rêza `try_` tena carekê daxwaza sîstemê dide, dema socket valî be jî di yekser `None` vedigere. Heman koma destgiran her duyan bi hev pêşkêş dike; reaktora dikare çend `try_` li pey hev bide heta rêzî vala bibe, tenê dema rastî valî bibe vegerê li wait-a asînxr.

## Taybetmendiyên bingehîn

- Poola portên bi awayî: `UdpSock::bind_pool` li gorî `cnt` portên bi awayî girê dide. Dema portê `P` hat diyarkirin, bi rêz girê dide `P, P+1, …`; dema port 0 be, pêşiyê yek portê demkî girê dide, paşê bi portê ku kernel hilbijartibû slotên paşê berdewam girê dide, ji ber vê yekê portên nav poolê her dem bi awayî ne. Dema port qediyan an yek ji slotan serkeftinê negihanda, hemû socketên hatî girêdan bi awayî sinkronî berdan ve, ne yek descriptor jî tê berhillîn.
- Girtina destgiran û şikandina dindê: `UdpSock::from_std` rasterast socketa standard a girtî digire, destnîşan nû ve naxerîne, pira ku di qonaxa şikandina dindê de hate hilbijartin û rewşa kornelê wekî xwe dimîne; `from_unbound` destgira nav-terxîbigir digire. `connect` dijbera bingehîn sabît dike, `into_connected` `ConnectedUdp` ya heman destgiran vedide; ya paşîn adresa dijberê hildigire, şandin û werandina paşê adr nadin.
- Kombûna bi carekê daxwaza sîstemê: `UdpSendBatch` li gorî `BATCH_CAP` (64) wekî sînor, bar û adresa armanc bi cot hildigire; `UdpRecvBatch` ji bo her qatê pirtêkeku nivîsbar û metadateyek amade dike. Her du ji bo `UdpBatch` û `UdpBatchMut` peyama xwedîtiyê bicih tînin, dema kornel barê hildigire, koma-dar bi ewlehî vedigere. Hejmara ku vedigere hejmara pakên ku kornel qebûl kir e, dibe kêmtir ji dirêjahiya rêzî; `drain_front` piştgirîya ku hate şandinê vedigire û beşa mayî dikare were şandin, şandina komî li ser rêzî valî bi `EmptyBatch` tê radostkirin û nadeve deriwander.
- Qatên werandinê yên koma: `UdpRecvBatch::from_net_pool` ji `NetBufPool` a hundirîn `SizeClass::K2` (2KB, frame-ek Ethernet bi sereka protokolê) blokekê dixe; di berêlêçûnên aram de tena bloka koma vedigere, nû nayê parvekirin. Her qat di dema barkirinê de carekê sifir dibe, ji ber vê `try_recv_batch` dikare bi ewlehî hemû qebareya blokê bide kornel.
- Rastkirina veguhastinê: `set_gro` hevkirina werandinê vedigire/an ve dibe, `gso_max_seg` herî mezin barê parçeya yekane raporkirî dike (1 nîşandana ne-piştgirî ye), `set_tos_ecn` beşa qatê herikînê ya ku berta ECN hildigire diyar dike. Platformên ku ne-piştgir dike daxwazê qebûl dike û tevgera berê diparêze, xweşeker nabe platformê biniqûşe.
- Valakirina ne-blokker: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` bi qanûnî tenê di `WouldBlock` an `EAGAIN` de `None` vedigerin; encamên din (tê de xeletiya hişk) hemû di nav `Some` de têne pakkirin, reaktora dibe ku xeleta hişk wekî "dema niha daneyê tune ye" negihîne û dîsa nehewle. `send_gso` û `try_send_gso` dema dirêjahiya parçe 0 be bi `InvalidSegSize` radost dike û buffer vedigere; `try_send_gso` yeke bi her awayî herî zêde `BATCH_CAP` parçe dorpêç dike, bufferên dirêjtir li gorî hejmara byteyên ku vedîtişin têne domandin.

## Pêkhateya modulê

- `src/lib.rs`: Rênîşana modulê û nû-berdana şûst a ji kokê crate.
- `src/error.rs`: Beşên bêseriya `UdpError` wekî `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, û veguherandina bo `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` û du pêkanînên xwedîtiya komî.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, parastina girtinê û hemû rêyên şandin û werandinê.
- `examples/udp_batch.rs`: Nîşanderkî temam a şandina komî ya 64 pakê, valakirina komî û şandina parçeyî.

## Mînak bikaranînê

Mînaka temam a ku dikare were kirîn li jêr, têkiliya `examples/udp_batch.rs` heye:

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

## Paşxaneya sêwirandinê

Lezgahiyê yekbûna gelek-rê di du tiyan de girêdayî ye: di yek jiyanê de çend datagram tên gihandin û di yek daxwaza sîstemê de çê têne pêşkêşkirin. Şandin û werandina asînxr pak bi pak di berêlêçûnên germ de ji her pakê yek jiyanê makîneya rewşê dixwaze; rûbeya komî 64 datagram di yek daxwaza sîstemê de têne pakkirin, bi hevkiriya parçebûna hardware (GSO ya Linux, USO ya Windows, `sendmsg_x` ya macOS) û hevkirina werandinê (GRO/URO/`recvmsg_x`), hejmara byteyên ku ji her jiyanê tên veguhastin caran zêde dibe.

Koma-dar ji ber vê yekê li gorî sînora sabît hate sêwirandin. `BATCH_CAP` sabîta dema karmendkirinê ye, dirêjahiya tabloya her du koman ji wê zêdetir nabe, pîşeya berêlêçûnê tenê di yek cihê de sînorkirî ye. Koma şandinê bar û adresa armanc di du tabloyên paralel de dihundirîne, adr li gorî nîşanker tê bigirtin, veguherandin di navbera strukturê de hewce nabe; koma werandinê ji bo her qatê metadateyekê dide, adresa çavkanî, dirêjahiya bar, dirêjahiya parçeya veguhastinê û berta ECN bi carekê vedigerin.

Qatên werandinê rasterast ji koma hundirîn a qatê 2KB tên girtin. MTU ya 1500 byte bi sereka protokolê tam dike nav yek blok; bloka koma di navbera berêlêçûnan de dîsa tê veberdan, di rewşa aram de werandin parvekirina heap-ê naxerîne. Qat di dema barkirinê de sifir dibe, ji ber vê hemû qebareya blokê byteyên înxter-şîkirî ne; werandina komî ya ne-blokker dikare slice-a xav bide kornel bê xwendina ne-înxter-şîkirî.

Ne-blokker û asînxr heman koma destgiran parve dikin, cûdahî tena di wateyê de ye. Rêza `try_` bi qanûnî navdî "tenê `WouldBlock`/`EAGAIN` dibe `None`"; dema reaktor xeleka rastî dibîne nayê gûrêkirin ku biceribe dîsa; rûbeya asînxr bikişandin û jiyan berdewandî. Xweşeker dikare pêşî vala bike paşê bistişave, hejmara jiyanê bimeşîne heta hejmara berêlêçûnan.

Hendek lineer in. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` xwediyetî ya yekane berdin destê bikêr; `close` û `into_connected` bi nirx digirin; destructor bi rêya `sock_drop` di threada bixwîner de bêyî belavkirin bi awayî sinkronî berdidin, tenê `close().await` a diyar xerabûnê driver ji bo girtina asînkrîn dike û xatê dide vegerandin, tu rêyek ji xêrbûna descriptor wê nîne.
