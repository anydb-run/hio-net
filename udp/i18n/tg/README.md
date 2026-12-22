[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Сатҳи UDP-и hio. Дар асоси сокетҳои [hio_net](https://docs.rs/hio_net) ва шартномаи драйвери датграммаи [hio_trait](https://docs.rs/hio_trait), бастани ҷӯзи портҳо, сокетҳои пайвастшуда, интиқол ва қабули банди 64-пакетӣ, танзими оффлоди сегментӣ ва якҷояшавӣ, инчунин роҳи тез ва ғайиқамкорро дар бешуди гарм бе ивазкунии когор пеш меофарад.

Дар стэки датграмма ду суръат вуҷуд дорад. Интерфейси асинхронӣ вазифаро мемонад, то ядро пешравӣ кунад ва баъд равшан кунад; қатори `try_` танҳо як маротиба системӣ-қомад мепардозад ва агар сокет холӣ бошад, фавран `None` бармегардонад. Як даста ҳамзамон ҳарду-ро пеш мекушояд: реактор метавонад чандон `try_`-ро пай дар пай пеш бикашад, то навсеро холӣ кунад, ва танҳо вақте ки воқеан холӣ шуд, ба мондаани асинхронӣ бозгашт кунад.

## Хусусиятҳои асосӣ

- Пул-и портҳои пайдарпай: `UdpSock::bind_pool` бо `cnt` портҳои пайдарпайро пайваст мекунад. Агар порти `P` муайян шавад, бо тартиб `P, P+1, …` пайваст карда мешаванд; агар порт 0 бошад, аввал як порти муваққатӣ пайваст карда мешавад, сипас бо порти интихобии ядро сохтори пас аз он пайваст карда мешавад, бинобар ин портҳо дар пул ҳамеша пайдарпай боқӣ мемонанд. Агар портҳо тамом шаванд ё ягон сохтор хато кунад, ҳамаи socket-ҳои пайвастшуда синхронӣ озод карда мешаванд ва ҳеҷ дескриптор боқӣ намемонад.
- Гирифтани даста ва сӯрохзанӣ: `UdpSock::from_std` сокетҳои стандартии басташидаро бевосита мегирад, дескрипторро боз намекушояд, портҳо ва ҳолати ядро дар марҳалаи сӯрохзанӣ чун ҷонибанд монанд; `from_unbound` дастаеро, ки ҳанӯз сабт нашуда, мегирад. `connect` қишери дигарро собит мекунад, `into_connected` `ConnectedUdp`-ро бо ҳамон даста супорӣ мекунад, ки ҳангоми қабул ва интиқол суроғаро дубора намерасонад.
- Банди як системӣ-қомад: `UdpSendBatch` бор ва суроғаи қишеро то ҳадди `BATCH_CAP` (64) ба ҷадвалҳои ҳампарто нигоҳ медорад, `UdpRecvBatch` барои ҳар слот як бӯфери навиштани ва як метамаълумот омода мекунад. Онҳо мусбатан шартномаҳои молкияти `UdpBatch` ва `UdpBatchMut`-ро иҷро мекунанд, ҳангоми дорудани бор тарафи ядро, контейнери банд бо амният бармегардонад. Ҳисоби баргашташуда шумораи пакетҳои қабулшудаи ядро аст, ки метавонад аз дарозии навсер камтар бошад; `drain_front` ин пешванди интиқолшударо хориҷ мекунад ва интиқоли қисмони боқимондаро идома медиҳад, банди навсери холӣ бо `EmptyBatch` рад карда мешавад ва ба драйвер пардоза намешавад.
- Слотҳои қабули ҷӯзӣ: `UdpRecvBatch::from_net_pool` аз `NetBufPool`-и ядроӣ қисмҳои дараҷаи `SizeClass::K2` (2КБ, як рамки Ethernet бо сари протокол)-ро ба боздошт мегирад, дар бешуди устувор танҳо қисмҳои ҷӯз баргашт мешаванд, ҷудошавӣ намешавад. Ҳар слот вақти гузоштан як маротиба сифр карда мешавад, бинобар ин `try_recv_batch` метавонад ноқисони бӯфери пурро бо амният ба ядро супорад.
- Танзими оффлод: `set_gro` якҷояи қабулро кушода-пӯш мекунад, `gso_max_seg` дарозии бор аз сегмент-якро хабар медиҳад (1 маънои ноидоҳӣ дорад), `set_tos_ecn` байти ҷуръи ҳаракатро бо битҳои ECN танзим мекунад. Платформаҳои ноидоҳӣ дархостро қабул мекунанд ва рафтори аслӣро нигоҳ медоранд, корбар санҷиши платфаро лозим надорад.
- Холӣкунии ғайиқамкор: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` сахт танҳо дар ҳолати `WouldBlock` ё `EAGAIN` `None` бармегардонанд, натиҷаҳои дигар (аз ҷумла хатоҳои сахт) дар `Some` ҷойгир мешаванд, реактор хатоҳои сахтро на ҳамчун «муваққатан маълумот нест» қабул карда, такрор намекунад. `send_gso` ва `try_send_gso` вақти дарозии сегмент 0 бошад, бо `InvalidSegSize` рад мекунанд ва бӯферро бармегардонанд; як `try_send_gso` то `BATCH_CAP` сегмент фаро мегирад, бӯферҳои дарозтар бо шумораи байтҳои баргашташуда идома меёбанд.

## Сохтори модулҳо

- `src/lib.rs`: эълони модулҳо ва баромади ҳамвор аз решаи crate.
- `src/error.rs`: шохаҳои номуваффақии `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, инчунин табдил ба `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` ва ду иҷрои банди молкият.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, мӯҳри пӯшиш ва ҳамаи роҳҳои қабул ва интиқол.
- `examples/udp_batch.rs`: намоиши пурраи интиқоли банди 64-пакетӣ, холӣкунии банд ва интиқоли сегментӣ.

## Намунаи истифода

Намунаи пурра ва иҷрошаванда зеро бо `examples/udp_batch.rs` мувофиқат дорад:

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

## Заминаи тарроҳӣ

Ҷараёни ҷамъшавии бисёрроҳӣ ба ду чиз вобаста аст: чанд датграмма дар як равшаншавӣ гирифта мешавад ва чанд тале дар як системӣ-қомад пеш бурда мешавад. Қабул ва интиқоли асинхронии барои ҳар пакет дар бешуди гарм ҳар пакет як равшаншавии машинаи ҳолатро пардохт мекунад; интерфейси бандӣ 64 датграммаро ба як системӣ-қомад фишур мекунад, бо сегменти хардверӣ (GSO дар Linux, USO дар Windows, `sendmsg_x` дар macOS) ва якҷояи қабул (GRO/URO/`recvmsg_x`), ҳаҷми байтҳои интиқолшуда дар ҳар равшаншавӣ чанд баробар зиёд мешавад.

Бинобар ин контейнерҳои банд бо ҳадди болотари собит тарроҳӣ шудаанд. `BATCH_CAP` доимии давраи тартибдиҳӣ аст, дарозии ҷадвалҳои ҳарду контейнер аз он зиёд нест, ҳаҷми бешуд танҳо дар як ҷой маҳдуд аст. Банди интиқол бор ва суроғаи қишеро дар ду ҷадвали ҳампарто нигоҳ медорад, суроғаро бо индекс мегирад, ҷаҳиш байни сохурҳо лозим нест; банди қабул барои ҳар слот як метамаълумот дорад, суроғаи сарчашма, дарозии бор, дарозии сегменти оффлод ва бити ECN-ро як бор меорад.

Слотҳои қабул бевосита аз дараҷаи 2КБ-и ҷӯзи ядроӣ меоянд. MTU-и 1500 байт бо сари протокол дақиқан дар як қисм ҷойгир мешавад, қисмҳои ҷӯз байни бешудиҳо такроран баргашт мешаванд, дар ҳолати устувор қабул ҷудошавии кӯчиширо ба вуҷуд намеорад. Слотҳо вақти гузоштан сифр карда мешаванд, ноқисони бӯфери пур инчунин байтҳои омода мебошанд, қабули бандии ғайиқамкор метавонад слайси холисро ба ядро супорад бе хондани ғайиқом.

Ғайиқамкор ва асинхронӣ як дастаро муштараки доранд, фарқ танҳо дар маъно аст. Қатори `try_` сахт риоя мекунад, ки «танҳо `WouldBlock`/`EAGAIN` `None` аст», реактор ҳангоми рӯ ба рӯ шудан бо хатои воқеӣ ба такрор монда намемонад; интерфейси асинхронӣ идомаи мондан ва равшанкуниро ба ӯҳда дорад. Корбар аввал холӣ карда сипас монда метавонад, шумораи равшаншавиро ба дараҷаи шумораи бешуд паст кунад.

Идораҳо хаттӣ мебошанд. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` ягона дороӣро мебахшанд; `close` ва `into_connected` қиматан мегиранд; вироншавӣ тавассути `sock_drop` дар риши даъваткунанда бе тақсимот синхронӣ озод карда мешавад, `close().await`-и равшан интизори пӯшиши асинхронии дариварро мекунад ва хатарро бармегардонад; ҳарду роҳ дескрипторро риз намекунанд.
