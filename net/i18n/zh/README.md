# hio_net

hio 网络栈的公共基座。它把各传输后端共用的部分放在同一层：地址字面量的就地解析、按核惰性创建的缓冲区池、套接字选项构建器，以及尚未被任何核接管的线性套接字句柄。

接口围绕单核事件循环设计。`NetCore<D>` 持有一个驱动与一个缓冲区池，`Unbound<D>` 表示已配置但未注册的套接字，`ToSockAddr` 只解析数字地址，不做域名查询。

默认启用 `std`，仅用于 `NetError` 与 `std::io::Error` 的互转；关闭后以 `no_std + alloc` 构建。`ext` 特性由上层 facade 转发，用于打开扩展套接字选项。

## 性能评测

${ ./bench.md }

## 核心特点

- 零分配地址解析：`ToSockAddr` 的 `to_sock_addr` 与 `first_sock_addr` 把文本就地解析为 `SocketAddr`，不做域名解析。`SingleAddrIter` 把结果保存在栈上的 `Option<SocketAddr>` 中，`size_hint`、`count` 与 `ExactSizeIterator::len` 都由这一个字段推出。已实现 `str`、`String`、`SocketAddr`、`SocketAddrV4`、`SocketAddrV6`、`(IpAddr, u16)`、`(Ipv4Addr, u16)`、`(Ipv6Addr, u16)`、`([u8; 4], u16)`、`([u8; 16], u16)`、`(&str, u16)`、`(String, u16)`、`[SocketAddr; N]` 与 `&T`；文本非法返回 `NetError::InvalidAddr`，来源为空返回 `NetError::EmptyAddr`。
- 惰性缓冲区池：`NetBufPool<D>` 用两个 `OnceCell` 分别保存驱动托管池与本地 arena 池。`NetBufPool::new` 与 `NetCore::new` 只建立空槽位，不分配缓冲区；`driver_pool` 首次调用才向 `NetDriver::buf_pool_new` 申请，失败不缓存，下一次调用重新尝试；`local_pool` 首次调用才用 `BufPool::with_cfg` 建池。`alloc(size)` 选择能容纳 `size` 的最小 `SizeClass`，`alloc_class(class)` 直接取指定大小类。
- 1 Hz 回收钩子：本地池在创建时若已进入 `hio_exec::CoreContext`，会以 `hio_exec::WeakReclaim` 包装自身并注册为 `ReclaimHook`，执行器的每秒回收 tick 随后调用 `on_reclaim` 释放空闲 arena。弱引用不延长池寿命，池析构时钩子自然失效。`is_reclaim_registered` 报告注册结果；启动循环前先建池的调用方可在进入上下文后调用幂等的 `register_reclaim` 补注册，该调用不会创建池。`trim_idle_rss(now_ns)` 在池已存在时手工触发同一回收流程，未被创建的池不会因此创建；`NetBufPool` 析构时注销钩子。
- 线性套接字句柄：`Unbound<D>` 包装 `NetDriver::UnboundSock`，按值跨线程移动；`adopt` 消费句柄并在目标核调用 `NetDriver::sock_adopt`，同一描述符因此无法注册两次。`OwnedSock<D>` 是已注册句柄的拥有者，把句柄保存在 `ManuallyDrop` 中，析构时同步释放，`close` 与 `into_parts` 则按值把句柄交给驱动的完成回调或另一个包装。选项契约是 `hio_trait::SockCfg`，其可复制构建方法 `with_reuse_addr`、`with_reuse_port`、`with_reuse_addr_port`、`with_nodelay`、`with_snd_buf`、`with_rcv_buf`、`with_buf_size`、`with_v6_only` 与 `with_dont_frag` 都位于 trait crate。`NetCore<D>` 用两个 `Rc` 共享驱动与池，`clone` 只增加引用计数。
- 共享拆分流：`BorrowedHalf<D>` 借用 `NetCore` 与已注册句柄，不分配、不改引用计数；`OwnedHalf<D>` 持有 `SockDropGuard<D>` 的一份 `Rc`，最后一个半部释放时关闭句柄。`SockDropGuard` 提供 `split_pair`、`reunite_pair` 与 `release`，`OwnedHalf::reunite` 在配对失败时原样交还两半。`ReuniteError<R, W>` 保留两侧半部，`Reunited<D>` 返回 `core` 与 `sock`。TCP 与 UDS 在此之上定义各自的读写半部。
- 选项与卸载转发：`BorrowedHalf`、`OwnedHalf`、`SockDropGuard` 都实现 `AsDriverSock` 与 `AsKtlsFd`，把 `ktls_supported`、`ktls_raw_fd`、`install_ktls` 转发到已注册句柄，上层 kTLS 卸载因此不必感知拆分布局。
- 低耦合与无线程同步：crate 除 `thiserror` 外只依赖 `hio_trait`、`hio_buf` 与 `hio_exec`，不依赖 `hio_sync`、`hio_dns` 或协议/空闲批量 watch crate。`NetBufPool` 用 `PhantomData<*mut ()>` 保持 `!Send + !Sync`，`NetCore<D>` 经由其中的 `Rc<NetBufPool<D>>` 继承同一约束；跨线程只移动 `Unbound<D>` 的所有权。池内状态由 `Rc`、`Cell` 与 `RefCell` 组织，没有原子指令与锁；`hio_tcp::idle` 仅借由本层 `NetCore` 与 `OwnedSock` 拆解来批量停泊句柄。

