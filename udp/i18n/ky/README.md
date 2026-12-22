[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio UDP катламы. Ал [hio_net](https://docs.rs/hio_net) соккет негизи менен [hio_trait](https://docs.rs/hio_trait) датаграмма драйвери келишиминин негизинде порт пулу баштоо, байланышкан соккет, 64 пакеттик топтук жөнөтүү-кабыл алуу, сегментирлөө жана бириктирүү offload жөндөөлөрүн, ошондой эле күчтүү burst учурунда корутин алмаштырбаган блоктук эмес тез жолду сунат.

Датаграмма стакы эки ылдамдыкка ээ. Асинхрондуу интерфейс тасканы илештирип, ядро алдыга жылганда гана оятат; `try_` серииси бир жолу системдик чакыруу жасайт, соккет бош болсо дароо `None` кайтарат. Ошол эле дескриптор экөөнү бирге камсыз кылат: реактор алгач ондогон `try_` чакырууларын кезеги менен жөнөтүп катарды бошотот, чынында эле бош болгондо гана асинхрондуу күтүүгө өтөт.

## Негизги өзгөчөлүктөр

- Кезектеш порт пулу: `UdpSock::bind_pool` `cnt` боюнча кезектеш портторду байлашат. Белгиленген порт `P` болсо, `P, P+1, …` кезеги менен байлашат; порт 0 болсо, алгач убактылуу порт байланып, андан кийүн ядродо тандалган порт менен келерки орундарды улантат, пул ичиндеги порттор ошондуктан ар дайым кезектеш болот. Порттор бүткөн же бир орун иштебегенде, байланган сокети бардыгы синхрондуу бошелет, дескриптор калтырбайт.
- Дескрипторду алуу жана NAT тескери чалылуу: `UdpSock::from_std` башталган стандарттуу соккетти түз алат, дескрипторду кайра ачпайт, тескери чалыuu фазасында тандалган порт жана ядро абалы өзгөртүлбөгөн бойдон сакталат; `from_unbound` катталбаган дескрипторду алат. `connect` негизги өнөкчүлөрдү бекемдейт, `into_connected` ошол эле дескрипторду уялар `ConnectedUdp` кайтарат, ал өнөкчүлөрдүн дарегин сактайт, кийинки жөнөтүү-кабыл алууда дарек берилбейт.
- Бир системдик чакыруунун топтук иштетүүсү: `UdpSendBatch` `BATCH_CAP` (64) чекти менен жүктөм жана максат даректерди жуптап сактайт, `UdpRecvBatch` ар бир слот үчүн бир жазылыуучу буфер жана бир метамаалымат даярдайт. Экөө жеке `UdpBatch` жана `UdpBatchMut` ээлик келишимдерин аткарат; ядро жүктөмдү уялган учурда топтук контейнер коопсуз кайтарылат. Кайтарылган сан — ядрого кабыл алынган пакеттердин саны, бул катар узундугуна караганда кичине болушу мүмкүн; `drain_front` жөнөтүлгөн алдыңкы бөлүктү алып салгандан кийин калган бөлүктү улантууга болот, бош катардын топтук жөнөтүүсү `EmptyBatch` менен кабыл алынбайт жана драйверге жөнөтүлбөйт.
- Пулдук кабыл алуу слоттору: `UdpRecvBatch::from_net_pool` ядроиык `NetBufPool`дон `SizeClass::K2` (2KB, бир Ethernet кадр protocol header менен) класстын блокторун алат; туруктуу burst учурунда пул блоктору гана кайра колдонулуп, жаңы бөлүштүрүү жасалбайт. Ар бир слот орнотулганда бир жолу нөлгө тегилет, ошондуктан `try_recv_batch` бүт блоктук сыйымдуулукту ядрого коопсуз тапшыра алат.
- Offload жөндөө: `set_gro` кабыл алуу бириктирүүнү күйгүзөт, `gso_max_seg` бир сегменттин максималдуу жүктөмүн билдирет (1 — колдоолбогон), `set_tos_ecn` ECN битин сактоо классы байтты жөндөйт. Колдоолбогон платформа өтүнүштү кабыл алып мурунку жүрүм-турумун сактайт, чакыруучу платфотун аныкташ керек эмес.
- Блоктук эмес бошотуу: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` так `WouldBlock` же `EAGAIN` учурунда гана `None` кайтарат, калган натыйжалар (каатааларды дагы) `Some` ичинде кайтарылт; реактор каталарды "учурда маалымат жок" деп чалкастырып кайра аракет кылбайт. `send_gso` жана `try_send_gso` сегмент узундугу 0 болсо `InvalidSegSize` менен кабыл алып буферди кайтарат; бир `try_send_gso` чөйрөсүндө `BATCH_CAP` сегментти камтыйт, узунураак буфер кайтарылган байт саны боюнча улантып жөнөтүлөт.

## Модул структурасы

- `src/lib.rs`: модул декларациялары жана crate түбүндөгү жазылуу жөнөтүүлөр.
- `src/error.rs`: `UdpError` кыймылсыз бутактары `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, ошондой эле `std::io::Error`го айландыруу.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` жана эки топтук ээлик иштештери.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, жабуу коргоочусу жана баардык жөнөтүү-кабыл алуу жолдору.
- `examples/udp_batch.rs`: 64 пакеттик топтук жөнөтүү, топтук бошотуу жана сегментирлүү жөнөтүүнүн толук демонстрациясы.

## Колдонуу мисалдары

Төмөндөгү толук иштөө мисалы `examples/udp_batch.rs`ке туура келет:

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

## Дизайн фоны

Көп жолдуу агрегациянын өтмө жөндөмү эки нерсенен көз каранды: бир оянууда канча датаграмма алынат жана бир системдик чакырууда канча жөнөтүлөт. Пакет-пакет асинхрондуу жөнөтүү-кабыл алуу күчтүү burst учурунда ар бир пакет үчүн бир жолу абал машинасын оятат; топтук интерфейс 64 датаграмманы бир системдик чакырууга сыйдырат, аппараттык сегментирлөө (Linux GSO, Windows USO, macOS `sendmsg_x`) жана кабыл алуу бириктирүү (GRO/URO/`recvmsg_x`) менен бирге, бир оянууда ташынган байт саны бир нече эсе өсөт.

Топтук контейнерлер ошондуктан туруктуу чек менен долбоорлонгон. `BATCH_CAP` компиляция мезгили туруктуусу; эки контейнердин таблицасынын узундугу андан ашпайт, burst өлчөмү бир гана жерде чектелет. Жөнөтүү тобу жүктөм жана максат даректерин эки параллельдик таблицадат сактайт, дарек индекси менен алынат, структуралар ортосунда секирүү талап кылынбайт; кабыл алуу тобу ар бир слотко бир метамаалымат коёт — булак дарек, жүктөм узундугу, offload сегмент узундугу жана ECN биттери бир жолу алып келинет.

Кабыл алуу слоттору түздөн-түз ядроиык пулдун 2KB класынан алынат. 1500 байттык MTU protocol header менен так бир блокоо сыяйт; пул блоктору burst аралыгында кайра колдонулуп, туруктуу абалда кабыл алуу үчүн жеп бөлүштүрүү болбойт. Слоттор орнотулганда нөлгө тегилет, бүт блоктук сыйымдуулук инициализацияланган байттар болот; блоктук эмес топтук кабыл алуу чылым чырайтты ядрого тапшырышы мүмкүн, инициализацияланбаган окуу болбойт.

Блоктук эмес жана асинхрондуу бир эле дескрипторлорду бөлүшөт; айырма гана семантикада. `try_` серииси "тап `WouldBlock`/`EAGAIN` гана `None`" эрежесин катыгын аткарат — реактор чыныгы катага туш болгондо кайра аракет кылуу деп калтырбайт; асинхрондуу интерфейс күтүү жана оятуу милдетин улантат. Чакыруучу алгач бошотуп, анан күтсө, оянуу санын burst саны менен бир деңгээлге чейин төмөндөтөт.

Кодел сызыктуу. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` жалгыз ээни чыгарат, `close` жана `into_connected` маани боюнча алат; деструктор `sock_drop` аркылуу чалуу жипинде бөлүштүрүүсүз синхрондуу бошетет, ачык `close().await` гана драйвердин асинхрондуу жабуусун күтүп катаны кайтарат, эки жол тең дескрипторду агызып жибербейт.
