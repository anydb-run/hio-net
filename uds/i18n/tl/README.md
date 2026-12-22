[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Ang Unix domain socket layer ng hio. Sa ibabaw ng path interface ng `UdsDriver` sa [hio_trait](https://docs.rs/hio_trait), nag-aalok ito ng connected stream, listener, at read/write half, na isinasama ang local IPC, SSH Agent, at katulad na intrachine communication sa isang single-core event loop.

Kilala lamang ng interface ang `Path`; hindi ikinadado ang descriptor type, address structure, o platform constant. Ang lahat ng low-level capability ay ipinagkatiwala sa driver; walang isang linya ng platform conditional compilation sa crate, at walang dependency sa TCP, UDP, DNS, file, o sync package.

Pinamamahalaan ang mga handle batay sa pagmamay-ari: nagbibigay ang `connect`, `accept`, at `accept_unbound` ng mga handle na nakarehistro na o hindi pa nakarehistro; hinihintay ng `close().await` na matapos ng driver ang pagsasara at nagbabalik ito ng error; sa pag-drop naman, synchronous na pinalalaya ng `sock_drop` ang handle sa tumatawag na thread nang walang alokasyon. Nagbabahagi ang dalawang kalahating nabuong pagkatapos ng split ng iisang guard, at isinasara lamang ang koneksyon kapag na-drop ang huling kalahati, kaya hindi kailangan ng atomic counting o mga lock.

## Pangunahing Katangian

- Pag-bind ng path at stale path: ang `UnixListener::bind` at `bind_with_backlog` ay nagpasa lamang ng path sa `UdsDriver::uds_bind`. Ang kung ang stale entry ay maaaring ma-recycle ay sinusukat ng driver; ang package na ito ay walang mananahimik na pagtatanggal ng file, kaya hindi i-overwrite ang isang listening socket o hindi kaugnayan na file.
- Dalawang uri ng accept loop: ang `accept_unbound` ay nagbabalik ng hindi pa registered na handle, maaaring tanghain ng caller sa kasalukuyang core o muna ibigay sa placement strategy; ang `accept` ay tinatanggap sa kasalukuyang core; ang `serve` ay nagpapa-serial na pagproseso ng connection sa mismong lugar; ang `serve_concurrent` ay nagpapaganda ng isang core-local task para sa bawat connection, kaya ang mabagal na handler ay hindi papigilan ang accept loop.
- Pag-borrow at ownership split: ang `split` ay nagloloan ng `ReadHalf` at `WriteHalf`, walang allocation, walang pagdagdag ng reference count; ang `into_split` ay nagbibigay ng dalawang ownership half na bawat isa ay may shared guard, kaya maaaring magkasabay ang pagbasa at pagsulat sa dalawang task, at ang handle ay isasara kapag na-destruct ang huling half. Ang `OwnedReadHalf::reunite` ay nagsasama-samang pabalik ang dalawang half ng iisang stream sa `UnixStream`; ang cross-stream pairing ay nagbabalik ng `ReuniteError` na may dalawang half.
- Opisyonal na handle passing: kapag ang driver ay naka-implement ang `UdsHandlePassDriver`, ang `send_with_handle` at `recv_with_handle` ay nagpapadala at natatanggap nang atomic ng native descriptor sa isang mensahe, para ibigay ang bukas na file o socket sa kaprocesong same-machine.

## Estruktura ng Modyul

- `src/lib.rs`: module declaration at crate root re-export.
- `src/error.rs`: mga failure branch ng `UdsError` — `Net`, `Io`, `Closed` — at ang conversion patungo sa `std::io::Error`.
- `src/stream.rs`: `UnixStream`, pagtatatag ng koneksyon at pag-aangkin, pagsasara, pagpasa ng handle, at synchronous na pagpapalaya ng handle sa pag-drop.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG`, at dalawang uri ng accept loop.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, internal shared guard, at `ReuniteError`.
- `examples/uds_agent.rs`: demo ng SSH Agent request-response gamit ang length-prefixed frames.

## Halimbawa ng Paggamit

Ang buong executable na halimbawa sa ibaba ay tumutugma sa `examples/uds_agent.rs`; ito ay gumagana sa isang deterministic na memory backend, kaya magkasinggaw na pagganap sa lahat ng platform:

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

## Background ng Disenyo

Ang local stream ay walang network address; may isang path lamang. Pagka-una ang address ay naunipika sa `Path`, hindi na kailangan ng caller na malaman ang descriptor type, encoding ng `sockaddr_un`, o platform constant; ang pag-bind, pag-listen, pag-accept, at pag-connect ay lahat ay nasa `UdsDriver`, kaya walang platform conditional compilation sa crate.

Ibinigay ang semantics ng stale path sa driver, dahil ang driver lamang ang alam ang dahilan ng pagkabigo ng bind sa platform na ito. Ang macOS at Linux ay maaaring gumamit ng isang probe connection upang ibangon ang "walang nakikinig" at "file pa rin ginagamit"; magkaiba naman ang `AF_UNIX` rules ng Windows; kung si `hio_uds` ang mag-`remove_file`, maaaring mabuhos ang listening path o hindi kaugnayan na file.

Linear ang pagsasara. Hinihintay ng tahasang `close().await` na matapos ang driver at nagbabalik ito ng error; sa pag-drop naman, synchronous na pinalalaya ng `sock_drop` ang handle sa tumatawag na thread nang walang alokasyon at hindi umaasa sa executor, at walang descriptor na nag-le-leak sa alinman sa dalawang path. Nangyayari lamang ang splitting sa loob ng iisang core: ang mga borrowed half ay dalawang shared reference lamang; gumagamit naman ang mga owned half ng `Rc` para magbahagi ng iisang guard, at synchronous na pinalalaya ang handle kapag na-drop ang huling kalahati. Magkahiwalay ang mga direksyon ng pagbasa at pagsulat, ngunit isang waiter lamang ang iniingatan ng readiness layer para sa bawat direksyon, kaya hindi maaaring sabay na maghintay ang dalawang task sa iisang direksyon.
