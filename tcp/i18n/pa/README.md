[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio ਦਾ TCP ਪੱਧਰ। ਇਹ [hio_net](https://docs.rs/hio_net) ਦੇ ਸੌਕੇਟ ਆਧਾਰ ਦੇ ਉੱਪਰ ਲੀਨੀਅਰ ਸੌਕੇਟ ਬਿਲਡਰ, ਲਿਸਨਰ, ਜੁੜੀ ਹੋਈ ਸਟਰੀਮ ਅਤੇ ਵੰਡੀਆਂ ਹੋਈਆਂ ਹਾਫ਼ਾਂ ਪੇਸ਼ ਕਰਦਾ ਹੈ, ਜੋ ਬਾਂਡਿੰਗ, ਕਨੈਕਸ਼ਨ, ਰਿਸੀਵ ਅਤੇ ਟਰਾਂਸਮਿਸ਼ਨ ਨੂੰ ਇੱਕ-ਕੋਰ ਇਵੈਂਟ ਲੂਪ ਵਿੱਚ ਸ਼ਾਮਲ ਕਰਦਾ ਹੈ।

ਇੰਟਰਫੇਸ ਮਾਲਕੀ ਦੇ ਸਿਧਾਂਤ ਅਨੁਸਾਰ ਡਿਜ਼ਾਈਨ ਕੀਤਾ ਗਿਆ ਹੈ: ਕਨਫ਼ਿਗਰੇਸ਼ਨ ਮੈਥਦ ਬਿਲਡਰ ਨੂੰ ਖਾਂਦੇ ਹੋਏ ਵਾਪਸ ਕਰਦੇ ਹਨ, `bind`, `listen`, `connect` ਹੈਂਡਲ ਵਾਲੇ-ਵਜੋਂ ਪਾਸ ਕਰਦੇ ਹਨ, ਵੰਡੇ ਗਏ ਦੋਵੇਂ ਹਾਫ਼ੇ ਇੱਕੋ ਡੈਸਕ੍ਰਿਪਟਰ ਸਾਂਝੇ ਕਰਦੇ ਹਨ ਅਤੇ ਆਖ਼ਰੀ ਹਾਫ਼ੇ ਦੀ ਡੀਸਟਰਕਸ਼ਨ ਵੇਲੇ ਕਨੈਕਸ਼ਨ ਬੰਦ ਕਰਦੇ ਹਨ। ਇਸ ਲਈ ਇੱਕੋ ਸੌਕੇਟ ਦੋਵਾਰ ਰਜਿਸਟਰ ਨਹੀਂ ਕੀਤਾ ਜਾਂਦਾ, ਅਤੇ ਹਾਫ਼ਿਆਂ ਦੇ ਦਰਮਿਆਨ ਐਟੋਮਿਕ ਕਾਉਂਟ ਜਾਂ ਲੌਕ ਦੀ ਲੋੜ ਨਹੀਂ ਹੁੰਦੀ।

ਬੰਦ ਕਰਨ ਦੇ ਦੋ ਰਾਹ ਹਨ: ਸਪੱਸ਼ਟ `close().await` ਡਰਾਈਵਰ ਦੇ ਮੁਕੰਮਲ ਹੋਣ ਦਾ ਉਡੀਕ ਕਰਦਾ ਹੈ ਅਤੇ ਬੰਦ ਕਰਨ ਦੀ ਗਲਤੀ ਵਾਪਸ ਕਰਦਾ ਹੈ; ਡਿਸਟਰਕਟਰ ਤਾਂ `sock_drop` ਰਾਹੀਂ ਮੁੱਖ ਥ੍ਰੈਡ 'ਤੇ ਜ਼ੀਰੋ ਅਲਾਕੇਸ਼ਨ ਨਾਲ ਸਿੰਕ੍ਰੋਨ ਹੇਂਡਲ ਛੁਡਾਉਂਦਾ ਹੈ, ਈਵੈਂਟ ਲੂਪ ਨੂੰ ਰੋਕਦਾ ਨਹੀਂ।

## ਮੁੱਖ ਖ਼ਾਸੀਆਤ

- ਹੋਲ-ਪੰਚ ਸ਼ੈਲੀ ਪੁਨਰਵਰਤਨ ਬਾਈਂਡਿੰਗ: `TcpSock` `set_reuse_addr`, `set_reuse_port` ਨਾਲ ਪੁਨਰਵਰਤਨ ਵਿਕਲਪ ਸੈੱਟ ਕਰਦਾ ਹੈ, `bind` ਸਥਾਨਕ ਐਡਰੈਸ ਖੋਲ੍ਹਿੰਦੀ ਅਤੇ ਬਾਈਂਡ ਕਰਦੀ ਹੈ, `connect` ਪਹਿਲਾਂ ਹੀ ਬਾਈਂਡ ਕੀਤੇ ਹੋਏ ਹੇਂਡਲ 'ਤੇ ਸਿੱਧੀ ਕਨੈਕਸ਼ਨ ਬਣਾਉਂਦੀ ਹੈ, ਸਥਾਨਕ ਪੋਰਟ ਕਨੈਕਸ਼ਨ ਤੋਂ ਪਹਿਲਾਂ-ਬਾਅਦ ਨਹੀਂ ਬਦਲਦਾ। ਬਾਈਂਡ ਨਹੀਂ ਹੋਏ ਸਮੇਂ, `connect` ਹਰ ਕੈਂਡੀਡੇਟ ਐਡਰੈਸ ਲਈ ਕ੍ਰਮਵਾਰ ਨਵਾਂ ਹੇਂਡਲ ਖੋਲ੍ਹਦੀ ਹੈ, ਹਾਰੀ ਵਾਰ ਪਹਿਲਾਂ ਸਿੰਕ੍ਰੋਨ ਛੁਡਾਈ ਜਾਂਦੀ ਹੈ ਫਿਰ ਅਗਲੀ ਕੋਸ਼ਿਸ਼ ਹੁੰਦੀ ਹੈ; `connect_with` ਪਹਿਲਾ ਪੇਲੋਡ ਹੈਂਡਸ਼ੇਕ ਨਾਲ ਭੇਜਦਾ ਹੈ, ਅਤੇ ਸਾਰੇ ਹਾਰ ਰਾਹਾਂ 'ਤੇ ਬੁਫਰ ਵਾਪਸ ਕਰਦਾ ਹੈ।
- ਡੁੱਵਾਂ ਨਮੂਨੇ ਦਾ ਲਿਸਨਿੰਗ: `TcpListener::bind_reused` ਇੱਕੋ ਸਮੇਂ ਐਡਰੈਸ ਅਤੇ ਪੋਰਟ ਦੀ ਵਾਪਸੀ ਸ਼ੁਰੂ ਕਰਦਾ ਹੈ, ਕਈ ਕੋਰ ਇੱਕੋ ਐਡਰੈਸ ਨੂੰ ਬਾਂਡ ਕਰ ਸਕਦੇ ਹਨ, ਅਤੇ ਕਨੈਕਸ਼ਨ ਨੂੰ ਨਵੇਂ ਜੋੜਨ ਵਾਲੇ ਕਰਨਲ ਵੱਖ-ਵੱਖ ਕੁਵੀਅਂ ਵਿੱਚ ਵੰਡਦਾ ਹੈ; `TcpListener::bind` ਸਿਰਫ਼ ਐਡਰੈਸ ਦੀ ਵਾਪਸੀ ਸ਼ੁਰੂ ਕਰਦਾ ਹੈ, ਤਾਂ ਜੋ ਰੀਸਟਾਰਟ ਕੀਤੇ ਸਰਵਰ ਨੂੰ ਸਿੱਧਾ ਮੂਲ ਪੋਰਟ ਮਿਲ ਸਕੇ। `accept_unbound` ਉਹ ਹੈਂਡਲ ਵਾਪਸ ਕਰਦਾ ਹੈ ਜੋ ਹੁਣ ਤੱਕ ਰਜਿਸਟਰ ਨਹੀਂ ਹੋਇਆ, `accept` ਮੌਜੂਦਾ ਕੋਰ 'ਤੇ ਸੰਭਾਲਦਾ ਹੈ, `serve` ਜਿਵੇਂ-ਹੈ ਸੀਰੀਅਲ ਪ੍ਰੋਸੈਸ ਕਰਦਾ ਹੈ, `serve_concurrent` ਹਰ ਕਨੈਕਸ਼ਨ ਲਈ ਇੱਕ ਮੌਜੂਦਾ ਕੋਰ ਟਾਸਕ ਬਣਾਉਂਦਾ ਹੈ। `mesh` ਫ਼ੀਚਰ ਸ਼ੁਰੂ ਕਰਨ 'ਤੇ, `serve_dispatch` ਬਾਂਡ ਨਾ ਹੋਏ ਹੈਂਡਲ `SockCorePort` ਨੂੰ ਦਿੰਦਾ ਹੈ, ਅਤੇ ਪਲੈਸਮੈਂਟ ਪਾਲਿਸੀ ਇਸ ਨੂੰ ਸਭ ਤੋਂ ਘੱਟ ਲੋਡ ਵਾਲੇ ਕੰਮ ਕਰ ਰਹੇ ਕੋਰ 'ਤੇ ਭੇਜਦੀ ਹੈ।
- ਸੰਖੇਪ ਸਟਰੀਮ ਅਤੇ ਪ੍ਰਬੰਧਿਤ ਰਿਸੀਵ: `TcpStream` ਖਾਲੀ ਵੇਲੇ ਕਰਨਲ ਬਫ਼ਰ ਨਹੀਂ ਰੱਖਦਾ, ਹੈਂਡਲ, ਸਾਂਝਾ ਡਰਾਈਵਰ ਅਤੇ ਪੂਲ ਮਾਲਕ ਅਤੇ ਇੱਕ ਵਿਕਲਪਿਕ ਰਿਸੀਵ ਵਿੰਡੋ 128 ਬਾਈਟ ਤੋਂ ਘੱਟ ਅਵਸਥਾ ਵਿੱਚ ਰੱਖੇ ਜਾਂਦੇ ਹਨ। `recv_managed` ਡਰਾਈਵਰ ਪੂਲ ਤੋਂ ਬਲੋਕ ਉਧਾਰ ਲੈਂਦਾ ਹੈ, `AsyncReadManaged::fill_buf` ਅਤੇ `consume` ਸਿੱਧਾ ਉਸ ਬਲੋਕ 'ਤੇ ਪੜ੍ਹਦੇ ਹਨ, ਅਤੇ ਵਿੰਡੋ ਖਾਲੀ ਹੋਣ 'ਤੇ ਹੀ ਇਸ ਨੂੰ ਵਾਪਸ ਕੀਤਾ ਜਾਂਦਾ ਹੈ。
- ਜ਼ਰੂਰਤ ਮੁਤਾਬਕ ਜ਼ੀਰੋ-ਕੋਪੀ ਲੇਖ: `AsyncWriteRent::write` ਹਮੇਸ਼ਾ ਆਮ ਭੇਜਣ ਦੇ ਰਾਹ 'ਤੇ ਚੱਲਦਾ ਹੈ; `write_zc` ਸਪੱਸ਼ਟ ਤੌਰ 'ਤੇ ਜ਼ੀਰੋ-ਕੋਪੀ ਚੁਣਦਾ ਹੈ, ਜਦੋਂ ਪੇਲੋਡ `SEND_ZC_THRESHOLD` (4096 ਬਾਈਟ) ਤੱਕ ਪਹੁੰਚਦਾ ਹੈ ਤਾਂ ਡਰਾਈਵਰ ਦੇ ਜ਼ੀਰੋ-ਕੋਪੀ ਭੇਜਣ ਨੂੰ ਸੌਂਪਦਾ ਹੈ, ਛੋਟੇ ਪੇਲੋਡ ਹਾਲੇ ਵੀ ਕਿਰਨਲ ਵਿੱਚ ਕਾਪੀ ਹੁੰਦੇ ਹਨ, ਛੋਟੇ ਫ੍ਰੇਮਾਂ ਲਈ ਰਜਿਸਟ੍ਰੇਸ਼ਨ ਅਤੇ ਕੰਪਲੀਸ਼ਨ ਕਾਲਬੈਕ ਦਾ ਖਰਚਾ ਟਾਲਿਆ ਜਾਂਦਾ ਹੈ।
- ਜ਼ਰੂਰੀ-ਐਟੋਮਿਕ ਦੋ-ਹਾਫ਼ੇ ਪੂਰਨ-ਡੁਯਲ ਮੋਡ: `split` `ReadHalf` ਅਤੇ `WriteHalf` ਨੂੰ ਉਧਾਰ ਦਿੰਦਾ ਹੈ, ਜ਼ਰੂਰੀ ਐਲਾਕੇਸ਼ਨ ਨਹੀਂ ਕਰਦਾ ਅਤੇ ਰੈਫ਼ਰੈਂਸ ਕਾਉਂਟ ਵੀ ਨਹੀਂ ਵਧਾਉਂਦਾ; `into_split` ਦੋ ਐੱਜ-ਮਾਲਕੀ ਵਾਲੇ ਹਾਫ਼ੇ ਪੇਸ਼ ਕਰਦਾ ਹੈ ਜੋ ਵੱਖ-ਵੱਖ ਤੌਰ 'ਤੇ ਸਾਂਝੇ ਗਾਰਡ ਰੱਖਦੇ ਹਨ, ਪੜ੍ਹਨ ਅਤੇ ਲਿਖਣ ਨੂੰ ਇੱਕੋ ਸਮੇਂ ਕੀਤਾ ਜਾ ਸਕਦਾ ਹੈ, ਅਤੇ ਹੈਂਡਲ ਆਖ਼ਰੀ ਹਾਫ਼ੇ ਦੀ ਡੀਸਟਰਕਸ਼ਨ ਵੇਲੇ ਬੰਦ ਹੁੰਦਾ ਹੈ। `OwnedReadHalf::reunite` ਇੱਕੋ ਸਟਰੀਮ ਦੇ ਦੋਵਾਂ ਹਾਫ਼ਿਆਂ ਨੂੰ ਮੁੜ `TcpStream` ਵਿੱਚ ਜੋੜਦਾ ਹੈ, ਅਤੇ ਅਜੇ ਖਾਧਾ ਨਾ ਹੋਇਆ ਰਿਸੀਵ ਵਿੰਡੋ ਆਪਣੇ ਨਾਲ ਲੈ ਜਾਂਦਾ ਹੈ; ਅੱਗੜ-ਪਾੜ ਜੋੜਨ 'ਤੇ ਦੋਵਾਂ ਹਾਫ਼ਿਆਂ ਨਾਲ `ReuniteError` ਵਾਪਸ ਕਰਦਾ ਹੈ。

## ਫ਼ੀਚਰ-ਗੇਟਿੰਗ

| ਫ਼ੀਚਰ     | ਅਵਸਥਾ   | ਕਾਰਜ                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| ਮੂਲ ਬਣਾਉਟ | ਕੋਈ ਫ਼ੀਚਰ ਨਹੀਂ | ਲੋਕਲ ਬਾਂਡਿੰਗ, ਕਨੈਕਸ਼ਨ, ਲਿਸਨਿੰਗ, ਵੰਡ ਅਤੇ ਰਿਸੀਵ/ਟਰਾਂਸਮਿਸ਼ਨ, [hio_mesh](https://docs.rs/hio_mesh) 'ਤੇ ਨਿਰਭਰ ਨਹੀਂ                          |
| `mesh`   | ਮੂਲ ਤੋਂ ਵੱਖਰਾ | `TcpListener::serve_dispatch` ਅਤੇ `TcpError::Mesh` ਸ਼ਾਮਲ ਕਰਦਾ ਹੈ, [hio_mesh](https://docs.rs/hio_mesh) ਪ੍ਰਭਾਵ ਲਿਆਉਂਦਾ ਹੈ |

## ਮਾਡੂਲ ਬਣਤਰ

- `src/lib.rs`: ਮਾਡੂਲ ਪ੍ਰਕਾਸ਼ਨ ਅਤੇ crate ਰੂਟ ਦਾ ਦੁਬਾਰਾ ਐਕਸਪੋਰਟ।
- `src/error.rs`: `TcpError` ਦੇ ਫ਼ੇਲ੍ਹ ਹੋਨ ਵਾਲੇ ਬਰੈਂਚ `Net`, `Io`, `Closed`, `ManagedPending` ਅਤੇ `Mesh`, ਅਤੇ `std::io::Error` ਵੱਲ ਪਰਿਵਰਤਨ।
- `src/sock.rs`: `TcpSock` ਬਿਲਡਰ ਅਤੇ ਬਾਂਡਿੰਗ, ਕਨੈਕਸ਼ਨ ਪ੍ਰਕਿਰਿਆ।
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` ਅਤੇ ਤਿੰਨ ਪ੍ਰਕਾਰ ਦੇ ਅਕਸੈਪਟ ਲੂਪ।
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, ਪ੍ਰਬੰਧਿਤ ਰਿਸੀਵ ਵਿੰਡੋ ਅਤੇ ਆਪਣਾਅ-ਅਨੁਕੂਲ ਟਰਾਂਸਮਿਸ਼ਨ।
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ਅੰਦਰੂਨੀ ਸਾਂਝਾ ਗਾਰਡ ਅਤੇ `ReuniteError`。
- `examples/tcp_echo.rs`: ਵਾਪਸੀ ਵਾਲੀ ਲਿਸਨਿੰਗ, ਹੋਲ-ਪੱਧਰੀ ਬਾਂਡਿੰਗ, ਵੰਡੇ ਹੋਏ ਹਾਫ਼ਿਆਂ ਦਾ ਇਕੋ-ਇਕ ਵਾਪਸੀ ਅਤੇ ਪ੍ਰਬੰਧਿਤ ਪੜ੍ਹਨ ਦਾ ਪੂਰਾ ਦਿਖਾਵਟ。

## ਉਪਯੋਗ ਉਦਾਹਰਣ

ਹੇਠਾਂ ਦਿੱਤਾ ਪੂਰਾ ਚੱਲਣ ਵਾਲਾ ਉਦਾਹਰਣ `examples/tcp_echo.rs` ਨਾਲ ਮੇਲ ਖਾਂਦਾ ਹੈ:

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

## ਡਿਜ਼ਾਈਨ ਪਿਛੋਕੜ

ਡੈਸਕ੍ਰਿਪਟਰ ਸਿਰਫ਼ ਇੱਕ ਵਾਰ ਰਜਿਸਟਰ ਕੀਤਾ ਜਾ ਸਕਦਾ ਹੈ, ਇਹ ਪਾਬੰਦੀ ਇੰਟਰਫੇਸ ਦੇ ਸਿਹਾਏ ਨੂੰ ਤੈਅ ਕਰਦੀ ਹੈ। `TcpSock` ਦਾ `bind` ਆਪਣੇ ਆਪ ਨੂੰ ਖਾਂਦਾ ਅਤੇ ਵਾਪਸ ਕਰਦਾ ਹੈ, ਬਾਂਡ ਕੀਤੇ ਮੁੱਲ ਨੂੰ ਦੁਬਾਰਾ ਬਾਂਡ ਕਰਨ 'ਤੇ `InvalidInput` ਮਿਲਦਾ ਹੈ; `listen` ਅਤੇ `connect` ਹੈਂਡਲ ਨੂੰ ਵਾਲੇ-ਵਜੋਂ ਲੈ ਜਾਂਦੇ ਹਨ, ਕਾਲ ਕਰਨ ਵਾਲਾ ਭਾਰ ਸੰਭਾਲਣ ਤੋਂ ਬਾਅਦ ਇਸ ਨੂੰ ਜਾਰੀ ਨਹੀਂ ਰੱਖ ਸਕਦਾ। ਹੋਲ ਪਾਉਣ ਲਈ ਲੋੜੀਂਦੇ ਤਿੰਨ ਕਦਮ ਵਾਪਸੀ ਆਪਸ਼ਨ, ਲੋਕਲ ਐਡਰੈਸ ਨੂੰ ਬਾਂਡ ਕਰਨਾ, ਅਤੇ ਦੂਜੇ ਪਾਸੇ ਜੋੜਨਾ ਬਣ ਗਏ ਹਨ.

ਲਿਸਨਰ ਇੱਕੋ ਐਡਰੈਸ ਨੂੰ ਬਾਂਡ ਕਰਦਾ ਹੈ, ਕਰਨਲ ਨਵੇਂ ਕਨੈਕਸ਼ਨ ਨੂੰ ਵੱਖ-ਵੱਖ ਕੁਵੀਅਂ ਵਿੱਚ ਵੰਡਣ ਦੀ ਜ਼ਿੰਮੇਵਾਰੀ ਸੰਭਾਲਦਾ ਹੈ, ਕੋਰਾਂ ਵਿਚਕਾਰ ਵੰਡ ਕਿਸੇ ਵੀ ਡੇਟਾ ਨੂੰ ਹੱਥ-ਨਾਲ-ਹੱਥ ਚਲਾਉਣਾ ਨਹੀਂ ਜੋੜਦੀ। `accept_unbound` ਅਜੇ ਰਜਿਸਟਰ ਨਾ ਹੋਏ ਹੈਂਡਲ ਵਾਪਸ ਕਰਦਾ ਹੈ, ਇਸ ਲਈ ਪਲੈਸਮੈਂਟ ਪਾਲਿਸੀ ਕਿਸੇ ਵੀ ਕੋਰ ਦੇ ਸੰਭਾਲ ਲੈਣ ਤੋਂ ਪਹਿਲਾਂ ਹੀ ਮਜ਼ਜੂਦਾ ਐਡਰੈਸ ਦੇਖ ਸਕਦੀ ਹੈ; `serve_dispatch` ਹੈਂਡਲ ਸਿੱਧਾ ਕੰਮ ਕਰ ਰਹੇ ਕੋਰ ਨੂੰ ਦਿੰਦਾ ਹੈ, ਰਿਸੀਵ ਕੋਰ 'ਤੇ ਪਹਿਲਾਂ ਰਜਿਸਟਰ ਕਰਕੇ ਫ਼ਿਰ ਸ਼ਿਫਟ ਕਰਨ ਦਾ ਰੌਂਦ-ਅਨਾਉਂਟ ਬਚਾਉਂਦਾ ਹੈ.

ਸਟ੍ਰੀਮ ਕਿਰਨਲ ਬੁਫਰ ਨੂੰ ਅਸਲ ਵਿੱਚ ਜ਼ਰੂਰਤ ਹੋਣ ਤੱਕ ਮੁਹਲਾ ਦਿੰਦੀ ਹੈ। ਮੈਨੇਜਡ ਰਿਸੀਵ ਪੂਲ ਬਲੌਕ ਨਾਲ ਇੱਕ ਪੜ੍ਹੀ ਯੋਗਦਾਨ ਕਰਦਾ ਹੈ, ਵਿੰਡੋ ਪੂਰੀ ਤਰ੍ਹਾਂ ਖਪਤ ਹੋਣ 'ਤੇ ਤੁਰੰਤ ਵਾਪਸ ਕਰਦਾ ਹੈ, ਆਸ਼ੀਨ ਕਨੈਕਸ਼ਨ ਬਲੌਕ 'ਤੇ ਜਗ੍ਹਾ ਨਹੀਂ ਲੈਂਦੇ; ਆਮ ਪੜ੍ਹੀਆਂ ਕਾਲਰ ਦੀ ਬੁਫਰ ਨੂੰ ਭਾੜ 'ਤੇ ਲੈਣਾ ਜਾਰੀ ਰੱਖਦੀਆਂ ਹਨ। ਜ਼ੀਰੋ-ਕੋਪੀ ਭੇਜਣ ਲਈ ਮੈਮੋਰੀ ਰਜਿਸਟ੍ਰੇਸ਼ਨ ਅਤੇ ਮੁਕੰਮਲ ਹੋਣ ਦੀ ਉਡੀਕ ਜ਼ਰੂਰੀ ਹੈ, ਛੋਟੇ ਪੇਲੋਡ 'ਤੇ ਇਹ ਫਿਕਸ਼ਡ ਖਰਚਾ ਮੁਨਾਫ਼ੇਦਾਰ ਨਹੀਂ, ਇਸ ਲਈ `write_zc` `SEND_ZC_THRESHOLD` 'ਤੇ ਜ਼ੀਰੋ-ਕੋਪੀ ਅਤੇ ਕਾਪੀ ਵਿਚਕਾਰ ਬਦਲਦਾ ਹੈ; `AsyncWriteRent::write` ਇਸ ਬਦਲਾਅ ਵਿੱਚ ਹਿੱਸਾ ਨਹੀਂ ਲੈਂਦਾ, ਹਮੇਸ਼ਾ ਆਮ ਭੇਜਣ ਦਾ ਰਾਹ ਲੈਂਦਾ ਹੈ।

ਵੰਡ ਸਿਰਫ਼ ਇੱਕ ਕੋਰ ਦੇ ਅੰਦਰ ਹੁੰਦੀ ਹੈ। ਭਾੜ 'ਤੇ ਲਈ ਅੱਧੀ ਹਿੱਸਾ ਰਫਰੈਂਸ ਕਾਉਂਟ ਨਹੀਂ ਰੱਖਦੀ; ਮਲਕੀਅਤ ਵਾਲੀ ਅੱਧੀ ਹਿੱਸਾ `Rc` ਰਾਹੀਂ ਇੱਕ ਗਾਰਡ ਸਾਂਝਾ ਕਰਦੀ ਹੈ, ਆਖਰੀ ਅੱਧੀ ਹਿੱਸਾ ਖਤਮ ਹੋਣ 'ਤੇ ਸਿੰਕ੍ਰੋਨ ਛੁਡਾਈ ਹੁੰਦੀ ਹੈ। ਪੜ੍ਹਨ ਅਤੇ ਲੇਖ ਦੀਆਂ ਦਿਸ਼ਾਵਾਂ ਅੱਡ-ਅੱਡ ਹਨ, ਪਰ ਰੀਡੀਨਸ ਲੇਅਰ ਹਰ ਦਿਸ਼ਾ 'ਤੇ ਸਿਰਫ਼ ਇੱਕ ਉਡੀਕੀ ਛੱਡਦਾ ਹੈ, ਦੋ ਟਾਸਕ ਇੱਕੋ ਦਿਸ਼ਾ 'ਤੇ ਇੱਕੋ ਸਮੇਂ ਉਡੀਕ ਨਹੀਂ ਕਰ ਸਕਦੇ। ਗਾਰਡ `sock_drop` ਰਾਹੀਂ ਕਾਲ ਕਰਨ ਵਾਲੇ ਥ੍ਰੈਡ 'ਤੇ ਸਿੰਕ੍ਰੋਨ ਹੇਂਡਲ ਛੁਡਾਉਂਦਾ ਹੈ, ਟਾਸਕ ਅਲਾਕੇਟ ਨਹੀਂ ਕਰਦਾ, ਈਕਸੀਕਿਊਟਰ 'ਤੇ ਨਿਰਭਰ ਨਹੀਂ ਹੈ, ਅਤੇ ਲੀਕ ਨਹੀਂ ਹੁੰਦਾ।
