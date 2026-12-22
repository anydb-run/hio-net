[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

UDP слоят на hio. Той надгражда сокетната основа на [hio_net](https://docs.rs/hio_net) и договора на дейтаграмния драйвер в [hio_trait](https://docs.rs/hio_trait), като предлага обвързване с пул от портове, свързани сокети, групово изпращане и получаване на 64 пакета, настройка на разтоварването при сегментиране и обединяване, както и неблокиращ бърз път, който не превключва корутини при интензивни изблици.

Дейтаграмният стек има две скорости. Асинхронният интерфейс спира задачата и я събужда, когато ядрото постигне напредък; серията `try_` прави само едно системно извикване и веднага връща `None`, когато сокетът е празен. Едни и същи манипулатори предоставят и двете, така че реакторът може първо да извика десетки `try_` подред, за да изпразни опашката, и да премине към асинхронно изчакване едва когато тя наистина е празна.

## Основни характеристики

- Непрекъснат пул на портове: `UdpSock::bind_pool` свързва последователни портове според `cnt`. При зададен порт `P` се свързват последователно `P, P+1, …`; при порт 0 първо се свързва временен порт, а след това се продължава с порт, избран от ядрото, за следващите слотове, така че портовете в пула остават винаги последователни. При изчерпване на портите или неуспех на някой слот всички свързани сокети се освобождават синхронно, без да оставят дескриптори.
- Поемане на манипулатори и пробиване на NAT: `UdpSock::from_std` поема директно вече обвързан стандартен сокет, без да отваря повторно дескриптора, а избраният по време на пробиването на NAT порт и състоянието на ядрото се запазват непроменени; `from_unbound` поема манипулатор, който все още не е регистриран. `connect` фиксира отдалечения край по подразбиране, а `into_connected` връща `ConnectedUdp`, който притежава същия манипулатор и пази адреса на отдалечения край, така че при следващо изпращане и получаване адресът вече не се предава.
- Групова обработка с едно системно извикване: `UdpSendBatch` съхранява по двойки полезен товар и адрес на получателя с горна граница `BATCH_CAP` (64), а `UdpRecvBatch` подготвя за всеки слот записваем буфер и запис с метаданни. Двата типа реализират съответно договорите за собственост на `UdpBatch` и `UdpBatchMut`, така че груповият контейнер може безопасно да бъде върнат, докато ядрото притежава полезния товар. Върнатият брой е броят на пакетите, приети от ядрото, и може да е по-малък от дължината на опашката; след като `drain_front` премахне този вече изпратен префикс, останалата част може да продължи да се изпраща. Груповото изпращане с празна опашка се отхвърля с `EmptyBatch`, без да се предава на драйвера.
- Слотове за получаване от пул: `UdpRecvBatch::from_net_pool` взема назаем от вградения в ядрото `NetBufPool` блокове от класа `SizeClass::K2` (2KB, една Ethernet рамка плюс протоколни заглавия). В устойчив режим при изблици се рециклират само блокове от пула, без нови заделяния. Всеки слот се занулява веднъж при зареждането си, така че `try_recv_batch` може безопасно да предаде целия му капацитет на ядрото.
- Настройка на разтоварването: `set_gro` включва и изключва обединяването при получаване, `gso_max_seg` съобщава максималния полезен товар на един сегмент (1 означава липса на поддръжка), а `set_tos_ecn` задава байта за клас на трафика, който носи ECN битовете. Платформите без поддръжка приемат заявката и запазват досегашното поведение, така че извикващият не трябва да проверява платформата.
- Неблокиращо изпразване: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch` и `try_send_gso` връщат `None` стриктно само при `WouldBlock` или `EAGAIN`, а всички останали резултати (включително твърдите грешки) са обгърнати в `Some`, така че реакторът не приема твърда грешка за „временно няма данни“ и не опитва отново. `send_gso` и `try_send_gso` отхвърлят с `InvalidSegSize` и връщат буфера, когато дължината на сегмента е 0; едно извикване на `try_send_gso` обхваща най-много `BATCH_CAP` сегмента, а по-дългите буфери се доизпращат според върнатия брой байтове.

## Структура на модула

- `src/lib.rs`: декларации на модули и плоско преекспортиране в корена на крейта.
- `src/error.rs`: вариантите за неуспех на `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, както и преобразуването към `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` и двете реализации на собственост при групова обработка.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, защитата при затваряне и всички пътища за изпращане и получаване.
- `examples/udp_batch.rs`: пълна демонстрация на групово изпращане на 64 пакета, групово изпразване и сегментирано изпращане.

## Пример за използване

Следващият пълен изпълним пример съответства на `examples/udp_batch.rs`:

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

## Обосновка на проектирането

Пропускателната способност при многопътна агрегация зависи от две неща: колко дейтаграми се обработват при едно събуждане и колко могат да бъдат подадени с едно системно извикване. Асинхронното изпращане и получаване пакет по пакет при интензивни изблици заплаща по едно събуждане на автомата на състоянията за всеки пакет, а груповият интерфейс побира 64 дейтаграми в едно системно извикване. Заедно с хардуерното сегментиране (GSO в Linux, USO в Windows, `sendmsg_x` в macOS) и обединяването при получаване (GRO/URO/`recvmsg_x`) това увеличава многократно броя байтове, пренасяни на едно събуждане.

Затова груповите контейнери са проектирани с фиксирана горна граница. `BATCH_CAP` е константа по време на компилация, дължините на таблиците в двата контейнера не я надвишават, а ограничението за размера на изблика е само на едно място. Груповият контейнер за изпращане държи полезния товар и адресите на получателите в две паралелни таблици и взима адреса по индекс, без преходи между структури; груповият контейнер за получаване добавя по един запис с метаданни към всеки слот и връща наведнъж адреса на източника, дължината на полезния товар, дължината на сегмента при разтоварване и ECN битовете.

Слотовете за получаване идват директно от 2KB класа на вградения в ядрото пул. MTU от 1500 байта плюс протоколните заглавия се побира точно в един блок, блоковете от пула се рециклират многократно между изблиците, а в установен режим получаването не заделя памет от хипа. Слотовете се зануляват при зареждане, така че целият капацитет представлява инициализирани байтове и неблокиращото групово получаване може да предаде суров срез на ядрото без четене на неинициализирана памет.

Неблокиращият и асинхронният интерфейс споделят едни и същи манипулатори; разликата е само в семантиката. Серията `try_` стриктно спазва правилото „само `WouldBlock`/`EAGAIN` води до `None`“, така че реакторът не се подлъгва да опитва отново при истинска грешка; асинхронният интерфейс продължава да отговаря за спирането и събуждането. Извикващият може първо да изпразни, а после да изчака, намалявайки броя на събужданията до същия порядък като броя на изблиците.

Дръжките са линейни. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` и `from_unbound` предават уникален собственик; `close` и `into_connected` приемат по стойност; разрушаването през `sock_drop` синхронно освобождава ресурсите в извикващия поток без отпазване, а изричното `close().await` изчака асинхронното затваряне от драйвера и връща грешка — и двата пътя не допускат изтичане на дескриптори.
