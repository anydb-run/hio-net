[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio UDP катлавы. [hio_net](https://docs.rs/hio_net) сокет нигезе һәм [hio_trait](https://docs.rs/hio_trait) датаграмма драйвер шартлары өстендә ул порт пулы бәйләү, тоташкан сокетлар, 64 пакетлы почта җибәрү-алу, сегментлау һәм берләштерү оффлоад тәңгәлләү, шул ук җылы үрүдә коррутина алмаштырмый торган блоксыз тиз юл тәэмин итә.

Датаграмма стакы ике тизлектә эшли. Асинхрон интерфейс вазифаны тоткарлый, ядро алдынгылык тапканчы көтә; `try_` сериясе бер генә системный чакыру җибәрә, сокет буш булганда аргында `None` кайтара. Бер үк хэндл икесен дә бер үк вакытта тәэмин итә: реактор алды белән унлап `try_` җибәрергә, өчередьне бушартырга мөмкин, чыннан да буш булганда гына асинхрон көтүгә күчә.

## Төп үзенчәлекләр

- Эзмә-эзлекле портлар пулы: `UdpSock::bind_pool` `cnt` буенча эзмә-эзлекле портларны бәйли. `P` порты күрсәтелгәндә, `P, P+1, …` эзмә-эзлек белән бәйләнә; порт 0 булганда, башта вакытлы порт бәйләнә, аннары ядро сайлаган порттан башлап калган слотлар бәйләнә, шуңа күрә пулдагы портлар һәрвакыт эзмә-эзлекле була. Портлар беткәндә яки теләсә нинди слот уңышсыз булганда, бәйләнгән сокетларның барысы да синхрон рәвештә бушатыла, дескрипторлар калмый.
- Хэндл алу һәм тире чыгару: `UdpSock::from_std` бәйләнгән стандарт сокетны турыдан-туры ала, дескрипторны яңадан ачмый — тире чыгару этабында сайлаган порт һәм ядро хәле бәярсез саклана; `from_unbound` теркәлмәгән хэндлне ала. `connect` тәүбигый каршы якны билгели, `into_connected` бер үк хэндлне тотучы `ConnectedUdp` бирә, соңгысы каршы як адресын саклый, соңрак җибәрү-алу адрес бирми.
- Бер системный чакыру почтасы: `UdpSendBatch` `BATCH_CAP` (64) чиге белән йөкне һәм максат адресын парлар буенча саклый, `UdpRecvBatch` һәр слотка бер язгылаучы буфер һәм бер метамагълүмат әзерли. Икесе дә `UdpBatch` һәм `UdpBatchMut` иялек шартларын үтәлә; ядро йөкне тоткан вакытта почта контейнеры имин кайтырга мөмкин. Кайтарылган сан — ядро кабул иткән пакетлар саны, ул өчередь озынлыгыннан кечерәк булырга мөмкин; `drain_front` эшлилгән алды өлешен алып салганнан соң калган өлешне җибәрергә мөмкин, буш өчередь почта җибәрүе `EmptyBatch` белән кире кагыла һәм драйвергә тапшырмый.
- Пулланган алу слотлары: `UdpRecvBatch::from_net_pool` ядро эчендәге `NetBufPool` дән `SizeClass::K2` (2 КБ, бер Ethernet кадр һәм протокол башы) дәрәҗәсендәге блокларны ыстәп ала, тотрыклы үрүдә бары тик пул блоклары гына кире җыела, яңа бүлендерү түгел. Һәр слот киергәндә бер тапкыр нольләнә, шуңа күрә `try_recv_batch` бөтен блок сыйдырмасын ядрога имин бирергә мөмкин.
- Оффлоад тәңгәлләү: `set_gro` алу берләштерүен ача/яба, `gso_max_seg` бер сегментның максималь йөген хәбәр итә (1 — тәэмин ителмәгән), `set_tos_ecn` ECN битлары ташый торган TOS байтын билгели. Тәэмин ителмәгән платформалар соравны кабул итәләр һәм төп хәрәкәтне саклыйлар, чакыручы платформаны тикшерергә мәҗбүр түгел.
- Блоксыз бушарту: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` бары тик `WouldBlock` яки `EAGAIN` булганда `None` кайтара, калган нәтиҗәләр (катый хаталар да) `Some` эчендә җыелана — реактор катый хатаны «вакытлыча мәгълүмат юк» дип кабул итеп кабатламай. `send_gso` һәм `try_send_gso` сегмент озынлыгы 0 булганда `InvalidSegSize` белән кире кага һәм буферны кире бирә; бер `try_send_gso` максимум `BATCH_CAP` сегментны каплый, озынрак буфер кайтарылган байтлар саны буенча дәвам итә.

## Модуль төзелеше

- `src/lib.rs`: модуль декларацияләре һәм crate тамырындагы тигезләнгән яңадан экспортлар.
- `src/error.rs`: `UdpError` җитемсез тармаклары `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, шулай ук `std::io::Error` га әйләндерү.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` һәм ике почта иялек реализациясе.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, ябу сакчысы һәм барлык җибәрү-алу юллары.
- `examples/udp_batch.rs`: 64 пакетлы почта җибәрү, почта бушарту һәм сегментлап җибәрүнең тулы күрсәтмәсе.

## Куллану мисаллары

Түбәндәге тулы эшләүче мисал `examples/udp_batch.rs` ка тап килә:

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

## Дизайн тарихы

Күп юллы агрегация тизлеге ике нәрсәдән бәйле: бер уятуда ничә датаграмма алына һәм бер системный чакыруда ничә пакет тапшырыла. Пакет-пакет асинхрон җибәрү-алу җылы үрүдә һәр пакет өчен бер коррутина уяту түләтә; почта интерфейсы 64 датаграмманы бер системный чакыруга җыя, аппарат сегментлавы (Linux GSO, Windows USO, macOS `sendmsg_x`) һәм кабул берләштерү (GRO/URO/`recvmsg_x`) белән бергә, уяту биренкән байтлар саны тапкырлап үсә.

Почта контейнлары шуңа күрә нык чик белән проектлана. `BATCH_CAP` — компиляция вакыты константасы, ике контейнерның тапа озынлыгы да аны арттырмай, үрү зурлыгы бер урында гына чикләнә. Җибәрү почтасы йөкне һәм максат адресын ике параллель тапада саклый, адрес индекс белән алына, төзеләр арасында сикерү кирәк түгел; алу почтасы һәр слотка бер метамагълүмат бирә, чыганак адрес, йөк озынлыгы, оффлоад сегмент озынлыгы һәм ECN битлары бер тапкыр кайтыла.

Алу слотлары турыдан-туры ядро пулының 2 КБ дәрәҗәсеннән алына. 1500 байтлы MTU һәм протокол башлары бер блокта ята, пул блоклары үрүләр арасында кире җыела, тотрыклы хәлдә алу өлкәсендә куча бүлендерүе юк. Слотлар киергәндә нольләнә, бөтен блок сыйдырмасы инициализацияләнгән байтлар, блоксыз почта кабул кискәнне ядрога бирергә мөмкин, инициализацияләнмәгән ухыруларсыз.

Блоксыз һәм асинхрон бер үк хэндлларны уртак кулланыла, аерма гына семаантикада. `try_` сериясе «бары тик `WouldBlock`/`EAGAIN` гына `None`» шартын каты үтәлә, реактор чын хата килеп чыкканда кабатлауга мыйлланмый; асинхрон интерфейс тоткарлау һәм уяту вазифаларын дәвам итә. Чакыручы алды белән бушартып, аннары көтә алырга мөмкин, уятулар санын үрү саны белән бер ук тәртиптә тотарга.

Тоткычлар сызыклы. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` бердәнбер хуҗаны тапшыра, `close` һәм `into_connected` аны кыйммәт буенча ала; деструкция вакытында `sock_drop` аша чакыру агымында бүлеп бирүләрсез синхрон бушатыла, тик ачык `close().await` драйверның асинхрон ябылуын көтә һәм хатаны кайтара, ике юл да дескрипторларны агызмый.
