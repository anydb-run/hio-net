[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

TCP ниво на hio. Въз основа на соковата база на [hio_net](https://docs.rs/hio_net) предоставя линеен соков строител, слушател, свързани потоци и разделени половинки, като събира привързване, свързване, получаване и изпращане в едноядрена събитийна петля.

Интерфейсът е проектиран според модела на собственост: методите за конфигурация консумират и връщат строителя, `bind`, `listen` и `connect` предават дескриптора по стойност, двете половинки от разделянето споделят един и същ дескриптор и затварят връзката при разрушаване на последната половинка. Един сок по този начин не се регистрира два пъти, а между половинките не са нужни атомни броячи или заключвания.

За затварянето има два пътя: експлицитното `close().await` изчаква драйвърът да завърши и връща грешка при затваряне, а деструкцията освобождава хандъла синхронно чрез `sock_drop` на главния поток, без аллокации, и не блокира цикъла на събитията.

## Основни характеристики

- Повторно обвързване с пробиване на дупки: `TcpSock` задава опциите за повторна употреба чрез `set_reuse_addr` и `set_reuse_port`, `bind` отваря и обвързва локалния адрес, `connect` извършва директно свързване върху вече обвързания хандъл, като локалният порт остава непроменен преди и след свързването. Когато не е обвързан, `connect` отваря нов хандъл за всеки кандидатски адрес последователно — при неуспех първо се освобождава синхронно, после се опитва следващият; `connect_with` праща първия товар като част от ръкостискането и връща буфера по всички пътища на неуспех.
- Двойн режим на слушане: `TcpListener::bind_reused` активира едновременно повторната употреба на адрес и порт, множество ядра могат да привързат един и същ адрес, а ядрото разпределя новите връзки в собствените си опашки; `TcpListener::bind` активира само повторна употреба на адрес, за да може рестартиран сървър да си възвърне оригиналния порт. `accept_unbound` връща все още нерегистриран дескриптор, `accept` поема на текущото ядро, `serve` обработва последователно на място, `serve_concurrent` създава задача на текущото ядро за всяка връзка. При активирането на функционалността `mesh`, `serve_dispatch` предава неprivързания дескриптор на `SockCorePort`, а стратегията за разпределяне го изпраща към ядрото с най-лек натоварване.
- Компактен поток и управлявано получаване: `TcpStream` не задържа ядрени буфери в бездейно състояние; дескрипторът, споделеният двигател и собственикът на пула, както и една опционална прозорец за получаване, се събират в състояние под 128 байта. `recv_managed` наема блок от пула на двигателя, `AsyncReadManaged::fill_buf` и `consume` четат директно върху този блок, а прозорецът се връща веднага след като се изпразни.
- Нулево-копирно записване по изискване: `AsyncWriteRent::write` винаги минава през обикновения път за изпращане; `write_zc` експлицитно избира нулево копиране и, когато товарът достигне `SEND_ZC_THRESHOLD` (4096 байта), го предава на нулево-копирното изпращане на драйвъра; по-малките товари се копират в ядрото, за да се избегнат разходите от регистриране и завършитни обратни повиквания за малки рамки.
- Нулеви атоми, двойни половинки, пълнодуплекс: `split` заема `ReadHalf` и `WriteHalf` като заеми, без алкация и без увеличаване на броя на референциите; `into_split` предава две половинки със собственост, всяка от които държи споделен страж; четенето и записването могат да се извършват едновременно, дескрипторът се затваря при разрушаване на последната половинка. `OwnedReadHalf::reunite` обединява двете половинки от един и същ поток обратно в `TcpStream` и поема все още неконсумирания прозорец за получаване; неспъряващо се съчетание от различни потоци връща `ReuniteError` с двете половинки.

## Портониране на функционалности

| Функционалност | Състояние | Роля                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Стандартно изграждане | Без функционалности | Локално привързване, свързване, слушане, разделяне и приемане/изпращане, без зависимост от [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | По избор | Добавя `TcpListener::serve_dispatch` и `TcpError::Mesh`, въвежда зависимост от [hio_mesh](https://docs.rs/hio_mesh) |

## Структура на модулите

- `src/lib.rs`: Декларации на модули и преизвеждане от корена на crate-а.
- `src/error.rs`: Погрешни клонове на `TcpError` — `Net`, `Io`, `Closed`, `ManagedPending` и `Mesh`, както и конверсия към `std::io::Error`.
- `src/sock.rs`: Строител `TcpSock` и потоци за привързване и свързване.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` и трите цикъла на приемане.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, управляван прозорец за получаване и адаптивно изпращане.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, вътрешен споделен страж и `ReuniteError`.
- `examples/tcp_echo.rs`: Пълна демонстрация на слушане с повторна употреба, привързване в стил NAT traversal, ехо през разделени половинки и управлявано четене.

## Примери за употреба

Следният пълноценен работещ пример съответства на `examples/tcp_echo.rs`:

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

## Проектиране и контекст

Дескрипторът може да се регистрира само веднъж; това ограничение определя формата на интерфейса. `bind` на `TcpSock` консумира и връща себе си; повторно привързване на вече привързана стойност дава `InvalidInput`; `listen` и `connect` приемат дескриптора по стойност, което прави невъзможно по-нататъшното му използване от повикващия. Стъпките за NAT traversal са фиксирани: опции за повторна употреба, привързване на локалния адрес, свързване към контрагента.

Когато слушатели привързват един и същ адрес, ядрото разпределя новите връзки в различни опашки, а натоварването между ядра не предизвиква дори едно преместване на данни. `accept_unbound` връща нерегистриран дескриптор, така че стратегията за разпределяне може да види целевия адрес преди всяко ядро да поеме връзката; `serve_dispatch` предава дескриптора директно на работното ядро, избягвайки обикалянето за регистрация на приемащото ядро и последваща миграция.

Потокът отлага ядрените буфери до реалната нужда. Управляваният получател използва блок от пула за едно четене; щом прозорецът бъде консумиран, блокът се връща веднага и свободните връзки не заемат блокове; обикновеното четене продължава да ползва буфера на повикващата страна. Нулево-копирното изпращане изисква регистриране на памет и изчакване за завършване, а фиксираният разход върху малки товари не се изплаща, затова `write_zc` превключва между нулево копиране и обикновено копиране според `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` не участва в това превключване и винаги минава през обикновено изпращане.

Разделянето се извършва само в рамките на едно ядро. Заемната половина не държи броене на референции; собствеността споделя съхранител чрез `Rc`, и последната половина освобождава синхронно при деструкция. Посоките четене и запис са независими, но слойът за готовност поддържа само един очакващ на посока — две задачи не могат едновременно да очакват една и съща посока. Съхранителят освобождава хандъла синхронно през `sock_drop` на текущия поток, без разпределяне на задачи, без зависимост от изпълнител и без изтичане.
