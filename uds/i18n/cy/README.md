[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Haen sŵcet ardal Unix ar gyfer hio. Ar sail rhyngwyneb llwybr `UdsDriver` [hio_trait](https://docs.rs/hio_trait), mae'n darparu llwyfannau cysylltiedig, gwrandoedd ac hanner darllen/ysgrifennu, gan gyfuno cyfathrawiau ar yr un peiriant—fel IPC lleol a Gwybonydd SSH—i gylch digwyddiadau un craidd.

Mae'r rhyngwyneb yn gwybod am `Path` yn unig; nid yw'n datgelu mathau disgrifwyr, strwythurau cyfeiriad na chysonion platform. Mae pob gallu gwreiddiol wedi'i adael i'r gyrru; nid oes un llinell o gympilu amodol platform yn y crate, ac nid yw'n dibynnu ar TCP, UDP, DNS, ffeiliau na phacynau cydlyniadol.

Rheolir claiau yn ôl eiddigrwydd: mae `connect`, `accept` ac `accept_unbound` yn rhoi allan claiau cofrestredig neu heb eu cofrestru eto; mae `close().await` yn aros hyd nes i'r gyrrwr orffen cau ac yn dychwelyd gwall; mae dinistrio yn rhyddhau yn syncronig drwy `sock_drop` ar y llinell galw heb unrhyw alweddoldeb. Mae'r ddau hanner a rhennwyd yn cyd-rannu'r un gwyliwr, ac ni chaiff y cysylltiad ei gau ond pan ddinistirir y hanner olaf, felly ni angan cyfrifyniad atomig na glo.

## Nodweddion craidd

- Cydlynnu llwybr a llwybrau hen: `UnixListener::bind` a `bind_with_backlog` yn anfon y llwybr at `UdsDriver::uds_bind` yn unig. I'r gyrru benderfynnu a all enghreifftiant hen gael ei ail-ddefnyddio; nid yw'r pecyn hwn yn dileu ffeiliau'n ffrwd erioed, felly ni chaiff sŵcet sy'n gwrando na ffeil annibynol ei gorwysgu.
- Dau gylch derbyn: `accept_unbound` yn dychwelyd dallen heb ei chofrestru; gall y galwgar ei chymryd ar y craidd presennol, neu ei gyflwyno i strategaeth lleoli cyn gyntaf; mae `accept` yn ei chymryd ar y craidd presennol; mae `serve` yn prosesu cysylltiadau'n gyfresol yn y lle; mae `serve_concurrent` yn codi tasg ar y craidd presennol ar gyfer pob cysylltiad, fel na chaiff proseswr araf atal y cylch derbyn.
- Byg a rhannu eiddo: `split` yn lŵen `ReadHalf` a `WriteHalf` heb ddyarannu na chynyddu cyfrif cyfeirio; `into_split` yn rhoddi dau hanner eiddo, pob un yn dal gwarchod rhannol; gall darllen a sgrifennu digwydd yn unwaith mewn dau dasg, a chaiff y dallen ei g cau pan gaiff yr hanner olaf ei dinistrio. Mae `OwnedReadHalf::reunite` yn ail-uno'r ddwy hanner o'r un llif yn ôl i `UnixStream`; mae pario croes-llif yn dychwelyd `ReuniteError` gyda'r ddwy hanner.
- Pasio ddalennau dewisol: pryd mae'r gyrru yn gweithredu `UdsHandlePassDriver`, mae `send_with_handle` a `recv_with_handle` yn anfon a derbyn disgrifwyr gwreiddiol yn atomig mewn un neges, er mwyn rhoddi ffeil agored neu sŵcet i broses ar yr un peiriant.

## Strwythur modynnau

- `src/lib.rs`: Datganiadau modynnau a ail-ddarganod o goeden y crate.
- `src/error.rs`: Ganghennau methu `UdsError` — `Net`, `Io`, `Closed` — a throsglwyddo i `std::io::Error`.
- `src/stream.rs`: `UnixStream`, cysylltiad a gwrthrychu, cau, pasio clais, a rhyddhau clais yn syncronig wrth dinistrio.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` a dau gylch derbyn.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, gwarchod rhannol mewnol a `ReuniteError`.
- `examples/uds_agent.rs`: Dangos o ffordd gofyn/ateb Gwybonydd SSH ar ymarfer gyda ffrâm cynnig hyd.

## Enghraifft ddefnydd

Mae'r enghraifft llawn weithredol ganlynol yn cyfateb i `examples/uds_agent.rs`, yn gweithred ar ôl ymarfer deddfol, gyda pherfformiad cyfartal ar bob platform:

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

## Cefndir cynllunio

Nid oes cyfeiriad rhwydwaith mewn llif lleol, dim ond un llwybr. Ar ôl unffurfio cyfeiriadau i `Path`, nid oes angen i'r galwgar wybod mathau disgrifwyr, codiad `sockaddr_un` na chysonion platform; mae cysylltu, gwrando, derbyn a chysylltu yn gorwedd cyfan ar `UdsDriver`, ac felly nid oes cympilu amodol platform yn y crate.

Rhoddir semanteg llwybrau hen i'r gyrru, gan ei bod yn unig yn gwybod resymau methu cysylltu ar y platform presennol. Gall macOS a Linux ddefnyddio cysylltiad archwil cyntaf i wahanu 'ni wrando' a 'mae'r ffeil yn cael ei defnyddio o hyd'; mae rheolau `AF_UNIX` ar Windows yn wahanol; pe bai `hio_uds` yn gwneud `remove_file` yn annibynnol, gallai ddileu llwybr sy'n gwrando neu ffeil annibynol.

Mae cau yn linol. Mae `close().await` glir yn aros hyd nes i'r gyrrwr orffen a dychwelydd gwall; mae dinistrio yn rhyddhau'r glais yn syncronig heb alweddoldeb ar y llinell galw drwy `sock_drop`, heb dibynnu ar weithredydd, ni lwyrhannir disgrifiadur ar naill lwybr. Mae rhannu'n digwydd yn unig o fewn un craidd: mae hanner morthwyl yn unig yn ddau gyfeirnod cyd-rannu; mae hanner eiddigrwydd yn defnyddio `Rc` i gyd-rannu gwardeidd, ac mae'r hanner olaf yn rhyddhau yn syncronig wrth dinistrio. Mae cyfeiriad darllen a chyfeiriad ysgrifennu yn annibynnol ar ei gilydd, ond mae haen barod yn cadw un arosiwr yn unig ar gyfer pob cyfeiriad; ni all ddau dasg aros ar yr un cyfeiriad ar yr un pryd.
