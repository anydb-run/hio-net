[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio Unix өченәкләр катламы. Ул [hio_trait](https://docs.rs/hio_trait) нең `UdsDriver` юл интерфейсы өстендә тотрылган агымнар, тыңлаучылар һәм уку/язу яртыларын тәкъдим итә, урынында IPC, SSH Agent кебек бер машина эчендәге аралашуны бер ядро вакыйгалар циклына җыя.

Интерфейс бары тик `Path` ны гына тани, тасвирлама төрләрен, адрес структуларын яки платформа константларын ачыклмый; түбән катлам сәләтләренең барысы да драйверга тапшырыла, crate эчендә бер юллык платформа шартлы компиляция юк, шулай ук TCP, UDP, DNS, файллар яки синхрон пакетларга бәйле түгел.

Ссылкалар үзәкләр буйынча идарә ителә: `connect`, `accept` һәм `accept_unbound` теркәлгән яки әлегә теркәлмәгән ссылкаларны бирә, `close().await` драйвер туктатуны тәмамлавын көтә һәм хата кайтара, җиңү функциясе isә `sock_drop` аша чакыру агымында нуль бүленмә синхрон рәвештә бүшәтә. Аерылган ике ярты бер үк саклагычны уртаклаша, соңгы ярты җиңгәндә генә тотрыклылык тукта, шуңа күрә атом исәү яки тилкә кирәк түгел.

## Нигези үзенчәлекләр

- Юл бәйләү һәм ләки юллар: `UnixListener::bind` һәм `bind_with_backlog` бары тик юлны `UdsDriver::uds_bind` кә тапшыра. Ләки элементларны кире алырга була-булмавын драйвер билгели, бу пакет беркайчан да күзсиз файлларны бетерми, шуңа күрә тыңлаучы өченәк яки бәйсез файлны өстеннән язмый.
- Ике кабул циклы: `accept_unbound` тагын теркәлмәгән кулланманы кайтара, чакыручы бу ядрота аны алырга яки алдына урнаштыру стратегиясенә тапшырырга мөмкин; `accept` бу ядрота ала; `serve` тотрышларны урынында рәттән эшли; `serve_concurrent` һәр тотрыш өчен бер ядро задасын тугълый, акрын процесслар кабул циклын калдырмый.
- Куллану һәм хөкем итү аеруы: `split` `ReadHalf` һәм `WriteHalf` ны кулланма рәвешендә чыгара, бүленмә бирми, чыганак санын артырмай; `into_split` ике хөкем итүче яртыны чыгара, һәрберсе уртак гардны тота, уку һәм язү бер үк вакытта ике задан эшли ала, кулланма соңгы ярты юк ителгәндә ябыла. `OwnedReadHalf::reunite` бер агымның ике яртын `UnixStream` кә кайта бәйли, агымнар арасындагы парлаштыру ике ярты белән `ReuniteError` кайтара.
- Ихтияды кулланма тапшыру: драйвер `UdsHandlePassDriver` ны гамәлгә ашырганда, `send_with_handle` һәм `recv_with_handle` бер хәбәрдә атом рәвешендә тулы тасвирламаларны җибәрә һәм кабул итә, ачык файллар яки өченәкләрне бер машинадагы процессларга тапшыру өчен кулланыла.

## Модуль структуасы

- `src/lib.rs`: модуль декларацияләре һәм crate тамыры кабертавы.
- `src/error.rs`: `UdsError` нең уңышсыз тармаклары `Net`, `Io`, `Closed`, шулай ук `std::io::Error` гә әйләндерү.
- `src/stream.rs`: `UnixStream`, тотрыклылык һәм алмаштыру, туктату, ссылка тапшыру, һәм җиңү вакытында синхрон рәвештә ссылка бүшәтү.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` һәм ике кабул циклы.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, эчке уртак гард һәм `ReuniteError`.
- `examples/uds_agent.rs`: озынлык алдына коелган фреймнар белән SSH Agent соравы-җавап демо.

## Куллану мисаллары

Түбәндәге тулы эшли торган мисал `examples/uds_agent.rs` кә туры килә, детерминантлык память бәдрәгендә эшли, барлык платформада аңлар бер үк:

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

## Дизайн тарафы

Югары агымда сеть адресы юк, бары тик бер юл гына бар. Адресны `Path` кә берләштергәннән соң, чакыручы тасвирлама төрен, `sockaddr_un` кодлауыны яки платформа константларын белмәве керәкми; бәйләү, тыңлау, кабул һәм тотрыш барысы да `UdsDriver` гә тапшырыла, шуңа күрә crate эчендә платформа шартлы компиляция юк.

Ләки юлларның семантикасын драйверга тапшыру, чөнки бу платформаның бәйләү уңышсызлык сәбәпләрен бары тик драйвер генә белә. macOS һәм Linux бер тапкыр тикшерүче тотрыш белән «кемдер тыңламый» һәм «файл әле кулланыла» аерып була, Windows ның `AF_UNIX` кагыйдәләре башка; `hio_uds` үзе `remove_file` итсә, тыңлаучы юлны яки бәйсез файлны бетерергә мөмкин.

Туктату сызыкча була. Ачык `close().await` драйвер тәмамлавын көтә һәм хата кайтара; җиңү функциясе `sock_drop` аша чакыру агымында нуль бүленмә синхрон рәвештә ссылка бүшәтә, үткәргечкә таянмый, ике юл да дескриптор югалтмый. Аеру бер үзәкләндә генә була: кире алынган яртылар — ике уртаксылган ссылка генә; үзәкләр яртысы `Rc` аша бер саклагыч уртаклаша, соңгы ярты җиңгәндә синхрон рәвештә бүшәтә. уку һәм язу юнәлешләре аерым, ә әзерлек катламында һәр юнәлештә бер көтүче генә тотыла, ике эш бер юнәлештә бер үк вакытта көтә алмый.
