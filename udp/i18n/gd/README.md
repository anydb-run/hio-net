[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

An ìre UDP de hio. Air bunait sockaid [hio_net](https://docs.rs/hio_net) agus conradh-treasdata datagram [hio_trait](https://docs.rs/hio_trait), a' toirt ceangal pool puirt, sockaid cheangailte, seata 64 pacaidean airson cur is gabhail, oirreadh roinneadh is cuingeach, agus sruth luath neo-bhlocach gun atharrachadh co-fhàs aig àm spruill teth.

Tha dà luath ag am stac-dhatagram. Tha an eadar-aghaidh asionach a' seacadh an tasg gus am bi an nùclas a' cur air bhog; na seirbheisean `try_` a' dèanamh aon ghairm siostaim a-mhàin, a' till `None` sa bhad nuair a tha an sockaid falach. Tha an aon làmhse a' toirt an dà phàirt; faodaidh am reactar a bhith a' cur suas deichean de `try_` gus an ciùb a dhèanamh falamh, agus a' tilleadh gu feitheamh asionach nuair nach eil dad ann.

## Prìomh fheartan

- Poil phortan leantainneach: ceanglaicheas `UdpSock::bind_pool` portan leantainneach a rèir `cnt`. Nuair a thèid port `P` a shònrachadh, ceangail `P, P+1, …` gu òrd; nuair a tha an port 0, ceangail port eadar-amail an toiseach, an uair sin le port a thaghas an kernel, lean air ceangal nan sloinn a leanas, agus mar sin bidh portan na phoil an-còrdach gu seasmhach. Nuair a thathar a' cur às do phortan no nuair a theip air sloinne sam bith, fuasgail gu h-eadar-ghnìomhach a h-uile soket air a ceangal, gun dhescriptear air fhàgail.
- Gabhail làmhse is tuill: Tha `UdpSock::from_std` a' gabhail ris an sockaid stannardach ceangailte dìreach, gun a bhith a' fosgladh an tuairsaire a-rithist; thathar a' cumail pòirt a thaghadh aig an ìre tuill agus staid an nùclais mar a th' orra; tha `from_unbound` a' gabhail làmhse nach eil air a chlàradh fhathast. Tha `connect` a' pinn a' chom-pàirtiche àbhaist, `into_connected` a' cur a-mach `ConnectedUdp` a bha e a' cumail an aon làmhse, a' glèidheadh seòladh a' chom-pàirtiche, agus mar sin chan eil e riatanach seòladh a chur aig cur is gabhail a leanas.
- Seata le aon ghairm siostaim: Tha `UdpSendBatch` a' glèidheadh càrr agus seòladh-targaid ann an paidhir a-rèir `BATCH_CAP` (64) mar uachdar; tha `UdpRecvBatch` a' deiseachadh bufair sgrìobhailte agus meata-dhàta aon airson gach slat. Tha gach aon a' cur an cèill conradh-seilbh `UdpBatch` agus `UdpBatchMut` fa leth; faodaidh an soitheach seata a thilleadh gu sàbhailte fhad 's a tha an nùclas a' cumail a' chra. 'S e an àireamh a thilleas na pacaidean a ghabh an nùclas, 's e dh'fhaodadh a bhith nas lugha na fadaid a' chiùb; faodaidh `drain_front` an ro-ràin a chaidh a chur a dhiùrraich, agus an uair sin cur a bharrachd; cur seata fhalamh air a chur a-mach le `EmptyBatch` gun a bhith a' cur a-nuas chun an draibhear.
- Slatan gabhail le pool: Tha `UdpRecvBatch::from_net_pool` a' faigh `SizeClass::K2` (2KB, frèam Ethernet aon le cinn protocol) bho `NetBufPool` a-staigh a' nùclais; fo spruill chunbhalach, thathar dìreach a' tilleadh blocaichean a' phool, gun a bhith a' geàrradh a-rithist. Tha gach slat air a chur fhalach aon turas nuair a thathar a' lìonadh, agus mar sin faodaidh `try_recv_batch` a chur gu sàbhailte an uachdar iomlan don nùclas.
- Gathadh oirreadh: Tha `set_gro` a' toirt air falbh no a' cur an gnìomh cuingeach gabhail; tha `gso_max_seg` a' toirt aithisg air càrr as motha aon segment (1 a' ciallachadh nach eil taic aige); tha `set_tos_ecn` a' cur an ìre chlas tràfag a bheireas bit ECN. Gabhaidh clàran nach eil a' toirt taic don iarrtas agus a' cumail an eileamaid thùsail; chan eil e agad a' sireadh a' chlàir.
- Falamhachadh neo-bhlocach: Tha `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` a' till `None` a-mhàin nuair a tha `WouldBlock` no `EAGAIN` ann; tha gach toradh eile (le earrach teann) air a phacaid ann an `Some`, chan eil am reactar a' gabhail earrach teann mar "gun dàta airson ùine" gus a chur an dàrna turas. Tha `send_gso` is `try_send_gso` a' cur a-mach `InvalidSegSize` nuair a tha fadaid a' segment 0 agus a' tilleadh a' bhufair; chan eil aon `try_send_gso` a' còmhdach barrachd na `BATCH_CAP` segments, agus thèid bufair nas fhaide a chur a-rèir na àireamh bhait a thilleas.

## Structar nan moduilean

- `src/lib.rs`: Declaraidean moduilean agus ath-eananan sreathach bunait a' chrait.
- `src/error.rs`: Bannachdan teagamh `UdpError` - `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` - agus tionndadh gu `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` agus dà chur an cèill seilbh seata.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, dìon cùlaidh agus gach slighe cur is gabhail.
- `examples/udp_batch.rs`: Sealladh-iomlan air seata 64 pacaidean airson cur, falamhachadh seata, agus cur segment.

## Eiseimpleadan cleachdaidh

'S e eisimpleir iomlan a thèid a ruith a leanas co-ionann ri `examples/udp_batch.rs`:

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

## Cùl-raon dealbhaidh

Tha tursanail cruinneachaidh ioma-shlighe an urra ri dà phàirt: cia mheud datagram a bheir aon chur air bhog, agus cia mheud a bheir aon ghairm siostaim. Fo spruill teth, tha cur is gabhail asionach paca-de-phaca a' pàigheadh cur air bhog staid-mheacanair paca air paca; tha eadar-aghaidhean seata a' cur 64 datagram a-steach aon ghairm siostaim, còmhla ri roinneadh cabadaireachd (GSO air Linux, USO air Windows, `sendmsg_x` air macOS) is cuingeach gabhail (GRO/URO/`recvmsg_x`), agus bidh bit air bit a ghluasad le cur air bhog a' dùblachadh.

Mar sin tha soitheach seata air an dealbhadh le uachdar stèidhichte. 'S e `BATCH_CAP` cunbhalant àm-litreachaidh, chan eil fadaid nan dà thaobh a' bith nas àirde na; tha meud spruill air a chur an crìoch aig aon àite. Tha seata cur a' cur càrr agus seòladh-targaid ann an dà shreath pharaillean, a' faighinn seòladh a-rèir innleag, gun a bhith a' leum eadar structaran; bidh seata gabhail a' toirt meata-dhàta aon do gach slat, tùs-seòladh, fadaid chra, fadaid segment oirreadh is bit ECN uile air am till aon turas.

Tha slatan gabhail a' tighinn dìrect bho `NetBufPool` a-staigh a' nùclais, slat 2KB. Tha MTU 1500 bait le cenn protocol a' dol gu dìreach a-steach aon bhloc; bidh blocaichean a' phool a' tilleadh eadar spruill; fo staid chunbhalach, chan eil gabhail a' dèanamh geàrradh cruinne. Tha slatan air an cur fhalach nuair a thathar a' lìonadh; mar sin tha an uachdar iomalan nan bait air an deiseachadh; faodaidh gabhail seata neo-bhlocach a chur slabhraidh saor don nùclas gun a bhith a' leughadh gun deiseachadh.

Tha neo-bhlocach is asionach a' roinn an aon làmhse seata; chan eil an eadar-dhealachadh ach ann an semantig. Tha na seirbheisean `try_` a' leantainn gu teann "chan eil `None` ach `WouldBlock`/`EAGAIN`"; chan eil am reactar ga chur air falbh le mearachd fhìor; tha an eadar-aghaidh asionach a' cumail a' chumhachd a bhith a' seacadh is a' cur air bhog. Faodaidh an gairmiche a bhith a' falamhachadh an toiseach agus an uair sin a' feitheamh, a' bruthadh àireamh nan cur air bhog gu òrdugh an aon ris àireamh nan spruill.

Tha na làimhs sreathach. Bheir `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` an tiugh aonach a-mach; gheibh `close` is `into_connected` a rèir luach; bidh an dearbhachadh tro `sock_drop` a' fuasgladh gu h-eadar-ghnìomhach, gun sònrachadh, air an t-snàithlean gairm, agus 's e `close().await` soilleir a bhios a' feitheamh air an draibhear a dhrùidheadh gu neo-eadar-ghnìomhach agus ceàrr a thilleadh; chan eil dà shlighe a' caitheamh dhescriptear.
