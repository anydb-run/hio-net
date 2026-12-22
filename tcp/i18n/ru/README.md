[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

TCP-слой hio. На сокетном фундаменте [hio_net](https://docs.rs/hio_net) он предоставляет линейный сокетный билдер, лиснер, подключённый поток и разделённые половины, сводя привязку, подключение, приём и отправку в одноядерный цикл событий.

Интерфейс спроектирован вокруг владения: методы конфигурации потребляют и возвращают билдер, `bind`, `listen`, `connect` принимают дескриптор по значению, две раздельные половины разделяют один и тот же дескриптор и закрывают соединение при деструкции последней половины. Таким образом, один и тот же сокет не регистрируется дважды, а между половинами не требуется атомарный счётчик или блокировки.

Закрытие выполняется по двум путям: явный `close().await` ожидает завершения драйвера и возвращает ошибку закрытия, а деструкция через `sock_drop` синхронно освобождает дескриптор на основном потоке без аллокаций, не блокируя цикл событий.

## Основные возможности

- Повторное использование привязки в стиле «пробивания»: `TcpSock` устанавливает опции повторного использования через `set_reuse_addr` и `set_reuse_port`; `bind` открывает и привязывает локальный адрес; `connect` подключается напрямую по уже привязанному дескриптору, при этом локальный порт не меняется до и после соединения. Если привязка не выполнена, `connect` последовательно открывает новый дескриптор для каждого кандидата; при неудаче сначала синхронно освобождает дескриптор, затем пробует следующий. `connect_with` отправляет первый блок данных вместе с рукопожатием и возвращает буфер на всех путях неудачи.
- Двухрежимное прослушивание: `TcpListener::bind_reused` одновременно включает повторное использование адреса и порта, нескольким ядрам можно привязать один и тот же адрес, ядро распределяет новые подключения по соответствующим очередям; `TcpListener::bind` включает только повторное использование адреса, что позволяет перезапускаемому серверу напрямую занять прежний порт. `accept_unbound` возвращает ещё незарегистрированный дескриптор, `accept` принимает его на текущем ядре, `serve` обрабатывает последовательно на месте, `serve_concurrent` порождает задачу на текущем ядре для каждого подключения. При включённом гейте `mesh` `serve_dispatch` передаёт непривязанный дескриптор в `SockCorePort`, а стратегия размещения направляет его на наименее загруженное рабочее ядро.
- Компактный поток и управляемое получение: `TcpStream` в неактивном состоянии не удерживает ядрабуферы — дескриптор, общий драйвер и владелец пула, а также необязательное окно получения упакованы в состояние менее 128 байт. `recv_managed` заимствует блок из пула драйвера, `AsyncReadManaged::fill_buf` и `consume` читают непосредственно в этот блок, окно возвращается при полном потреблении.
- Запись без копирования по требованию: `AsyncWriteRent::write` всегда идёт по обычному пути отправки; `write_zc` явно выбирает режим без копирования — при достижении нагрузкой порога `SEND_ZC_THRESHOLD` (4096 байт) передача делегируется механизму без копирования драйвера, а меньшие нагрузки всё же копируются в ядро, чтобы не нести накладные расходы регистрации и обратного вызова завершения для малых кадров.
- Нулевой атомарный полнодуплексный dual-half: `split` выдаёт `ReadHalf` и `WriteHalf` по заимствованию — без аллокаций и без увеличения счётчика ссылок; `into_split` передаёт две половины, каждая владеющая общим стражем, при этом чтение и запись могут идти параллельно, дескриптор закрывается при деструкции последней половины. `OwnedReadHalf::reunite` объединяет две половины одного и того же потока обратно в `TcpStream`, забирая непоконченное окно получения; парирование между потоками возвращает `ReuniteError` с двумя половинами.

## Гейты фичей

| Фича             | Статус       | Назначение                                                                                               |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Сборка по умолчанию | Без фич | Локальная привязка, подключение, прослушивание, разделение и обмен данными, без зависимости от [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Не по умолчанию | Добавляет `TcpListener::serve_dispatch` и `TcpError::Mesh`, вводит зависимость от [hio_mesh](https://docs.rs/hio_mesh) |

## Структура модулей

- `src/lib.rs`: объявления модулей и реэкспорт на уровне корня crate.
- `src/error.rs`: варианты сбоя `TcpError` — `Net`, `Io`, `Closed`, `ManagedPending` и `Mesh`, а также преобразование в `std::io::Error`.
- `src/sock.rs`: сокетный билдер `TcpSock` и процессы привязки и подключения.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` и три цикла приёмки.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, управляемое окно получения и адаптивная отправка.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, внутренний общий страж и `ReuniteError`.
- `examples/tcp_echo.rs`: полный демонстрационный пример с повторным использованием прослушивания, punch-hole привязкой, echo через разделённые половины и управляемым чтением.

## Примеры использования

Приведённый ниже полный исполняемый пример соответствует `examples/tcp_echo.rs`:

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

## Контекст проектирования

Дескриптор может быть зарегистрирован лишь один раз — это ограничение определяет форму интерфейса. `bind` в `TcpSock` потребляет и возвращает сам себя; повторная привязка уже привязанного значения возвращает `InvalidInput`; `listen` и `connect` принимают дескриптор по значению, и вызывающая сторона не может продолжать его использование после передачи. Три шага, необходимые для punch-hole, закреплены как: опции повторного использования, привязка локального адреса, подключение к удалённой стороне.

При привязке одного и того же адреса нескольким лиснерам ядро распределяет новые подключения по разным очередям, межъядрое распределение не вызывает ни одного перемещения данных. `accept_unbound` возвращает ещё незарегистрированный дескриптор, поэтому стратегия размещения видит целевой адрес до того, как какое-либо ядро его примет; `serve_dispatch` передаёт дескриптор непосредственно рабочему ядру, устраняя лишний цикл регистрации на принимающем ядре и последующей миграции.

Поток откладывает выделение буферов ядра до момента реальной необходимости. Управляемое получение использует блок из пула для одного чтения; после потребления окна блок немедленно возвращается, и свободное соединение не занимает блоки. Обычное чтение продолжает заимствовать буфер вызывающего. Отправка без копирования требует регистрации памяти и ожидания завершения — фиксированные издержки на малых нагрузках нецелесообразны, поэтому `write_zc` переключается между режимами без копирования и копирования по порогу `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` в этом переключении не участвует и всегда идёт по обычному пути отправки.

Разделение происходит только в рамках одного ядра. Заимствованная половина не держит счётчик ссылок; владеющая половина использует `Rc` для общего доступа к одному охраннику; освобождение происходит синхронно при деструкции последней половины. Направления чтения и записи независимы, но слой готовности держит по одному ожидающему на каждое направление — две задачи не могут одновременно ожидать одно и то же направление. Охранник через `sock_drop` синхронно освобождает дескриптор в потоке вызова, не создавая задач, не полагаясь на исполнитель и не допуская утечек.
