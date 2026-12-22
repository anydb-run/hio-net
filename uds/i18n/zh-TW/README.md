[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio 的 Unix 域通訊端層。它在 [hio_trait](https://docs.rs/hio_trait) 的 `UdsDriver` 路徑介面之上提供已連接流、監聽器與讀寫半部，把本地 IPC、SSH Agent 這類同一台機器內的通信收進單核事件循環。

介面只認 `Path`，不暴露描述子類型、位址結構或平台常數；底層能力全部委託給驅動，crate 內沒有一行平台條件編譯，也不依賴 TCP、UDP、DNS、檔案或同步套件。

控制代碼按所有權管理：`connect`、`accept` 與 `accept_unbound` 交出已註冊或尚未註冊的控制代碼，`close().await` 等待驅動完成關閉並回傳錯誤，解構則經 `sock_drop` 在呼叫執行緒零配置同步釋放。拆分出的兩個半部共享同一個守衛，最後一個半部解構時才關閉連線，因此不需要原子計數或鎖。

## 核心特點

- 路徑繫結與陳舊路徑：`UnixListener::bind` 與 `bind_with_backlog` 只把路徑交給 `UdsDriver::uds_bind`。陳舊項目是否可回收由驅動判斷，本包從不盲目刪除檔案，因此不會覆蓋正在監聽的通訊端或無關檔案。
- 兩種接受循環：`accept_unbound` 返回尚未註冊的句柄，調用方可在本核接管，也可先交給放置策略；`accept` 在本核接管；`serve` 原地串行處理連接；`serve_concurrent` 為每條連接派生一個本核任務，慢處理器不會拖住接受循環。
- 借用與所有權拆分：`split` 借出 `ReadHalf` 與 `WriteHalf`，不分配、不增加引用計數；`into_split` 交出兩個各自持有共享守衛的所有權半部，讀與寫可以同時在兩個任務中進行，句柄在最後一個半部析構時關閉。`OwnedReadHalf::reunite` 把同一流的兩個半部合回 `UnixStream`，跨流配對返回帶兩個半部的 `ReuniteError`。
- 可選句柄傳遞：驅動實現 `UdsHandlePassDriver` 時，`send_with_handle` 與 `recv_with_handle` 在一次訊息中原子地收發原生描述子，用於把已開啟的檔案或通訊端交給同機程序。

## 模組結構

- `src/lib.rs`：模組宣告與 crate 根重新匯出。
- `src/error.rs`：`UdsError` 的失敗分支 `Net`、`Io`、`Closed`，以及到 `std::io::Error` 的轉換。
- `src/stream.rs`：`UnixStream`、連線與接管、關閉、控制代碼傳遞，以及解構時同步釋放控制代碼。
- `src/listener.rs`：`UnixListener`、`DEFAULT_BACKLOG` 與兩種接受循環。
- `src/split.rs`：`ReadHalf`、`WriteHalf`、`OwnedReadHalf`、`OwnedWriteHalf`、內部共享守衛與 `ReuniteError`。
- `examples/uds_agent.rs`：長度前綴幀的模擬 SSH Agent 請求回應示範。

## 使用範例

以下完整可執行範例對應 `examples/uds_agent.rs`，在確定性記憶體後端上運行，各平台表現一致：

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

## 設計背景

本地流沒有網路位址，只有一條路徑。把位址統一口成 `Path` 之後，調用方不需要知道描述子類型、`sockaddr_un` 的編碼方式或平台常數；繫結、監聽、接受與連接全部落在 `UdsDriver` 上，crate 內因此沒有平台條件編譯。

陳舊路徑的語義交給驅動，是因為只有驅動知道本平台的繫結失敗原因。macOS 與 Linux 可以先用一次探測連接區分「無人在聽」與「檔案仍在用」，Windows 的 `AF_UNIX` 規則又不同；`hio_uds` 若自行 `remove_file`，就可能刪掉正在監聽的路徑或無關檔案。

關閉是線性的。顯式 `close().await` 等待驅動完成並回傳錯誤；解構經 `sock_drop` 在呼叫執行緒零配置同步釋放控制代碼，不依賴執行器，兩條路徑都不會洩漏描述子。拆分只發生在單核心內：借用半部只是兩個共享參照；所有權半部用 `Rc` 共享一個守衛，最後一個半部解構時同步釋放。讀、寫方向各自獨立，但就緒層每個方向只保留一個等待者，兩個任務不能同時等待同一方向。