## 文件布局

- `src/lib.rs`：模块声明、crate 级文档、全局 lint 约束与 crate 根重导出。
- `src/error.rs`：`NetError` 的失败分支、`Result<T>` 别名与到 `std::io::Error` 的转换。
- `src/addr.rs`：`ToSockAddr`、`SingleAddrIter` 与全部地址来源实现。
- `src/pool.rs`：`NetBufPool`、`NetBufPoolCfg`、`DEFAULT_DRIVER_BUF_CAP` 与 `DEFAULT_DRIVER_BUF_LEN`。
- `src/sock.rs`：`Unbound<D>`、`OwnedSock<D>` 与 `NetCore<D>`。
- `src/split.rs`：`SockDropGuard<D>`、`BorrowedHalf<D>`、`OwnedHalf<D>`、`Reunited<D>` 与通用 `ReuniteError<R, W>`，以及 `stream_halves!`（一次生成四个半部及其 `reunite` 与 trait 转发）、`forward_half!`、`read_half_impl!`、`read_vec_half_impl!`、`write_half_impl!`、`write_vec_half_impl!` 宏。
- `src/serve.rs`：`Acceptor`、`serve`、`serve_with`、`serve_concurrent` 与 `DEFAULT_BACKLOG`，TCP 与 UDS 监听器共用。串行循环只在接受失败时结束，处理器失败只影响自己那条连接；`serve_with` 把每次处理器失败交给回调。
- `examples/net_base.rs`：地址解析、惰性缓冲区池与未绑定套接字的完整演示。

## 使用与接口

以下完整可运行示例对应 `examples/net_base.rs`：

```rust
//! 就地解析套接字地址，借用惰性创建的池缓冲区，并在单个核上接管线性未绑定套接字。

#![expect(
  clippy::disallowed_macros,
  reason = "the example prints its result to stdout"
)]
use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockCfg, SockType};

/// 解析文本与值来源，不接触堆。
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // 文本字面量就地解析：不做 DNS 查询，也不产生中间字符串。IPv4 与 IPv6
  // 字面量共用同一入口。
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // 地址值加端口已存在于内存中，元组来源只把它包装成 `SocketAddr`。
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// 首次使用时创建两个池，并接管一个未绑定套接字。
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` 包装一个未初始化的池：两个后备池都还不存在，因此构造内核
  // 不分配任何缓冲区存储。
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // 首次本地借用才创建 arena 池。由于此时处于已进入的内核上下文，池还会注册
  // 其 1 Hz 回收钩子。
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // 本地池选取能容纳请求大小的最小大小类。
  let sized = core
    .pool()
    .local_pool()
    .alloc_for(3000)
    .expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // 驱动托管的接收池由后端在首次借用时创建，此后缓存；创建失败的结果不会被缓存。
  let pool = core.driver_pool()?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP.get()));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN.get() as usize);
  assert!(core.pool().is_driver_init());

  // 选项遵循契约的 `SockCfg` 构建器。
  let cfg = SockCfg::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &cfg)?;

  // `Unbound` 是线性句柄：接管会消费它并注册到当前核，因此同一描述符无法被
  // 接管两次。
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

## 设计背景

标准库的 `ToSocketAddrs` 把文本交给域名解析，可能分配、可能阻塞，并且把数值解析与名字解析绑在同一条路径上。`hio_net` 只承担数值地址：文本就地交给 `SocketAddr::parse`，域名字符串留给上层的 `hio_dns`。`ToSockAddr` 用 trait 统一文本、`SocketAddr`、地址与端口元组以及数组等来源，协议代码无需区分调用方给的是哪一种；`SingleAddrIter` 让单个结果也能以迭代器形式返回，而不必装箱或分配 `Vec`。

缓冲区池的选择取决于连接是否真的使用托管接收。只收发普通套接字的程序不需要驱动池，只做少量协议解析的程序也不需要大块 arena。两个 `OnceCell` 把创建时机推迟到第一次借用，`NetBufPool::new` 本身不产生堆分配，`NetCore::new` 只为共享句柄分配一个 `Rc`；`driver_pool` 的失败结果不写入槽位，避免一次瞬时错误让池永久不可用。驱动池由后端按固定块数分配，本地池按大小类映射 arena，两者用途不同，因此互不触发。

arena 在流量突发时扩张，突发结束后空闲块仍占着映射页。每个核已有执行器的回收 tick，池只需注册为 `ReclaimHook`，不必自带计时器或后台线程；一秒的粒度足以回收空闲内存，又不会让回收本身成为负担。回收挂在执行器而不是池上：空闲判定有统一的时钟来源，池本身不必持有计时器，也不必假设自己处于某个运行中的循环里。

套接字描述符只能注册一次，`Unbound` 用消费式 `adopt` 把这条约束写进类型系统：句柄按值传递，接管后原值不再存在。池状态属于单核，`NetBufPool` 的 `!Send + !Sync` 把跨线程共享变成编译错误；跨核只移动 `Unbound`，它持有的原始句柄是 `Send`。这样无需原子计数或锁，正确性由所有权而不是同步原语保证。

## 性能评测明细

${ ./bench/detail.md }
