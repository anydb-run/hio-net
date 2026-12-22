# hio_uds

hio 的 Unix 域套接字层。它在 [hio_trait](https://docs.rs/hio_trait) 的 `UdsDriver` 路径接口之上提供已连接流、监听器与读写半部，把本地 IPC、SSH Agent 这类同一台机器内的通信收进单核事件循环。

接口只认 `Path`，不暴露描述符类型、地址结构或平台常量；底层能力全部委托给驱动，crate 内没有一行平台条件编译，也不依赖 TCP、UDP、DNS、文件或同步包。

句柄按所有权管理：`connect`、`accept` 与 `accept_unbound` 交出已注册或尚未注册的句柄，`close().await` 等待驱动完成关闭并返回错误，析构则经 `sock_drop` 在调用线程零分配同步释放。拆分出的两个半部共享同一个守卫，最后一个半部析构时才关闭连接，因此不需要原子计数或锁。

## 性能评测

网络性能评测见 [hio_net](https://atomgit.com/anydb/hio-net/blob/main/net/i18n/zh/README.md)。

## 核心特点

- 路径绑定与陈旧路径：`UnixListener::bind` 与 `bind_with_backlog` 只把路径交给 `UdsDriver::uds_bind`。陈旧条目是否可回收由驱动判断，本包从不盲目删除文件，因此不会覆盖正在监听的套接字或无关文件。
- 两种接受循环：`accept_unbound` 返回尚未注册的句柄，调用方可在本核接管，也可先交给放置策略；`accept` 在本核接管；`serve`、`serve_with` 与 `serve_concurrent` 由 `hio_net::Acceptor` 的默认方法提供——串行处理时处理器失败只关闭自己那条连接，并发处理时为每条连接派生一个本核任务，慢处理器不会拖住接受循环。
- 借用与所有权拆分：`split` 借出 `ReadHalf` 与 `WriteHalf`，不分配、不增加引用计数；`into_split` 交出两个各自持有共享守卫的所有权半部，读与写可以同时在两个任务中进行，句柄在最后一个半部析构时关闭。两对半部复用 [hio_net](https://docs.rs/hio_net) 的 `BorrowedHalf<D>` 与 `OwnedHalf<D>`，`OwnedReadHalf::reunite` 把同一流的两个半部合回 `UnixStream`，跨流配对返回带两个半部的 `ReuniteError`。
- 可选句柄传递：驱动实现 `UdsHandlePassDriver` 时，`send_with_handle` 与 `recv_with_handle` 在一次消息中原子地收发原生描述符，用于把已打开的文件或套接字交给同机进程。`UdsDriver::RawHandle` 决定具体句柄类型，本包不解释其内容。

特性 `pass` 当前不改动本 crate 的编译结果；`hio` facade 用它决定是否重导出 `UdsHandlePassDriver`。

## 文件布局

- `src/lib.rs`：模块声明与 crate 根重导出。
- `src/stream.rs`：`UnixStream`、连接与接管、关闭、句柄传递，以及析构时同步释放句柄。
- `src/listener.rs`：`UnixListener` 与两种接受循环；`DEFAULT_BACKLOG` 与共享接受循环来自 `hio_net`。
- `src/split.rs`：`ReadHalf`、`WriteHalf`、`OwnedReadHalf`、`OwnedWriteHalf`；共享守卫、`ReuniteError` 与半部基础类型来自 [hio_net](https://docs.rs/hio_net)。
- `examples/uds_agent.rs`：长度前缀帧的模拟 SSH Agent 请求响应演示。

## 使用与接口

以下完整可运行示例对应 `examples/uds_agent.rs`，在确定性内存后端上运行，各平台表现一致：

```rust
//! 在 Unix 域套接字上模拟 SSH agent 的请求与响应。
//!
//! 流程运行在确定性的内存后端上，因此在所有平台上行为一致。每条消息以一个 `u32` 大端长度开头，
//! 后跟相应数量的载荷字节，这是真实 agent 使用的帧格式。

use std::{error::Error, io, path::Path, rc::Rc};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{AsyncReadRent, AsyncWriteRent, DriverCfg};
use hio_uds::{UnixListener, UnixStream};

/// 大端帧前缀的长度。
const HEAD_LEN: usize = 4;

/// 一次模拟 `SSH_AGENTC_SIGN_REQUEST` 的载荷。
const REQUEST: &[u8] = b"sign this payload";

/// 模拟 agent 套接字的本地路径。
const AGENT_PATH: &str = "/tmp/hio_uds_agent_demo.sock";

/// 写入一个带长度前缀的帧。
async fn write_frame<S: AsyncWriteRent>(sink: &mut S, payload: &[u8]) -> io::Result<()> {
  let len = u32::try_from(payload.len()).expect("frame length fits u32");
  let mut framed = Vec::with_capacity(HEAD_LEN + payload.len());
  framed.extend_from_slice(&len.to_be_bytes());
  framed.extend_from_slice(payload);
  let (res, _buf) = sink.write_all(framed).await;
  res
}

/// 读取一个带长度前缀的帧。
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

  // 路径只绑定一次；由驱动决定是否回收陈旧条目，因此存活的 agent 不会被替换。
  let listener = UnixListener::bind(core.clone(), Path::new(AGENT_PATH))?;

  exec.block_on(async move {
    // agent 接受一个连接，回应请求后关闭。
    let agent_task = spawn_local(async move {
      let mut agent = listener.accept().await?;
      let request = read_frame(&mut agent).await?;
      let mut response = vec![0x0e];
      response.extend_from_slice(&[0x42; 256]);
      write_frame(&mut agent, &response).await?;
      Ok::<_, io::Error>(request)
    });

    // 客户端连接并拆分，因此一个方向写入，另一个方向通过共享半部读取回复。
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

## 设计背景

本地流没有网络地址，只有一条路径。把地址统一成 `Path` 之后，调用方不需要知道描述符类型、`sockaddr_un` 的编码方式或平台常量；绑定、监听、接受与连接全部落在 `UdsDriver` 上，crate 内因此没有平台条件编译。

陈旧路径的语义交给驱动，是因为只有驱动知道本平台的绑定失败原因。macOS 与 Linux 可以先用一次探测连接区分「无人在听」与「文件仍在用」，Windows 的 `AF_UNIX` 规则又不同；`hio_uds` 若自行 `remove_file`，就可能删掉正在监听的路径或无关文件。

关闭是线性的。显式 `close().await` 等待驱动完成并返回错误；析构经 `sock_drop` 在调用线程零分配同步释放句柄，不依赖执行器，两条路径都不会泄漏描述符。拆分只发生在单核内：借用半部只是两个共享引用；所有权半部用 `Rc` 共享一个守卫，最后一个半部析构时同步释放。读、写方向各自独立，但就绪层每个方向只保留一个等待者，两个任务不能同时等待同一方向。
