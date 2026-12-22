[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

La UDP-haŭto de hio. Sur la soĉeta fondaĵo de [hio_net](https://docs.rs/hio_net) kaj la datagrama ŝofa kontrakto de [hio_trait](https://docs.rs/hio_trait), ĝi ofertas porta-poola ligado, konektitaj soĉetoj, 64-paka maso-sendo kaj -ricevo, partigo- kaj kunsigo-ofldo-ŝangetuŝo, kaj senbloka rapida vojo sen kokoreina ŝaltado dum varma skurbo.

La datagrama stako havas du rapidecojn. La asinkrona interfaco suspendas la taskon kaj atendas, ĝis la kerno faras progreson, antaŭ ol vekĝi; la `try_`-serio sendas nur unu sistemonvokon kaj tuj revenas `None` kiam la soĉeto estas malplena. La samaj poŝtoj ofertas ambaŭ samtempe, do la reaktilo povas unue elsendi dekdaŭzenojn da `try_` por malpleni la vicoon kaj refoje nur vere malplena fali al asinkrona atendo.

## Ĉefaj trajtoj

- Konsekutivporda pordo: `UdpSock::bind_pool` ligas `cnt`-n da konsekutivaj pordoj. Kiam pordo `P` estas indikita, oni sekve ligas `P, P+1, …`; kiam pordo estas 0, unue ligas provizoran pordon, poste la per kernelo elektitaj pordoj plenigas la restantajn lokojn, do la pordoj en la pordo ĉiam restas konsekutivaj. Kiam pordoj estas eltiritaj aŭ iu loko malsukcesas, ĉiuj jam ligitaj soketoj sinkrone liberigiĝas; neniu deskriptoro restas.
- Poŝta prenpreno kaj truado: `UdpSock::from_std` rekte prenas jam ligitan standardan soĉeton, ne re-malfermante la priskribilon; la en la truado-fazo elektita porto kaj la kerna stato estas konservitaj nekŝange; `from_unbound` prenas poŝton ankoraŭ ne registritan. `connect` fiksas la defaŭltan kunulon, `into_connected` eldonas `ConnectedUdp` tenantan la saman poŝton, kiu stokas la kunulan adreson, do sekvaj sendoj kaj ricevoj plu ne transdonas adreson.
- Masoprocado per unu sistemonvoko: `UdpSendBatch` memoras ŝargojn kaj celadresojn en paroj, kun `BATCH_CAP` (64) kiel maksimumo; `UdpRecvBatch` pretigas por ĉiu loko skribeblan bufron kaj unu metadatumon. Ambaŭ respektive implementas la posedkontraktojn de `UdpBatch` kaj `UdpBatchMut`; dum la kerno tenas la ŝargon, la masokontenilo povas sekure reveni. La revenanta nombro estas la pakoj akceptitaj de la kerno, eble pli malgranda ol la vico; `drain_front` forigas tiun jam senditan prefikson, kaj poste oni povas daŭrigi sendi la reston; maso-sendo de malplena vico estas rifuzita per `EmptyBatch` kaj ne estas transdonita al la ŝofilo.
- Pooligitaj ricev- lokoj: `UdpRecvBatch::from_net_pool` pruntas el la enkerna `NetBufPool` blokojn de la `SizeClass::K2`-nivo (2 KB, unu etereca kadraro plus protokolaŝpuro); dum stabila skurbo nur poolblokoj estas re-prezitaj, sen plia allokado. Ĉiu loko estas nuligita unufoje dum ŝarĝo, do `try_recv_batch` povas sekure transdoni la tutan blokecon al la kerno.
- Ofldo-ŝangetuŝo: `set_gro` ŝaltas la ricev-kunigon; `gso_max_seg` raportas la maksimuman ŝargon per segmento (1 signifas nestutantan); `set_tos_ecn` metas la trafikklasejan byton portan la ECN-biton. Nestutaj platformoj akceptas la peton kaj konservas la originalan konduton; la vokanto ne bezonas sondi la platformon.
- Senbloka malplenigo: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` strikte nur revenas `None` ĉe `WouldBlock` aŭ `EAGAIN`; ĉiuj aliaj rezultoj (inklude hardajn erarojn) estas envolvitaj en `Some`, do la reaktilo ne konfuzas hardan eraron kun „momenta manko de datumoj" kaj ne ripetas. `send_gso` kaj `try_send_gso` rifuzas per `InvalidSegSize` kaj revenigas la bufron kiam la segmenta longo estas 0; unu `try_send_gso` kovras maksimume `BATCH_CAP` segmentojn; pli longaj bufratoj daŭriĝas laŭ la revenita bytnombro.

## Modula strukturo

- `src/lib.rs`: modulaj deklaroj kaj plata reeksporto ĉe la crate-rado.
- `src/error.rs`: fiask-branĉoj de `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` — kaj la konvertado al `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` kaj du masposedimplementoj.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, ferm-gardantoj kaj ĉiuj send-ricev-vojoj.
- `examples/udp_batch.rs`: plena demonstrado de 64-paka masa sendo, masa malplenigo kaj segmenta sendo.

## Uz-ekzemplo

La sekvanta plena, funkciuma ekzemplo korespondas al `examples/udp_batch.rs`:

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

## Dezajna fono

La traputemo de multipat-a aggregado dependas de du aferoj: kiom da datagramoj unu vekigo forprenas, kaj kiom unu sistemonvoko submetas. Pako-paka asinkrona send-ricevo sub varma skurbo kostas unu statmaŝinan vekigon per pako; la masa interfaco premas 64 datagramojn en unu sistemonvokon, kun aparatura segmentado (GSO de Linux, USO de Windows, `sendmsg_x` de macOS) kaj ricev-kunigo (GRO/URO/`recvmsg_x`), la bytojn portitaj per vekigo multiplikis.

La masokonteniloj do estas desegnitaj laŭ fiksa maksimumo. `BATCH_CAP` estas kompilada konstanto; la tablolongoj de ambaŭ konteniloj ne superas ĝin, do la skurbskalo estas limigata nur en unu loko. La send-maso metas ŝargojn kaj celadresojn en du paralelaj tabeloj, aliro per indekso sen salto inter strukturoj; la ricev-maso donas al ĉiu loko unu metadatumon, kiu en unu fojo alportas la fontadreson, ŝarĝlongon, oflda segmentlongon kaj la ECN-biton.

La ricev-lokoj rekte venas el la 2 KB-nivo de la enkerna poolo. La 1500-bitaj MTU plus protokolaŝpuro ĵuste eniras unu blokon; poolblokoj estas ripetataj re-prezita inter skurboj, kaj en stabila stato la ricevo ne produktas staletan allokadon. Lokoj estas nuligitaj dum ŝarĝo, do la tuta blokeco konsistas el jam initialigitaj bajtoj; senbloka masa ricevo povas transdoni krudajn tranĉaĵojn al la kerno sen neinitialigitaj legadoj.

Senbloka kaj asinkrona kompartas la saman maspoŝton; la diferenco estas nur semantika. La `try_`-serio strikte observas „nur `WouldBlock`/`EAGAIN` donas `None`", do la reaktilo ne estas misgvidata ripeti ĉe vera eraro; la asinkrona interfaco plu traktas suspendadon kaj vekadon. La vokanto povas unue malplenigi kaj poste atendi, premante la vekojn al la sama ordo kiel la skurboj.

La manĝeloj estas linearaj. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, kaj `from_unbound` transdonas unikan posedanton; `close` kaj `into_connected` prenas laŭ valoro; la faligo tra `sock_drop` sinkrone liberigas en la vokanta gisto sen iu ajn aloko, dum eksplica `close().await` atendos la asinkronan fermon de la ŝofilo kaj revenos eraron — neniu el la du vojoj lekumas deskriptorojn.
