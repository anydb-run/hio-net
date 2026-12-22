[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Шар Unix-доменних сокетів hio. На інтерфейсі шляхів `UdsDriver` з [hio_trait](https://docs.rs/hio_trait) він надає підключені потоки, слухачі та половинки читання/запису, об'єднуючи локальний IPC, SSH Agent і подібний мішаний комунікаційний трафік на одній машині в подієвий цикл єдиного ядра.

Інтерфейс розпізнає лише `Path`, не видає типів дескрипторів, адресних структур чи платформних констант; усі нижньорівневі можливості делеговані драйверу, у crate не міститься жодного рядка платформної умовної компіляції, і немає залежностей від TCP, UDP, DNS, файлів чи синхронних пакетів.

Дескриптори управляються за власністю: `connect`, `accept` та `accept_unbound` передають зареєстровані або ще незареєстровані дескриптори, `close().await` чекає, доки драйвер завершить закриття, і повертає помилку; деструктор через `sock_drop` синхронно звільняє дескриптор на потоці виклику без жодного виділення пам'яті. Дві половини, отримані від розбиття, спільно використовують один захисник, і з'єднання закривається лише при знищенні останньої половини, тому атомний лічильник чи блок не потрібні.

## Основні особливості

- Прив'язка шляху та застарілі шляхи: `UnixListener::bind` і `bind_with_backlog` лише передають шлях `UdsDriver::uds_bind`. Вирішення про те, чи можна вилучити застарілий запис, приймає драйвер; цей пакет ніколи не видаляє файли внаслідок, тому не перезапише активний слухаючий сокет чи сторонній файл.
- Два цикл accept: `accept_unbound` повертає незареєстрований дескриптор, викликаючий може призначити його на поточне ядро або спершу передати стратегії розміщення; `accept` призначає на поточне ядро; `serve` обробляє з'єднання послідовно на місці; `serve_concurrent` створює окремий завдання на поточному ядрі для кожного з'єднання, і повільні обробники не затримують цикл accept.
- Позичене та власницьке розділення: `split` видає `ReadHalf` і `WriteHalf` у запозиченому вигляді — без алікацій і без збільшення лічильника посилань; `into_split` видає дві власницькі половинки, кожна з яких тримає спільний захисник, тож читання і запис можуть іти паралельно в двох завданнях, а дескриптор закривається, коли знищується остання половинка. `OwnedReadHalf::reunite` повертає дві половинки того самого потоку назад у `UnixStream`; поєднання половінок з різних потоків повертає `ReuniteError` з обидвома половинками.
- Необов'язкова передача дескрипторів: якщо драйвер реалізує `UdsHandlePassDriver`, `send_with_handle` та `recv_with_handle` атомарно передають і приймають нативні дескриптори в межах одного повідомлення, що дозволяє передати відкритий файл або сокет процесу на тій самій машині.

## Структура модулів

- `src/lib.rs`: оголошення модулів і перевидання на рівні кореня crate.
- `src/error.rs`: гілки помилок `UdsError` — `Net`, `Io`, `Closed` — і перетворення на `std::io::Error`.
- `src/stream.rs`: `UnixStream`, з'єднання та перехоплення, закриття, передача дескрипторів, а також синхронне звільнення дескриптора при деструкції.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` і два цикл accept.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, внутрішній спільний захисник і `ReuniteError`.
- `examples/uds_agent.rs`: демонстраційний клієнт-серверний запит/відповідь імітації SSH Agent із кадрами з префіксом довжини.

## Приклад використання

Нижче наведено повний робочий приклад, що відповідає `examples/uds_agent.rs`; він працює на детермінованому впам'яті.backend і поведінковий ідентичний на всіх платформах:

```rust
//! Simulated SSH agent request and response over a Unix domain socket.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform. Every message is a `u32` big-endian length followed by
//! that many payload bytes, the framing a real agent uses.

use std::{error::Error, io, path::Path, rc::Rc};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{AsyncReadRent, AsyncWriteRent, DriverCfg};
use hio_uds::{UnixListener, UnixStream};

/// Length of the big-endian frame prefix.
const HEAD_LEN: usize = 4;

/// Payload of one simulated `SSH_AGENTC_SIGN_REQUEST`.
const REQUEST: &[u8] = b"sign this payload";

/// Local path of the simulated agent socket.
const AGENT_PATH: &str = "/tmp/hio_uds_agent_demo.sock";

/// Writes one length-prefixed frame.
async fn write_frame<S: AsyncWriteRent>(sink: &mut S, payload: &[u8]) -> io::Result<()> {
  let len = u32::try_from(payload.len()).expect("frame length fits u32");
  let mut framed = Vec::with_capacity(HEAD_LEN + payload.len());
  framed.extend_from_slice(&len.to_be_bytes());
  framed.extend_from_slice(payload);
  let (res, _buf) = sink.write_all(framed).await;
  res
}

/// Reads one length-prefixed frame.
async fn read_frame<S: AsyncReadRent>(src: &mut S) -> io::Result<Vec<u8>> {
  let (res, head) = src.read_exact(vec![0u8; HEAD_LEN]).await;
  res?;
  let len = usize::try_from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]))
    .expect("frame length fits usize");
  let (res, body) = src.read_exact(vec![0u8; len]).await;
  res?;
  Ok(body)
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // The path is bound once; the driver decides whether a stale entry may be
  // reclaimed, so a live agent is never replaced.
  let listener = UnixListener::bind(core.clone(), Path::new(AGENT_PATH))?;

  exec.block_on(async move {
    // The agent accepts one connection, answers the request and closes.
    let agent_task = spawn_local(async move {
      let mut agent = listener.accept().await?;
      let request = read_frame(&mut agent).await?;
      let mut response = vec![0x0e];
      response.extend_from_slice(&[0x42; 256]);
      write_frame(&mut agent, &response).await?;
      Ok::<_, io::Error>(request)
    });

    // The client connects and splits, so one direction writes while the other
    // reads the reply through the shared half.
    let client = UnixStream::connect(core, Path::new(AGENT_PATH)).await?;
    let (rd, wr) = client.into_split();
    let mut out = &wr;
    write_frame(&mut out, REQUEST).await?;
    let mut src = &rd;
    let response = read_frame(&mut src).await?;

    let request = agent_task.await??;
    assert_eq!(request, REQUEST);
    assert_eq!(response.len(), 257);
    println!("agent answered {} bytes", response.len());
    Ok::<(), io::Error>(())
  })?;
  Ok(())
}
```

## Контекст проєктування

Локальні потоки не мають мережевої адреси — лише один шлях. Після уніфікації адреси в `Path` викликаючий не повинен знати тип дескриптора, спосіб кодування `sockaddr_un` чи платформні константи; прив'язка, слухання, accept і підключення повністю покладені на `UdsDriver`, тому в crate немає платформної умовної компіляції.

Семантику застарілих шляхів передано драйверу, бо лише драйвер знає причини невдачі прив'язки на цій платформі. На macOS і Linux можна спочатку виконати розвідувальне підключення, щоб відрізнити «ніхто не слухає» від «файл досі у використанні»; правила `AF_UNIX` на Windows відрізняються. Якби `hio_uds` сам виконував `remove_file`, він міг би видалити активний слухаючий шлях чи сторонній файл.

Закриття лінійне. Явне `close().await` чекає завершення драйвером і повертає помилку; деструктор через `sock_drop` синхронно звільняє дескриптор на потоці виклику без виділення пам'яті, без залежності від виконавця — жодна з двох течій не призводить до витоку дескрипторів. Розбиття відбувається лише в межах одного ядра: запозичена половина — це просто два спільні посилання; половина з власністю використовує `Rc` для спільного захисника, і синхронне звільнення відбувається при знищенні останньої половини. Напрямки читання й запису незалежні, але шар готовності утримує лише одного очікувача на кожен напрямок, тому два завдання не можуть одночасно чекати на той самий напрямок.
