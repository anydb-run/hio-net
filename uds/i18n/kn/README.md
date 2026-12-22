[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio ನಿಯಂತ Unix ಡೊಮೇನ್ ಸಾಕೆಟ್ ಪದ್ಧತಿ. ಇದು [hio_trait](https://docs.rs/hio_trait) ನಿಯಂತ `UdsDriver` ಪಥ ಇಂಟರ್‌ಫೇಸ್ ಮೇಲೆ ಸಂಪರ್ಕಿತ ಹರಿವುಗಳು, ಲಿಸ್ಟನರ್‌ಗಳು ಮತ್ತು ಓದು/ಲಿಖನ ಅರ್ಧ-ಭಾಗಗಳನ್ನು ಒದಗಿಸುತ್ತದೆ; ಸ್ಥಳೀಯ IPC, SSH Agent ಇತ್ಯಾದಿ ಒಂದೇ ಯಂತ್ರದ ಒಳಗಿನ ಸಂವಹನಗಳನ್ನು ಏಕ-ಕೋರು ಇವೆಂಟ್ ಲೂಪ್‌ಗೆ ಸೇರಿಸುತ್ತದೆ.

ಇಂಟರ್‌ಫೇಸ್ `Path` ಅನ್ನು ಮಾತ್ರ ಗುರುತಿಸುತ್ತದೆ; ದೃಶ್ಯಕರಣಿ ಪ್ರಕಾರ, ವಿಳಾಸ ರಚನೆ ಅಥವಾ ಪ್ಲಾಟ್‌ಫಾರ್ಮ್ ಸ್ಥಿರಾಂಕಗಳನ್ನು ಬಹಿರಂಗಪಡಿಸುವುದಿಲ್ಲ; ಮೂಲ ಸಾಮರ್ಥ್ಯಗಳನ್ನು ಆಯ್ದು ನಿಯಂತ್ರಕಕ್ಕೆ ವಹಿಸಲಾಗಿದೆ, ಕ್ರೇಟ್‌ನಲ್ಲಿ ಪ್ಲಾಟ್‌ಫಾರ್ಮ್ ಷರತ್ತುಬದ್ಧ ಸಂಚಲನೆಯ ಒಂದೇ ಸطرವೂ ಇಲ್ಲ, TCP, UDP, DNS, ಫೈಲ್ ಅಥವಾ ಸಿಂಕ್ರೋನಸ್ ಪ್ಯಾಕೇಜ್‌ಗಳ ಮೇಲೂ ಅವಲಂಭನೆ ಇಲ್ಲ.

handle ಅನ್ನು ಅಧಿಕಾರದ ಮೂಲಕ ನಿರ್ವಹಿಸಲಾಗುತ್ತದೆ: `connect`, `accept` ಮತ್ತು `accept_unbound` ಪಂಜರಾಗಿದ್ದ ಅಥವಾ ಇನ್ನೂ ಪಂಜರಾಗದ handle ಹೊರಟಿಸುತ್ತವೆ; `close().await` ಡ್ರೈವರ್ ಮುಚ್ಚುವಿಕೆ ಪೂರ್ಣಗೊಳಿಸುವವರೆಗೆ ನಿರೀಕ್ಷಿಸಿ ತಪ್ಪು ಹಿಂತಿರುಗಿಸುತ್ತದೆ; ವಿಘಟಕ `sock_drop` ಮೂಲಕ ಕರೆಯುವ ಧ್ರುವಿಯಲ್ಲಿ ಶೂನ್ಯ-ಹಂಚಿಕೆ ಸಮನ್ವಯ handle ಬಿಡುಗಡೆ ಮಾಡುತ್ತದೆ. ವಿಭಜಿಸಿದ ಎರಡು ಅರ್ಧಗಳು ಒಂದೇ ಗಾರ್ಡ್‌ವನ್ನು ಹಂಚಿಕೊಳ್ಳುತ್ತವೆ; ಕೊನೆಯ ಅರ್ಧ ವಿಘಟಿಸುವಾಗ ಮಾತ್ರ ಸಂಪರ್ಕ ಮುಚ್ಚಲಾಗುತ್ತದೆ, ಆದ್ದರಿಂದ ಪರಮಾಣು-ಎಣಿಕೆ ಅಥವಾ ಲಾಕ್‌ಗಳ ಅಗತ್ಯವಿಲ್ಲ.

## ಪ್ರಮುಖ ಲಕ್ಷಣಗಳು

- ಪಥ ಬಂಧನ ಮತ್ತು ಹಳೆಯ ಪಥಗಳು: `UnixListener::bind` ಮತ್ತು `bind_with_backlog` ಪಥವನ್ನು `UdsDriver::uds_bind` ಗೆ ಮಾತ್ರ ಹಸ್ತಾಂತರಿಸುತ್ತವೆ. ಹಳೆಯ ಪ್ರವೇಶಗಳು ಮರುಬಳಕೆಗೆ ಸಾಧ್ಯವೇ ಎಂಬುದನ್ನು ನಿಯಂತ್ರಕ ನಿರ್ಧರಿಸುತ್ತದೆ; ಈ ಪ್ಯಾಕೇಜ್ ಫೈಲ್‌ಗಳನ್ನು ಅಜ್ಞಾತವಾಗಿ ಅಳಿಸುವುದಿಲ್ಲ, ಆದ್ದರಿಂದ ಇಲ್ಲಿಯೇ ಲಿಸ್ಟನ್ ಮಾಡುತ್ತಿರುವ ಸಾಕೆಟ್ ಅಥವಾ ಸಂಬಂಧಿತವಲ್ಲದ ಫೈಲ್ ಮೇಲೆ ಲೇಹಿಸುವುದಿಲ್ಲ.
- ಎರಡು ಪ್ರಕಾರದ ಗಮನಿಸುವ ಲೂಪ್‌ಗಳು: `accept_unbound` ನಿಯಂಜಿತವಲ್ಲದ ಕೈಹೊತ್ತಿಕೆಯನ್ನು ಹಿಂತಿರುಗಿಸುತ್ತದೆ, ಕರೆಯುವವರು ಪ್ರಸ್ತುತ ಕೋರಿಗೆ ವಹಿಸಬಹುದು ಅಥವಾ ಮೊದಲು ನಿಯೋಜನಾ ನೀತಿಗೆ ಒಪ್ಪಿಸಬಹುದು; `accept` ಪ್ರಸ್ತುತ ಕೋರಿಗೆ ವಹಿಸುತ್ತದೆ; `serve` ಇಲ್ಲಿಯೇ ಸರಪರಿವರ್ತನೆ ಸಂಪರ್ಕಗಳನ್ನು ಪ್ರಕ್ರಿಯೆ ಮಾಡುತ್ತದೆ; `serve_concurrent` ಪ್ರತಿಯೊಂದು ಸಂಪರ್ಕಕ್ಕೆ ಒಂದು ಪ್ರಸ್ತುತ-ಕೋರು ಕಾರ್ಯದನ್ನು ಪುರಸರಿಸುತ್ತದೆ, ನಿಧಾನ ಪ್ರಕ್ರಿಯೆಕಾರ ಗಮನಿಸುವ ಲೂಪ್‌ಗೆ ಹಿಗ್ಗಲು ಬಿಡುವುದಿಲ್ಲ.
- ಋಣಾತ್ಮಕ ಮತ್ತು ಆವಲಂಬನೆ ವಿಭಜನೆ: `split` `ReadHalf` ಮತ್ತು `WriteHalf` ಒಪ್ಪಿಸುತ್ತದೆ, ಹಂಚಿಕೆ ಮಾಡುವುದಿಲ್ಲ, ಉಲ್ಲೇಖ ಎಣಿಕೆ ಹೆಚ್ಚಿಸುವುದಿಲ್ಲ; `into_split` ಪ್ರತಿಯೊಂದೂ ಹಂಚಿದ ರಕ್ಷಕವನ್ನು ಹೊಂದಿರುವ ಎರಡು ಆವಲಂಬನೆ ಅರ್ಧ-ಭಾಗಗಳನ್ನು ಹೊರಸೂಸುತ್ತದೆ, ಓದು ಮತ್ತು ಬರವಣಿವು ಎರಡು ಕಾರ್ಯಗಳಲ್ಲಿ ಒಂದೇ ಸಮಯದಲ್ಲಿ ನಡೆಯಬಹುದು, ಕೈಹೊತ್ತಿಕೆ ಕೊನೆಯ ಅರ್ಧ-ಭಾಗ ವಿಲೇಪನಗೊಂಡಾಗ ಮುಕ್ತಗೊಳ್ಳುತ್ತದೆ. `OwnedReadHalf::reunite` ಒಂದೇ ಹರಿವಿನ ಎರಡು ಅರ್ಧ-ಭಾಗಗಳನ್ನು `UnixStream` ನಲ್ಲಿ ಮರುಹೊಂದಿಸುತ್ತದೆ, ಪ್ರತ್ಯೇಕ ಹರಿವು ಜೋಡಿಗೆ `ReuniteError` ಹಿಂತಿರುಗಿಸುತ್ತದೆ.
- ಆಯ್ಕೆ ಕೈಹೊತ್ತಿಕೆ ಹಸ್ತಾಂತರ: ನಿಯಂತ್ರಕ `UdsHandlePassDriver` ಅನ್ನು ಅನುಸರಿಸಿದಾಗ, `send_with_handle` ಮತ್ತು `recv_with_handle` ಒಂದೇ ಸಂದೇಶದಲ್ಲಿ ದ್ವಿಮುಖವಾಗಿ ಮೂಲ ದೃಶ್ಯಕರಣಿಗಳನ್ನು ಕಳುಹಿಸಿ/ಸ್ವೀಕರಿಸುತ್ತವೆ; ತೆರೆಯಲ್ಪಟ್ಟ ಫೈಲ್ ಅಥವಾ ಸಾಕೆಟ್ ಅನ್ನು ಒಂದೇ ಯಂತ್ರದ ಪ್ರಕ್ರಿಯೆಗೆ ವಹಿಸಲು ಬಳಸಲಾಗುತ್ತದೆ.

## ಘಟಕ ರಚನೆ

- `src/lib.rs`: ಘಟಕ ಪ್ರಕಟಣೆಗಳು ಮತ್ತು ಕ್ರೇಟ್ ಮೂಲ ಮರುಒದಗಿಸಿಕೆಗಳು.
- `src/error.rs`: `UdsError` ವಿಫಲತಾ ಶಾಖೆಗಳು `Net`, `Io`, `Closed`, ಮತ್ತು `std::io::Error` ಗೆ ಪರಿವರ್ತನೆ.
- `src/stream.rs`: `UnixStream`, ಸಂಪರ್ಕ ಮತ್ತು ಕೈಗೊಳ್ಳುವಿಕೆ, ಮುಚ್ಚುವಿಕೆ, handle ಪರಿವರ್ತನೆ, ಮತ್ತು ವಿಘಟಕ ಸಮಯದಲ್ಲಿ handle ಸಮನ್ವಯ ಬಿಡುಗಡೆ.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` ಮತ್ತು ಎರಡು ಪ್ರಕಾರದ ಗಮನಿಸುವ ಲೂಪ್‌ಗಳು.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ಒಳಗಿನ ಹಂಚಿದ ರಕ್ಷಕ ಮತ್ತು `ReuniteError`.
- `examples/uds_agent.rs`: ಉದ್ದ-ಮುನ್ಯಾಶ್ರಿತ ಫ್ರೇಮಿನ ಸಿಮುಲೇಟೆಡ್ SSH Agent ಪ್ರಶ್ನೆ-ಉತ್ತರ ಪ್ರದರ್ಶನ.

## ಬಳಕೆ ಉದಾಹರಣೆಗಳು

ಕೆಳಗಿನ ಪೂರ್ಣವಾಗಿ ಚಾಲಿತ-ಸಾಧ್ಯ ಉದಾಹರಣೆ `examples/uds_agent.rs` ಗೆ ಸಂಬಂಧಿಸಿದೆ; ನಿರ್ಧಾರಕ ಮೆಮೊರಿ ಪರತಂತ್ರದ ಮೇಲೆ ಚಾಲನೆಯಾಗುತ್ತದೆ, ಎಲ್ಲಾ ಪ್ಲಾಟ್‌ಫಾರ್ಮ್‌ಗಳಲ್ಲಿ ಒಂದೇ ರೀತಿ ವರ್ತಿಸುತ್ತದೆ:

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

## ವಿನ್ಯಾಸದ ಹಿನ್ನೆಲೆ

ಸ್ಥಳೀಯ ಹರಿವಿಗೆ ಜಾಲ ವಿಳಾಸಗಳಿಲ್ಲ, ಒಂದೇ ಪಥ ಮಾತ್ರ ಇದೆ. ವಿಳಾಸಗಳನ್ನು `Path` ಗೆ ಒಗ್ಮತೀಕರಿಸಿದ ನಂತರ, ಕರೆಯುವವರಿಗೆ ದೃಶ್ಯಕರಣಿ ಪ್ರಕಾರ, `sockaddr_un` ಕೋಡೀಕರಣ ವಿಧಾನ ಅಥವಾ ಪ್ಲಾಟ್‌ಫಾರ್ಮ್ ಸ್ಥಿರಾಂಕಗಳ ಬಗ್ಗೆ ತಿಳಿದಿರಬೇಕು. ಬಂಧಿಸುವುದು, ಲಿಸ್ಟನ್ ಮಾಡುವುದು, ಗಮನಿಸುವುದು ಮತ್ತು ಸಂಪರ್ಕಿಸುವುದು ಎಲ್ಲವೂ `UdsDriver` ಮೇಲೆ ಇರುತ್ತವೆ, ಕ್ರೇಟ್‌ನಲ್ಲಿ ಪ್ಲಾಟ್‌ಫಾರ್ಮ್ ಷರತ್ತುಬದ್ಧ ಸಂಚಲನೆ ಇಲ್ಲ.

ಹಳೆಯ ಪಥಗಳ ಅರ್ಥವ್ಯಾಖ್ಯಾನವನ್ನು ನಿಯಂತ್ರಕಕ್ಕೆ ಒಪ್ಪಿಸಲಾಗಿರುವುದು, ಕಾರಣ ಮೂಲ ಪ್ಲಾಟ್‌ಫಾರ್ಮ್‌ನ ಬಂಧನ ವಿಫಲತೆ ಕಾರಣಗಳನ್ನು ನಿಯಂತ್ರಕ ಮಾತ್ರ ತಿಳಿದಿರುತ್ತದೆ. macOS ಮತ್ತು Linux ಮೊದಲು ಒಂದು ಪರಿಶೀಲನಾ ಸಂಪರ್ಕದ ಮೂಲಕ "ಯಾರೂ ಗಮನಿಸುತ್ತಿಲ್ಲ" ಮತ್ತು "ಫೈಲ್ ಇನ್ನೂ ಬಳಕೆಯಲ್ಲಿದೆ" ಎಂಬವುಗಳನ್ನು ಬೇರ್ಪಡಿಸಬಹುದು, Windows ನ `AF_UNIX` ನಿಯಮಗಳು ಬೇರೆ; `hio_uds` ತಾನಾಗಿಯೇ `remove_file` ಮಾಡಿದರೆ, ಲಿಸ್ಟನ್ ಮಾಡುತ್ತಿರುವ ಪಥ ಅಥವಾ ಸಂಬಂಧಿತವಲ್ಲದ ಫೈಲ್ ಅನ್ನು ಅಳಿಸಬಹುದು.

ಮುಚ್ಚುವಿಕೆ ರೇಖೀಯವಾಗಿದೆ. ಸ್ಪಷ್ಟ `close().await` ಡ್ರೈವರ್ ಮುಚ್ಚುವಿಕೆ ಪೂರ್ಣಗೊಳಿಸುವವರೆಗೆ ನಿರೀಕ್ಷಿಸಿ ತಪ್ಪು ಹಿಂತಿರುಗಿಸುತ್ತದೆ; ವಿಘಟಕ `sock_drop` ಮೂಲಕ ಕರೆಯುವ ಧ್ರುವಿಯಲ್ಲಿ ಶೂನ್ಯ-ಹಂಚಿಕೆ ಸಮನ್ವಯ handle ಬಿಡುಗಡೆ ಮಾಡುತ್ತದೆ, ಲಸುತ್ಸಾಕಿ-ನಿರ್ವಹಕರ ಮೇಲೆ ಅವಲಂಬಿಸುವುದಿಲ್ಲ, ಎರಡೂ ಮಾರ್ಗಗಳು ವಿವರಣಾಧಿಕಾರಿ ಸೋಲಿಸುವುದಿಲ್ಲ. ವಿಭಜನೆ ಏಕ-ಮೆಳವಿನೊಳಗೆ ಮಾತ್ರ ನಡೆಯುತ್ತದೆ: ಒರೆ-ಅರ್ಧ ಎರಡು ಹಂಚಿಕೆಯ ಕೊಂಡಿಗಳು ಮಾತ್ರ; ಅಧಿಕಾರ-ಅರ್ಧ `Rc` ಬಳಸಿ ಒಂದು ಗಾರ್ಡ್ ಹಂಚಿಕೊಳ್ಳುತ್ತದೆ, ಕೊನೆಯ ಅರ್ಧ ವಿಘಟಿಸುವಾಗ ಸಮನ್ವಯ ಬಿಡುಗಡೆ ಮಾಡುತ್ತದೆ. ಓದು, ಬರೆಯುವ ದಿಕ್ಕುಗಳು ಪ್ರತ್ಯೇಕವಾಗಿವೆ, ಆದರೆ ಸಿದ್ಧತೆ-ಪದರವು ಪ್ರತಿ ದಿಕ್ಕಿಗೆ ಒಬ್ಬ ನಿರೀಕ್ಷಕರನ್ನು ಮಾತ್ರ ಉಳಿಸಿಕೊಳ್ಳುತ್ತದೆ; ಎರಡು ಕಾರ್ಯಗಳು ಒಂದೇ ದಿಕ್ಕಿನ ಸಮಕಾಲೀನ ನಿರೀಕ್ಷೆ ಮಾಡಲು ಸಾಧ್ಯವಿಲ್ಲ.
