[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Haen UDP hio. Ar sail sgosod [hio_net](https://docs.rs/hio_net) a chytgundeb arweinydd datagram [hio_trait](https://docs.rs/hio_trait), mae'n darparu rhwymo pwll porthau, sgosod cysylltiedig, derbyn a gorffen mewn batri o 64 pecyn, addasu daddasgu rhannu a chyd-uni, a llwybr cyflym anghyswrdol heb newid cyd-llinell mewn gwrthdarllyn poeth.

Mae gan y stac datagram ddau gyflymder. Mae'r rhyngwyneb anweithredol yn gorssod y dasg ac yn ei hwyby yn unig pan fo cynnydd gan y craidd; nid yw'r gyfres `try_` ond yn gwneud un alwad system, gan dychwelyd `None` yn syth pan fo'r sgosod yn wag. Mae'r un set deyniau yn darparu'r ddau gyda'i gilydd; gellir i'r reactwr gynta anfon dwsinau o `try_` yn olynol i waddo'r côl, ac yn unig pan fo'n wirionedd yn wag y mae'n troi'n ôl at aros anweithredol.

## Nodweddau craidd

- Pwll porthau cyfolyngus: mae `UdpSock::bind_pool` yn cysylltu porthau cyfolyngus yn ôl `cnt`. Wrth benodi porth `P`, cysylltir `P, P+1, …` yn dilynol; pan fo'r porth yn 0, cysylltir porth dros dro yn gyntaf, yna defnyddir y porth a ddewisodd yr acryn i barhau cysylltu'r sleoau nesaf, felly mae porthau'r pwll bob amser yn gyfolyngus. Pan fo porthau wedi eu defnydo neu pan wrth unrhyw sleoaf, rheddir pob sgeti cysylltiedig yn gydamserol, heb adael disgrifwr.
- Cymryd dein a phwerddu: mae `UdpSock::from_std` yn cymryd dalian sgosod safonol a rhywmodd yn uniongyrchol, heb ailagor y disgrifwr; cadw porth a ddewiswyd yn y cam pwerddu a sefyllfa'r craidd yn ddi-chwist; mae `from_unbound` yn cymryd dein heb ei gofrestru eto. Mae `connect` yn sefydlogi'r gymharwr rhagosodedig; mae `into_connected` yn rhoi allan `ConnectedUdp` sy'n cadw'r un dein, sydd yn cadw cyfeiriad y gymparwr, felly nid oes angen cyfeiriadau yn y derbyn a'r gorffen sy'n dilyn.
- Prosesu batri mewn un alwad system: mae `UdpSendBatch` yn cadw lwyth a chyfeiriad targed mewn parau, gyda `BATCH_CAP` (64) fel terfyn uchaf; mae `UdpRecvBatch` yn paratoi un bfin ysgrifennadwy a un gofnod metadata ar gyfer pob slot. Mae'r ddau yn gweithredu cytluniad muedoliaeth `UdpBatch` a `UdpBatchMut` ar wahân; gellir i'r cynhwysydd batri dychwelyd yn ddiogel tra'r craidd yn cadw'r lwyth. Y nifer a ddychwelir yw nifer y pecynnau a dderhannwyd gan y craidd, a all fod yn llai na hyd y côl; ar ôl i `drain_front` dynnu'r rhifyn blaen sydd eisoes wedi'i anfon, gellir parhau i anfon yr arian sydd ar ôl, ac mae anfon batri côl wag yn cael ei wrthod gan `EmptyBatch` yn hytrach na'i harchwilio at yr arweinydd.
- Sloti derbyn wedi'u pwllu: mae `UdpRecvBatch::from_net_pool` yn brynu blociau o `SizeClass::K2` (2KB, un ffrâm Ethernet gyda phenawd protol) o `NetBufPool` y tu mewn i'r craidd; mewn gwrthdarllyn sefydlogol nid yw'n newid ond blociau'r pwll, heb alw i greu. Mae pob slot yn cael ei glinen unwaith wrth ei lechu, felly gellir i `try_recv_batch` roi'r holl grynhyffordd i'r craidd yn ddiogel.
- Addasu daddasgu: mae `set_gro` yn tagáu cyd-uni derbyn; mae `gso_max_seg` yn adrodd mawrdeb uchaf llwyth segment unigol (1 yn golygu heb ei gefnogi); mae `set_tos_ecn` yn gosod byteddos dosbarth llif sy'n cario bitiau ECN. Mae platfformau heb gefnogaeth yn derbyn y cais ac yn cadw'r weithrediad gwreiddiol; nid oes angen i'r galwfares archwilio'r platfform.
- Gwaedu anghyswrdol: mae `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` yn dychwelyd `None` yn unig mewn `WouldBlock` neu `EAGAIN`; mae pob canlyniad arall (gan gynnwys gwall caled) wedi'i fasio mewn `Some`, felly nid yw'r reactwr yn cyffwrdd â gwall caled fel "dim data ar y tro" ac yn ailgysylltu. Mae `send_gso` a `try_send_gso` yn gwrthod gyda `InvalidSegSize` a chychwyn y bfin pan fo hyd segment yn 0; mae un `try_send_gso` yn cwmpasu hyd at `BATCH_CAP` segment ar y mwyaf, ac mae bfin hirach yn cael ei anfon ar ol yn unol â nifer y bythau a ddychwelwyd.

## Strwythur modwl

- `src/lib.rs`: datganiad modwl a ail-echrydu fflat ar wreiddyn y crate.
- `src/error.rs`: cenhedloedd methiant `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` — a thransfformiad i `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` a'r ddau weithrediad muedoliaeth batri.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, gwyddwyr cau a phob llwybr derbyn a gorffen.
- `examples/udp_batch.rs`: dangos ar gyfan anfon batri o 64 pecyn, gwaedu batri a gadael segmentio.

## Enghreifftiau defnyddio

Mae'r enghraifft llawn weithredol ganlynol yn cyfateb i `examples/udp_batch.rs`:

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

## Cefndir dylun

Mae trwythwch cymrysgynhig llwybr mwy yn dibynnu ar ddau beth: pa mor sawl datagram y gellir eu caru mewn un gwyby, a pha mor sawl y gellir eu hymrwymo mewn un alwad system. Mae derbyn a gorffen anweithredol pecyn-wrth-pecyn yn talu am un gwyby peiriant cyflwr ar bob pecyn mewn gwrthdarllyn poeth; mae'r rhyngwyneb batri yn gwasgnu 64 datagram i mewn i un alwad system, gyda rhannu hardware (GSO ar Linux, USO ar Windows, `sendmsg_x` ar macOS) a chyd-uni derbyn (GRO/URO/`recvmsg_x`), gan ddyblu nifer y bythau a glirir fesul gwyby.

Felly mae batri wedi'u dylunio gyda theryn sefydlog. Mae `BATCH_CAP` yn gysonyn amser cyfuno; nid yw hyd y tablau yn y ddau grynffon yn trosgraifto, a dim ond mewn un man y mae maint y gwrthdarllyn wedi'i gyfyngu. Mae batri anfon yn gosod lwyth a chyfeiriad targed mewn dwbl tablau cyfochrog, gan gymryd cyfeiriadau gan eu cyfeiriad heb newid rhwng strwythurau; mae batri derbyn yn rhoi un metadata i bob slot, gan ddychwelyd cyfeiriad tarddiadol, hyd lwyth, hyd segment daddasgu a bitiau ECN mewn un gwaed.

Mae sloti derbyn yn dod yn union o'r gradd 2KB o'r pwll y tu mewn i'r craidd. Mae MTU o 1500 bith gweithredu gyda phenawd protol yn ffitio'n berffaith mewn un bloc; mae blociau pwll yn cael eu hailnewid rhwng gwrthdarllynnau, ac nid yw derbyn yn cynhyrchu alwadau stŵb mewn sefyllfa gyson. Mae sloti'n cael eu glinen wrth eu llechu, felly mae pob cynhwysedd y bloc yn bythau wedi'u cychwynnol, ac mae derbyn batri anghyswrdol yn gallu rhoi trawsliad craidd i'r craidd heb ddarllen heb eu cychwynnol.

Mae anghyswrdol ac anweithredol yn rhannu'r un set deyniau, y gwahaniaeth yn unig yn y semegoleg. Mae'r gyfres `try_` yn dilyn yn llym "dim ond `WouldBlock`/`EAGAIN` sy'n `None`", felly nid yw'r reactwr yn cael ei gyffwrdd pan fo gwall go iawn; mae'r rhyngwyneb anweithredol yn parhau i gario orsedd ac wyby. Gall y galwfares waddo'n gyntaf yna aros, gan roi nifer yr wyby i radd yr un fath â nifer y gwrthdarllynnau.

Mae dolennau'n linol. Mae `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` yn rhoi perchenog unigryw; mae `close` a `into_connected` yn cymryd gan werth; mae diddymu drwy `sock_drop` yn rheddi'r sgeti yn gydamserol ar y gwlith galw heb argybudd; dim ond `close().await` esblygonol sy'n aros am orofod anghydymser y gyrrwr ac yn dychwelyd gwall; ni leifir disgrifwr ar y ddau olwyn.
