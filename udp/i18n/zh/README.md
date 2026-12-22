# hio_udp

hio 的 UDP 层。它在 [hio_net](https://docs.rs/hio_net) 的套接字基座与 [hio_trait](https://docs.rs/hio_trait) 的数据报驱动契约之上，提供端口池绑定、已连接套接字、64 包批量收发、分段与合并卸载调优，以及热突发下不切换协程的非阻塞快路径。

数据报栈有两种速度。异步接口把任务挂起，等内核有进展再唤醒；`try_` 系列只发一次系统调用，套接字为空时立刻返回 `None`。同一套句柄同时提供两者，反应堆可以先连发几十个 `try_` 把队列排空，只在真正空时才回落到异步等待。

## 性能评测

网络性能评测见 [hio_net](https://atomgit.com/anydb/hio-net/blob/main/net/i18n/zh/README.md)。

## 核心特点

- 连续端口池：`UdpSock::bind_pool` 按 `cnt` 绑定连续端口。指定端口 `P` 时依次绑定 `P, P+1, …`；端口为 0 时先绑定一个临时端口，再用内核选出的端口续绑后续槽位，池内端口因此始终连续。端口用尽或任一槽位失败时，已绑定的套接字全部同步释放，不留描述符。
- 句柄接管与打洞：`UdpSock::from_std` 直接接管已绑定的标准套接字，不重新打开描述符，打洞阶段选定的端口与内核状态原样保留；`from_unbound` 接管尚未注册的句柄。`connect` 固定默认对端，`into_connected` 交出持有同一句柄的 `ConnectedUdp`，后者保存对端地址，后续收发不再传地址。`recv` 与 `try_recv` 只返回负载长度，内核已过滤对端以外的来源；需要地址时调用 `peer_addr`。`ConnectedUdp` 直接转发与对端无关的地址、调优与批量接收方法；`send_to` 与 `connect` 只对未连接套接字成立，需要时用 `into_sock` 取回底层句柄（仍保持连接状态）。
- 单次系统调用的批处理：`UdpSendBatch` 按 `BATCH_CAP`（64）为上限成对保存载荷与目的地址，`UdpRecvBatch` 为每个槽位准备一块可写缓冲与一条元数据。两者分别实现 `UdpBatch` 与 `UdpBatchMut` 的所有权契约，内核持有载荷期间批容器可以安全返回。返回的计数是内核接受的包数，可能小于队列长度；`drain_front` 去掉这段已发前缀后可以继续发送剩余部分，空队列的批发送以 `EmptyBatch` 拒绝而不下传驱动。
- 池化接收槽：`UdpRecvBatch::from_net_pool` 从核内 `NetBufPool` 借调用方指定 `SizeClass` 档位的块，稳定突发下只回收池块，不再分配。每个槽位在装入时清零一次，`try_recv_batch` 因此可以安全地把整块容量交给内核。
- 托管收包：`UdpSock::recv_managed` 从核内驱动池取块接收一个数据报，返回源地址、载荷长度、卸载段长与 ECN 位，载荷就在池块里，逐包丢弃的收包循环因此零分配。`io_uring` 由常驻的内核 multishot `recvmsg` 填充，该路径需同时开启 `udp` 与 `tcp`（`hio_uring` 的 `recvm` 模块由 `tcp` 门控）；内核不接受该形式、池块装不下「内核头部 + 地址 + 控制预留」或缓冲环按增量方式消费时回落到单发路径，其他后端默认也走单发。
- 卸载与选项调优：`set_gro` 开关接收合并，`gso_max_seg` 报告单段最大载荷（1 表示不支持），`set_tos_ecn` 设置承载 ECN 位的流量类别字节，`set_ttl` 设置 IPv4 TTL 或 IPv6 跳数上限，`dont_frag_ok` 报告内核是否在该套接字上启用「不分片」。不支持的平台接受请求并保持原行为，调用方无需探测平台。
- 非阻塞排空：`try_recv_from`、`try_send_to`、`try_recv_batch`、`try_send_batch`、`try_send_gso` 严格只在 `WouldBlock` 或 `EAGAIN` 时返回 `None`，其余结果（含硬错误）都封装在 `Some` 里，反应堆不会把硬错误当成“暂时没数据”而重试。`send_gso` 与 `try_send_gso` 的段长由 `SegSize` 表示，零段在构造时即被拒绝（`SegSize::new` 返回 `None`），失败时归还缓冲区；一次 `try_send_gso` 最多覆盖 `BATCH_CAP` 段，更长的缓冲按返回的字节数续发。`try_send_gso_vec` 把调用方的段表原样交给驱动，超过 `BATCH_CAP` 段时驱动以 `InvalidInput` 拒绝而不是丢弃尾部，由调用方自行分段。批量发送在包表非空而地址表为空时以 `InvalidInput` 拒绝，不提交任何数据报；单个地址视为广播，其余按索引配对。
- 零容量接收：`recv_from`、`recv_meta_from`、`try_recv_from`、`ConnectedUdp::recv`、`ConnectedUdp::try_recv`、批量接收 `recv_batch`、`try_recv_batch`、`try_recv_slice_batch` 以及驱动层的散列接收 `udp_recv_vec_from` 在可写容量为 0 时以 `InvalidInput` 拒绝，且不下发系统调用。零长度接收并非空操作，内核会吞掉一个数据报却只报告长度为 0；提前拒绝可让该数据报保留在队列中，供下一次正常接收。批量接收只校验使用中的槽位，任一为零即整批拒绝，不会吞掉部分数据报。

## 文件布局

- `src/lib.rs`：模块声明与 crate 根扁平重导出。
- `src/error.rs`：`UdpError` 的失败分支 `Net`、`Io`、`EmptyBatch`、`BatchFull`、`PortOverflow`，`Result` 别名，以及到 `std::io::Error` 的转换。
- `src/batch.rs`：`BATCH_CAP`、`UdpSendBatch`、`UdpRecvBatch` 与两个批量所有权实现。
- `src/sock/mod.rs`：`UdpSock` 的构造、端口池、地址、调优与单包收发。
- `src/sock/batch_io.rs`：批量收发、GSO/GRO 与非阻塞 `try_` 路径；三处 GSO 入口共用段长与目标地址校验。
- `src/sock/connected.rs`：`ConnectedUdp` 固定对端包装。
- `examples/udp_batch.rs`：64 包批量发送、批量排空与分段发送的完整演示。

## 使用与接口

以下完整可运行示例对应 `examples/udp_batch.rs`：

```rust
//! 通过一次批量系统调用发出一批数据报，并经非阻塞路径排空回复。
//!
//! 流程运行在确定性的内存后端上，因此在所有平台上行为一致。

#![expect(
  clippy::disallowed_macros,
  reason = "示例需要把结果打印到标准输出"
)]

use std::{error::Error, net::Ipv4Addr, rc::Rc};

use hio_buf::{PooledBuf, SizeClass};
use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{DriverCfg, IoBufMut};
use hio_udp::{BATCH_CAP, SegSize, UdpRecvBatch, UdpSendBatch, UdpSock};

/// 一次突发搬运的数据报数量。
const PKT_CNT: usize = BATCH_CAP;

/// 单个数据报的载荷长度。
const PKT_LEN: usize = 64;

/// 合并发送的分段载荷大小。
const SEG_LEN: u16 = 256;

/// 合并发送携带的字节数，分摊到多个分段。
const GSO_LEN: usize = SEG_LEN as usize * 4;

/// 租借一个 2 KB 池块，装入 `len` 字节的 `seq`。
fn payload_block(core: &NetCore<MockDriver>, seq: u8, len: usize) -> PooledBuf {
  let mut buf = core.pool().alloc_class(SizeClass::K2);
  // SAFETY: 循环恰好初始化前 `len` 个字节，并由 `set_len` 发布。
  for slot in unsafe { &mut buf.as_uninit()[..len] } {
    slot.write(seq);
  }
  // SAFETY: 上面的循环恰好初始化了前 `len` 个字节，且不会超过块容量。
  unsafe { buf.set_len(len) };
  buf
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // 两个套接字都绑定一个临时回环端口。
  let sender = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let receiver = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let peer = receiver.local_addr()?;

  exec.block_on(async move {
    // 一个批次从核内池为每个数据报租借一个块并排队，整个队列经一次系统调用发出。
    let mut batch = UdpSendBatch::new();
    for seq in 0..PKT_CNT {
      batch.push(payload_block(&core, seq as u8, PKT_LEN), peer)?;
    }
    let (res, _batch) = sender.send_batch(batch).await;
    assert_eq!(res?, PKT_CNT);

    // 接收方用一次批量接收排空整个突发，然后读取已发布每个数据报的元数据。
    let mut burst = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP, SizeClass::K2);
    let cnt = receiver
      .try_recv_batch(&mut burst)
      .expect("a queued burst never waits")
      .expect("batched receive");
    assert_eq!(cnt, PKT_CNT);
    for idx in 0..cnt {
      let (payload, meta) = burst.pkt(idx).expect("published datagram");
      assert_eq!(payload.len(), meta.len);
      assert_eq!(meta.addr, sender.local_addr()?);
    }

    // 合并发送把一个缓冲区拆成固定分段，接收方为内核送达的每个数据报报告一条元数据。
    let payload = payload_block(&core, 0xA5, GSO_LEN);
    let seg = SegSize::new(SEG_LEN).expect("非零段长");
    let (res, _buf) = sender.send_gso(payload, peer, seg).await;
    assert_eq!(res?, GSO_LEN);
    let mut got = 0;
    while got < GSO_LEN {
      match receiver.try_recv_batch(&mut burst) {
        Some(Ok(seg_cnt)) => {
          for idx in 0..seg_cnt {
            let (part, _meta) = burst.pkt(idx).expect("published datagram");
            got += part.len();
          }
        }
        Some(Err(err)) => return Err(err.into()),
        None => break,
      }
    }
    assert_eq!(got, GSO_LEN);

    sender.close().await?;
    receiver.close().await?;
    println!("moved {PKT_CNT} datagrams in one batch and drained {got} segmented bytes");
    Ok::<_, Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## 设计背景

多路径聚合的吞吐取决于两件事：一次唤醒能带走多少数据报，以及一次系统调用能提交多少。逐包异步收发在热突发下每包付一次状态机唤醒，批量接口把 64 个数据报压进一次系统调用，配合硬件分段（Linux 的 GSO、Windows 的 USO、macOS 的 `sendmsg_x`）与接收合并（GRO/URO/`recvmsg_x`），单位唤醒搬运的字节数成倍上升。

批容器因此按固定上限设计。`BATCH_CAP` 是编译期常量，两个容器的表长都不超过它，突发规模只在一处约束。发送批把载荷与目的地址放在两张平行表里，按索引取地址，不需要在结构之间跳转；接收批给每个槽位配一条元数据，源地址、载荷长度、卸载段长与 ECN 位一次带回。

接收槽直接来自核内池，档位由调用方按数据报上限选择：默认 MTU 用 2KB 块，较大的数据报（如 QUIC 的 `max_udp`）用更大的块，池块在突发之间反复回收，稳态下接收不产生堆分配。槽位在装入时清零，整块容量因此都是已初始化字节，非阻塞批量接收可以把裸切片交给内核而没有未初始化读。

非阻塞与异步共用同一批句柄，区别只在语义。`try_` 系列严格遵守“只有 `WouldBlock`/`EAGAIN` 才是 `None`”，反应堆遇到真实错误时不会被误导成重试；异步接口继续承担挂起与唤醒。调用方可以先排空再等待，把唤醒次数压到与突发次数同阶。

句柄是线性的。`bind`、`bind_with_cfg`、`bind_pool`、`from_std`、`from_unbound` 交出唯一所有者，`close` 与 `into_connected` 按值取走；析构经 `sock_drop` 在调用线程零分配同步释放，显式 `close().await` 才等待驱动异步关闭并返回错误，两条路径都不泄漏描述符。
