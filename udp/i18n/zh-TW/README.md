[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio 的 UDP 層。它在 [hio_net](https://docs.rs/hio_net) 的 socket 基座與 [hio_trait](https://docs.rs/hio_trait) 的資料報驅動程式契約之上，提供連接埠池綁定、已連線 socket、64 封包批次收發、分段與合併卸載調優，以及熱突發下不切換協程的非阻塞快速路徑。

資料報堆疊有兩種速度。非同步介面把任務掛起，等核心有進展再喚醒；`try_` 系列只發出一次系統呼叫，socket 為空時立刻回傳 `None`。同一套 handle 同時提供兩者，reactor 可以先連發幾十個 `try_` 把佇列排空，只在真正空時才回落到非同步等待。

## 核心特點

- 連續端口池：`UdpSock::bind_pool` 依 `cnt` 繫結連續端口。指定端口 `P` 時依序繫結 `P, P+1, …`；端口為 0 時先繫結一個臨時端口，再用核心選出的端口續繫後續槽位，池內端口因此始終連續。端口用盡或任一槽位失敗時，已繫結的套接字全部同步釋放，不留描述符。
- handle 接管與打洞：`UdpSock::from_std` 直接接管已綁定的標準 socket，不重新開啟描述子，打洞階段選定的連接埠與核心狀態原樣保留；`from_unbound` 接管尚未註冊的 handle。`connect` 固定預設對端，`into_connected` 交出持有同一 handle 的 `ConnectedUdp`，後者保存對端位址，後續收發不再傳位址。
- 單次系統呼叫的批次處理：`UdpSendBatch` 以 `BATCH_CAP`（64）為上限成對保存酬載與目的位址，`UdpRecvBatch` 為每個槽位準備一塊可寫緩衝區與一條元資料。兩者分別實作 `UdpBatch` 與 `UdpBatchMut` 的所有權契約，核心持有酬載期間批次容器可以安全回傳。回傳的計數是核心接受的封包數，可能小於佇列長度；`drain_front` 去掉這段已傳送前綴後可以繼續傳送剩餘部分，空佇列的批次傳送以 `EmptyBatch` 拒絕而不下傳給驅動程式。
- 池化接收槽：`UdpRecvBatch::from_net_pool` 從核心內 `NetBufPool` 借 `SizeClass::K2`（2KB，一個乙太網路訊框加協定標頭）檔位的區塊，穩定突發下只回收池區塊，不再配置。每個槽位在裝入時清零一次，`try_recv_batch` 因此可以安全地把整塊容量交給核心。
- 卸載調優：`set_gro` 開啟或關閉接收合併，`gso_max_seg` 回報單段最大酬載（1 表示不支援），`set_tos_ecn` 設定承載 ECN 位元的流量類別位元組。不支援的平台接受請求並保持原行為，呼叫方無需探測平台。
- 非阻塞排空：`try_recv_from`、`try_send_to`、`try_recv_batch`、`try_send_batch`、`try_send_gso` 嚴格只在 `WouldBlock` 或 `EAGAIN` 時回傳 `None`，其餘結果（含硬錯誤）都封裝在 `Some` 裡，reactor 不會把硬錯誤當成“暫時沒資料”而重試。`send_gso` 與 `try_send_gso` 在區段長度為 0 時以 `InvalidSegSize` 拒絕並歸還緩衝區；一次 `try_send_gso` 最多涵蓋 `BATCH_CAP` 個區段，更長的緩衝區按回傳的位元組數續傳。

## 模組結構

- `src/lib.rs`：模組宣告與 crate 根扁平重新匯出。
- `src/error.rs`：`UdpError` 的失敗分支 `Net`、`Io`、`Closed`、`ZeroPoolCnt`、`InvalidSegSize`、`EmptyBatch`、`BatchFull`、`PortOverflow`，以及到 `std::io::Error` 的轉換。
- `src/batch.rs`：`BATCH_CAP`、`UdpSendBatch`、`UdpRecvBatch` 與兩個批次所有權實作。
- `src/sock.rs`：`UdpSock`、`ConnectedUdp`、關閉守衛與全部收發路徑。
- `examples/udp_batch.rs`：64 封包批次傳送、批次排空與分段傳送的完整示範。

## 使用範例

以下完整可執行範例對應 `examples/udp_batch.rs`：

```rust
//! Moves a burst of datagrams through one batched system call and drains the
//! replies through the non-blocking path.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, net::Ipv4Addr, rc::Rc};

use hio_buf::{PooledBuf, SizeClass};
use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{DriverCfg, IoBufMut};
use hio_udp::{BATCH_CAP, UdpRecvBatch, UdpSendBatch, UdpSock};

/// Datagrams one burst moves.
const PKT_CNT: usize = BATCH_CAP;

/// Payload length of one datagram.
const PKT_LEN: usize = 64;

/// Segment payload size of the coalesced send.
const SEG_LEN: u16 = 256;

/// Bytes the coalesced send carries, spread over several segments.
const GSO_LEN: usize = SEG_LEN as usize * 4;

/// Rents one 2 KB pool block holding `len` bytes of `seq`.
fn payload_block(core: &NetCore<MockDriver>, seq: u8, len: usize) -> PooledBuf {
  let mut buf = core.pool().alloc_class(SizeClass::K2);
  for slot in &mut buf.as_uninit()[..len] {
    slot.write(seq);
  }
  // SAFETY: the loop above initialized exactly the first `len` bytes, which never
  // exceeds the block capacity.
  unsafe { buf.set_len(len) };
  buf
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Both sockets bind an ephemeral loopback port.
  let sender = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let receiver = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let peer = receiver.local_addr()?;

  exec.block_on(async move {
    // One batch queues one datagram per block rented from the core pool, and the
    // whole queue goes out in a single system call.
    let mut batch = UdpSendBatch::new();
    for seq in 0..PKT_CNT {
      batch.push(payload_block(&core, seq as u8, PKT_LEN), peer)?;
    }
    let (res, _batch) = sender.send_batch(batch).await;
    assert_eq!(res?, PKT_CNT);

    // The receiver drains the burst with one batched receive, then reads the
    // metadata of every datagram it published.
    let mut burst = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP);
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

    // A coalesced send splits one buffer into fixed segments, and the receiver
    // reports one metadata entry per datagram the kernel delivered.
    let payload = payload_block(&core, 0xA5, GSO_LEN);
    let (res, _buf) = sender.send_gso(payload, peer, SEG_LEN).await;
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

## 設計背景

多路徑聚合的吞吐量取決於兩件事：一次喚醒能帶走多少資料報，以及一次系統呼叫能提交多少。逐封包非同步收發在熱突發下每封包都付出一次狀態機喚醒的成本，批次介面把 64 個資料報壓進一次系統呼叫，配合硬體分段（Linux 的 GSO、Windows 的 USO、macOS 的 `sendmsg_x`）與接收合併（GRO/URO/`recvmsg_x`），單次喚醒搬運的位元組數成倍上升。

批次容器因此按固定上限設計。`BATCH_CAP` 是編譯期常數，兩個容器的表長都不超過它，突發規模只在一處約束。傳送批次把酬載與目的位址放在兩張平行表裡，依索引取得位址，不需要在結構之間跳轉；接收批次給每個槽位配一條元資料，來源位址、酬載長度、卸載區段長度與 ECN 位元一次帶回。

接收槽直接來自核心內池的 2KB 檔位。1500 位元組的 MTU 加協定標頭正好落進一個區塊，池區塊在突發之間反覆回收，穩態下接收不產生堆積配置。槽位在裝入時清零，整塊容量因此都是已初始化位元組，非阻塞批次接收可以把裸切片交給核心而沒有未初始化讀取。

非阻塞與非同步共用同一批 handle，差別只在語意。`try_` 系列嚴格遵守“只有 `WouldBlock`/`EAGAIN` 才是 `None`”，reactor 遇到真實錯誤時不會被誤導成重試；非同步介面繼續承擔掛起與喚醒。呼叫方可以先排空再等待，把喚醒次數壓到與突發次數同階。

句柄是線性的。`bind`、`bind_with_cfg`、`bind_pool`、`from_std`、`from_unbound` 交出唯一所有者，`close` 與 `into_connected` 依值取走；析構經 `sock_drop` 在呼叫線程零分配同步釋放，顯式 `close().await` 才等待驅動異步關閉並返回錯誤，兩條路徑都不洩漏描述符。
