[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio-и қабати сокетҳои домении Unix. Дар болои рӯйдори роҳи `UdsDriver` аз [hio_trait](https://docs.rs/hio_trait) равишҳои пайвасти пурра, шунавандагон ва нимҳаҳои хондан/навиштанро фароҳам меоварад ва иттилооти маҳаллии IPC, SSH Agent ва ғайраро — яъне иттилоот дар дохили як компютер — ба ҳалқаи воқеаҳои як-ядроӣ ҷамъ мекунад.

Рӯидор танҳо `Path`-ро эътироф мекунад, намуди тавсифдиҳанда, сохтори сурат ё доимии платформаро нишон намедиҳад; ҳамаи қобилиятҳои зерин ба драйвар супорда шудаанд, дар crate ягон сатри компилатсияи шартии платформавӣ нест, на вобаста ба TCP, UDP, DNS, файлҳо ё бастаҳои синхронӣ.

Ҳандалҳо аз рӯи маълкумӣ идора карда мешаванд: `connect`, `accept` ва `accept_unbound` ҳандалҳои бақайдшуда ё ҳангоми бақайдгирии ҳандалҳоро ба даст мебахшанд, `close().await` интизорӣ мекунад, то раванд бастаниро ба поён расонад ва хаторо бармеояд, деструктор орқои `sock_drop` дар риштаи даъокуна ҳандалро бо тақсимоти сифрӣ ва таври синхронӣ озод мекунад. Ду нимаи ҷудосуда як гвардиро мусhtaкиманд ва пайвастҳат танҳо ҳангоми деструксияи охирин нима баста мешавад, бинобар ин ҳисобкуни атомӣ ё қулф лозим нест.

## Хусусиятҳои асосӣ

- Пайвасткунии роҳ ва роҳҳои кӯҳна: `UnixListener::bind` ва `bind_with_backlog` танҳо роҳро ба `UdsDriver::uds_bind` супоранд. Оё қайдҳои кӯҳна барҳвар карда мешаванд ё не, драйвар муайян мекунад, ин пакет ҳеҷ гоҳ бемаъно файлро нест намекунад, бинобар ин сокетҳои дар ҳоли шунавоӣ ё файлҳои бетааллиқро пӯшида намемонад.
- Ду ҳалқаи қабул: `accept_unbound` мӯҳими набақайдгирифташударо бармегардонад, даъованда метавонад дар ядрои ҷорӣ қабул кунад ё аввал ба сиёсати ҷойгиршавӣ супорад; `accept` дар ядрои ҷорӣ қабул мекунад; `serve` пайвастҳоро дар ҷо ҷоръ-ба-ҷоръ кор мекунад; `serve_concurrent` барои ҳар пайваст як вазифаи ядрои ҷорӣ ба вуҷуд меоварад, коргари оҳиста ҳалқаи қабулро боз намерасонад.
- Иқорат ва ҷудоии мулкият: `split` `ReadHalf` ва `WriteHalf`-ро иқорат мекунад, ҳеҷ ҷудокунии хотира ва афзудани шумораи ишора нест; `into_split` ду нимҳаи мулкиятро супорид, ки ҳар кадом ҳамон муҳофизи мутақобилаашударо нигоҳ медоранд, хондан ва навистан метавонанд дар ду вазифа ҳамзамон идома ёбанд, мӯҳим вақте пӯшида мешавад, ки охирин нимҳа таркиш ёфтад. `OwnedReadHalf::reunite` ду нимҳаи як равишро дубора ба `UnixStream` мегардонад, ҷуфткунии равишҳои гуногун `ReuniteError`-ро бо ду нимҳа бармегардонад.
- Супоридани мӯҳимҳои ихтиёрӣ: вақте драйвар `UdsHandlePassDriver`-ро татбиқ мекунад, `send_with_handle` ва `recv_with_handle` дар як паём атомӣ тавсифдиҳандаҳои аслиро мефиристад ва қабул мекунад, барои супоридани файлҳои кушода ё сокетҳо ба равандҳои ҳамин компютер.

## Сохтори модулҳо

- `src/lib.rs`: эълонҳои модулӣ ва боз-эҳоли root-и crate.
- `src/error.rs`: шохаҳои хатоии `UdsError` — `Net`, `Io`, `Closed` — ва табдили ба `std::io::Error`.
- `src/stream.rs`: `UnixStream`, пайвастӣ ва дастгири, бастан, интиқоли ҳандал, ва озодсозии синхронии ҳандал ҳангоми деструксия.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` ва ду ҳалқаи қабул.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, муҳофизи дохилии мутақобила ва `ReuniteError`.
- `examples/uds_agent.rs`: намоиши овардуфири талабот-ҷавоби SSH Agent бо фармҳои пешниёбӣ-дарозӣ.

## Намунаи истифода

Намунаи пурраи зерин, ки иҷро мешавад, ба `examples/uds_agent.rs` мувофиқ аст, дар паси хотираи муайянкоронанда кор мекунад, дар ҳамаи платформаҳо якхела иҷро мешавад:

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

## Заминаи тарроҳӣ

Равишҳои маҳаллӣ сурати шабакавӣ надоранд, танҳо як роҳ доранд. Баъд аз ягонакунии сурат ба `Path`, даъованда бояд намуди тавсифдиҳандаро, тарзи рамзгузории `sockaddr_un` ё доимии платформаро надонист; пайвасткуни, шунавоӣ, қабул ва пайваст шудан ҳама ба `UdsDriver` мегуреданд, бинобар ин дар crate ягон компилатсияи шартии платформавӣ нест.

Маънои роҳҳои кӯҳна ба драйвар супорда шудааст, зеро танҳо драйвар сабаби нофабои пайвасткуниро дар ин платформа медонад. macOS ва Linux метавонанд аввал бо як пайвасткунии санҷишӣ байни «ҳеҷ кас намешунонад» ва «файл ҳанӯз истифода шудааст» фарқуни кунад, қоидаҳои `AF_UNIX`-и Windows низ дигар аст; агар `hio_uds` худ `remove_file`-ро иҷро кунад, метавонад роҳи дар ҳоли шунавоӣ ё файлҳои бетааллиқро нест кунад.

Бастани хаттӣ аст. `close().await`-и равшан интизорӣ мекунад, то раванд бастаниро ба поён расонад ва хаторо бармеояд; деструктор орқои `sock_drop` дар риштаи даъокуна ҳандалро бо тақсимоти сифрӣ ва таври синхронӣ озод мекунад, ба иҷрокуна вобаста нест, ҳарду роҳ чорхӯрии тавсифкунандагиро надоранд. Ҷудосози танҳо дар дохили ядрои ягона сурат мегирад: нимаи қарозӣ (borrowed) танҳо ду ишораи мусhtaким аст; нимаи маълкумӣ бо `Rc` як гвардиро мусhtaким мекунад ва ҳангоми деструксияи охирин нима озодсозии синхронӣ сурат мегирад. Самти хондан ва навиштан ҳар кадом мустақиланд, аммо қабати омодагӣ барои ҳар самт танҳо як интизорикунанда нигоҳ медорад, ду вазифа неметавонанд ҳамзамон барои як самт интизорӣ кунанд.
