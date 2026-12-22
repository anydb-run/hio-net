[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio-ның Unix домендік сокет қабілеті. hio_trait-тегі `UdsDriver` жол интерфейсінің үстінде жалғанған ағын, тыңдаушы және оқу/жазу жартыларын ұсынады; жергілікті IPC, SSH Agent секілді бір машина ішіндегі байланысты бір ядролы оқиғалар цикліне біріктіреді.

Көне қосылыс тек `Path`-ты таныйды, дескриптор түрін, мекенжай құрылымын немесе платформа тұрақтыларын ашпайды; төменгі қабілеттердің бәрі драйверге өтендіріледі, crate ішінде платформаға байланысты жинау жолы жоқ, сондай-ақ TCP, UDP, DNS, файл немесе синхронды пакеттерге тәуелді емес.

Хэндл іелік арқылы басқарылады: `connect`, `accept` және `accept_unbound` тіркелген немесе әлі тіркелмеген хэндлді береді, `close().await` драйвер жабыруды аяқтағанша күтіп қатені қайтарады, деструктор `sock_drop` арқылы шақырушы тредте нөлдік бөлумен синхронды түрде босатады. Бөлінген екі жартысы бір қорғаушыны ортақтасады, соңғы жартысы деструкторланғанда ғана байланыс жабылады, сондықтан атомдық санағыш немесе қалтас қажет емес.

## Негізгі ерекшеліктер

- Жол байлау және көне жолдар: `UnixListener::bind` және `bind_with_backlog` жолды тек `UdsDriver::uds_bind`-ке өткізеді. Көне жазбаларды қайта қолдану мүмкіндігін драйвер анықтайды; бұл пакет файлдарды ешқашан ерексіз жоқпайды, сондықтан тыңдауға тұрған сокетті немесе байланысты емес файлды басып алмайды.
- Екі қабылдау циклі: `accept_unbound` әлі тіркелмеген дескрипторды қайтарады, шақырушы оны қазіргі ядрода өзі қабылдай алады немесе алдымен орналасу саясатына бере алады; `accept` қазіргі ядрода қабылдайды; `serve` қосылыстарды орында ретті өңдейді; `serve_concurrent` әр қосылыс үшін қазіргі ядрода жаңа тапсырманы жолдайды, баяу өңдеуші қабылдау циклін тоқтатпайды.
- Борж және иелік бөлу: `split` `ReadHalf` мен `WriteHalf`-ты борж ретінде береді, ештеңе бөлмейді, сілтеу санын арттырмайды; `into_split` әрқайсысы ортақ қорғаушыны ұстайтын екі иелік жартысын береді, оқу мен жазу екі тапсырмада бір мезгілде жүруі мүмкін, дескриптор соңғы жарты босатылғанда жабылады. `OwnedReadHalf::reunite` бір ағынның екі жартысын қайта `UnixStream`-ге біріктіреді; ағындар аралық жұптау екі жартысы бар `ReuniteError` қайтарады.
- Қажетті дескриптор өткізу: драйвер `UdsHandlePassDriver`-ді іске қарса, `send_with_handle` мен `recv_with_handle` бір хабарламада туындаған дескрипторларды атомдық түрде жіберіп қабылдайды; бұл ашылған файлдарды немесе сокеттерді сол машинадағы процесстерге өткізу үшін қолданылады.

## Модуль құрылымы

- `src/lib.rs`: модуль декларациялары және crate түбіндегі қайта экспорттау.
- `src/error.rs`: `UdsError`-дың сәтсіз тармақтары `Net`, `Io`, `Closed` және `std::io::Error`-ға айналдыру.
- `src/stream.rs`: `UnixStream`, байланыс пен қолға алу, жабу, хэндл беру, сондай-ақ деструкторланғанда хэндлді синхронды босату.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` және екі қабылдау циклі.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ішкі ортақ қорғаушы және `ReuniteError`.
- `examples/uds_agent.rs`: ұзындық алдына орнатылған кадрлармен модельденген SSH Agent сұрау-жауап демонстрациясы.

## Қолдану мысалы

Төмендегі толық жұмыс істейтін мысал `examples/uds_agent.rs`-қа сәйкес келеді, детерминисттілік жады аяқтасында орындалады, барлық платформада бірдей нәтиже береді:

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

## Жобалау контексті

Жергілікті ағынның желі мекенжайы жоқ, тек бір жол ғана бар. Мекенжайды `Path`-ке біріктіргеннен кейін шақырушы дескриптор түрін, `sockaddr_un` кодтауын немесе платформа тұрақтыларын білуі қажет емес; байлау, тыңдау, қабылдау және қосылу барлығы `UdsDriver`-ға тапсырылады, сондықтан crate ішінде платформаға байланысты жинау жоқ.

Көне жолдардың семастикасын драйверге өткерудің себебі – платформадағы байлаудың сәтсіз болу себебін тек драйвер ғана біледі. macOS пен Linux алдымен бір сынау қосылысы арқылы «ешкім тыңдамайды» мен «файл әлі қолданыста» дегенді ажыратуы мүмкін; Windows-тағы `AF_UNIX` ережелері ерекше; егер `hio_uds` өз бетінше `remove_file` шақырса, тыңдауға тұрған жолды немесе байланысты емес файлды өшіріп алуы мүмкін.

Жабу сызықтық. Түзегі `close().await` драйвер аяқтағанша күтіп қатені қайтарады; деструктор `sock_drop` арқылы шақырушы тредте нөлдік бөлумен синхронды түрде хэндлді босатады, орындаушыға тәуелді емес, екі жол да дескрипторды жоғалтпайды. Бөлу тек бір ядро ішінде орындалады: сипаттау жартысы – екі ортақ сілтеме; іелік жартысы `Rc` арқылы бір қорғаушыны ортақтасады, соңғы жартысы деструкторланғанда синхронды босатылады. Оқу мен жазу бағыттары өзара тәуелсіз, бірақ дайындық қабатында әр бағыт тек бір күтуді сақтайды – екі тапсырма бір бағытты бір мезгілде күте алмайды.
