[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Tabaka la UDP la hio. Linajenga juu ya msingi wa sokiti wa [hio_net](https://docs.rs/hio_net) na mkataba wa mteja wa datagramu wa [hio_trait](https://docs.rs/hio_trait), likitoa uunganishaji wa puli ya mawindo, soketi zilizounganishwa, kutuma na kupokea kwa kikundi cha vitufe 64, usawazishaji wa utawanyaji na mgusanyiko wa offload, na njia ya haraka isiyo na kubana isiyobadilisha koorine wakati wa mafuruko ya joto.

Stack ya datagramu ina kasi mbili. Kikamari cha async hukamua majukumu, kuitabiri mpaka kernel iwe na maendeleo kisha iwashe; mfululuo wa `try_` unatuma system call mara moja tu, na ukisoketi iwe tete unarudisha `None` papale. Seti moja ya vikamari hutoa vitu viwili hivi wakati mmoja — reactor inaweza kutuma `try_` kadiri ya maeneo ili kuondoa queue, na kutorudi kwa kutazama async isipokuwa queue iwe tute kabisa.

## Sifa Muhimu

- Pula ya porti mfululizo: `UdpSock::bind_pool` inabandisha porti mfululizo kulingana na `cnt`. Porti `P` ipangiwa, inabandisha `P, P+1, …` kwa mpangilio; porti ikiwa ni 0, kwanza inabandisha porti ya muda, kisha inatumia porti iliyo chaguliwa na kiini kubandisha nafasi zifuatazo, hivyo porti ndani ya pula hubaki mfululizo. Porti zikiisha au nafasi yoyote ikihatarisha, soseki zote zilizobandishwa zinatolewa kwa ushirikiano, hakuna descriptor inayobaki.
- Kuchukua kikamari na NAT hole punching: `UdpSock::from_std` huchukua soketi za kawaida zilizounganishwa moja kwa moja, haziufungii descriptor tena, mawindo yaliyochaguliwa katika awamu ya hole punching na hali ya kernel yanabaki kama yaliyo; `from_unbound` huchukua vikamari ambavyo bado hazijabujiliwa. `connect` hufaa mwingiliano wa chaguo-msingi, `into_connected` hutoa `ConnectedUdp` inayoshika kikamari kilemo, ambayo huhifadhi mwingiliano wa mwingiliano, na matumizi ya kutuma na kupokea hayajaiwahi mwingiliano tena.
- Usambazaji wa system call mara moja: `UdpSendBatch` huhifadhi beba na mwingiliano wa mwingiliano kama jozi kwa kifani cha `BATCH_CAP` (64), `UdpRecvBatch` hufaa block ya kuandika na metadata kwa kila nafasi. Viwili hivi vinakamilisha mkataba wa umiliki wa `UdpBatch` na `UdpBatchMut` mtawalia, container ya batch inaweza kurudi kwa usalama wakati kernel inashika beba. Idadi inayorudi ni anguru za vitufe ziliyokubaliwa na kernel, inaweza kuwa chini ya urefu wa queue; `drain_front` hutoa mfululuzi wa mbele uliotumwa kisha unaweza kuendelea kutuma sehemu zilizobaki, uthibitisho wa batch wa queue tete hurudishwa kwa `EmptyBatch` na hupitia driver.
- Nafasi za kupokea zilizopuliwa: `UdpRecvBatch::from_net_pool` huchukua block ya `SizeClass::K2` (2KB, frame ya Ethernet moja na protocol headers) kutoka `NetBufPool` ya ndani ya kernel, katika mafuruko ya utulivu inasubiri tu blocks ya puli, haiandishi tena. Kila nafasi hufuliwa mara moja wakati wa kuweka, hivyo `try_recv_batch` inaweza kuwa salama kuwapa kernel uwezo wote wa block.
- Usawazishaji wa offload: `set_gro` inawasha kupokea kwa mgusanyiko, `gso_max_seg` inaripoti beba ya kikubwa cha segment moja (1 ni kuwa haipatikani), `set_tos_ecn` huweka baite ya TOS inayobeba ECN. Platform zisizozungumza zinakubali ombi na kubadilisha tabia ya awali, mtumiaji hahitaji kuthubiria platform.
- Kusafisha isiyo na kubana: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` hurudisha `None` wakati wa `WouldBlock` au `EAGAIN` tu, matokeo yote mengine (pamoja na makosa makali) yanajengwa ndani ya `Some`, reactor haitamani kosa kali kama "hakuna data kwa sasa" na kurudia. `send_gso` na `try_send_gso` hurudia kwa `InvalidSegSize` na kurudisha buffer ukirefu wa segment ni 0; `try_send_gso` moja hufichua segment `BATCH_CAP` tu, buffer ndefu zaidi huendelea kutumwa kwa idadi ya byeti zilizoangaziwa.

## Muundo wa Moduli

- `src/lib.rs`: maelezo ya moduli na flat re-export ya crate route.
- `src/error.rs`: sehemu za kushindwa za `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, pamoja na mabadiliko hadi `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` na usaidizi mbili wa umiliki wa batch.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, mlinzi wa kufunga na njia zote za kutuma na kupokea.
- `examples/udp_batch.rs`: maelezo kamili ya kutuma batch ya vitufe 64, batch drain na kutuma kwa segments.

## Mfano wa Matumizi

Mfano kamili wa kutekelezwa hapa unalingana na `examples/udp_batch.rs`:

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

## Mazingira ya Muundo

Kasi ya kupanga njia nyingi inategemea vitu viwili: datagramu ngapi inaweza kubebwa kwa awamu moja ya kupiga, na ngapi inaweza kutumwa kwa system call moja. Kutuma na kupokea kwa vitufe kila moja kwa async katika mafuruko ya joto hutoa wakati wa koorine kwa kila datagramu; kikamari cha batch kinapiga datagramu 64 ndani ya system call moja, pamoja na segmentation ya hardware (GSO ya Linux, USO ya Windows, `sendmsg_x` ya macOS) na mgusanyiko wa kupokea (GRO/URO/`recvmsg_x`), namba ya byeti inazobebwa kwa kila awamu ya kupiga inazidishwa mara nyingi.

Hivyo containers ya batch zimeundwa kwa kifani kimoja cha msingi. `BATCH_CAP` ni konstant ya wakati wa kugusanyisha, urefu wa tables za containers zote mbili hukidhi kufikia kifani hicho, ukubwa wa mafuruko hulinganishwa sehemu moja tu. Send batch hushika beba na mwingiliano wa mwingiliano kwenye tables mbili za parallel, inachukua mwingiliano kwa index, haihitaji kushona kati ya structures; receive batch hushika metadata moja kwa kila nafasi, mwingiliano wa asili, urefu wa beba, segment ya offload na ECN bits zinarudiwa mara moja.

Nafasi za kupokea zinakuwa moja kwa moja kutoka kwa 2KB tier ya puli ya ndani ya kernel. MTU ya 1500 bytes na protocol headers inawekwa kama block moja tu, blocks ya puli husubiri kati ya mafuruko, katika hali ya utulivu kupokea hakuzitengenezi heap. Nafasi hufuliwa wakati wa kuweka, hivyo uwezo wote wa block ni byeti zilizowekwa, kupokea batch isiyo na kubana inaweza kumwambia kernel raw slice bila kusoma lisilowekwa.

Isiyo na kubana na async zinaendelea na seti iile ya vikamari, tofauti ni kwa maana tu. Mfululuo wa `try_` hufuata kwa uaminifu "tu `WouldBlock`/`EAGAIN` ni `None`", reactor haikubadilishwi wakati wa kosa halisi; kikamari cha async linaweza kuendelea kuhudumu kuamua na kupiga. Mtumiaji anaweza kwanza kufuta queue kisha kutorudi, kushusha idadi ya kupiga kulingana na idadi ya mafuruko.

Henda ni ya mstari. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` zinamwpatia umiliki mmoja tu; `close` na `into_connected` zinachukua kwa thamani; kufutwa kupitia `sock_drop` kwenye thiredu iliyoitisha kinafuta kwa ushirikiano bila ugawaji wowote, `close().await` kwa wazi husubiri driva ifute kwa asinkroni na kurudi kosa, njia zote mbili hazijepesi descriptor.
