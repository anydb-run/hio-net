# hio_net

hio 網路棧的公共基座。它把各傳輸後端共用的部分放在同一層：地址字面量的就地解析、按核延遲建立的緩衝區池、套接字選項建構器，以及尚未被任何核接管的線性套接字句柄。

介面圍繞單核事件迴圈設計。`NetCore<D>` 持有一個驅動與一個緩衝區池，`Unbound<D>` 表示已設定但未註冊的套接字，`ToSockAddr` 只解析數字位址，不做網域名稱查詢。

## 效能評測

${ ./bench.md }

## 核心特點

- 零分配位址解析：`ToSockAddr` 的 `to_sock_addr` 與 `first_sock_addr` 把文字就地解析為 `SocketAddr`，不做網域名稱解析。`SingleAddrIter` 把結果儲存在堆疊上的 `Option<SocketAddr>` 中，`size_hint`、`count` 與 `ExactSizeIterator::len` 都由這一個欄位推出。已實作 `str`、`String`、`SocketAddr`、`SocketAddrV4`、`SocketAddrV6`、`(IpAddr, u16)`、`(Ipv4Addr, u16)`、`(Ipv6Addr, u16)`、`([u8; 4], u16)`、`([u8; 16], u16)`、`(&str, u16)`、`(String, u16)`、`[SocketAddr; N]` 與 `&T`；文字非法回傳 `NetError::InvalidAddr`，來源為空回傳 `NetError::EmptyAddr`。
- 惰性緩衝區池：`NetBufPool<D>` 用兩個 `OnceCell` 分別儲存驅動託管池與本機 arena 池。`NetBufPool::new` 與 `NetCore::new` 只建立空槽位，不分配緩衝區；`driver_pool` 首次呼叫才向 `NetDriver::buf_pool_new` 申請，失敗不暫存，下一次呼叫重新嘗試；`local_pool` 首次呼叫才以 `BufPool::with_cfg` 建池。`alloc(size)` 選擇能容納 `size` 的最小 `SizeClass`，`alloc_class(class)` 直接取指定大小類。
- 1 Hz 回收鉤子：本機池在建立時若已進入 `hio_exec::CoreContext`，會透過 `hio_exec::try_register_reclaim` 註冊為 `ReclaimHook`，執行器的每秒回收 tick 隨後調用 `on_reclaim` 釋放閒置 arena。`is_reclaim_registered` 報告註冊結果；未進入上下文時池保持未註冊，可以在啟動迴圈之前先建池。`trim_idle_rss(now_ns)` 在池已存在時手動觸發同一回收流程，未被建立的池不會因此建立；`NetBufPool` 析構時註銷鉤子。
- 線性套接字句柄：`Unbound<D>` 包裝 `NetDriver::UnboundSock`，按值跨執行緒移動；`adopt` 消費句柄並在目標核調用 `NetDriver::sock_adopt`，同一描述子因此無法註冊兩次。`OwnedSock<D>` 是已註冊句柄的擁有者，把句柄儲存在 `ManuallyDrop` 中，析構時同步釋放，`close` 與 `into_parts` 則按值把句柄交給驅動的完成回呼或另一個包裝。`SockOpt` 是 `SockCfg` 的可複製建構器，提供 `with_reuse_addr`、`with_reuse_port`、`with_reuse_addr_port`、`with_nodelay`、`with_snd_buf`、`with_rcv_buf`、`with_buf_size` 與 `with_v6_only`；其中兩個批量設定方法直接複用 `SockCfg` 的實作。`NetCore<D>` 用兩個 `Rc` 共享驅動與池，`clone` 只增加引用計數。
- 低耦合與無執行緒同步：crate 除 `thiserror` 外只依賴 `hio_trait`、`hio_buf` 與 `hio_exec`，不依賴 `hio_sync`、`hio_dns` 或協定 crate。`NetBufPool` 用 `PhantomData<*mut ()>` 保持 `!Send + !Sync`，`NetCore<D>` 經由其中的 `Rc<NetBufPool<D>>` 繼承同一約束；跨執行緒只移動 `Unbound<D>` 的所有權。池內狀態由 `Rc`、`Cell` 與 `RefCell` 組織，沒有原子指令與鎖。

## 檔案佈局

