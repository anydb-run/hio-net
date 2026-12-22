# hio_uds

The Unix domain socket layer for hio. It provides connected streams, listeners, and read/write halves on top of the `UdsDriver` path interface in [hio_trait](https://docs.rs/hio_trait), folding same-machine communication such as local IPC and SSH Agent into a single-core event loop.

The interface accepts only `Path`, exposing no descriptor types, address structures, or platform constants; all low-level capabilities are delegated to the driver. The crate contains no platform-conditional compilation and has no dependency on TCP, UDP, DNS, file, or sync packages.

Handles are managed by ownership: `connect`, `accept`, and `accept_unbound` hand out registered or not-yet-registered handles; `close().await` waits for the driver to complete the close and returns the error; the destructor releases synchronously on the calling thread via `sock_drop` with zero allocation. The two split halves share the same guard, and the connection is closed only when the last half is dropped, so no atomic counter or lock is required.

## Performance Benchmark

For network performance evaluation, see [hio_net](https://atomgit.com/anydb/hio-net/blob/main/net/i18n/zh/README.md).

## Core Features

- Path binding and stale paths: `UnixListener::bind` and `bind_with_backlog` simply hand the path to `UdsDriver::uds_bind`. Whether a stale entry can be reclaimed is decided by the driver; this crate never blindly removes files, so it will not clobber a listening socket or an unrelated file.
- Two accept loops: `accept_unbound` returns a handle that has not yet been registered; the caller can take it over on the current core or first hand it to the placement policy; `accept` takes it over on the current core; `serve`, `serve_with`, and `serve_concurrent` are provided by the default methods of `hio_net::Acceptor`—in serial processing, if a handler fails, only its own connection is closed; in concurrent processing, a core-local task is spawned for each connection, so a slow handler will not hold up the accept loop.
- Borrowing and ownership splitting: `split` borrows out `ReadHalf` and `WriteHalf` without allocation or reference-count increment; `into_split` yields ownership of two halves, each carrying its own shared guard, so that read and write can proceed concurrently on two tasks. The underlying handle is closed when the last half is dropped. Both pairs of halves reuse `BorrowedHalf<D>` and `OwnedHalf<D>` from [hio_net](https://docs.rs/hio_net); `OwnedReadHalf::reunite` merges two halves of the same stream back into a `UnixStream`, while cross-stream pairing returns a `ReuniteError` carrying both halves.
- Optional handle passing: when the driver implements `UdsHandlePassDriver`, `send_with_handle` and `recv_with_handle` atomically send and receive a native descriptor in a single message, used to hand off an already-open file or socket to a process on the same host. `UdsDriver::RawHandle` determines the concrete handle type; this crate does not interpret its contents.

The `pass` feature currently does not change the compilation output of this crate; the `hio` facade uses it to decide whether to re-export `UdsHandlePassDriver`.

## File Layout

- `src/lib.rs`: module declarations and crate-root re-exports.
- `src/stream.rs`: `UnixStream`, connect and takeover, close, handle passing, and synchronous handle release on drop.
- `src/listener.rs`: `UnixListener` and the two accept loops; `DEFAULT_BACKLOG` and the shared accept loop come from `hio_net`.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`; the shared guard, `ReuniteError`, and half base types come from [hio_net](https://docs.rs/hio_net).
- `examples/uds_agent.rs`: a mock SSH Agent request/response demo using length-prefixed frames.

## Usage and Interface

The following complete, runnable example corresponds to `examples/uds_agent.rs`; it runs on a deterministic in-memory backend and behaves identically across platforms:

```rust
//! Simulate SSH agent requests and responses over a Unix domain socket.
//!
//! The flow runs on a deterministic in-memory backend, so it behaves consistently on all platforms. Each message starts with a `u32` big-endian length,
//! followed by the corresponding number of payload bytes, which is the frame format used by the real agent.

use std::{error::Error, io, path::Path, rc::Rc};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{AsyncReadRent, AsyncWriteRent, DriverCfg};
use hio_uds::{UnixListener, UnixStream};

/// The length of the big-endian frame prefix.
const HEAD_LEN: usize = 4;

/// A payload for simulating one `SSH_AGENTC_SIGN_REQUEST`.
const REQUEST: &[u8] = b"sign this payload";

/// The local path of the simulated agent socket.
const AGENT_PATH: &str = "/tmp/hio_uds_agent_demo.sock";

/// Writes a length-prefixed frame.
async fn write_frame<S: AsyncWriteRent>(sink: &mut S, payload: &[u8]) -> io::Result<()> {
  let len = u32::try_from(payload.len()).expect("frame length fits u32");
  let mut framed = Vec::with_capacity(HEAD_LEN + payload.len());
  framed.extend_from_slice(&len.to_be_bytes());
  framed.extend_from_slice(payload);
  let (res, _buf) = sink.write_all(framed).await;
  res
}

/// Reads a length-prefixed frame.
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

  // The path is bound only once; the driver decides whether to reclaim stale entries, so a live agent will not be replaced.
  let listener = UnixListener::bind(core.clone(), Path::new(AGENT_PATH))?;

  exec.block_on(async move {
    // The agent accepts a connection, responds to the request, and then closes.
    let agent_task = spawn_local(async move {
      let mut agent = listener.accept().await?;
      let request = read_frame(&mut agent).await?;
      let mut response = vec![0x0e];
      response.extend_from_slice(&[0x42; 256]);
      write_frame(&mut agent, &response).await?;
      Ok::<_, io::Error>(request)
    });

    // The client connects and splits the stream, so one direction writes and the other reads the reply through the shared half.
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

## Design Background

A local stream has no network address—only a path. Once the address is unified as `Path`, callers need not know about descriptor types, `sockaddr_un` encoding, or platform constants; binding, listening, accepting, and connecting all fall to `UdsDriver`, so the crate contains no platform-conditional compilation.

Stale-path semantics are left to the driver because only the driver knows why binding fails on a given platform. macOS and Linux can distinguish "no one is listening" from "the file is still in use" with a probe connection, while Windows `AF_UNIX` rules differ; if `hio_uds` called `remove_file` on its own, it could delete a path that is currently listening or an unrelated file.

Close is linear. Explicit `close().await` waits for the driver to finish and returns the error; the destructor releases the handle synchronously on the calling thread via `sock_drop` with zero allocation, without relying on the executor—neither path leaks a descriptor. Splitting occurs only within a single core: borrow halves are just two shared references; ownership halves share a guard via `Rc`, released synchronously when the last half is dropped. Read and write directions are independent, but the readiness layer keeps only one waiter per direction, so two tasks cannot wait on the same direction simultaneously.
