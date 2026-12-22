[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio-ի UDP շերտը։ [hio_net](https://docs.rs/hio_net)-ի սոկետային հիմքի և [hio_trait](https://docs.rs/hio_trait)-ի դատագրամային վարիչի պայմանագրի վրա կառուցված՝ ապահովում է պորտերի լուծարանի կապում, միացված սոկետ, 64 փաթեթի ծալունակ փոխանցում, ճյուղավորման և միավորման արտաբեռնման կարգավորում, ինչպես նաև թունդ փայլատակումների ժամանակ կոռուտին անցում չառանց ոչ խոչոտող արագ ուղի։

Դատագրամային շերտն ունի երկու արագություն։ Ասինքրոն միջերեսը կանգնեցնում է առաջադրանքը՝ սպասելով, մինչև համակարգիչը առաջընթաց կունենա, և միայն հետո է զարգացնում այն; `try_` շարքը կատարում է միայն մեկ համակարգչային կանչ և անմիջապես վերադարձնում է `None`, երբ սոկետը դատարկ է։ Նույն կառավարիչը միաժամանակ առաջարկում է երկուսն էլ. ռեակտորը կարող է անընդմեջ ուղարկել տասնյակ `try_` կանչեր՝ հերթը դատարկելու համար, և վերադառնալ ասինքրոն սպասման միայն այն դեպքում, երբ իսկապես դատարկ է։

## Հիմնական առանձնահատկություններ

- Կարգաթվյալ կոնդակների ավազան․ `UdpSock::bind_pool`-ը `cnt`-ի համաձայն կապում է անընդհատ կոնդակներ։ Նշված `P` կոնդակի դեպքում հաջորդապես կապվում են `P, P+1, …`-ը, իսկ կոնդակը 0 լինելու դեպքում նախ կապվում է անցումային կոնդակ, ապա՝ ամբիենտի ընտրած կոնդակով շարունակվում է հաջորդ խոցերի կապումը, ուստի ավազանում կոնդակները միշտ անընդհատ են։ Կոնդակների սպառվելու կամ որևէ խոցի անհաջողության դեպքում բոլոր կապված սոկետները համաձայնեցված ազատվում են, նկարագրիչներ չեն մնում։
- Handle վերցնում և անցքի հատում։ `UdpSock::from_std` անմիջապես վերցնում է կապված ստանդարտ սոկետը՝ չվերաբացելով նկարագրություն, և նախընտրած դիտարկներն ու համակարգչային վիճակը պահպանվում են առանց փոխպատվաստման; `from_unbound` վերցնում է դեռևս չգրանցված handle-ն։ `connect` կարգավորում է մեկնակետի արդյունավետ փոխնախադրյալ, `into_connected` հանձնում է համանման handle պահող `ConnectedUdp`, որն իր մեջ է պահում մեկնակետի հասցեն, հետագա առաքում/կանգնեցումների համար հասցեն այլևս չի փոխանցվում։
- Մեկ համակարգչային կանչով միավորային մշակում։ `UdpSendBatch` պահում է վերաբերն ու նպատակային հասցեն զույգ առ զույգ՝ `BATCH_CAP` (64) վերին սահմանով, `Udp
- Լուծարանային ստացման բազայքներ։ `UdpRecvBatch::from_net_pool` վարկ է առնում ներուժային `NetBufPool`-ից `SizeClass::K2` (2KB, մեկ էթերնետային ռամկաճառի և պրոտոկոլային հոստի) չափի բլոկներ. խաղացված փայլատակումների ժամանակ միայն լուծարանի բլոկներ են վերադարձվում՝ նորից հատկացում չառանց։ Յուրաքանչյուր բազայքը լիցքավորման ժամանակ մեկ անգամ զրոյացվում է, ուստի `try_recv_batch`-ը կարող է անվտանգորեն ամբողջ բլոկի տարողությունը հանձնել համակարգիչին։
- Արտաբեռնման կարգավորում։ `set_gro` ակտիվացնում կամ դադարեցնում է ստացման միավորումը, `gso_max_seg`-ը հաղորդում է մեկ ճյուղի առավելագույն փոխանցվող տվյալների ծավալը (1-ը նշանակում է, որ չի աջակցվում), `set_tos_ecn`-ը կարգավորում է ECN բիթ պարունակող հոսքի դասի բայթը։ Աջակցություն չունեցող հարթակները ընդունում են հարցումը և պահպանում են նախորդ վարույթը, կանչողից չի պահանջվում հարթակը հայտնաբերել։
- Ոչ խոչոտող դատարկում։ `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` խիստ միայն `WouldBlock` կամ `EAGAIN` դեպքում են վերադարձնում `None`։ Մնացած արդյունքները (ներառյալ խոշոր սխալները) բոլորն էլ փաթեթավորված են `Some`-ում, ռեակտորը չի համարում խոշոր սխալը «տվյալներ ժամանակավորապես չկան» և նորից փորձում։ `send_gso`-ն ու `try_send_gso`-ն ճյուղի երկարությունը 0 լինելիս մերժում են `InvalidSegSize`-ով և վերադարձնում են բուֆերը։ Եկեղին `try_send_gso`-ը առավելագույնը `BATCH_CAP` ճյուղ է ցուրցում, ավելի երկար բուֆերը շարունակվում է ուղարկել հաշված բայթերի թվով։

## Մոդուլների կառուցվածք

- `src/lib.rs`. Մոդուլների հայտարարություններ և crate-ի արմատային հարթ վերահանում։
- `src/error.rs`. `UdpError`-ի ձախողման ճյուղեր՝ `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, ինչպես նաև `std::io::Error`-ի հանդեպ ձևափոխություն։
- `src/batch.rs`. `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` և երկու ծալունակ սեփականության գործադրումներ։
- `src/sock.rs`. `UdpSock`, `ConnectedUdp`, փակման հսկիչ և բոլոր փոխանցման ուղիներ։
- `examples/udp_batch.rs`. 64 փաթեթի ծալունակ ուղարկման, ծալունակ դատարկման և ճյուղավորված ուղարկման ամբողջական ցուցադրություն։

## Օգտագործման օրինակներ

Ցած նշված ամբողջական գործադրվող օրինակը համապատասխանում է `examples/udp_batch.rs`-ին.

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

## Դիզայնի համատեքստ

Բազմաուղի միավորման արտադրողականությունը կախված է երկու բանից. մեկ արթնցման ժամանակ քանի դատագրամ է հանվում և մեկ համակարգչային կանչի ժամանակ քանին է ներկայացվում։ Փաթեթ առանձին առանձին ասինքրոն փոխանցումը թունդ փայլատակումների ժամանակ յուրաքանչյուր փաթեթի համար վճարում է մեկ վիճակափոխիչ արթնցում, ծալունակ միջերեսը 64 դատագրամ սեղմում է մեկ համակարգչային կանչ, զուգահեռ արտադրամասային ճյուղավորման (Linux-ի GSO, Windows-ի USO, macOS-ի `sendmsg_x`) և ստացման միավորման (GRO/URO/`recvmsg_x`) հետ մեկտեղ, մեկ արթնցման փոխանցված բայթերի ծավալը բազմապատիկ աճում է։

Ծալային փոսուդները ձևավորվում են ֆիքսված վերին սահմանով։ `BATCH_CAP`-ը հավաքագրման ժամանակի հաստատուն է, երկու փոսուդների աղյուսակների երկարությունը չի անցնում այն, և փայլատակման ծավալը սահմանափակվում է միայն մեկ տեղում։ Ուղարկման ծալը փոխանցվող տվյալներն ու նպատակային հասցեն տեղավորում է երկու զուգահեռ աղյուսակում, հասցեն վերցնում է ինդեքսով, կառուցվածքների միջև թռիչք չի պահանջվում. ստացման ծալը յուրաքանչյուր բազայքի համար տեղավորում է մեկ մետատվության գրառում, սկզբնական հասցեն, փոխանցվող տվյալների երկարությունը, արտաբեռնված ճյուղի երկարությունը և ECN բիթը մեկտեղ են բերվում։

Ստացման բազայքներն ուղղակիորեն վերցվում են ներուժային լուծարանի 2KB չափից։ 1500 բայթ MTU պրոտոկոլային հոստով ճիշտ համապատասխանում է մեկ բլոկի, լուծարանի բլոկները փայլատակումների միջև ներկայացվում են, և կայուն ռեժիմում ստացումը չի առաջացնում քարտեզագրված հիշողության հատկացում։ Բազայքը լիցքավորման ժամանակ զրոյացվում է, ուստի ամբողջ բլոկի տարողությունը արդեն առանձնացված բայթեր է. ոչ խոչոտող ծալունակ ստացումը կարող է մերկ կտրվածքը հանձնել համակարգիչին առանց անօգտագործված կարդալների։

Ոչ խոչոտողն ու ասինքրոնը միաժամանակ օգտագործում են նույն կառավարիչը, տարբերությունը միայն սենտիպիսում է։ `try_` շարքը խիստ պահպանում է «միայն `WouldBlock`/`EAGAIN`-ը է `None`» կանոնը, ռեակտորը իրական սխալի հանդիպելիս չի նմանակում նորից փորձել. ասինքրոն միջերեսը շարունակում է կատարել կանգնեցման ու արթնցման գործառույթը։ Կանչողը կարող է նախ դատարկել, ապա սպասել, և արթնցումների թիվը սահմանափակել փայլատակումների թվի արձանագրությամբ։

Վահանակը գծային է։ `bind`-ը, `bind_with_cfg`-ը, `bind_pool`-ը, `from_std`-ը և `from_unbound`-ը հանձնում են միակ սեփականատիրոջը, `close`-ը և `into_connected`-ը արժեքով վերցնում են։ Դեստրուկտորը `sock_drop`-ով ազատում է կանչող տրադում առանց հատկացման, համաձայնեցված կերպով, իսկ արտահայտական `close().await`-ը միայն սպասում է տրվորի ասինկրոն փակմանը և վերադարձնում սխալը․ երկու ճանապարհներն էլ նկարագրիչներ չեն բացեցնում։
