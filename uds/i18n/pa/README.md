[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio ਦਾ Unix ਡੋਮੇਨ ਸਾਕਟ ਲੇਅਰ। ਇਹ [hio_trait](https://docs.rs/hio_trait) ਦੇ `UdsDriver` ਪਾਥ ਇੰਟਰਫੇਸ ਉੱਤੇ ਕਨੈਕਟੇਡ ਸਟ੍ਰੀਮ, ਲਿਸਨਰ ਅਤੇ ਰਿਡ/ਰਾਈਟ ਅੱਢੇ ਪ੍ਰਦਾਨ ਕਰਦਾ ਹੈ, ਜੋ ਲੋਕਲ IPC, SSH Agent ਵਰਗੇ ਇੱਕੋ ਮਸ਼ੀਨ ਦੇ ਅੰਦਰੂਨੀ ਸੰਚਾਰ ਨੂੰ ਇੱਕਲੇ-ਕੋਰ ਇਵੈਂਟ ਲੂਪ ਵਿੱਚ ਲਿਆਉਂਦਾ ਹੈ।

ਇੰਟਰਫੇਸ ਸਿਰਫ਼ `Path` ਮੰਨਦਾ ਹੈ, ਡਿਸਕ੍ਰਿਪਟਰ ਟਾਈਪ, ਐਡਰੈਸ ਸਟ੍ਰਕਚਰ ਜਾਂ ਪਲੈਟਫਾਰਮ ਕੰਸਟੈਂਟ ਜਾਹਿਰ ਨਹੀਂ ਕਰਦਾ; ਥੱਲੀ ਦੀਆਂ ਸਾਰੀਆਂ ਯੋਗਤਾਵਾਂ ਪੂਰੀਆਂ ਡ੍ਰਾਈਵਰ ਨੂੰ ਸੌਂਪੀਆਂ ਜਾਂਦੀਆਂ ਹਨ, ਕ੍ਰੇਟ ਵਿੱਚ ਪਲੈਟਫਾਰਮ-ਸ਼ਰਤੀ ਕੰਪਾਈਲ ਦੀ ਇੱਕ ਵੀ ਲਾਈਨ ਨਹੀਂ ਹੈ, ਨਾ ਹੀ TCP, UDP, DNS, ਫਾਈਲ ਜਾਂ ਸਿੰਕਰੋਨਸ ਪੈਕ 'ਤੇ ਨਿਰਭਰਤਾ ਹੈ।

ਹੈਂਡਲ ਮਲਕੀਅਤ ਅਨੁਸਾਰ ਪ੍ਰਬੰਧਿਤ ਹਨ: `connect`, `accept` ਅਤੇ `accept_unbound` ਰਜਿਸਟਰ ਕੀਤੇ ਜਾਂ ਅਜੋਹੇ ਰਜਿਸਟਰ ਨਹੀਂ ਹੋਏ ਹੈਂਡਲ ਬਾਹਰ ਪਾਉਂਦੇ ਹਨ, `close().await` ਡਰਾਈਵ ਦੇ ਬੰਦ ਕਰਨਾ ਪੂਰਾ ਹੋਣ ਦਾ ਇੰਤਜ਼ਾਰ ਕਰਦਾ ਹੈ ਅਤੇ ਗਲਤੀ ਮੁੜ ਮਿਲਦੀ ਹੈ, ਡਿਸਟ੍ਰਕਟਰ `sock_drop` ਰਾਹੀਂ ਕਾਲ ਕਰਨ ਵਾਲੇ ਥ੍ਰੇਡ ਵਿੱਚ ਜ਼ਿਰੋ-ਅਲੋਕੇਸ਼ਨ ਸਿੰਕ੍ਰੋਨਿਸ ਰਿਲੀਜ਼ ਕਰਦਾ ਹੈ। ਵੰਡੇ ਗਏ ਦੋ ਅੱਧੇ ਹਿੱਸੇ ਇੱਕੋ ਗਾਰਡ ਸਾਂਝਾ ਕਰਦੇ ਹਨ, ਅੰਤਿਮ ਅੱਧੇ ਹਿੱਸੇ ਦੇ ਡਿਸਟ੍ਰਕਟ ਹੋਣ ਤੇ ਹੀ ਕਨੈਕਸ਼ਨ ਬੰਦ ਹੁੰਦਾ ਹੈ, ਇਸ ਲਈ ਐਟੋਮਿਕ ਕਾਊਂਟਰ ਜਾਂ ਲਾਕ ਦੀ ਲੋੜ ਨਹੀਂ ਹੈ।

## ਮੁੱਖ ਵਿਸ਼ੇਸ਼ਤਾਵਾਂ

- ਪਾਥ ਬਾਈਂਡਿੰਗ ਅਤੇ ਪੁਰਾਣਾ ਪਾਥ: `UnixListener::bind` ਅਤੇ `bind_with_backlog` ਸਿਰਫ਼ ਪਾਥ ਨੂੰ `UdsDriver::uds_bind` ਨੂੰ ਸੌਂਪਦੇ ਹਨ। ਪੁਰਾਣੀ ਐਂਟਰੀ ਮੁੜ-ਸਿੰਗਣ ਯੋਗ ਹੈ ਜਾਂ ਨਹੀਂ, ਇਹ ਡ੍ਰਾਈਵਰ ਤੈਅ ਕਰਦੀ ਹੈ; ਇਹ ਪੈਕ ਫਾਈਲ ਕਦੇ ਮਹਲੇ ਨਹੀਂ ਮਿਟਾਉਂਦਾ, ਇਸ ਲਈ ਲਿਸਨ ਕਰ ਰਹੇ ਸਾਕਟ ਜਾਂ ਅਲਬਤਾ ਫਾਈਲ 'ਤੇ ਲਾਹੁ ਨਹੀਂ ਪੈਂਦਾ।
- ਦੋ ਕਿਸਮਾਂ ਦੇ ਅਕਸੈਪਟ ਲੂਪ: `accept_unbound` ਅਜ਼ਾਹ ਰਜਿਸਟਰ ਨਹੀਂ ਹੋਇਆ ਹੈਂਡਲ ਮੁੱਦਦਾ ਹੈ, ਕਾਲਰ ਮੌਜੂਦਾ ਕੋਰ 'ਤੇ ਲੈ ਸਕਦਾ ਹੈ ਜਾਂ ਪਹਿਲਾਂ ਪਲੇਸਮੈਂਟ ਸਟ੍ਰੈਟਜੀ ਨੂੰ ਸੌਂਪ ਸਕਦਾ ਹੈ; `accept` ਮੌਜੂਦਾ ਕੋਰ 'ਤੇ ਲੈਂਦਾ ਹੈ; `serve` ਥਾਏਂ 'ਤੇ ਕ੍ਰਮਵਾਰ ਕਨੈਕਸ਼ਨ ਪ੍ਰੋਸੈਸ ਕਰਦਾ ਹੈ; `serve_concurrent` ਹਰ ਕਨੈਕਸ਼ਨ ਲਈ ਇੱਕ ਲੋਕਲ-ਕੋਰ ਟਾਸਕ ਉਤਪੰਨ ਕਰਦਾ ਹੈ, ਧੀਮਾ ਹੈਂਡਲਰ ਅਕਸੈਪਟ ਲੂਪ ਨੂੰ ਧੀਮਾ ਨਹੀਂ ਕਰਦਾ।
- ਬੋਰੋਅ ਅਤੇ ਮਿਲਕੀਅਤ ਵੰਡ: `split` `ReadHalf` ਅਤੇ `WriteHalf` ਟਿਕਾ ਲੈਂਦਾ ਹੈ, ਨਾ ਕੋਈ ਅਲੋਕੇਸ਼ਨ, ਨਾ ਰਿਫਰੈਂਸ ਕਾਂਟ ਵਧਦਾ ਹੈ; `into_split` ਦੋ ਅਜਿਹੇ ਮਿਲਕੀਅਤ ਅੱਢੇ ਮੁੱਦਦਾ ਹੈ ਜੋ ਹਰੇਕ ਸਾਂਝਾ ਗਾਰਡ ਰੱਖਦਾ ਹੈ, ਪੜ੍ਹਨ ਅਤੇ ਲਿਖਣ ਦੋ ਟਾਸਕਾਂ ਵਿੱਚ ਇੱਕੋ ਸਮੇਂ ਹੋ ਸਕਦੇ ਹਨ, ਹੈਂਡਲ ਸਭ ਤੋਂ ਅਖਰੀ ਅੱਢੇ ਦੇ ਖ਼ਤਮ ਹੋਣ 'ਤੇ ਬੰਦ ਹੁੰਦਾ ਹੈ। `OwnedReadHalf::reunite` ਇੱਕੋ ਸਟ੍ਰੀਮ ਦੇ ਦੋ ਅੱਢੇ ਫਿਰ `UnixStream` ਵਿੱਚ ਜੋੜਦਾ ਹੈ, ਵੱਖਰੀ ਸਟ੍ਰੀਮ ਦੇ ਜੋੜੇ ਲਈ ਦੋਵੇਂ ਅੱਢੇ ਲਾਹੁਣਦਾ `ReuniteError` ਮੁੱਦਦਾ ਹੈ।
- ਵਿਕਲਪਿਕ ਹੈਂਡਲ ਪਹਿੰਚਾਉਣਾ: ਜਦੋਂ ਡ੍ਰਾਈਵਰ `UdsHandlePassDriver` ਲਾਗੂ ਕਰਦਾ ਹੈ, ਤਾਂ `send_with_handle` ਅਤੇ `recv_with_handle` ਇੱਕ ਮੈਸੇਜ ਵਿੱਚ ਐਟੋਮਿਕ ਤੌਰ 'ਤੇ ਨੇਟਿਵ ਡਿਸਕ੍ਰਿਪਟਰ ਭੇਜਾਂ-ਲੈਣ ਦਿੰਦੇ ਹਨ, ਜਿਸ ਨਾਲ ਖੋਲ੍ਹੀ ਹੋਈ ਫਾਈਲ ਜਾਂ ਸਾਕਟ ਨੂੰ ਇੱਕੋ ਮਸ਼ੀਨ ਦੇ ਪ੍ਰੋਸਸ ਨੂੰ ਸੌਂਪਿਆ ਜਾ ਸਕਦਾ ਹੈ।

## ਮੋਡਿਊਲ ਬਣਤਰ

- `src/lib.rs`: ਮੋਡਿਊਲ ਘੋਸ਼ਣਾਵਾਂ ਅਤੇ ਕ੍ਰੇਟ ਖੇਤਰੀ ਮੁੜ-ਨਿਕਾਸ।
- `src/error.rs`: `UdsError` ਦੇ ਅਸਫਲ ਸ਼ਾਖਾਵਾਂ `Net`, `Io`, `Closed`, ਅਤੇ `std::io::Error` ਵਿੱਚ ਬਦਲਾਅ।
- `src/stream.rs` ਵਿੱਚ: `UnixStream`, ਕਨੈਕਸ਼ਨ ਅਤੇ ਹੈਂਡਓਫ਼, ਬੰਦ ਕਰਨਾ, ਹੈਂਡਲ ਪਾਸ ਕਰਨਾ, ਅਤੇ ਡਿਸਟ੍ਰਕਟਸ਼ਨ ਵਿੱਚ ਹੈਂਡਲ ਦੀ ਸਿੰਕ੍ਰੋਨਿਸ ਰਿਲੀਜ਼।
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` ਅਤੇ ਦੋ ਕਿਸਮਾਂ ਦੇ ਅਕਸੈਪਟ ਲੂਪ।
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ਅੰਦਰੂਨੀ ਸਾਂਝਾ ਗਾਰਡ ਅਤੇ `ReuniteError`।
- `examples/uds_agent.rs`: ਲੈਂਥ-ਪ੍ਰਿਫਿਕਸ ਫ੍ਰੇਮ ਵਾਲਾ ਮਾਡਲ SSH Agent ਬੇਨਤੀ-ਜਵਾਬ ਦਿਖਾਵਾ।

## ਵਰਤੋਂ ਦੀ ਮਿਸਾਲ

ਹੇਠ ਦਿੱਤਾ ਪੂਰਾ ਚਲਾਉਣ ਯੋਗ ਉਦਾਹਰਨ `examples/uds_agent.rs` ਨਾਲ ਮੇਲ ਖਾਂਦਾ ਹੈ, ਡਿਟਰਮਿਨਿਸਟਿਕ ਮੈਮੋਰੀ ਬੈਕਐਂਡ 'ਤੇ ਚੱਲਦਾ ਹੈ, ਸਾਰੇ ਪਲੈਟਫਾਰਮਾਂ 'ਤੇ ਇੱਕੋ ਵਾਈਤਾਵਾਂ:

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

## ਡਿਜ਼ਾਈਨ ਪਿੱਠਭੂ

ਲੋਕਲ ਸਟ੍ਰੀਮ ਕੋਲ ਨੈਟਵਰਕ ਐਡਰੈਸ ਨਹੀਂ ਹੁੰਦਾ, ਸਿਰਫ਼ ਇੱਕ ਪਾਥ ਹੁੰਦਾ ਹੈ। ਐਡਰੈਸ ਨੂੰ ਇੱਕੋ `Path` ਬਣਾਉਣ 'ਤੇ, ਕਾਲਰ ਨੂੰ ਡਿਸਕ੍ਰਿਪਟਰ ਟਾਈਪ, `sockaddr_un` ਦਾ ਕੋਡਿੰਗ ਤਰੀਕਾ ਜਾਂ ਪਲੈਟਫਾਰਮ ਕੰਸਟੈਂਟ ਜਾਣਨ ਦੀ ਲੋੜ ਨਹੀਂ; ਬਾਈਂਡ, ਲਿਸਨ, ਅਕਸੈਪਟ ਅਤੇ ਕਨੈਕਟ ਸਾਰਾ `UdsDriver` 'ਤੇ ਆਉਂਦਾ ਹੈ, ਇਸ ਲਈ ਕ੍ਰੇਟ ਵਿੱਚ ਪਲੈਟਫਾਰਮ-ਸ਼ਰਤੀ ਕੰਪਾਈਲ ਨਹੀਂ।

ਪੁਰਾਣੇ ਪਾਥ ਦੇ ਅਰਥ ਡ੍ਰਾਈਵਰ ਨੂੰ ਛੱਡੇ ਹੋਏ ਹਨ, ਕਿਉਂਕਿ ਸਿਰਫ਼ ਡ੍ਰਾਈਵਰ ਨੂੰ ਪਤਾ ਹੈ ਕਿ ਮੌਜੂਦਾ ਪਲੈਟਫਾਰਮ 'ਤੇ ਬਾਈਂਡ ਕਿਉਂ ਅਸਫਲ ਹੋਇਆ। macOS ਅਤੇ Linux ਇੱਕ ਪ੍ਰੋਬ ਕਨੈਕਸ਼ਨ ਨਾਲ "ਕੋਈ ਸੁਣ ਨਹੀਂ ਰਿਹਾ" ਅਤੇ "ਫਾਈਲ ਆਖਾਈ ਵਰਤੋਂ ਵਿੱਚ ਹੈ" ਵਿੱਚ ਫ਼ਰਕ ਕਰ ਸਕਦੇ ਹਨ, Windows ਦੇ `AF_UNIX` ਨਿਯਮ ਵੱਖ ਹਨ; ਜੇ `hio_uds` ਖੁਦ `remove_file` ਕਰੇ, ਤਾਂ ਲਿਸਨ ਕਰ ਰਹੀ ਪਾਥ ਜਾਂ ਅਲਬਤਾ ਫਾਈਲ ਮਿਟ ਜਾਵੇ।

ਬੰਦ ਕਰਨਾ ਲੀਨੀਅਰ ਹੈ। ਸਪਸ਼ਟ `close().await` ਡਰਾਈਵ ਦੇ ਪੂਰਾ ਹੋਣ ਦਾ ਇੰਤਜ਼ਾਰ ਕਰਦਾ ਹੈ ਅਤੇ ਗਲਤੀ ਮੁੜ ਮਿਲਦੀ ਹੈ; ਡਿਸਟ੍ਰਕਟਰ `sock_drop` ਰਾਹੀਂ ਕਾਲ ਕਰਨ ਵਾਲੇ ਥ੍ਰੇਡ ਵਿੱਚ ਜ਼ਿਰੋ-ਅਲੋਕੇਸ਼ਨ ਸਿੰਕ੍ਰੋਨਿਸ ਹੈਂਡਲ ਰਿਲੀਜ਼ ਕਰਦਾ ਹੈ, ਇਜੈਕਿਊਟਰ ਤੇ ਨਿਰਭਰ ਨਹੀਂ, ਦੋਵੇਂ ਰਸਤੇ ਡਿਸਕ੍ਰਿਪਟਰ ਨੂੰ ਲੀਕ ਨਹੀਂ ਕਰਦੇ। ਵੰਡ ਸਿਰਫ਼ ਇੱਕ ਕੋਰ ਅੰਦਰ ਹੁੰਦੀ ਹੈ: ਬੋਰੋਅ ਅੱਧੇ ਹਿੱਸੇ ਸਿਰਫ਼ ਦੋ ਸ਼ੇਅਰਡ ਰੈਫ਼ਰੈਂਸ ਹਨ; ਮਲਕੀਅਤ ਅੱਧੇ ਹਿੱਸੇ `Rc` ਨਾਲ ਇੱਕ ਗਾਰਡ ਸਾਂਝਾ ਕਰਦੇ ਹਨ, ਅੰਤਿਮ ਅੱਧੇ ਹਿੱਸੇ ਦੇ ਡਿਸਟ੍ਰਕਟ ਹੋਣ ਤੇ ਸਿੰਕ੍ਰੋਨਿਸ ਰਿਲੀਜ਼ ਹੁੰਦਾ ਹੈ। ਪੜ੍ਹਨ, ਲਿਖਣ ਦੀਆਂ ਦੋਨਾਂ ਦਿਸ਼ਾਵਾਂ ਵੱਖਰੀਆਂ ਹਨ, ਪਰ ਰੀਡੀਨੈਸ ਪਰਤ ਵਿੱਚ ਹਰ ਦਿਸ਼ਾ ਲਈ ਸਿਰਫ਼ ਇੱਕ ਵੇਟਰ ਰੱਖਿਆ ਜਾਂਦਾ ਹੈ, ਦੋ ਟਾਸਕ ਇੱਕੋ ਦਿਸ਼ਾ ਦਾ ਇੰਤਜ਼ਾਰ ਇੱਕੋ ਸਮੇਂ ਨਹੀਂ ਕਰ ਸਕਦੇ।
