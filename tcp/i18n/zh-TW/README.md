[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio 的 TCP 層。它在 [hio_net](https://docs.rs/hio_net) 的套接字基座之上提供線性套接字建構器、監聽器、已連接流與拆分半部，把綁定、連接、接收與發送收進單核事件迴圈。

介面按所有權設計：配置方法消費並返回建構器，`bind`、`listen`、`connect` 按值傳遞句柄，拆分出的兩個半部共享同一描述符並在最後一個半部析構時關閉連線。同一套接字因此不會被註冊兩次，半部之間也不需要原子計數或鎖。

關閉有兩條軌道：顯式 `close().await` 等待驅動完成並返回關閉錯誤，析構則經 `sock_drop` 在主執行緒零分配同步釋放句柄，不阻塞事件迴圈。

## 核心特點

- 打洞式重用綁定：`TcpSock` 用 `set_reuse_addr`、`set_reuse_port` 設定重用選項，`bind` 開啟並綁定本機位址，`connect` 在已綁定的句柄上直接連線，本機連接埠在連線前後保持不變。未綁定時，`connect` 按候選位址逐個開啟新句柄，失敗的那次先同步釋放再嘗試下一個；`connect_with` 讓首個負載隨握手帶出，並在所有失敗路徑上歸還緩衝區。
- 雙模監聽：`TcpListener::bind_reused` 同時啟用位址與埠重用，多個核心可以綁定同一位址，由核心將新連線分到各自的佇列；`TcpListener::bind` 只啟用位址重用，供重啟的伺服器直接取回原埠。`accept_unbound` 返回尚未註冊的句柄，`accept` 在本核接管，`serve` 原地串行處理，`serve_concurrent` 為每條連線派生一個本核任務。啟用 `mesh` 特性後，`serve_dispatch` 把未綁定的句柄交給 `SockCorePort`，由放置策略送往負載最輕的工作核心。
- 緊湊流與託管接收：`TcpStream` 在閒置時不持有核心緩衝區，句柄、共享的驅動與池擁有者以及一個可選接收視窗裝進不足 128 位元組的狀態。`recv_managed` 從驅動池租借區塊，`AsyncReadManaged::fill_buf` 與 `consume` 直接在該區塊上讀取，視窗讀空即歸還。
- 按需零拷贝寫：`AsyncWriteRent::write` 始終走普通發送路徑；`write_zc` 顯式選擇零拷贝，在負載達到 `SEND_ZC_THRESHOLD`（4096 位元組）時交給驅動的零拷贝發送，較小負載仍複製進核心，避免為小幀支付註冊與完成回呼的開銷。
- 零原子雙半全雙工：`split` 借出 `ReadHalf` 與 `WriteHalf`，不分配也不增加引用計數；`into_split` 交出兩個各自持有共享護衛的所有權半部，讀與寫可以同時進行，句柄在最後一個半部析構時關閉。`OwnedReadHalf::reunite` 把同一流的兩個半部合回 `TcpStream`，並帶走尚未消耗的接收視窗；跨流配對返回帶兩個半部的 `ReuniteError`。

## 特性門控

| 特性     | 狀態   | 作用                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| 預設建構 | 無特性 | 本地綁定、連接、監聽、拆分與收發，不依賴 [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | 非預設 | 增加 `TcpListener::serve_dispatch` 與 `TcpError::Mesh`，引入 [hio_mesh](https://docs.rs/hio_mesh) 依賴 |

## 模組結構

- `src/lib.rs`：模組宣告與 crate 根重新匯出。
- `src/error.rs`：`TcpError` 的失敗分支 `Net`、`Io`、`Closed`、`ManagedPending` 與 `Mesh`，以及到 `std::io::Error` 的轉換。
- `src/sock.rs`：`TcpSock` 建構器與綁定、連接流程。
- `src/listener.rs`：`TcpListener`、`DEFAULT_BACKLOG` 與三種接受迴圈。
- `src/stream.rs`：`TcpStream`、`SEND_ZC_THRESHOLD`、託管接收視窗與自適應發送。
- `src/split.rs`：`ReadHalf`、`WriteHalf`、`OwnedReadHalf`、`OwnedWriteHalf`、內部共享護衛與 `ReuniteError`。
- `examples/tcp_echo.rs`：重用監聽、穿洞式綁定、拆分半部回顯與託管讀取的完整示範。

## 使用範例

以下完整可運行範例對應 `examples/tcp_echo.rs`：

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

## 設計背景

描述符只能註冊一次，這個約束決定了介面的形狀。`TcpSock` 的 `bind` 消費並返回自身，已綁定的值再次綁定得到 `InvalidInput`；`listen` 與 `connect` 按值取走句柄，呼叫方無法在移交後繼續使用。穿洞所需的三步被固化為重用選項、綁定本機位址、連接對端。

監聽器綁定同一位址時，核心負責把新連線分發到不同佇列，跨核分擔不產生一次數據搬運。`accept_unbound` 返回尚未註冊的句柄，放置策略因此在任何核心接管之前就能看到目標位址；`serve_dispatch` 把句柄直接交給工作核心，省去先在接收核心註冊再遷移的往返。

串流把核心緩衝區推遲到真正需要時。託管接收用池區塊承載一次讀取，視窗消費完立即歸還，閒置連線不佔區塊；普通讀取繼續借用呼叫方緩衝區。零拷贝發送需要註冊記憶體並等待完成，固定開銷落在小負載上不划算，`write_zc` 因此按 `SEND_ZC_THRESHOLD` 在零拷贝與複製之間切換；`AsyncWriteRent::write` 不參與該切換，始終走普通發送。

拆分只發生在單核內。借用半部不持有引用計數；所有權半部用 `Rc` 共享一個守衛，最後一個半部析構時同步釋放。讀、寫方向各自獨立，但就緒層每個方向只保留一個等待者，兩個工作無法同時等待同一方向。守衛經 `sock_drop` 在呼叫執行緒上同步釋放句柄，不分配工作，不依賴執行器，也不會洩漏。
