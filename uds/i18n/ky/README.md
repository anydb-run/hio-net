[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hioдун Unix домендик сокет катмары. Ал [hio_trait](https://docs.rs/hio_trait) ичиндеги `UdsDriver` жол интерфейсине таянып, туташкан агымдарды, угуучуларды жана окуу/жазуу жарымдарын камсыз кылат; жергиликтүү IPC, SSH Agent сыяктуу бир эле машинадагы байланыштарды бир ядролук окуя циклине жыйнайт.

Интерфейс `Path`тан башка бир нерсени танбайт; дескриптор түрүн, дареке структурасын же платформалык туруктуулуктарды ачып көрсөтпөйт; негизги жөндөмдөрдүн баары драйверге өткөрүлөт, crate ичинде бир жол эле платформалык шарттуу компиляция жок, ошондой эле TCP, UDP, DNS, файл же синхрондуу пактка көз каранды эмес.

Колдуноолор ээлик боюнча башкарылат: `connect`, `accept` жана `accept_unbound` катталган же дагы катталбаган колдуноолорду тапшырат, `close().await` айдоочу жабууну бүткүргөнчө күтүп катаны кайтарат, бузулуш болсо `sock_drop` аркылуу чакырган потокто нөл бөлүү менен синхрондук бошотот. Бөлүнгөн эки жарым бөлүк бир коргоочуну башат, акырындагы жарым бузулганда гана байланыш жабылат, ошондуктан атомдук санагыч же кесүүчү талап кылынбайт.

## Негизги өзгөчөлүктөр

- Жол байлашуу жана эски жолдор: `UnixListener::bind` жана `bind_with_backlog` жолду `UdsDriver::uds_bind`ке гана тапшырат. Эски кирүүлөрдү кайтарууга болорун драйвер аныктайт, бул пакет файлдарды коркунучсуз өчүрбөйт, ошондуктан иштеп жаткан угуучу сокетти же башка файлды жазып өтпөйт.
- Эки кабыл алуу цикли: `accept_unbound` дагы катталбаган колду кайтарат, чакыруучу аны ушул ядродо кабыл ала алат же алгач жайгаштыруу саясатына бере алат; `accept` ушул ядродо кабыл алат; `serve` байланыштарды ордунда сызыктуу иштетет; `serve_concurrent` ар бир байланыш үчүн ядролук тапшырмат алат, жай иштеген процесстар кабыл алуу циклин токтотпойт.
- Колдонуу жана мülк ээлөө бөлүштүрүү: `split` `ReadHalf` жана `WriteHalf`ты кайтып алуучу катары берет, бөлүү жана санкөө эсепти жогорулатпайт; `into_split` эки мülк ээлөөчү жарымды берет, ар бири орток сакчыны колдонот, окуу жана жазуу эки тапшырматта бир учурда жүрө алат, кол акыркы жарым деструкцияланганда жабылат. `OwnedReadHalf::reunite` бир эле агымдын эки жарымын `UnixStream`ге кайра бириктирет, ар башка агымдар үчүн жупташтыруу эки жарымды камтыган `ReuniteError` кайтарат.
- Опциялык кол өткөрүү: драйвер `UdsHandlePassDriver`ди ишке ашырганда, `send_with_handle` жана `recv_with_handle` бир эле билдирүүдө нативдик дескрипторлорду атомдук жөнөтүп-кабыл алат, бул ачылган файлды же сокетти бир эле машинадагы процесстерге өткөрүү үчүн колдонулат.

## Модулдук түзүлүш

- `src/lib.rs`: модул декларациялары жана crate түбүнөн кайра экспорттоо.
- `src/error.rs`: `UdsError`дун ийрөө бутактары `Net`, `Io`, `Closed`, ошондой эле `std::io::Error`га айландыруу.
- `src/stream.rs`: `UnixStream`, байланыш жана кабыл алуу, жабуу, колдуноо өткөрүү, ошондой эле бузууда колдуноону синхрондук бошотуу.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` жана эки кабыл алуу цикли.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ички орток сакчы жана `ReuniteError`.
- `examples/uds_agent.rs`: узундугу алдын атанган кадрлуу симуляцияланган SSH Agent сураныч-жооп көрсөтмөсү.

## Колдонуу мисалы

Төмөндөгү толук иштөөчү мисал `examples/uds_agent.rs`ке туура келет, анык эстутум башкаруучусунда иштейт, бардык платформаларда бирдей жүрүм-турум көрсөтөт:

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

## Долбоорлоо фону

Жергиликтүү агымдардын тармак дареги жок, бир гана жол бар. Даректи `Path`га бириктиргенден кийин, чакыруучу дескриптор түрүн, `sockaddr_un` коддоо ыкмасын же платформалык туруктуулуктарды билүүсү шарт эмес; байлашуу, угүү, кабыл алуу жана туташуу баары `UdsDriver`ге таандык, ошондуктан crate ичинде платформалык шарттуу компиляция жок.

Эски жолдордун мааниси драйверге өткөрүлөт, анткени ушул платформанын байлашуу ийрөө себептерин гана драйвер билет. macOS менен Linux бир текшерүүчү байланыш аркылуу «эч ким угуп жатпайт» менен «файл дагы колдонууда» дегенди айырмалай алат, Windowsдун `AF_UNIX` эрежелери башка; `hio_uds` өзү `remove_file` кылса, угуп жаткан жолду же башка файлды өчүрүп коюшу мүмкүн.

Жабуу сызыктүү. Үчмө `close().await` айдоочу бүткөнчө күтүп катаны кайтарат; бузуу `sock_drop` аркылуу чакырган потокто нөл бөлүү менен синхрондук колдуноону бошотот, аткаруучуга көз каранды эмес, эки жол дагы декрептор жоготпоёт. Бөлүү бир ядрода гана жүрөт: колдоноо жарымы жөн гана эки баштуу кийишүү; ээлик жарымы `Rc` аркылуу бир коргоочуну башат, акырындагы жарым бузулганда синхрондук бошотот. Окуу жана жазуу багыттары ар башка, бирок даярдык катмары ар бир багытта бир гана күтүүчүнү сактайт, эки милдет бир багытта бир убакта күтө албайт.
