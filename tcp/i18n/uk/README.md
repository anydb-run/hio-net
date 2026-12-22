[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

TCP-шар hio. На сокетній базі [hio_net](https://docs.rs/hio_net) він надає лінійний конструктор сокетів, слухача, підключений стрімен і розділені напівчастини, зводячи прив'язування, підключення, отримання та надсилання до подійного циклу на одному ядрі.

Інтерфейс проєктовано за моделлю володіння: методи налаштування споживають і повертають конструктор, `bind`, `listen`, `connect` передають дескриптор за значенням; дві розділені напівчастини ділять спільний дескриптор і закривають з'єднання при знищенні останньої. Тож один і той самий сокет не реєструється двічі, а між напівчастинами не потрібен атомарний лічильник чи замки.

Закриття має два шляхи: явний `close().await` очікує завершення драйвера та повертає помилку закриття, а деструктор через `sock_drop` синхронно звільняє дескриптор у головному потоку без розподілу пам'яті, не блокуючи цикл подій.

## Основні особливості

- Прив'язування з повторним використанням у стилі проколювання: `TcpSock` встановлює опції повторного використання через `set_reuse_addr` та `set_reuse_port`, `bind` відкриває та прив'язує локальну адресу, `connect` встановлює з'єднання безпосередньо на вже прив'язаному дескрипторі, локальний порт залишається незмінним до та після з'єднання. Якщо прив'язування не виконано, `connect` відкриває новий дескриптор для кожної кандидатської адреси по черзі, синхронно звільняючи невдалу спробу, перш ніж пробувати наступну; `connect_with` дозволяє першому навантаженню піти разом із рукопожаттям і повертає буфер на всіх шляхах збою.
- Дворежимне слухання: `TcpListener::bind_reused` одночасно вмикає повторне використання адреси та порту — кілька ядер можуть прив'язуватись до тієї самої адреси, а ядро розподіляє нові з'єднання по власних чергах; `TcpListener::bind` вмикає лише повторне використання адреси, щоб перезапущений сервер безпосередньо повернув початковий порт. `accept_unbound` повертає незареєстрований дескриптор, `accept` приймає на поточному ядрі, `serve` обробляє послідовно на місці, `serve_concurrent` створює завдання на ядрі для кожного з'єднання. Після ввімкнення функції `mesh` команда `serve_dispatch` передає неприв'язаний дескриптор у `SockCorePort`, а стратегія розміщення надсилає його на найдоступніше робоче ядро.
- Компактний стрімен і кероване отримання: у стані простою `TcpStream` не утримує буферів ядра — дескриптор, спільний драйвер і власник пулу, а також необов'язкове вікно отримання поміщуються в стан менший за 128 байтів. `recv_managed` позичає блок із пулу драйвера; `AsyncReadManaged::fill_buf` та `consume` читають безпосередньо з цього блоку, і вікно повертається, щойно прочитане.
- Запис без копіювання за потреби: `AsyncWriteRent::write` завжди йде звичайним шляхом відправки; `write_zc` явним чином обирає запис без копіювання, передаючи навантаження драйверу, коли воно досягає `SEND_ZC_THRESHOLD` (4096 байт), менші навантаження все ще копіюються в ядро, щоб уникнути вартості реєстрації та зворотних викликів завершення для малих кадрів.
- Безатомарні напівчастини у повному дуплексі: `split` позичає `ReadHalf` та `WriteHalf` без виділення і без збільшення лічильника посилань; `into_split` видає дві напівчастини з правами володіння, кожна з яких тримає спільного охоронця, — читання і запис можуть відбуватись одночасно, а дескриптор закривається при знищенні останньої напівчастини. `OwnedReadHalf::reunite` об'єднує дві напівчастини одного стрімена назад у `TcpStream`, забираючи неспожите вікно отримання; поєднання напівчастин із різних стріменів повертає `ReuniteError` з двома напівчастинами.

## Керування функціями

| Функція     | Статус   | Призначення                                                                                              |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Типовий збірка | Без функцій | Локальне прив'язування, підключення, слухання, розділення та обмін даними; не залежить від [hio_mesh](https://docs.rs/hio_mesh)                       |
| `mesh`   | Не типово | Додає `TcpListener::serve_dispatch` та `TcpError::Mesh`, впроваджує залежність від [hio_mesh](https://docs.rs/hio_mesh) |

## Структура модулів

- `src/lib.rs`: оголошення модулів та повторний експорт у корені crate.
- `src/error.rs`: гілки помилок `TcpError` — `Net`, `Io`, `Closed`, `ManagedPending` та `Mesh`, а також перетворення на `std::io::Error`.
- `src/sock.rs`: конструктор `TcpSock` та процеси прив'язування й підключення.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` та три цикли приймання.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, кероване вікно отримання та адаптивне надсилання.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, внутрішній спільний охоронець та `ReuniteError`.
- `examples/tcp_echo.rs`: повний демонстративний приклад із повторним слуханням, прив'язуванням через «дірку», ехом на розділених напівчастинах і керованим читанням.

## Приклади використання

Нижче наведено повний робочий приклад, що відповідає `examples/tcp_echo.rs`:

```rust
//! Echo one payload through a reused listener and a split, full-duplex stream.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, io, net::Ipv4Addr, rc::Rc};

use hio_buf::IoBufExt;
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_tcp::{OwnedReadHalf, OwnedWriteHalf, SEND_ZC_THRESHOLD, TcpListener, TcpSock};
use hio_trait::{AsyncReadManaged, AsyncReadRent, DriverCfg, TcpDriver};

/// Sends the whole initialized prefix through the shared write half.
///
/// A send may accept only part of the payload, so the unsent tail is retried as
/// a slice of the returned buffer.
async fn send<D: TcpDriver>(wr: &OwnedWriteHalf<D>, mut buf: Vec<u8>) -> io::Result<Vec<u8>> {
  let mut sent = 0;
  while sent < buf.len() {
    let (res, view) = wr.write_zc(buf.slice(sent..)).await;
    buf = view.into_inner();
    match res? {
      0 => return Err(io::Error::from(io::ErrorKind::WriteZero)),
      cnt => sent += cnt,
    }
  }
  Ok(buf)
}

/// Echoes every received byte back through the shared halves.
async fn echo<D: TcpDriver>(
  mut rd: &OwnedReadHalf<D>,
  wr: &OwnedWriteHalf<D>,
) -> io::Result<usize> {
  let mut total = 0;
  // One buffer is reused across iterations; a receive replaces its prefix.
  let mut buf = vec![0u8; SEND_ZC_THRESHOLD];
  loop {
    let (res, back) = rd.read(buf).await;
    let cnt = res?;
    buf = back;
    if cnt == 0 {
      return Ok(total);
    }
    total += cnt;
    // `write_zc` takes the zero-copy path at or above 4 KiB and copies below.
    buf = send(wr, buf).await?;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Address and port reuse lets several cores bind the same listening address.
  let listener = TcpListener::bind_reused(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let addr = listener.local_addr()?;

  exec.block_on(async move {
    // Reuse flags let the client pick its local port before connecting, so the
    // bound address survives the handshake.
    let bound = TcpSock::new_v4(core.clone())
      .set_reuse_addr(true)
      .set_reuse_port(true)
      .set_nodelay(true)
      .bind((Ipv4Addr::LOCALHOST, 0))?;
    let local = bound.local_addr()?;
    let client = bound.connect(addr).await?;

    let (server, peer) = listener.accept().await?;
    assert_eq!(peer, local);

    // The server halves run on their own task: one direction reads while the
    // other writes.
    let (rd, wr) = server.into_split();
    let echo_task = spawn_local(async move { echo(&rd, &wr).await });

    // The client writes from its own task while this task reads the echoes.
    let (mut crd, cwr) = client.into_split();
    let payload = vec![b'e'; SEND_ZC_THRESHOLD];
    let writer = spawn_local(async move {
      let buf = send(&cwr, payload).await?;
      Ok::<_, io::Error>((cwr, buf))
    });

    // Managed windows read the echo: fill, copy the bytes, then consume them.
    let mut got = Vec::with_capacity(SEND_ZC_THRESHOLD);
    while got.len() < SEND_ZC_THRESHOLD {
      let window = crd.fill_buf().await?;
      if window.is_empty() {
        return Err(io::Error::new(
          io::ErrorKind::UnexpectedEof,
          "echo ended before the payload came back",
        ));
      }
      let cnt = window.len().min(SEND_ZC_THRESHOLD - got.len());
      got.extend_from_slice(&window[..cnt]);
      crd.consume(cnt);
    }

    let (cwr, echoed) = writer.await??;
    assert_eq!(echoed, got);

    // Rejoining the halves restores one stream, which is closed explicitly.
    let stream = crd.reunite(cwr).expect("halves belong to the same stream");
    stream.close().await?;

    let total = echo_task.await??;
    assert_eq!(total, SEND_ZC_THRESHOLD);
    println!("echoed {total} bytes");

    // The same address stays reusable: a second live listener shares `addr`.
    let second = TcpListener::bind_reused(core, addr)?;
    assert_eq!(second.local_addr()?, addr);

    second.close().await?;
    listener.close().await?;
    Ok(())
  })?;
  Ok(())
}
```

## Контекст проєкту

Дескриптор можна зареєструвати лише раз, і це обмеження визначає форму інтерфейсу. `bind` у `TcpSock` споживає і повертає себе; повторне прив'язування вже прив'язаного значення повертає `InvalidInput`; `listen` та `connect` забирають дескриптор за значенням, і викликаючий не може продовжувати користуватись ним після передачі. Три кроки, потрібні для «дірки», зафіксовано: опції повторного використання, прив'язування локального адресу, підключення до кінцевого вузла.

Коли слухачі прив'язуються до тієї самої адреси, ядро розподіляє нові з'єднання по різних чергах, і між'ядерний розподіл не потребує переміщення даних. `accept_unbound` повертає незареєстрований дескриптор, тому стратегія розміщення може бачити цільовий адрес до того, як будь-яке ядро його прийме; `serve_dispatch` передає дескриптор безпосередньо робочому ядру, уникуючи зайвого циклу реєстрації на приймальному ядрі й подальшого переміщення.

Потік відкладає використання буферів ядра до моменту, коли вони дійсно знадобляться. Керуване отримання використовує блоки пулу для одного читання, повертаючи їх негайно після споживання вікна; бездіяльні з'єднання не займають блоки; звичайне читання продовжує запозичувати буфер викликаючої сторони. Запис без копіювання потребує реєстрації пам'яті та очікування завершення, стала вартість на малих навантаженнях невигідна, тому `write_zc` перемикається між записом без копіювання та копіюванням за `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` не бере участі в цьому перемиканні, завжди йде звичайним шляхом відправки.

Розбиття відбувається лише всередині одного ядра. Запозичена половина не тримає лічильник посилань; власницька половина спільно використовує охоронця через `Rc`, і при деструкції останньої половини звільнення відбувається синхронно. Напрямки читання та запису незалежні, але шар готовності тримає лише одного очікувача на кожен напрямок, два завдання не можуть одночасно чекати на той самий напрямок. Охоронець через `sock_drop` синхронно звільняє дескриптор у потоці виклику, не розподіляє завдань, не залежить від виконавця та не спричиняє витоку.
