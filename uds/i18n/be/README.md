[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Слой Unix-дамэнавых сакетаў hio. Ён размяшчаецца над шляхавым інтэрфэйсам `UdsDriver` з [hio_trait](https://docs.rs/hio_trait), забяспечваючы падключаныя патокі, пачульнікі і чытацкія/запісальныя паўскраіны, і аб'ядноўвае лакальныя IPC, SSH Agent і іншыя апрацты ў межах адной машыны ў аднаядравы цыкл падзей.

Інтэрфэйс прымае толькі `Path`, не раскрывае тыпы дэскрыптараў, адрасныя структуры або платформныя канстаранты; усе базавыя магчымасці перадаюцца драйверу. У crate няма ніводнага рада платформнай умовнай кампіляцыі, і ён не залежыць ад TCP, UDP, DNS, файлаў або пакетаў сінхранізацыі.

Гэндлы кіруюцца паводле валодання: `connect`, `accept` і `accept_unbound` перадаюць зарэгістраваныя або не зарэгістраваныя гэндлы, `close().await` чакае, пакуль драйвер завершыць закрыванне, і вяртае памылку, дэструктар жа праз `sock_drop` синхронна вызваляе гэндл на ніці выклікаючага без алікацыі. Дзве паловы, атрыманыя ў выніку падзелу, дзеляць адзін і той жа гард; злучэнне закрываецца толькі дэструктарам апошняй паловы, таму атаматычны лічыльнік і замкоўка не патрэбныя.

## Асноўныя асаблівасці

- Прывязка да шляху і старэлыя шляхі: `UnixListener::bind` і `bind_with_backlog` проста перадаюць шлях `UdsDriver::uds_bind`. Ці можна адсваіць старэлы запіс, вырашае драйвер; гэты пакет ніколі не выдаляе файлы наўзагад, таму не перакрывае актыўнага пачульніка або несанкцыянаваныя файлы.
- Два тыпы цыклаў прыняцця: `accept_unbound` вяртае незарэгістраваны ручаўтор; выклікоўца можа прыняць яго на бягучым ядры або спачатку перадаць палітыцы размяшчэння; `accept` прымае на бягучым ядры; `serve` апрацоўвае падключэнні паслядоўна на месцы; `serve_concurrent` стварае задачу на бягучым ядры для кожнага падключэння, павольныя апрацоўшчыкі не затрымліваюць цыкл прыняцця.
- Заем і раздзяленне ўласніцтвам: `split` пазычае `ReadHalf` і `WriteHalf` без выдзялення памяці і без павелічэння ліку спасылак; `into_split` перадае два паўскраіны ўласніцтва, кожны з якімі трымае спольны ахоўнік; чытанне і запіс могуць ісці адначасова ў двух задачах, ручаўтор закрываецца пры адкінуць апошняга паўскраіны. `OwnedReadHalf::reunite` аб'ядноўвае два паўскраіны аднаго патоку зноў у `UnixStream`; пара на розных патокі вяртае `ReuniteError` з двума паўскраінамі.
- Неабавязковая перадача ручаўтоў: калі драйвер рэалізуе `UdsHandlePassDriver`, `send_with_handle` і `recv_with_handle` атамна адпраўляюць і прымаюць нарматыўныя дэскрыптары ў адным паведамленні, што дазваляе перадаць адкрытыя файлы або сакеты працэсам на той жа машыне.

## Структура модуляў

- `src/lib.rs`: дэкларацыі модуляў і паўторны экспарт з корана crate.
- `src/error.rs`: галіны памылкі `UdsError` — `Net`, `Io`, `Closed` — і перавод у `std::io::Error`.
- `src/stream.rs`: `UnixStream`, падключэнне і перадача ў валоданне, закрыванне, перадача гэндлаў, а таксама синхроннае вызваленне гэндлаў пры дэструкцыі.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` і два тыпы цыклаў прыняцця.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, унутраны спольны ахоўнік і `ReuniteError`.
- `examples/uds_agent.rs`: дэманстрацыя запытаў-адказаў эмуляцыі SSH Agent з кадрамі, якія маюць даўжыню ў якасці прэфікса.

## Прыклад выкарыстання

Наступны поўны працаздольны прыклад адпавядае `examples/uds_agent.rs`, выконваецца на даказальным бэкендзе памяці, паводзіны аднолькавыя на ўсіх платформах:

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

## Кантэкст дызайну

Лакальны паток не мае сеткавага адраса, толькі адзін шлях. Пасля ўніфікацыі адраса ў `Path` выклікоўцу не трэба ведаць тыпы дэскрыптараў, спосаб кадзіроўкі `sockaddr_un` або платформныя канстаранты; прывязка, слуханне, прыняццё і падключэнне цалкам ляжаць на `UdsDriver`, таму ў crate адсутнічае платформная умовная кампіляцыя.

Семаніка старэлых шляхоў перадаецца драйверу, бо толькі драйвер ведае прычыны няўдачы прывязкі на дадзенай платформе. На macOS і Linux можна адным прабным падключэннем адрозніць «ніхто не слухае» ад «файл усё яшчэ ў выкарыстанні»; правілы `AF_UNIX` на Windows адрозніваюцца; калі б `hio_uds` сама выклікала `remove_file`, яна магла б выдаліць шлях, які зараз слухае, або несанкцыянаваны файл.

Закрыванне лінейнае. Яўнае `close().await` чакае, пакуль драйвер завершыцца, і вяртае памылку; дэструктар праз `sock_drop` синхронна вызваляе гэндл на ніці выклікаючага без алікацыі, не залежачы ад выканаўцы; ні адна з дзвюх шляхоў не прыводзіць да ўцечкі дэсскрыптара. Падзел адбываецца толькі ў межах аднаго ядра: заёмная палова гэта проста два агульныя спасылкі; уласная палова дзеляць адзін гард праз `Rc`, і апошняя палова вызваляе гэндл синхронна пры дэструкцыі. Направы чытання і запісу незалежныя адна ад адной, але слой гатовасці захоўвае толькі аднага чакальніка для кожнага накірунку, і два задачы не могуць адначасова чакаць адзін і той жа накірунак.
