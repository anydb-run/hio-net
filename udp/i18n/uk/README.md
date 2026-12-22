[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

UDP-шар hio. Побудований на сокетній базі [hio_net](https://docs.rs/hio_net) та контракті датаграмного драйвера [hio_trait](https://docs.rs/hio_trait), він забезпечує прив'язку пулу портів, під'єднані сокети, пакетний обмін 64 датаграмами, налаштування сегментаційного та об'єднувального розвантаження, а також неблокуючий швидкий шлях без перемикання корутин під час інтенсивного сплеску.

Датаграмний стек має два режими швидкості. Асинхронний інтерфейс блокує завдання й чекає, доки ядро не зробить поступ, після чого пробуджує його; серія `try_` виконує лише один системний виклик і негайно повертає `None`, коли сокет порожній. Одинаковий набір дескрипторів одночасно надає обидва варіанти: реактор може послідовно виконати десятки `try_`, щоб вивести чергу, і переходити до асинхронного очікування лише тоді, коли вона справді порожня.

## Основні особливості

- Пул послідовних портів: `UdpSock::bind_pool` прив’язує `cnt` послідовних портів. Якщо вказано порт `P`, послідовно виконується прив’язка до `P, P+1, …`; якщо порт дорівнює 0, спочатку виконується прив’язка до тимчасового порту, а потім подальші слоти прив’язуються, починаючи з порту, вибраного ядром, тому порти в пулі завжди залишаються послідовними. У разі вичерпання портів або невдачі для будь-якого слота всі вже прив’язані сокети синхронно звільняються, і жоден дескриптор не залишається.
- Передача керування дескриптором та пробивання NAT: `UdpSock::from_std` безпосередньо приймає прив'язаний стандартний сокет, не відкриваючи дескриптор заново; порти та стан ядра, обрані на етапі пробивання, зберігаються без змін; `from_unbound` приймає незареєстрований дескриптор. `connect` фіксує адресу протилежного кінця за замовчуванням, `into_connected` повертає `ConnectedUdp`, який утримує той самий дескриптор та зберігає адресу протилежного кінця, тож подальший обмін не вимагає передачі адреси.
- Пакетна обробка в одному системному виклику: `UdpSendBatch` зберігає пари «вантаж + адреса призначення» з обмеженням `BATCH_CAP` (64), `UdpRecvBatch` готує для кожного слота буфер запису та запис метаданих. Вони реалізують відповідно контракти власності `UdpBatch` та `UdpBatchMut`; доки ядро утримує вантаж, пакетний контейнер може безпечно повернутися. Повернуте значення — кількість пакетів, прийнятих ядром, що може бути меншою за довжину черги; `drain_front` прибирає відправлений префікс, після чого можна продовжити надсилання залишку, а пакетна відправка з порожньою чергою відхиляється як `EmptyBatch` без передачі в драйвер.
- Пуль слотів для отримання: `UdpRecvBatch::from_net_pool` запозичує блоки класу `SizeClass::K2` (2 КБ — один ethernet-кадр із заголовками протоколу) з внутрішньоядерного `NetBufPool`; під час стійкого сплеску відбувається лише повернення пулових блоків без подальшого розподілу. Кожен слот обнуляється один раз при завантаженні, тому `try_recv_batch` може безпечно передати ядру весь об'єм блоку.
- Налаштування розвантаження: `set_gro` вмикає/вимикає об'єднання при отриманні, `gso_max_seg` повертає максимальний вантаж одного сегмента (1 означає, що не підтримується), `set_tos_ecn` встановлює байт класу трафіку з бітами ECN. Платформи без підтримки приймають запит і зберігають попередню поведінку, тож викликаючому не потрібно визначати платформу.
- Неблокуюче виснаження: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` повертають `None` суто лише при `WouldBlock` або `EAGAIN`; всі інші результати (включно з жорсткими помилками) запаковуються в `Some`, тож реактор не сплутує жорстку помилку з «тимчасово немає даних» і не повторює спробу. `send_gso` та `try_send_gso` відхиляють запит як `InvalidSegSize` і повертають буфер, коли довжина сегмента дорівнює 0; один виклик `try_send_gso` обробляє не більше `BATCH_CAP` сегментів, довший буфер продовжується за кількістю повернутих байтів.

## Структура модулів

- `src/lib.rs`: оголошення модулів і плоскі re-експорти з кореня crate.
- `src/error.rs`: галужі помилок `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, а також перетворення в `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` та дві реалізації пакетних контрактів власності.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, охоронник закриття та всі шляхи відправки й отримання.
- `examples/udp_batch.rs`: повна демонстрація пакетної відправки 64 пакетів, пакетного виснаження та сегментованої відправки.

## Приклад використання

Наступний повний робочий приклад відповідає `examples/udp_batch.rs`:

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

## Обґрунтування проєкту

Пропускна здатність багатошляхової агрегації визначається двома факторами: скільки датаграм можна забрати за одне пробудження та скільки можна подати за один системний виклик. Посувова асинхронна обробка за пакетом під час інтенсивного сплеску сплачує пробудження станового автомата за кожний пакет; пакетний інтерфейс витискає 64 датаграми в один системний виклик, що в поєднанні з апаратною сегментацією (GSO на Linux, USO на Windows, `sendmsg_x` на macOS) та об'єднанням при отриманні (GRO/URO/`recvmsg_x`) у декілька разів збільшує кількість байтів, що переміщуються на одне пробудження.

Тому пакетні контейнери проєктовані із фіксованим обмеженням. `BATCH_CAP` — константа часу компіляції; довжини таблиць обох контейнерів не перевищують його, отже масштаб сплеску контролюється в єдиному місці. Вихідний пакет зберігає вантажі та адреси призначення в двох паралельних таблицях; до адреси звертаються за індексом без переходів між структурами. Вхідний пакет призначає кожному слоту один запис метаданих, у якому одночасно повертаються джерельна адреса, довжина вантажу, довжина розвантаженого сегмента та біти ECN.

Слоти для отримання безпосередньо беруться з 2-КБ класу внутрішньоядерного пулу. MTU 1500 байтів разом із заголовками протоколу точно вміщується в один блок; пулові блоки повертаються між сплесками, тому в стані рівноваги отримання не спричиняє розподілу в купі. Слоти обнуляються при завантаженні, весь об'єм блоку є ініціалізованими байтами, і неблокуюча пакетна отримання може передати ядру «сирий» зріз без ризику читання неініціалізованих даних.

Неблокуючі та асинхронні виклики спільно використовують той самий набір дескрипторів, відмінність лише в семантиці. Серія `try_` строго дотримується принципу «`None` тільки при `WouldBlock`/`EAGAIN`», тож реактор не буде помилятися при реальних помилках і не повторюватиме спроб; асинхронний інтерфейс і далі відповідає за блокування та пробудження. Викликаючий може спочатку виснажити чергу, а потім чекати, зводячи кількість пробуджень до того ж порядку, що й кількість сплесків.

Дескриптори лінійні. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` та `from_unbound` передають єдиного власника, а `close` та `into_connected` приймають його за значенням; під час знищення `sock_drop` синхронно звільняє ресурс у потоці виклику без виділення пам’яті, і лише явний виклик `close().await` очікує асинхронного закриття з боку драйвера та повертає помилку. Обидва шляхи не допускають витоку дескрипторів.
