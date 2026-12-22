# hio_tcp

hio 的 TCP 层。它在 [hio_net](https://docs.rs/hio_net) 的套接字基座之上提供线性套接字构建器、监听器、已连接流与拆分半部，把绑定、连接、接收与发送收进单核事件循环。

接口按所有权设计：配置方法消费并返回构建器，`bind`、`listen`、`connect` 按值传递句柄，拆分出的两个半部共享同一描述符并在最后一个半部析构时关闭连接。同一套接字因此不会被注册两次，半部之间也不需要原子计数或锁。

关闭有两条轨道：显式 `close().await` 等待驱动完成并返回关闭错误，析构则经 `sock_drop` 在主线程零分配同步释放句柄，不阻塞事件循环。

## 性能评测

网络性能评测见 [hio_net](https://atomgit.com/anydb/hio-net/blob/main/net/i18n/zh/README.md)。

## 核心特点

- 打洞式重用绑定：`TcpSock` 通过 `hio_trait::SockCfg` 的 `with_reuse_addr`、`with_reuse_port`、`with_nodelay` 配置重用与 Nagle，`bind` 打开并绑定本地地址，`connect` 在已绑定的句柄上直接连接，本地端口在连接前后保持不变。未绑定时，`connect` 按候选地址逐个打开新句柄，失败的那次先同步释放再尝试下一个；`connect_with` 让首个载荷随握手带出，并在所有失败路径上归还缓冲区。
- 双模监听：`TcpListener::bind_reused` 同时启用地址与端口重用，多个核可以绑定同一地址，由内核把新连接分到各自的队列；`TcpListener::bind` 只启用地址重用，供重启的服务器直接取回原端口。`accept_unbound` 返回尚未注册的句柄，`accept` 在本核接管，`serve` 原地串行处理且处理器失败只关闭自己那条连接，`serve_with` 把每次处理器失败交给回调，`serve_concurrent` 为每条连接派生一个本核任务。启用 `mesh` 特性后，`serve_dispatch` 把未绑定的句柄交给 `SockCorePort`，由放置策略送往负载最轻的工作核。
- 紧凑流与托管接收：`TcpStream` 在空闲时不持有内核缓冲区，句柄、共享的驱动与池所有者以及一个可选接收窗装进不足 128 字节的状态。`recv_managed` 从驱动池租借块，`AsyncReadManaged::fill_buf` 与 `consume` 直接在该块上读取，窗口读空即归还；实现了 `AsyncReadable`（`has_buffered_read` / `readable`），并提供 `into_raw_sock`、`from_raw_sock` 与 `RawSockParts`，方便 `hio_tcp::idle` 零拷贝拆解并接管空闲描述符。
- 空闲连接停泊：启用 `idle` 后，`IdleTcpSet` 允许流与集合使用不同的 `NetCore`，两者须共享同一个驱动实例。驱动不同时，`park_with` 和 `park_settled_with` 会原样归还流与元数据，并返回 `InvalidInput`。
- 自适应零拷贝写：`AsyncWriteRent::write` 按载荷大小选择发送路径，载荷达到 crate 内部阈值时交给驱动的零拷贝发送，较小载荷仍复制进内核，避免为小帧支付注册与完成回调的开销。
- 零原子双半全双工：`split` 借出 `ReadHalf` 与 `WriteHalf`，不分配也不增加引用计数；`into_split` 交出两个各自持有共享守卫的所有权半部，读与写可以同时进行，句柄在最后一个半部析构时关闭。`OwnedReadHalf::reunite` 把同一流的两个半部合回 `TcpStream`，并带走尚未消费的接收窗；跨流配对返回带两个半部的 `ReuniteError`。借用半部与所有权半部都实现 `AsKtlsFd`，把 `ktls_supported`、`ktls_raw_fd` 与 `install_ktls` 转发到共享句柄。

## 特性门控

| 特性     | 状态   | 作用                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| 默认构建 | 无特性 | 本地绑定、连接、监听、拆分与收发，不依赖 [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | 非默认 | 增加 `TcpListener::serve_dispatch`，引入 [hio_mesh](https://docs.rs/hio_mesh) 依赖 |
| `idle`   | 非默认 | 启用 `hio_tcp::idle` 批量空闲连接监视，并打开 [hio_trait](https://docs.rs/hio_trait) 的 `idle` 特性 |

## 文件布局

- `src/lib.rs`：模块声明与 crate 根重导出。
- `src/sock.rs`：`TcpSock` 构建器与绑定、连接流程。
- `src/listener.rs`：`TcpListener` 与三种接受循环；`DEFAULT_BACKLOG` 与共享接受循环来自 `hio_net`。
- `src/stream.rs`：`TcpStream`、托管接收窗与自适应发送。
- `src/idle.rs`：`IdleTcpSet` 批量空闲连接监视，park/unpark 空闲连接并内联 `try_recv`、`try_send`、`rearm`。
- `src/split.rs`：`ReadHalf`、`WriteHalf`、`OwnedReadHalf`、`OwnedWriteHalf`；共享守卫与 `ReuniteError` 来自 [hio_net](https://docs.rs/hio_net)，半部的 `AsKtlsFd` 实现把卸载查询转发到底层句柄。
- `examples/tcp_echo.rs`：重用监听、打洞式绑定、拆分半部回显与托管读取的完整演示。
- `examples/idle_basic.rs`：park 空闲连接并内联处理短请求的演示，需要 `idle` 特性。

## 使用与接口

以下完整可运行示例对应 `examples/tcp_echo.rs`：

```rust
//! 通过复用的监听器与拆分的全双工流回显一份载荷。
//!
//! 流程运行在确定性的内存后端上，因此在所有平台上行为一致。

#![expect(
  clippy::disallowed_macros,
  reason = "示例需要把结果打印到标准输出"
)]

use std::{error::Error, io, net::Ipv4Addr, rc::Rc};

use hio_buf::IoBufExt;
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_tcp::{OwnedReadHalf, OwnedWriteHalf, TcpListener, TcpSock};
use hio_trait::{
  AsyncReadManaged, AsyncReadRent, AsyncWriteRent, Domain, DriverCfg, IoError, IoResult, SockCfg,
  TcpDriver,
};

/// 载荷达到该大小时，crate 选择零拷贝发送路径。
const SEND_ZC_THRESHOLD: usize = 4096;

/// 通过共享写半部发送整个已初始化的前缀。
///
/// 一次发送可能只接受部分载荷，因此未发送的尾部会作为返回缓冲区的切片重试。
async fn send<D: TcpDriver>(mut wr: &OwnedWriteHalf<D>, mut buf: Vec<u8>) -> IoResult<Vec<u8>> {
  let mut sent = 0;
  while sent < buf.len() {
    let (res, view) = wr.write(buf.slice(sent..)).await;
    buf = view.into_inner();
    match res? {
      0 => return Err(IoError::from(io::Error::from(io::ErrorKind::WriteZero))),
      cnt => sent += cnt,
    }
  }
  Ok(buf)
}

/// 通过共享半部把收到的每个字节回显回去。
async fn echo<D: TcpDriver>(mut rd: &OwnedReadHalf<D>, wr: &OwnedWriteHalf<D>) -> IoResult<usize> {
  let mut total = 0;
  // 同一个缓冲区在多次迭代间复用；一次接收会替换其前缀。
  let mut buf = vec![0u8; SEND_ZC_THRESHOLD];
  loop {
    let (res, back) = rd.read(buf).await;
    let cnt = res?;
    buf = back;
    if cnt == 0 {
      return Ok(total);
    }
    total += cnt;
    // `write` 在 4 KiB 及以上走零拷贝路径，低于该值则复制。
    buf = send(wr, buf).await?;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // 地址与端口重用让多个核可以绑定同一监听地址。
  let listener = TcpListener::bind_reused(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let addr = listener.local_addr()?;

  exec.block_on(async move {
    // 重用标志让客户端在连接前选定本地端口，因此绑定地址在握手后保持不变。
    let cfg = SockCfg::new().with_reuse_addr_port().with_nodelay(true);
    let bound = TcpSock::with_opt(core.clone(), Domain::V4, cfg).bind((Ipv4Addr::LOCALHOST, 0))?;
    let local = bound.local_addr()?;
    let client = bound.connect(addr).await?;

    let (server, peer) = listener.accept().await?;
    assert_eq!(peer, local);

    // 服务端两个半部在各自任务上运行：一个方向读，另一个方向写。
    let (rd, wr) = server.into_split();
    let echo_task = spawn_local(async move { echo(&rd, &wr).await });

    // 客户端在独立任务中写入，而本任务读取回显。
    let (mut crd, cwr) = client.into_split();
    let payload = vec![b'e'; SEND_ZC_THRESHOLD];
    let writer = spawn_local(async move {
      let buf = send(&cwr, payload).await?;
      Ok::<_, IoError>((cwr, buf))
    });

    // 托管窗口读取回显：填充、复制字节，然后消费它们。
    let mut got = Vec::with_capacity(SEND_ZC_THRESHOLD);
    while got.len() < SEND_ZC_THRESHOLD {
      let window = crd.fill_buf().await?;
      if window.is_empty() {
        return Err(IoError::from(io::Error::new(
          io::ErrorKind::UnexpectedEof,
          "echo ended before the payload came back",
        )));
      }
      let cnt = window.len().min(SEND_ZC_THRESHOLD - got.len());
      got.extend_from_slice(&window[..cnt]);
      crd.consume(cnt);
    }

    let (cwr, echoed) = writer.await??;
    assert_eq!(echoed, got);

    // 重新合并半部可恢复为一个流，随后显式关闭。
    let stream = crd.reunite(cwr).expect("halves belong to the same stream");
    stream.close().await?;

    let total = echo_task.await??;
    assert_eq!(total, SEND_ZC_THRESHOLD);
    println!("echoed {total} bytes");

    // 同一地址保持可重用：第二个存活的监听器共享 `addr`。
    let second = TcpListener::bind_reused(core, addr)?;
    assert_eq!(second.local_addr()?, addr);

    second.close().await?;
    listener.close().await?;
    Ok(())
  })?;
  Ok(())
}
```

## 设计背景

描述符只能注册一次，这个约束决定了接口的形状。`TcpSock` 的 `bind` 消费自身并返回 `BoundTcpSock`，重复绑定在编译期即被拒绝；`listen` 与 `connect` 按值取走句柄，调用方无法在移交后继续使用。打洞所需的三步被固化为重用选项、绑定本地地址、连接对端。

监听器绑定同一地址时，内核负责把新连接分发到不同队列，跨核分担不产生一次数据搬运。`accept_unbound` 返回尚未注册的句柄，放置策略因此在任何核接管之前就能看到目标地址；`serve_dispatch` 把句柄直接交给工作核，省去先在接收核注册再迁移的往返。

流把内核缓冲区推迟到真正需要时。托管接收用池块承载一次读取，窗口消费完立即归还，空闲连接不占块；普通读取继续借用调用方缓冲区。零拷贝发送需要注册内存并等待完成，固定开销落在小载荷上不划算，`AsyncWriteRent::write` 因此按载荷大小在零拷贝与复制之间切换，切换阈值是 crate 私有。

拆分只发生在单核内。借用半部不持有引用计数；所有权半部用 `Rc` 共享一个守卫，最后一个半部析构时同步释放。读、写方向各自独立，但就绪层每个方向只保留一个等待者，两个任务不能同时等待同一方向。守卫经 `sock_drop` 在调用线程上同步释放句柄，不分配任务，不依赖执行器，也不会泄漏。
