[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Слој за Unix домейн сокети во hio. Врз патотен интерфејс на `UdsDriver` од [hio_trait](https://docs.rs/hio_trait) обезбедува поврзани текови, слушатели и половини за читање и пишување, собирајќи ги локалните IPC, SSH Agent и слични комуникации на иста машина во циклус на настани со едно ядро.

Интерфејсот препознава само `Path` — не изложува типови на дескриптори, адресни структури ниту платни константи. Сите основни способности се делегираат на двиџачот; во crate нема ниту еден ред платно-условна компилација, ниту зависности од TCP, UDP, DNS, фајлови или синхронизирачки пакети.

Средствата се управуваат по сопственост: `connect`, `accept` и `accept_unbound` предаваат регистрирани или унерегистрирани средства, `close().await` чека возачот да го заврши затворањето и враќа грешка, а деструкторот преку `sock_drop` ги ослободува синхроното ослобедување со нула алокација на повикувачката нитка. Двете одвоени половини делат истиот чувар и само последната половина го затвора поврзувањето при деструкција, па не е потребен атомски брояч ниту заклучок.

## Основни карактеристики

- Врзување на патеки и застарени патеки: `UnixListener::bind` и `bind_with_backlog` само ја предаваат патеката на `UdsDriver::uds_bind`. Дали застарената ставка е повратлива одлучува двиџачот — овој пакет никогаш слепо не брише фајлови, па затоа не го преписува слушачкиот сокет ниту безврсен фајл.
- Две видови прифатни циклуси: `accept_unbound` вraќа уште нерегистрирана рачка — повикот може да ја преземе на тековното ядро или прво да ја предаде на стратегија за распоредување; `accept` ја презема на тековното ядро; `serve` сериски ги обработува поврзувањата на местото; `serve_concurrent` за секое поврзување изведува задача на тековното ядро, па бавниот обработувач не го задржува прифатниот циклус.
- Делење со позајмување и сопственост: `split` позајмува `ReadHalf` и `WriteHalf` — не алокира и не зголемува бројач на референци; `into_split` вraќа две половини со сопственост, секоја со заедничка заштитница, така што читање и пишување може истовремено да се одвиваат во две задачи, а рачката се затвора кога последната половина се деструктира. `OwnedReadHalf::reunite` ги поврзува двете половини од ист ток назад во `UnixStream`; спарување меѓу различни текови вraќа `ReuniteError` со двете половини.
- Опционално предавање на рачки: кога двиџачот го имплементира `UdsHandlePassDriver`, `send_with_handle` и `recv_with_handle` атомски праќаат и примаат нативни дескриптори во една порака, за да се предадат отворени фајлови или сокети на процес на иста машина.

## Структура на модули

- `src/lib.rs`: декларации на модули и ре-експортирање на коренот на crate.
- `src/error.rs`: гранки за неуспех на `UdsError` — `Net`, `Io`, `Closed` — и конверзија кон `std::io::Error`.
- `src/stream.rs`: `UnixStream`, поврзување и преземање, затворање, пренесување на средства, и синхроното ослободување на средства при деструкција.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` и двата вида прифатни циклуси.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, внатрешна заедничка заштитница и `ReuniteError`.
- `examples/uds_agent.rs`: симулиран SSH Agent барање-одговор демо со рамки со преднина на должина.

## Примери за употреба

Следниот целосно работлив пример одговара на `examples/uds_agent.rs`, работи на детерминистички мемориски бекенд и се однесува исто на сите платформи:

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

## Дизајнски контекст

Локалните текови немаат мрежна адреса — има само една патека. Штом адресата се уедини во `Path`, повикот не мора да знае тип на дескриптор, начин на кодирање на `sockaddr_un` ниту платни константи; врзувањето, слушањето, прифаќањето и поврзувањето сè паѓаат врз `UdsDriver`, па во crate нема платно-условна компилација.

Семантиката на застарени патеки се преостава на двиџачот, бидејќи само двиџачот знае зошто врзувањето неуспеева на таа платформа. macOS и Linux прво можат да прават тестирачко поврзување за да разложат «нема слушајки» од «фајлот сè уште е во употреба», а правилата за `AF_UNIX` на Windows се други; ако `hio_uds` сам да правеше `remove_file`, би можел да избрише патека што слуша или безврсен фајл.

Затворањето е линеарно. Експлицитното `close().await` чека возачот да заврши и враќа грешка; деструкторот преку `sock_drop` ги ослободува синхроното ослобедување со нула алокација на повикувачката нитка, без зависност од извршуваачот, и ниту една од двете патеки не истекува дескриптори. Раздвојувањето се случува само во рамките на едно јадро: позајмените половини се само две заеднички референци; половините со сопственост користат `Rc` за да делат еден чувар, и последната половина при деструкција синхроното ослободува. Патеките за читање и пишување се независни, но слојот за подготвеност чува само еден чекалец по патека, две задачи не можат истовремено да чекаат на истата патека.
