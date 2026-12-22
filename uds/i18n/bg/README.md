[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Слой на Unix доменни сокъчета в hio. Осигурява свързани потоци, слушатели и половинки за четене/писане върху пътечния интерфейс на `UdsDriver` от [hio_trait](https://docs.rs/hio_trait), като побира локалната IPC, SSH Agent и подобни съобщения в рамките на една машина в едноядрен цикъл на събития.

Интерфейтът разпознава само `Path`, не излага типове на дескриптори, адресни структури или платформени константи; всички базови възможности са делегирани на драйвера, в crate-а няма нито един ред с платформена условна компилация и няма зависимости от TCP, UDP, DNS, файлове или синхронни пакети。

Управлението на дескрипторите се основава на собствеността: `connect`, `accept` и `accept_unbound` предават регистриран или все още нерегистриран дескриптор, `close().await` изчаква драйверът да завърши затварянето и връща евентуална грешка, а при унищожаване `sock_drop` освобождава синхронно, без заделяния, в извикващата нишка. Двете половини, получени при разделяне, споделят един и същ пазач; връзката се затваря едва когато последната половина бъде унищожена, така че не са необходими атомарно броене или заключвания.

## Основни характеристики

- Свързване на път и остарели пътища: `UnixListener::bind` и `bind_with_backlog` просто предават пътя на `UdsDriver::uds_bind`. Решението дали остарелият запис може да бъде освободен поема драйверът; този пакет никога не премахва файлове сляпо, затова не закрива слушащ сокет или нерелевантен файл。
- Два цикъла на приемане: `accept_unbound` връща нерегистриран ръкав; повикващият може да поеме управлението в текущото ядро или първо да го предаде на политика за разполагане; `accept` поема управлението в текущото ядро; `serve` обработва връзките последователно на място; `serve_concurrent` стартира задача в текущото ядро за всяка връзка, така че бавен обработчик не задръпва цикъла на приемане。
- Разделяне чрез заимстване и собственост: `split` отдава `ReadHalf` и `WriteHalf` по заимстване, без алокация и без увеличаване на броя на препратките; `into_split` връща две половинки със собственост, всяка държаща общ гард, като четенето и писането могат да протичат едновременно в две задачи; ръкавът се затваря при деконструиране на последната половинка. `OwnedReadHalf::reunite` обединява двете половинки на един и същ поток обратно в `UnixStream`; при несъответствие между потоци се връща `ReuniteError` съдържащ и двете половинки。
- Незадължително предаване на дескриптори: когато драйверът реализира `UdsHandlePassDriver`, `send_with_handle` и `recv_with_handle` извършват атомно изпращане/приемане на нативни дескриптори в едно съобщение, за да предадат отворен файл или сокет на процес на същата машина。

## Структура на модулите

- `src/lib.rs`: декларации на модули и повторно експортиране от корена на crate-а。
- `src/error.rs`: клоните `Net`, `Io`, `Closed` на `UdsError` при провал, както и конверсията към `std::io::Error`。
- `src/stream.rs`: `UnixStream`, свързване и поемане, затваряне, предаване на дескриптори, както и синхронно освобождаване на дескриптори при унищожаване.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` и двата цикъла на приемане。
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, вътрешен общ гард и `ReuniteError`。
- `examples/uds_agent.rs`: симулирана демонстрация на заявка-отговор за SSH Agent с кадриране чрез дължина-префикс。

## Примери за използване

Полният изпълним пример по-долу съответства на `examples/uds_agent.rs`, работи върху детерминиран в-паметта backend и се държи еднакво на всички платформи:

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

## Обосновка на дизайна

Локалните потоци нямат мрежов адрес, а само един път. След като адресът се унифицира в `Path`, повикващият не трябва да знае за типове на дескриптори, кодирането на `sockaddr_un` или платформени константи; свързването, слушането, приемането и установяването на връзка са изцяло върху `UdsDriver`, затова в crate-а няма платформена условна компилация。

Семантиката на остарели пътища се оставя на драйвера, защото само той знае причините за неуспех при свързване на текущата платформа. macOS и Linux могат първо да използват проучваща връзка, за да разграничат „никой не слуша" от „файлът все още се използва"; правилата на `AF_UNIX` в Windows са различни; ако `hio_uds` сам извика `remove_file`, може да изтрие активно слушащ път или нерелевантен файл。

Затварянето е линейно. Изричното `close().await` изчаква драйверът да завърши и връща евентуална грешка; при унищожаване `sock_drop` синхронно освобождава дескриптора в извикващата нишка, без заделяния и без да зависи от изпълнителя, като никой от двата пътя не води до изтичане на дескриптори. Разделянето се случва само в рамките на едно ядро: заеманите половини са просто две споделени препратки; притежаваните половини споделят един пазач чрез `Rc`, а при унищожаване на последната половина освобождаването е синхронно. Посоките за четене и писане са независими една от друга, но слоят за готовност пази само по един чакащ за всяка посока и две задачи не могат да чакат едновременно в една и съща посока.
