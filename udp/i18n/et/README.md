[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio UDP kiht. Toetub [hio_net](https://docs.rs/hio_net) soketite baasplatvormile ja [hio_trait](https://docs.rs/hio_trait) datagrammi draiveri lepingule ning pakub portidepooli sidumist, ühendatud sokette, 64-pakilise massi saatmise ja vastuvõtmise, segmenteerimise ja ühendamise offloadi häälestust ning blokeerimatu kiirtee, mis ei lüita korrutiini kuumal plahvatusel.

Datagrammipilastril on kaks kiirust. Asünkroonne liides peatab ülesande, kuni tuum on saavutanud edenemist ja ärkabellib; `try_` seeria teeb vaid ühe süsteemikorra ja tagastab kohe `None`, kui sokett on tühi. Samad käskede settid pakuvad mõlemat: reaktor suudab esmalt viia mitu tohtut `try_` kordust järjest, tühjendades järjekorra, ja lülituda asünkroonsele ootel ainult siis, kui see on tõeliselt tühi.

## Põhiomadused

- Järjestikuste portide pool: `UdpSock::bind_pool` seob `cnt` järgi järjestikused pordid. Kui on määratud port `P`, seob see järjest `P, P+1, …`; kui pordiks on 0, seob see esmalt ajutise pordi ja seejärel järgmised pesad tuuma valitud pordist edasi, nii et pooli pordid on alati järjestikused. Kui pordid saavad otsa või mõne pesa sidumine ebaõnnestub, vabastatakse kõik juba seotud soklid sünkroonselt ega jäeta alles ühtki deskriptorit.
- Käski üleandmine ja lõuendi puurimine: `UdpSock::from_std` võtab otse üle juba sidunud standard-soketi, ei ava uuesti descriptorit; lõuendi puurimise etapis valitud port ja tuuma olek jäävad muutmata; `from_unbound` võtab üle registreerimata käsk. `connect` fikseerib vaikimisi vastase, `into_connected` annab üle sama käsi hoidva `ConnectedUdp`-objekti, mis salvestab vastase aadressi, nii et edasine saatmine ja vastuvõtt ei vaja aadressi edastamist.
- Ühe süsteemikorra massitöötlus: `UdpSendBatch` hoiab kaupa `BATCH_CAP` (64) limiidi piires koormuse ja sihi aadressi paaris, `UdpRecvBatch` valmistab iga pesa jaoks kirjutatava mäluvälja ja ühe metaandme. Mõlemad rakendavad vastavalt `UdpBatch` ja `UdpBatchMut` omanduse lepingut; kogu tuum hoiab koormust, massi konteineri võib turvaliselt tagasi saata. Tagasiantud arv on tuuma poolt vastu võetud pakikogu, mis võib olla väiksem kui järjekorra pikkus; `drain_front` eemaldab saadetud eesliide, võimaldades jätkata saama jäänud osa, tühe järjekorra massi saatmine tagastatakse `EmptyBatch`-iga, ilma et see edastaks draiverile.
- Poolitud vastuvõtu pesad: `UdpRecvBatch::from_net_pool` laenab tuuma siseasul `NetBufPool`-ist `SizeClass::K2` (2KB, üks Ethernet-kaadlus koos protokoli päistega) klassi blokke; stabiilsel plahvatusel taastatakse ainult pooli blokke ilma uute eraldusteta. Iga pesa nullitakse ühekordselt paigaldamisel, mistõttu `try_recv_batch` võib turvaliselt kogu bloki mahutu tuulele üle anda.
- Offloadi häälestamine: `set_gro` lülitab vastuvõtu ühendamist, `gso_max_seg` teatab ühe segmendi maksimaalse koormuse (1 tähendab, et toetamata), `set_tos_ecn` määrab ECN-biiti kandva liiklusklassi baidi. Toetamata platvormid võtavad taotluse vastu ja hoiavad esialgse käitumise; kõneleja ei pea platvormi tuvastama.
- Blokeerimatu tühjendamine: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` tagastavad rangelt ainult `None` korral `WouldBlock` või `EAGAIN`; kõik teised tulemused (ka tahad vead) pakitakse `Some`-sisesse, reaktor ei peeta tahet viga „temporaalselt andmete puudumise" ning ei kordu. `send_gso` ja `try_send_gso` tagavad segmendi pikkuse 0 korral `InvalidSegSize`-iga ning tagastavad mäluvälja; üks `try_send_gso` katseb maksimaalselt `BATCH_CAP` segmenti, pikemad mäluväljad jätkatakse saama vastavalt tagasiantud baidide arvule.

## Moduli struktuur

- `src/lib.rs`: moduli deklareerimine ja crate juurelame lame uuesti eksportimine.
- `src/error.rs`: `UdpError` viga-araudud `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` ning teisendus `std::io::Error`-iks.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` ning kaks massi omanduse rakendust.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, sulgemise kaitsja ja kõik saatmise-vastuvõtmise teed.
- `examples/udp_batch.rs`: 64-pakilise massi saatmise, massi tühjendamise ja segmenteeritud saatmise täielik demontre.

## Kasutuse näide

Allpool olev täielik käivitatav näide vastab `examples/udp_batch.rs`-ile:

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

## Disaini taust

Mitme tee agregatsiooni läbilaskevõime sõltub kahest asjast: kui palju datagrammi ühe ärkamise kohta kaasa viia ja kui palju ühe süsteemikorra kohta edasi anda. Pakk-kaupa asünkroonne saatmine ja vastuvõtt maksab kuumal plahvatusel iga pakki kohta ühe olekumootori ärkamise, massi liides surub 64 datagrammi ühe süsteemikorra sisse; koos riistvaraliste segmenteerimisega (Linux GSO, Windows USO, macOS `sendmsg_x`) ja vastuvõtu ühendamisega (GRO/URO/`recvmsg_x`) kasvab ühe ärkamise kohta edastatav baidide arv kordades.

Masi konteinerid on seetõttu disainitud fikseeritud limiidi järgi. `BATCH_CAP` on kompileerimisperioodi konstant, mõlema konteineri tabelede pikkused ei ületa seda, plahvatuse suurus on piiratud ainult ühes kohas. Saatmise mass hoiab koormuse ja sihi aadressi kahe paralleelset tabelisse, aadressi hääldatakse indeksist ilma et peaks ühelt struktuurilt teisele hüppama; vastuvõtu massiga on igale pesale ühendatud üks metaandme, allika aadress, koormuse pikkus, offloadi segmendi pikkus ja ECN-bitt kordagi tagasi antakse.

Vastuvõtu pesad tulevad otse tuuma siseasul pooli 2KB klassist. 1500 baidi MTU koos protokoli päistega mahtub täpselt ühte blokki, pooli blokke taastatakse plahvatuste vahel korduvalt; stabiilses olekus vastuvõtt ei tekita lahter eraldust. Pesad nullitakse paigaldamisel, kogu bloki mahut on seetõttu initialiseeritud baidid; blokeerimatu massi vastuvõtt võib tuulele anda palja lõigu ilma inicialiseerimata lugemiseta.

Blokeerimatu ja asünkroonne jagavad sama käskede setti, erinevus on ainult semantikas. `try_` seeria järgib rangelt reeglit „ainult `WouldBlock`/`EAGAIN` on `None`"; reaktor ei eksita tahet viga uuesti proovima. Asünkroonne liides jätkab peatamist ja ärkutamist. Kõneleja võib esmalt tühjendada ja seejärel oodata, surudes ärkumiste arvu plahvatuste arvuga samale suurusjärkule.

Käepide on lineaarne. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` ja `from_unbound` loovutavad ainuomaniku, `close` ja `into_connected` tarbivad selle väärtusena; hävitamine vabastab ressursi `sock_drop` kaudu kutsuvas lõimes sünkroonselt ja ilma mällu eraldamata. Ainult selgesõnaline `close().await` ootab draiveri asünkroonset sulgemist ja tagastab vea; kummalgi teel ei leki deskriptoreid.
