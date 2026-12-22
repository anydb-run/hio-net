[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio ನ TCP ಪದರ. ಇದು [hio_net](https://docs.rs/hio_net) ನ ಸಾಕೆಟ್ ಆಧಾರದ ಮೇಲೆ ರೇಖೀಯ ಸಾಕೆಟ್ ನಿರ್ಮಾಪಕ, ಲಿಸ್ಟ್ನರ್, ಸಂಪರ್ಕಿತ ಸ್ಟ್ರೀಮ್ ಮತ್ತು ವಿಭಜಿತ ಅರ್ಧಗಳನ್ನು ಒದಗಿಸುತ್ತದೆ, ಬೈಂಡಿಂಗ್, ಸಂಪರ್ಕ, ಸ್ವೀಕರಣ ಮತ್ತು ಸಂವಹನವನ್ನು ಏಕ-ಕೋರ್ ಘಟನಾ ಲೂಪ್‌ನಲ್ಲಿ ಒಗ್ಗೂಡಿಸುತ್ತದೆ.

ಇಂಟರ್ಫೇಸ್ ಅಧಿಕಾರವ್ಯಾಪ್ತಿ ವಿನ್ಯಾಸದ ಪ್ರಕಾರ: ಸಂರಚನೆ ವಿಧಾನಗಳು ನಿರ್ಮಾಪಕವನ್ನು ಹಿಂಸಿಸಿ ಮರಳಿಸುತ್ತವೆ, `bind`, `listen`, `connect` ಹ್ಯಾಂಡಲ್‌ಗಳನ್ನು ಮೌಲ್ಯವಾಗಿ ಹಂಚಿಕೊಳ್ಳುತ್ತವೆ, ವಿಭಜಿತವಾದ ಎರಡು ಅರ್ಧಗಳು ಒಂದೇ ವಿವರಣಾಕರವನ್ನು ಹಂಚಿಕೊಳ್ಳುತ್ತವೆ ಮತ್ತು ಕೊನೆಯ ಅರ್ಧವು ವಿಸರ್ಜನೆಯಾಗಿದರೆ ಸಂಪರ್ಕವನ್ನು ಮುಚ್ಚುತ್ತದೆ. ಒಂದೇ ಸಾಕೆಟ್ ಅನ್ನು ಎರಡು ಬಾರಿ ನೋಂದಾಯಿಸಲಾಗುವುದಿಲ್ಲ, ಅರ್ಧಗಳ ನಡುವೆ ಪರಮಾಣು ಎಣಿಕೆ ಅಥವಾ ಲಾಕ್ ಬೇಕಿಲ್ಲ.

ಮುಚ್ಚುವಿಕೆಗೆ ಎರಡು ಮಾರ್ಗಗಳಿವೆ: ಸ್ಪಷ್ಟ `close().await` ಡ್ರೈವರ್ ಕಾರ್ಯ ಪೂರ್ಣಗೊಳ್ಳುವವರೆಗೆ ಕಾಯುತ್ತದೆ ಮತ್ತು ಮುಚ್ಚುವಿಕೆಯ ದೋಷವನ್ನು ಹಿಂತಿರುಗಿಸುತ್ತದೆ; ಡಿಸ್ಟ್ರಕ್ಟರ್ `sock_drop` ಮೂಲಕ ಮುಖ್ಯ ಥ್ರೆಡ್‌ನಲ್ಲಿ ಯಾವುದೇ ಹಂಚಿಕೆಯಿಲ್ಲದೆ ಹ್ಯಾಂಡಲ್‌ ಅನ್ನು ಸಿಂಕ್ರೊನಸ್ ಆಗಿ ಬಿಡುಗಡೆ ಮಾಡುತ್ತದೆ ಮತ್ತು ಇವೆಂಟ್ ಲೂಪ್‌ ಅನ್ನು ನಿರ್ಬಂಧಿಸುವುದಿಲ್ಲ。

## ಪ್ರಮುಖ ವೈಶಿಷ್ಟ್ಯಗಳು

- ಹೋಲ್-ಪಂಚಿಂಗ್ ಶೈಲಿಯ ಮರುಬಳಕೆ ಬೈಂಡಿಂಗ್: `TcpSock` `set_reuse_addr`, `set_reuse_port` ಬಳಸಿ ಮರುಬಳಕೆಯ ಆಯ್ಕೆಗಳನ್ನು ಹೊಂದಿಸುತ್ತದೆ, `bind` ಸ್ಥಳೀಯ ವಿಳಾಸವನ್ನು ತೆರೆದು ಬೈಂಡ್ ಮಾಡುತ್ತದೆ, `connect` ಈಗಾಗಲೇ ಬೈಂಡ್ ಆಗಿರುವ ಹ್ಯಾಂಡಲ್‌ನಲ್ಲಿ ನೇರವಾಗಿ ಸಂಪರ್ಕಿಸುತ್ತದೆ ಮತ್ತು ಸಂಪರ್ಕದ ಮೊದಲೂ ನಂತರವೂ ಸ್ಥಳೀಯ ಪೋರ್ಟ್ ಬದಲಾಗುವುದಿಲ್ಲ. ಬೈಂಡ್ ಆಗಿಲ್ಲದಿದ್ದಾಗ, `connect` ಪ್ರತಿ ಆಯ್ದ ವಿಳಾಸಕ್ಕಾಗಿ ಪ್ರತ್ಯೇಕವಾಗಿ ಹೊಸ ಹ್ಯಾಂಡಲ್ ತೆರೆಯುತ್ತದೆ; ವಿಫಲವಾದ ಪ್ರಯತ್ನದ ಹ್ಯಾಂಡಲ್‌ ಅನ್ನು ಮೊದಲು ಸಿಂಕ್ರೊನಸ್ ಆಗಿ ಬಿಡುಗಡೆ ಮಾಡಿ ನಂತರ ಮುಂದಿನದನ್ನು ಪ್ರಯತ್ನಿಸುತ್ತದೆ; `connect_with` ಮೊದಲ ಪೇಲೋಡ್ ಅನ್ನು ಹ್ಯಾಂಡ್‌ಶೇಕ್‌ನೊಂದಿಗೆ ಕಳುಹಿಸಲು ಅನುಮತಿಸುತ್ತದೆ ಮತ್ತು ಎಲ್ಲಾ ವಿಫಲತೆಯ ಮಾರ್ಗಗಳಲ್ಲಿ ಬಫರ್ ಅನ್ನು ಹಿಂತಿರುಗಿಸುತ್ತದೆ。
- ದ್ವಿ-ಮೋಡ್ ಲಿಸ್ಟ್ನಿಂಗ್: `TcpListener::bind_reused` ಸಂಕೇತ ಮತ್ತು ಪೋರ್ಟ್ ಪುನಃಬಳಕೆಯನ್ನು ಒಟ್ಟಿಗೆ ಸಕ್ರಿಯಗೊಳಿಸುತ್ತದೆ, ಹಲವಾರು ಕೋರ್‌ಗಳು ಒಂದೇ ಸಂಕೇತವನ್ನು ಬೈಂಡ್ ಮಾಡಬಹುದು, ಕರ್ನಲ್ ಹೊಸ ಸಂಪರ್ಕಗಳನ್ನು ಪ್ರತ್ಯೇಕ ಕ್ಯೂಗಳಿಗೆ ಹಂಚಿಸುತ್ತದೆ; `TcpListener::bind` ಸಂಕೇತ ಪುನಃಬಳಕೆಯನ್ನು ಮಾತ್ರ ಸಕ್ರಿಯಗೊಳಿಸುತ್ತದೆ, ಪುನಃಸ್ಟಾರ್ಟ್ ಆದ ಸರ್ವರ್ ಮೂಲ ಪೋರ್ಟ್‌ನನ್ನು ನೇರವಾಗಿ ಹಿಂಸಿಸಿಕೊಳ್ಳಲು. `accept_unbound` ನೋಂದಾಯಿಸಲ್ಪಡದ ಹ್ಯಾಂಡಲ್‌ನನ್ನು ಮರಳಿಸುತ್ತದೆ, `accept` ಇದೇ ಕೋರ್‌ನಲ್ಲಿ ಸ್ವೀಕರಿಸುತ್ತದೆ, `serve` ಸ್ಥಾನದಲ್ಲಿ ಶ್ರೇಣಿಯಾಗಿ ಪ್ರಸ್ತುತಪಡಿಸುತ್ತದೆ, `serve_concurrent` ಪ್ರತಿ ಸಂಪರ್ಕಕ್ಕೆ ಒಂದು ಕೋರ್-ಸ್ಥಳೀಯ ಕಾರ್ಯವನ್ನು ಉತ್ಪಾದಿಸುತ್ತದೆ. `mesh` ಫೀಚರ್ ಆನ್ ಆದರೆ, `serve_dispatch` ಬೈಂಡ್ ಆದಿಲ್ಲದ ಹ್ಯಾಂಡಲ್‌ನನ್ನು `SockCorePort` ಗೆ ಒಪ್ಪಿಸುತ್ತದೆ, ಪ್ಲೇಸ್ಮೆಂಟ್ ನೀತಿ ಅತಿ ಕಡಿಮೆ ಲೋಡ್‌ನ ಕಾರ್ಯ ಕೋರ್‌ಗೆ ಕಳುಹಿಸುತ್ತದೆ.
- ಸಂಕಟಕರ ಸ್ಟ್ರೀಮ್ ಮತ್ತು ಆಡಳಿತದ ಸ್ವೀಕರಣ: `TcpStream` ಖಾಲಿ ಸಮಯದಲ್ಲಿ ಕರ್ನಲ್ ಬಫರ್‌ಗಳನ್ನು ಹಿಡಿಯುವುದಿಲ್ಲ, ಹ್ಯಾಂಡಲ್, ಹಂಚಿದ ಡ್ರೈವರ್ ಮತ್ತು ಪೂಲ್ ಮಾಲಿಕ್ ಮತ್ತು ಒಂದು ಆಯ್ಕೆ ಸ್ವೀಕರಣ ವಿಂಡೋ 128 ಬೈಟ್‌ಗಿಂತ ಕಡಿಮೆ ಸ್ಥಿತಿಗೆ ತುಂಬಲಾಗಿದೆ. `recv_managed` ಡ್ರೈವರ್ ಪೂಲ್‌ನಿಂದ ಬ್ಲಾಕ್ ಬಾಡಿಗೆ ಮಾಡುತ್ತದೆ, `AsyncReadManaged::fill_buf` ಮತ್ತು `consume` ಆ ಬ್ಲಾಕ್ ಮೇಲೆ ನೇರವಾಗಿ ಓದುತ್ತವೆ, ವಿಂಡೋ ಖಾಲಿಯಾದಾಗ ಮರಳಿಸಲಾಗುತ್ತದೆ.
- ಅಗತ್ಯಾನುಗುಣವಾಗಿ ಜೀರೋ-ಕಾಪಿ ಬರೆಯುವಿಕೆ: `AsyncWriteRent::write` ಯಾವಾಗಲೂ ಸಾಮಾನ್ಯ ಕಳುಹಿಸುವ ಮಾರ್ಗವನ್ನೇ ಬಳಸುತ್ತದೆ; `write_zc` ಜೀರೋ-ಕಾಪಿಯನ್ನು ಸ್ಪಷ್ಟವಾಗಿ ಆಯ್ಕೆಮಾಡುತ್ತದೆ ಮತ್ತು ಪೇಲೋಡ್ `SEND_ZC_THRESHOLD`（4096 ಬೈಟ್‌ಗಳು）ತಲುಪಿದಾಗ ಅದನ್ನು ಡ್ರೈವರ್‌ನ ಜೀರೋ-ಕಾಪಿ ಕಳುಹಿಸುವಿಕೆಗೆ ಒಪ್ಪಿಸುತ್ತದೆ; ಚಿಕ್ಕ ಪೇಲೋಡ್‌ಗಳನ್ನು ಇನ್ನೂ ಕರ್ನಲ್‌ಗೆ ನಕಲಿಸಲಾಗುತ್ತದೆ, ಇದರಿಂದ ಚಿಕ್ಕ ಫ್ರೇಮ್‌ಗಳಿಗೆ ನೋಂದಣಿ ಮತ್ತು ಪೂರ್ಣಗೊಳ್ಳುವಿಕೆಯ ಕಾಲ್‌ಬ್ಯಾಕ್‌ಗಳ ಖರ್ಚನ್ನು ತಪ್ಪಿಸಲಾಗುತ್ತದೆ。
- ಜೀರೋ-ಅಟಾಮಿಕ್ ದ್ವಿ-ಅರ್ಧ ಪೂರ್ಣ-ದ್ವಿಮಾರ್ಗ: `split` `ReadHalf` ಮತ್ತು `WriteHalf` ಉದ್ದಿಯನ್ನು ನೀಡುತ್ತದೆ, ಹೊಸದಾಗಿ ನಿರ್ಮಿಸುವುದಿಲ್ಲ ಅಥವಾ ರೆಫರೆನ್ಸ್ ಕೌಂಟ್ ಹೆಚ್ಚಿಸುವುದಿಲ್ಲ; `into_split` ಎರಡು ಒದುವಿಕೆ ಅರ್ಧಗಳನ್ನು ಕೊಡುತ್ತದೆ, ಪ್ರತಿಯೊಂದೂ ಹಂಚಿದ ಗಾರ್ಡ್‌ನ ಆಡಳಿತ ಹೊಂದಿದೆ, ಓದು ಮತ್ತು ಬರವಣಿತಿ ಒಟ್ಟಿಗೆ ನಡೆಯಬಹುದು, ಹ್ಯಾಂಡಲ್ ಕೊನೆಯ ಅರ್ಧವು ವಿಸರ್ಜನೆಯಾದಾಗ ಮುಚ್ಚಲ್ಪಡುತ್ತದೆ. `OwnedReadHalf::reunite` ಒಂದೇ ಸ್ಟ್ರೀಮ್‌ನ ಎರಡು ಅರ್ಧಗಳನ್ನು `TcpStream` ಆಗಿ ಮರುಹಂಚಿಕೊಳ್ಳುತ್ತದೆ, ಮತ್ತು ಇನ್ನೂ ಸೇವಿಸದ ಸ್ವೀಕರಣ ವಿಂಡೋವನ್ನು ತೆಗೆದುಕೊಳ್ಳುತ್ತದೆ; ಪಾರ್ಶ್ವ-ಸ್ಟ್ರೀಮ್ ಜೋಡಿ ಎರಡು ಅರ್ಧಗಳೊಂದಿಗೆ `ReuniteError` ಮರಳಿಸುತ್ತದೆ.

## ಫೀಚರ್ ಫಲಕಗಳು

| ಫೀಚರ್     | ಸ್ಥಿತಿ   | ಕಾರ್ಯ                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| ಮೂಲ ನಿರ್ಮಾಣ | ಫೀಚರ್ ಇಲ್ಲ | ಸ್ಥಳೀಯ ಬೈಂಡಿಂಗ್, ಸಂಪರ್ಕ, ಲಿಸ್ಟ್ನಿಂಗ್, ವಿಭಜನೆ ಮತ್ತು ಸಂವಹನ, [hio_mesh](https://docs.rs/hio_mesh) ಅವಲಂಬನೆ ಇಲ್ಲ                          |
| `mesh`   | ಅ-ಮೂಲ | `TcpListener::serve_dispatch` ಮತ್ತು `TcpError::Mesh` ಸೇರಿಸುತ್ತದೆ, [hio_mesh](https://docs.rs/hio_mesh) ಅವಲಂಬನೆ ಪರಿಚಯಿಸುತ್ತದೆ |

## ಮಾಡ್ಯೂಲ್ ರಚನೆ

- `src/lib.rs`: ಮಾಡ್ಯೂಲ್ ಪ್ರಕಟಣೆಗಳು ಮತ್ತು ಕ್ರೇಟ್ ಮೂಲ ಪುನಃ-ಹರಿಕೆಗಳು.
- `src/error.rs`: `TcpError` ನ ವಿಫಲತೆ ಶಾಖೆಗಳು `Net`, `Io`, `Closed`, `ManagedPending` ಮತ್ತು `Mesh`, ಮತ್ತು `std::io::Error` ಗೆ ಪರಿವರ್ತನೆ.
- `src/sock.rs`: `TcpSock` ನಿರ್ಮಾಪಕ ಮತ್ತು ಬೈಂಡಿಂಗ್, ಸಂಪರ್ಕ ಪ್ರಕ್ರಿಯೆಗಳು.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` ಮತ್ತು ಮೂರು ಸ್ವೀಕರಣ ಲೂಪ್‌ಗಳು.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, ಆಡಳಿತದ ಸ್ವೀಕರಣ ವಿಂಡೋ ಮತ್ತು ಸ್ವ-ತಾಂತ್ರಿಕ ಸಂವಹನ.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ಒಳಗಿನ ಹಂಚಿದ ಗಾರ್ಡ್ ಮತ್ತು `ReuniteError`.
- `examples/tcp_echo.rs`: ಪುನಃಬಳಕೆ ಲಿಸ್ಟ್ನಿಂಗ್, ಹೊರಡಿಸುವಿಕೆ-ಶೈಲಿ ಬೈಂಡಿಂಗ್, ವಿಭಜಿತ ಅರ್ಧಗಳ ಎಕೋ ಮತ್ತು ಆಡಳಿತದ ಓದುವಿಕೆಯ ಪೂರ್ಣ ಪ್ರದರ್ಶನ.

## ಬಳಕೆ ಉದಾಹರಣೆಗಳು

ಈ ಕೆಳಗಿನ ಪೂರ್ಣ ಕಾರ್ಯನೀತ ಉದಾಹರಣೆ `examples/tcp_echo.rs` ಗೆ ಅನುರೂಪ:

```rust
//! Echo one payload through a reused listener and a split, full-duplex stream.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, io, net::Ipv4Addr, rc::Rc};

use hio_buf::IoBufExt;
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_tcp::{OwnedReadHalf, OwnedWriteHalf, SEND_ZC_THRESHOLD, TcpListener, TcpSock};
use hio_trait::{AsyncReadManaged, AsyncReadRent, DriverCfg, TcpDriver};

/// Sends the whole initialized prefix through the shared write half.
///
/// A send may accept only part of the payload, so the unsent tail is retried as
/// a slice of the returned buffer.
async fn send<D: TcpDriver>(wr: &OwnedWriteHalf<D>, mut buf: Vec<u8>) -> io::Result<Vec<u8>> {
  let mut sent = 0;
  while sent < buf.len() {
    let (res, view) = wr.write_zc(buf.slice(sent..)).await;
    buf = view.into_inner();
    match res? {
      0 => return Err(io::Error::from(io::ErrorKind::WriteZero)),
      cnt => sent += cnt,
    }
  }
  Ok(buf)
}

/// Echoes every received byte back through the shared halves.
async fn echo<D: TcpDriver>(
  mut rd: &OwnedReadHalf<D>,
  wr: &OwnedWriteHalf<D>,
) -> io::Result<usize> {
  let mut total = 0;
  // One buffer is reused across iterations; a receive replaces its prefix.
  let mut buf = vec![0u8; SEND_ZC_THRESHOLD];
  loop {
    let (res, back) = rd.read(buf).await;
    let cnt = res?;
    buf = back;
    if cnt == 0 {
      return Ok(total);
    }
    total += cnt;
    // `write_zc` takes the zero-copy path at or above 4 KiB and copies below.
    buf = send(wr, buf).await?;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Address and port reuse lets several cores bind the same listening address.
  let listener = TcpListener::bind_reused(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let addr = listener.local_addr()?;

  exec.block_on(async move {
    // Reuse flags let the client pick its local port before connecting, so the
    // bound address survives the handshake.
    let bound = TcpSock::new_v4(core.clone())
      .set_reuse_addr(true)
      .set_reuse_port(true)
      .set_nodelay(true)
      .bind((Ipv4Addr::LOCALHOST, 0))?;
    let local = bound.local_addr()?;
    let client = bound.connect(addr).await?;

    let (server, peer) = listener.accept().await?;
    assert_eq!(peer, local);

    // The server halves run on their own task: one direction reads while the
    // other writes.
    let (rd, wr) = server.into_split();
    let echo_task = spawn_local(async move { echo(&rd, &wr).await });

    // The client writes from its own task while this task reads the echoes.
    let (mut crd, cwr) = client.into_split();
    let payload = vec![b'e'; SEND_ZC_THRESHOLD];
    let writer = spawn_local(async move {
      let buf = send(&cwr, payload).await?;
      Ok::<_, io::Error>((cwr, buf))
    });

    // Managed windows read the echo: fill, copy the bytes, then consume them.
    let mut got = Vec::with_capacity(SEND_ZC_THRESHOLD);
    while got.len() < SEND_ZC_THRESHOLD {
      let window = crd.fill_buf().await?;
      if window.is_empty() {
        return Err(io::Error::new(
          io::ErrorKind::UnexpectedEof,
          "echo ended before the payload came back",
        ));
      }
      let cnt = window.len().min(SEND_ZC_THRESHOLD - got.len());
      got.extend_from_slice(&window[..cnt]);
      crd.consume(cnt);
    }

    let (cwr, echoed) = writer.await??;
    assert_eq!(echoed, got);

    // Rejoining the halves restores one stream, which is closed explicitly.
    let stream = crd.reunite(cwr).expect("halves belong to the same stream");
    stream.close().await?;

    let total = echo_task.await??;
    assert_eq!(total, SEND_ZC_THRESHOLD);
    println!("echoed {total} bytes");

    // The same address stays reusable: a second live listener shares `addr`.
    let second = TcpListener::bind_reused(core, addr)?;
    assert_eq!(second.local_addr()?, addr);

    second.close().await?;
    listener.close().await?;
    Ok(())
  })?;
  Ok(())
}
```

## ವಿನ್ಯಾಸ ಹಿನ್ನೆಲೆ

ವಿವರಣಾಕರವನ್ನು ಒಮ್ಮೆ ಮಾತ್ರ ನೋಂದಾಯಿಸಬಹುದು, ಈ ನಿರ್ಬಂಧನವು ಇಂಟರ್ಫೇಸ್ ಆಕಾರವನ್ನು ನಿರ್ಧರಿಸುತ್ತದೆ. `TcpSock` ನ `bind` ಇದನ್ನು ಹಿಂಸಿಸಿ ಮರಳಿಸುತ್ತದೆ, ಬೈಂಡ್ ಆದ ಮೌಲ್ಯವನ್ನು ಮತ್ತೆ ಬೈಂಡ್ ಮಾಡಿದರೆ `InvalidInput` ಒಡೆಯುತ್ತದೆ; `listen` ಮತ್ತು `connect` ಹ್ಯಾಂಡಲ್‌ಗಳನ್ನು ಮೌಲ್ಯವಾಗಿ ತೆಗೆದುಕೊಳ್ಳುತ್ತವೆ, ಕರೆಯುವವರು ವರ್ಗಾವಣೆ ನಂತರ ಮುಂದುರಿಸಲು ಸಾಧ್ಯವಿಲ್ಲ. ಹೊರಡಿಸುವಿಕೆಗೆ ಬೇಕಾದ ಮೂರು ಹಂತಗಳನ್ನು ಪುನಃಬಳಕೆ ಆಯ್ಕೆಗಳು, ಸ್ಥಳೀಯ ಸಂಕೇತ ಬೈಂಡಿಂಗ್, ಸಂಕಟ ಪಾರ್ಶ್ವ ಸಂಪರ್ಕ ಎಂದು ಗಟ್ಟಿಮುಟ್ಟು ಮಾಡಲಾಗಿದೆ.

ಲಿಸ್ಟ್ನರ್ ಒಂದೇ ಸಂಕೇತವನ್ನು ಬೈಂಡ್ ಮಾಡಿದಾಗ, ಕರ್ನಲ್ ಹೊಸ ಸಂಪರ್ಕಗಳನ್ನು ಪ್ರತ್ಯೇಕ ಕ್ಯೂಗಳಿಗೆ ಹಂಚಿಸುವ ಜವಾಬ್ದಾರಿ ಹೊಂದುತ್ತದೆ, ಕ್ರಾಸ್-ಕೋರ್ ಹಂಚಿಕೆ ಒಂದು ದತ್ತಾಂಶ ಸಾಗಣೆಗೆ ದಾರಿಯಾಗುವುದಿಲ್ಲ. `accept_unbound` ನೋಂದಾಯಿಸಲ್ಪಡದ ಹ್ಯಾಂಡಲ್‌ನನ್ನು ಮರಳಿಸುತ್ತದೆ, ಪ್ಲೇಸ್ಮೆಂಟ್ ನೀತಿ ಆದ್ದರಿಂದ ಯಾವುದೇ ಕೋರ್‌ನ ಸ್ವೀಕರಣಕ್ಕೆ ಮೊದಲೇ ಗುರಿ ಸಂಕೇತವನ್ನು ನೋಡಬಹುದು; `serve_dispatch` ಹ್ಯಾಂಡಲ್‌ನನ್ನು ನೇರವಾಗಿ ಕಾರ್ಯ ಕೋರ್‌ಗೆ ಒಪ್ಪಿಸುತ್ತದೆ, ಮೊದಲು ಸ್ವೀಕರಣ ಕೋರ್‌ನಲ್ಲಿ ನೋಂದಾಯಿಸಿ ನಂತರ ಸಾಗಿಸುವ ಪ್ರಯಾಣವನ್ನು ಉಳಿಸುತ್ತದೆ.

ಸ್ಟ್ರೀಮ್ ಕರ್ನಲ್ ಬಫರ್‌ಗಳನ್ನು ಪಡೆಯುವುದನ್ನು ನಿಜವಾಗಿ ಅಗತ್ಯವಿರುವವರೆಗೆ ಮುಂದೂಡುತ್ತದೆ. ನಿರ್ವಹಿತ ಸ್ವೀಕೃತಿಯು ಒಮ್ಮೆ ಓದುವಿಕೆಯನ್ನು ಪೂಲ್ ಬ್ಲಾಕ್‌ನಲ್ಲಿ ಹೊತ್ತುಕೊಂಡು, ವಿಂಡೋ ಸಂಪೂರ್ಣವಾಗಿ ಬಳಸಲ್ಪಟ್ಟ ತಕ್ಷಣ ಅದನ್ನು ಹಿಂತಿರುಗಿಸುತ್ತದೆ; ನಿಷ್ಕ್ರಿಯ ಸಂಪರ್ಕಗಳು ಬ್ಲಾಕ್‌ಗಳನ್ನು ಆಕ್ರಮಿಸಿಕೊಳ್ಳುವುದಿಲ್ಲ. ಸಾಮಾನ್ಯ ಓದುವಿಕೆಗಳು ಕರೆದುಕೊಳ್ಳುವವರ ಬಫರ್ ಅನ್ನು ಮುಂದುವರಿಯಿತು ಎರವಲು ಪಡೆಯುತ್ತವೆ. ಜೀರೋ-ಕಾಪಿ ಕಳುಹಿಸುವಿಕೆಗೆ ಮೆಮೊರಿ ನೋಂದಾಯಿಸುವುದು ಮತ್ತು ಪೂರ್ಣಗೊಳ್ಳುವವರೆಗೆ ಕಾಯುವುದು ಅಗತ್ಯವಿರುತ್ತದೆ; ಚಿಕ್ಕ ಪೇಲೋಡ್‌ಗಳಲ್ಲಿ ಈ ಸ್ಥಿರ ಖರ್ಚು ಲಾಭದಾಯಕವಲ್ಲ, ಆದ್ದರಿಂದ `write_zc` `SEND_ZC_THRESHOLD` ಆಧರಿಸಿ ಜೀರೋ-ಕಾಪಿ ಮತ್ತು ನಕಲಿನ ನಡುವೆ ಬದಲಾಯಿಸುತ್ತದೆ; `AsyncWriteRent::write` ಈ ಬದಲಾವಣೆಯಲ್ಲಿ ಭಾಗವಹಿಸುವುದಿಲ್ಲ ಮತ್ತು ಯಾವಾಗಲೂ ಸಾಮಾನ್ಯ ಕಳುಹಿಸುವಿಕೆಯನ್ನೇ ಬಳಸುತ್ತದೆ。

ವಿಭಜನೆಯು ಒಂದೇ ಕೋರ್‌ನೊಳಗೆ ಮಾತ್ರ ನಡೆಯುತ್ತದೆ. ಎರವಲು ಪಡೆದ ಅರ್ಧಭಾಗಗಳು ರೆಫರೆನ್ಸ್ ಕೌಂಟ್ ಅನ್ನು ಹೊಂದಿರುವುದಿಲ್ಲ; ಮಾಲೀಕತ್ವದ ಅರ್ಧಭಾಗಗಳು `Rc` ಮೂಲಕ ಒಂದೇ ಗಾರ್ಡ್ ಅನ್ನು ಹಂಚಿಕೊಳ್ಳುತ್ತವೆ ಮತ್ತು ಕೊನೆಯ ಅರ್ಧಭಾಗ ನಾಶವಾಗುವಾಗ ಅದನ್ನು ಸಿಂಕ್ರೊನಸ್ ಆಗಿ ಬಿಡುಗಡೆ ಮಾಡಲಾಗುತ್ತದೆ. ಓದುವ ಮತ್ತು ಬರೆಯುವ ದಿಕ್ಕುಗಳು ಪರಸ್ಪರ ಸ್ವತಂತ್ರವಾಗಿವೆ, ಆದರೆ ರೆಡಿನೆಸ್ ಪದರವು ಪ್ರತಿ ದಿಕ್ಕಿನಲ್ಲಿ ಒಂದೇ ವೇಟರ್ ಅನ್ನು ಮಾತ್ರ ಇರಿಸುತ್ತದೆ; ಎರಡು ಟಾಸ್ಕ್‌ಗಳು ಏಕಕಾಲದಲ್ಲಿ ಒಂದೇ ದಿಕ್ಕಿಗಾಗಿ ಕಾಯಲು ಸಾಧ್ಯವಿಲ್ಲ. ಗಾರ್ಡ್ `sock_drop` ಮೂಲಕ ಕರೆ ಮಾಡುವ ಥ್ರೆಡ್‌ನಲ್ಲೇ ಹ್ಯಾಂಡಲ್‌ ಅನ್ನು ಸಿಂಕ್ರೊನಸ್ ಆಗಿ ಬಿಡುಗಡೆ ಮಾಡುತ್ತದೆ; ಯಾವುದೇ ಟಾಸ್ಕ್ ಅನ್ನು ಹಂಚುವುದಿಲ್ಲ, ಎಕ್ಸಿಕ್ಯೂಟರ್ ಅನ್ನು ಅವಲಂಬಿಸುವುದಿಲ್ಲ ಮತ್ತು ಸೋರಿಕೆಯಾಗುವುದೂ ಇಲ್ಲ。
