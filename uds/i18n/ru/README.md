[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Unix-доменный сокетный слой для hio. На базе интерфейса `UdsDriver` из [hio_trait](https://docs.rs/hio_trait) предоставляет подключённые потоки, слушатели и половинки чтения/записи, сводя локальный IPC, SSH Agent и подобные коммуникации в рамках одной машины в событийный цикл одиночного ядра.

Интерфейс принимает только `Path`, не раскрывая типы дескрипторов, структуры адресов или платформенные константы; все низкоуровневые возможности делегированы драйверу, в crate нет ни одной строки условной платформенной компиляции и отсутствуют зависимости от TCP, UDP, DNS, файлов или синхронных пакетов.

Хэндлы управляются по модели владения: `connect`, `accept` и `accept_unbound` передают зарегистрированные или ещё не зарегистрированные хэндлы, `close().await` ждёт завершения закрытия со стороны драйвера и возвращает ошибку, а деструкция через `sock_drop` синхронно освобождает хэндл в вызывающем потоке без выделений. Две половины, полученные при разделении, разделяют общий guard, и соединение закрывается только при деструкции последней половины, поэтому атомные счётчики и блокировки не требуются.

## Ключевые особенности

- Привязка по пути и устаревшие пути: `UnixListener::bind` и `bind_with_backlog` лишь передают путь в `UdsDriver::uds_bind`. О решение о возможности повторного использования устаревшей записи принимает драйвер; данный пакет никогда не удаляет файлы вслепую, поэтому не затирает слушающий сокет или нерелевантный файл.
- Два вида циклов принятия: `accept_unbound` возвращает незарегистрированный дескриптор, вызывающий код может перехватить его в текущем ядре или сначала передать стратегии размещения; `accept` перехватывает в текущем ядре; `serve` последовательно обрабатывает соединения на месте; `serve_concurrent` порождает локальную задачу ядра для каждого соединения, и медленный обработчик не тормозит цикл принятия.
- Разделение на заимствование и владение: `split` выдаёт `ReadHalf` и `WriteHalf` без аллокации и увеличения счётчика ссылок; `into_split` возвращает две половинки с владением, каждая из которых держит разделяемый страж, чтение и запись могут протекать одновременно в двух задачах, а дескриптор закрывается при деструкции последней половинки. `OwnedReadHalf::reunite` объединяет две половинки одного потока обратно в `UnixStream`; несостоявшаяся пара из разных потоков возвращает `ReuniteError` с обеими половинками.
- Необязательная передача дескрипторов: при реализации драйвером `UdsHandlePassDriver` методы `send_with_handle` и `recv_with_handle` атомарно отправляют и принимают нативные дескрипторы в одном сообщении, что позволяет передать открытый файл или сокет процессу на той же машине.

## Структура модулей

- `src/lib.rs`: объявления модулей и повторный экспорт на корне crate.
- `src/error.rs`: ветки ошибок `UdsError` — `Net`, `Io`, `Closed` — а также преобразование в `std::io::Error`.
- `src/stream.rs`: `UnixStream`, соединения и перехват, закрытие, передача хэндлов и синхронное освобождение хэндлов при деструкции.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` и два вида циклов принятия.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, внутренний разделяемый страж и `ReuniteError`.
- `examples/uds_agent.rs`: демонстрация запросов/ответов эмулятора SSH Agent с кадрами, имеющими префикс длины.

## Примеры использования

Ниже приведён полностью исполняемый пример, соответствующий `examples/uds_agent.rs`, работающий на детерминированном в-памяти бэкенде с одинаковым поведением на всех платформах:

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

## Контекст проектирования

Локальный поток не имеет сетевого адреса — лишь один путь. После унификации адреса в `Path` вызывающему коду не нужно знать тип дескриптора, способ кодирования `sockaddr_un` или платформенные константы; привязка, прослушивание, принятие и подключение полностью лежат на `UdsDriver`, поэтому в crate отсутствует платформенная условная компиляция.

Семантика устаревших путей делегирована драйверу, поскольку только он знает причины неудачи привязки на данной платформе. На macOS и Linux предварительным пробным соединением можно различить «никто не слушает» и «файл всё ещё в использовании»; правила `AF_UNIX` на Windows отличаются; если бы `hio_uds` самостоятельно выполнял `remove_file`, он мог удалить активный слушающий путь или нерелевантный файл.

Закрытие линейное. Явный `close().await` ожидает завершения закрытия со стороны драйвера и возвращает ошибку; деструкция через `sock_drop` синхронно освобождает хэндл в вызывающем потоке без выделений, не полагаясь на рантайм. Ни один из двух путей не приводит к утечке дескриптора. Разделение происходит только в рамках одного ядра: заимствованная половина — это просто две общие ссылки, а владеющая половина использует `Rc` для разделения общего guard; синхронное освобождение выполняется при деструкции последней половины. Направления чтения и записи независимы, но слой готовности удерживает не более одного ожидателя на каждое направление, поэтому две задачи не могут одновременно ждать одно и то же направление.