- `src/lib.rs`：模組宣告、crate 級文件、全域 lint 約束與 crate 根重導出。
- `src/error.rs`：`NetError` 的失敗分支、`Result<T>` 別名與到 `std::io::Error` 的轉換。
- `src/addr.rs`：`ToSockAddr`、`SingleAddrIter` 與全部位址來源實作。
- `src/pool.rs`：`NetBufPool`、`NetBufPoolCfg`、`DEFAULT_DRIVER_BUF_CAP` 與 `DEFAULT_DRIVER_BUF_LEN`。
- `src/sock.rs`：`SockOpt`、`Unbound<D>`、`OwnedSock<D>` 與 `NetCore<D>`。
- `src/split.rs`：`SockDropGuard<D>`、通用 `ReuniteError<R, W>`，以及 `forward_half!`、`split_io!` 兩個巨集；TCP 與 UDS 的借用/所有權半部與讀寫 trait 實作由它們複用。
- `src/serve.rs`：`Acceptor`、`serve`、`serve_with`、`serve_concurrent` 與 `DEFAULT_BACKLOG`，TCP 與 UDS 監聽器共用。串列迴圈只在接受失敗時結束，處理器失敗只影響自己那條連線；`serve_with` 把每次處理器失敗交給回呼。
- `examples/net_base.rs`：位址解析、惰性緩衝區池與未綁定套接字的完整示範。

## 使用與介面

以下完整可執行範例對應 `examples/net_base.rs`：

```rust
//! 就地解析套接字位址，借用延遲建立的池緩衝區，並在單一核上接管線性未綁定套接字。

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// 解析文字與值來源，不接觸堆。
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // 文字字面量就地解析：不做 DNS 查詢，也不產生中間字串。IPv4 與 IPv6
  // 字面量共用同一入口。
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // 位址值加埠號已存在於記憶體中，元組來源只把它包裝成 `SocketAddr`。
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// 首次使用時建立兩個池，並接管一個未綁定套接字。
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` 包裝一個未初始化的池：兩個後備池都還不存在，因此建構核心
  // 不分配任何緩衝區儲存空間。
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // 首次本機借用才建立 arena 池。由於此時處於已進入的核心上下文，池還會註冊
  // 其 1 Hz 回收鉤子。
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` 選取能容納請求大小的最小大小類別。
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // 驅動託管的接收池由後端在首次借用時建立，此後快取；建立失敗的結果不會被快取。
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // 選項是可複製的建構器，包裝契約的 `SockCfg`。
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` 是線性句柄：接管會消費它並註冊到當前核，因此同一描述子無法被
  // 接管兩次。
  let sock = unbound.adopt(core.driver())?;
  println!("adopted socket: {sock:?}");
  Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
  parse_demo()?;
  core_demo()?;
  Ok(())
}
```

## 設計背景

標準庫的 `ToSocketAddrs` 把文字交給網域解析，可能分配、可能阻塞，並且把數值解析與名稱解析綁在同一路徑上。`hio_net` 只承擔數值位址：文字就地交給 `SocketAddr::parse`，網域字串留給上層的 `hio_dns`。`ToSockAddr` 用 trait 統一文字、`SocketAddr`、位址與埠號元組以及陣列等來源，協定程式碼無需區分調用方給的是哪一種；`SingleAddrIter` 讓單一結果也能以迭代器形式返回，而不必裝箱或分配 `Vec`。

緩衝區池的選擇取決於連線是否真的使用託管接收。只收發一般套接字的程式不需要驅動池，只做少量協定解析的程式也不需要大塊 arena。兩個 `OnceCell` 把建立時機推遲到第一次借用，`NetBufPool::new` 本身不產生堆分配，`NetCore::new` 只為共享句柄分配一個 `Rc`；`driver_pool` 的失敗結果不寫入槽位，避免一次瞬時錯誤讓池永久不可用。驅動池由後端按固定區塊數分配，本機池按大小類映射 arena，兩者用途不同，因此互不觸發。

arena 在流量突增時擴張，突增結束後閒置區塊仍佔用映射頁面。每個核已有執行器的回收 tick，池只需註冊為 `ReclaimHook`，不必自帶計時器或背景執行緒；一秒的粒度足以回收閒置記憶體，又不會讓回收本身成為負擔。回收掛在執行器而非池上：閒置判定有統一的時鐘來源，池本身不必持有計時器，也不必假設自己處於某個執行中的迴圈裡。

套接字描述元只能註冊一次，`Unbound` 用消費式 `adopt` 把這條約束寫進型別系統：句柄按值傳遞，接管後原值不再存在。池狀態屬於單核，`NetBufPool` 的 `!Send + !Sync` 把跨執行緒共享變成編譯錯誤；跨核只移動 `Unbound`，它所持有的原始句柄是 `Send`。這樣無需原子計數或鎖，正確性由所有權而非同步原語保證。

## 效能評測明細

${ ./bench/detail.md }
