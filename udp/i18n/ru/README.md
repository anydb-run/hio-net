[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

UDP-слой hio. Поверх сокетной основы [hio_net](https://docs.rs/hio_net) и контракта драйвера датаграмм [hio_trait](https://docs.rs/hio_trait) он предоставляет привязку пула портов, подключённые сокеты, пакетную отправку и приём по 64 пакета, настройку разгрузки для сегментации и объединения, а также неблокирующий быстрый путь без переключения корутин при интенсивных всплесках.

Стек датаграмм работает на двух скоростях. Асинхронный интерфейс приостанавливает задачу и пробуждает её, когда ядро продвинулось; семейство `try_` выполняет только один системный вызов и немедленно возвращает `None`, если сокет пуст. Один и тот же набор дескрипторов предоставляет оба варианта: реактор может сначала выполнить несколько десятков вызовов `try_` подряд, чтобы опустошить очередь, и перейти к асинхронному ожиданию, только когда она действительно пуста.

## Основные особенности

- Пул последовательных портов: `UdpSock::bind_pool` привязывает `cnt` последовательных портов. При указанном порте `P` привязываются `P, P+1, …`; при порте 0 сначала привязывается временный порт, а затем выбранный ядром порт используется для привязки последующих слотов, в результате чего порты в пуле всегда остаются последовательными. При исчерпании портов или сбое любого слота все уже привязанные сокеты синхронно освобождаются, дескрипторы не остаются.
- Захват дескриптора и пробивание NAT: `UdpSock::from_std` напрямую принимает уже привязанный стандартный сокет, не открывая дескриптор заново; выбранный на этапе пробивания NAT порт и состояние ядра сохраняются без изменений; `from_unbound` принимает ещё не зарегистрированный дескриптор. `connect` закрепляет удалённый узел по умолчанию, `into_connected` возвращает `ConnectedUdp`, владеющий тем же дескриптором; последний хранит адрес удалённого узла, поэтому при дальнейшей отправке и приёме адрес больше не передаётся.
- Пакетная обработка одним системным вызовом: `UdpSendBatch` хранит пары из полезной нагрузки и адреса назначения с верхним пределом `BATCH_CAP` (64), а `UdpRecvBatch` подготавливает для каждого слота записываемый буфер и запись метаданных. Оба реализуют контракты владения `UdpBatch` и `UdpBatchMut` соответственно, поэтому контейнер пакетной обработки может безопасно вернуться, пока ядро удерживает полезную нагрузку. Возвращаемый счётчик — число пакетов, принятых ядром; он может быть меньше длины очереди. `drain_front` удаляет этот отправленный префикс, после чего можно отправить остаток; пакетная отправка пустой очереди отклоняется с `EmptyBatch`, не передаваясь драйверу.
- Пул слотов приёма: `UdpRecvBatch::from_net_pool` заимствует из `NetBufPool` в ядре рантайма блоки класса `SizeClass::K2` (2 КБ — один кадр Ethernet плюс заголовки протоколов); при стабильных всплесках происходит лишь повторное использование блоков пула, без новых выделений. Каждый слот обнуляется один раз при заполнении, поэтому `try_recv_batch` может безопасно передать ядру всю ёмкость блока.
- Настройка разгрузки: `set_gro` включает и отключает объединение при приёме, `gso_max_seg` сообщает максимальную полезную нагрузку одного сегмента (1 означает, что поддержка отсутствует), `set_tos_ecn` задаёт байт класса трафика, содержащий биты ECN. На неподдерживаемых платформах запрос принимается без изменения поведения, поэтому вызывающей стороне не нужно проверять платформу.
- Неблокирующее опустошение: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` возвращают `None` строго только при `WouldBlock` или `EAGAIN`; все остальные результаты (включая фатальные ошибки) обёрнуты в `Some`, поэтому реактор не примет фатальную ошибку за «данных пока нет» и не станет повторять попытку. При нулевой длине сегмента `send_gso` и `try_send_gso` отклоняют вызов с `InvalidSegSize` и возвращают буфер; один вызов `try_send_gso` охватывает не более `BATCH_CAP` сегментов, а отправка более длинного буфера продолжается с учётом возвращённого числа байтов.

## Структура модулей

- `src/lib.rs`: объявления модулей и плоские реэкспорты в корне крейта.
- `src/error.rs`: варианты ошибок `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, а также преобразование в `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` и две реализации типажей владения для пакетной обработки.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, страж закрытия и все пути отправки и приёма.
- `examples/udp_batch.rs`: полная демонстрация пакетной отправки 64 пакетов, пакетного опустошения и сегментированной отправки.

## Пример использования

Ниже приведён полный работающий пример, соответствующий `examples/udp_batch.rs`:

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

## Предпосылки проектирования

Пропускная способность при агрегации нескольких путей зависит от двух факторов: сколько датаграмм можно забрать за одно пробуждение и сколько — передать за один системный вызов. При асинхронной отправке и приёме по одному пакету в условиях интенсивного всплеска на каждый пакет приходится отдельное пробуждение конечного автомата; пакетный интерфейс умещает 64 датаграммы в один системный вызов, а в сочетании с аппаратной сегментацией (GSO в Linux, USO в Windows, `sendmsg_x` в macOS) и объединением при приёме (GRO/URO/`recvmsg_x`) число байтов, переносимых за одно пробуждение, возрастает многократно.

Поэтому контейнеры пакетной обработки спроектированы с фиксированным верхним пределом. `BATCH_CAP` — константа времени компиляции, длина таблиц обоих контейнеров её не превышает, а ограничение на масштаб всплеска задаётся только в одном месте. Контейнер отправки размещает полезную нагрузку и адреса назначения в двух параллельных таблицах и получает адрес по индексу, без переходов между структурами; контейнер приёма снабжает каждый слот записью метаданных, возвращая за один раз адрес источника, длину полезной нагрузки, длину сегмента оффлоада и биты ECN.

Слоты приёма напрямую берутся из блоков класса 2 КБ пула ядра рантайма. MTU 1500 байт вместе с заголовками протоколов как раз помещается в один блок; блоки пула многократно используются повторно между всплесками, поэтому в установившемся режиме приём не вызывает выделений в куче. Слоты обнуляются при заполнении, поэтому вся их ёмкость состоит из инициализированных байтов, и неблокирующий пакетный приём может передать ядру срез напрямую, без чтения неинициализированной памяти.

Неблокирующий и асинхронный интерфейсы используют один и тот же набор дескрипторов и различаются только семантикой. Семейство `try_` строго следует правилу «`None` возвращается только при `WouldBlock`/`EAGAIN`», поэтому при реальной ошибке реактор не будет по ошибке повторять попытку; асинхронный интерфейс по-прежнему отвечает за приостановку и пробуждение. Вызывающая сторона может сначала опустошить очередь, а затем перейти к ожиданию, сократив число пробуждений до величины того же порядка, что и число всплесков.

Дескрипты линейны. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` передают едественного владельца; `close` и `into_connected` забирают по значению. Деструкция через `sock_drop` синхронно освобождает без аллокаций в потоке вызывающего; явное `close().await` ожидает асинхронного закрытия драйвером и возвращает ошибку. Оба пути не приводят к утечке дескрипторов.
