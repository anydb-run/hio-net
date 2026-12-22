# hio_dns

hio 的 DNS 解析层。它在单核异步运行时里完成域名查询，不再把 `getaddrinfo` 这种同步阻塞调用丢进线程池。套接字来自 [hio_net](https://docs.rs/hio_net)，收发驱动契约来自 [hio_trait](https://docs.rs/hio_trait)。

查询报文写入随套接字复用的池化发送窗口，响应在接收窗口上原地解析；解析结果按 TTL 缓存在核内，同名并发查询只发一次网络报文。双栈域名按 RFC 8305 并行解析 `A` 与 `AAAA`，再以交错的地址列表竞速建连。

默认只走 UDP。开启 `tcp` 特性后增加 `resolve_auto`、`connect_happy` 与 `connect_happy_with`，截断响应自动改为 TCP 查询。

## 性能评测

${ ./bench.md }

## 核心特点

- 零额外分配的编解码：`encode_query` 把问题写入槽位的池化发送窗口，并附带 EDNS0 OPT 记录声明 1232 字节 UDP 载荷；编码时逐个标签校验 63 字节上限与 255 字节名字总长，不合法即返回 `InvalidName`。`decode_reply` 原地读取响应并跳过 OPT。压缩指针只允许严格向后跳转，跳转次数、目标边界与名称长度都有上限，恶意循环指针统一得到 `MalformedPkt`。
- 紧凑 TTL 缓存：固定上限的双链 LRU，槽位从空闲链表复用，缓存到界后不再增长。每个条目记录绝对过期时刻，1 Hz 回收钩子会清掉过期条目。
- 在途查询合并：同一 `(域名, 类型)` 的并发查询共享一个 `Notify`，只有第一个调用者访问网络，其余调用者在唤醒后读取同一结果。领导者被取消时不发布结果，而是标记本次查询已放弃并唤醒等待者；等待者重新加入队列自行查询，重试超过 `ABANDON_RETRY_MAX` 次才返回超时，因此不会永久挂起。
- 双栈竞速：同时查询 `AAAA` 与 `A`。`A` 先成功时 `AAAA` 获得 50 毫秒追赶时间；`AAAA` 先成功时 `A` 继续查询，因为全部 IPv6 尝试失败后只有 IPv4 列表可回退。一族失败或为空时另一族继续等到自身查询超时，不会因单族失败提前放弃。建连时按 IPv6、IPv4 交替排序，以 250 毫秒间隔启动尝试；唯一在途尝试失败时立即启动下一个地址，首个成功连接会取消全部落败任务并回收其套接字。
- UDP 与 TCP 两条路径：普通响应走 UDP，套接字与接收缓冲按命名服务器复用。回收时仅在限定次数内确认接收队列为空才允许复用，读满次数或遇到接收错误就关闭套接字。开启 `tcp` 特性且驱动实现 `TcpDriver` 时，带截断标志的响应自动改为两字节长度前缀的 TCP 查询。
- 系统配置：`load_system_cfg` 在 Unix 读取 `/etc/resolv.conf` 与 `/etc/hosts`；在 Windows 读取 `%SystemRoot%\System32\drivers\etc\hosts`，并始终补上 `localhost` 的环回地址。文件缺失时回落到 `127.0.0.1:53` 与空主机表，沙箱与 Miri 环境下行为保持一致。

## 文件布局

- `src/codec.rs`：`AddrQType`、`encode_query`、`encode_txt_query`、`decode_reply`、`decode_txt_li`、`RCODE_NXDOMAIN`、`DnsReply` 与压缩指针防护。
- `src/conf.rs`：`DnsCfg`、`parse_resolv_conf`、`parse_host_file` 与 `load_system_cfg`。
- `src/cache.rs`：`DnsCache`、`QueryKey`、LRU 槽位表与在途查询合并。
- `src/resolver/`：`Resolver`，负责主机表、缓存、UDP 查询与 TCP 回退；`mod.rs` 共享状态与单一查询入口，`future.rs` 就绪或未决的返回类型，`udp.rs` 与 `tcp.rs` 分别为两条传输路径。
- `src/eyeball.rs`：地址交错、双栈解析竞速与建连竞速。
- `examples/dns_resolve.rs`：完整演示解析、地址交错与竞速。

## 使用与接口

以下完整可运行示例对应 `examples/dns_resolve.rs`：

```rust
//! 解析一个双栈域名并对得到的地址发起竞速。
//!
//! 程序运行在确定性内存后端上：一个任务扮演名称服务器，解析器通过模拟
//! 网络收发真实数据报，执行器推进模拟时钟。因此打印出的地址顺序在任何
//! 平台上都一致。
//!
//! 开启 `--features tcp` 后，示例还会通过 [`hio_dns::connect_happy`] 解析
//! 并建连：它先用 TCP 重试被截断的 UDP 应答，再套用同样的建连竞速。

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  num::NonZeroU8,
  rc::Rc,
  time::Duration,
};

use hio_buf::{LocalBuf, LocalBufMut};
#[cfg(feature = "tcp")]
use hio_dns::connect_happy;
use hio_dns::{
  DnsCfg, EDNS_OPT_LEN, MAX_PKT_LEN, AddrQType, Resolver, interleave_addr_li, race_connect,
};
use hio_exec::Executor;
use hio_mock::{MockDriver, MockSock};
use hio_net::NetCore;
use hio_trait::{Domain, DriverCfg, IoResult, SockCfg, SockType, TcpDriver, UdpDriver};

/// 示例连接的端口。
const PORT: u16 = 8080;
/// 示例服务端返回的每条应答的 TTL。
const TTL: u32 = 60;

/// 打开并接管一个未绑定的流式套接字。
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockCfg::new())?;
  unbound.adopt(core.driver())
}

/// 在回环临时端口上绑定一个数据报套接字。
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockCfg::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// 构造应答标志字，可选置位截断标志。
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// 回显 `query` 的问题，并附带一条回环地址答案。
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // 查询末尾的 EDNS0 OPT 不会回显到应答中。
  let question = &query[..query.len() - EDNS_OPT_LEN];
  let mut out = question.to_vec();
  out[2..4].copy_from_slice(&reply_flag(false, 0).to_be_bytes());
  out[6..8].copy_from_slice(&1u16.to_be_bytes());
  out[8..12].fill(0);
  let qtype_off = question.len() - 4;
  let qtype = u16::from_be_bytes([question[qtype_off], question[qtype_off + 1]]);
  out.extend_from_slice(&[0xC0, 0x0C]);
  out.extend_from_slice(&qtype.to_be_bytes());
  out.extend_from_slice(&1u16.to_be_bytes());
  out.extend_from_slice(&TTL.to_be_bytes());
  match ip {
    IpAddr::V4(v4) => {
      out.extend_from_slice(&4u16.to_be_bytes());
      out.extend_from_slice(&v4.octets());
    }
    IpAddr::V6(v6) => {
      out.extend_from_slice(&16u16.to_be_bytes());
      out.extend_from_slice(&v6.octets());
    }
  }
  out
}

/// 对 `A` 应答 `127.0.0.1`，对 `AAAA` 应答 `::1`，直到循环被丢弃。
async fn serve(driver: Rc<MockDriver>, sock: MockSock) {
  loop {
    let (res, buf) = driver
      .udp_recv_from(&sock, LocalBufMut::with_cap(MAX_PKT_LEN))
      .await;
    let Ok((n, src)) = res else {
      continue;
    };
    let query = &buf.as_slice()[..n];
    let qtype_off = query.len() - 4 - EDNS_OPT_LEN;
    let qtype = u16::from_be_bytes([query[qtype_off], query[qtype_off + 1]]);
    let ip = if qtype == AddrQType::Aaaa.code() {
      IpAddr::V6(Ipv6Addr::LOCALHOST)
    } else {
      IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let pkt = reply_pkt(query, ip);
    let _ = driver
      .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
      .await;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let (server, nameserver) = bind_udp(&core)?;
  let _server_task = exec.spawn(serve(Rc::clone(&driver), server));

  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(NonZeroU8::new(1).unwrap());
  let resolver = Resolver::new(core.clone(), cfg);

  let listener = open_stream(&core)?;
  core
    .driver()
    .tcp_bind(&listener, SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)))?;
  core.driver().tcp_listen(&listener, 16)?;

  exec.block_on(async {
    let v4_li = resolver.resolve("example.com", AddrQType::A).await?;
    let v6_li = resolver.resolve("example.com", AddrQType::Aaaa).await?;
    println!("A    {v4_li:?}");
    println!("AAAA {v6_li:?}");

    let addr_li = interleave_addr_li(&v6_li, &v4_li, PORT);
    println!("race {addr_li:?}");
    let dial_core = core.clone();
    let sock = race_connect(addr_li, Duration::from_millis(250), move |addr| {
      let core = dial_core.clone();
      async move {
        let unbound =
          core.open_unbound(Domain::from_addr(addr), SockType::Stream, &SockCfg::new())?;
        let sock = unbound.adopt(core.driver())?;
        core.driver().tcp_connect(&sock, addr).await?;
        Ok(sock)
      }
    })
    .await?;
    println!("connected {:?}", core.driver().tcp_peer_addr(&sock)?);
    drop(sock);

    #[cfg(feature = "tcp")]
    {
      let (sock, peer) = connect_happy(&resolver, "example.com", PORT).await?;
      println!("happy {peer:?}");
      drop(sock);
    }
    Ok::<(), Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## 解析接口

`Resolver::resolve` 按主机表、TTL 缓存、在途合并、UDP 查询的顺序取值，返回请求类型的地址列表 `AddrList`（`SmallVec<[IpAddr; 4]>`，常规的一到四条地址不占堆）。域名会统一转为小写并去掉末尾点；IP 字面量直接返回自身。

`Resolver::resolve_one` 是同一主机表的同步单地址探针：名称已规范化、且表项只映射一个请求族地址时直接返回 `IpAddr`，不构造 future，适合已知只需要一个地址的调用方；其余情况返回 `None`，由 `resolve` 继续查缓存与网络。

它返回 `ResolveFuture`：单地址主机表命中跳过名称规范化，仅保存单个地址并在首次轮询时组装返回，查表与这次组装都内联进调用方；缓存或其余主机表命中同样在首次轮询时直接给出结果；只有真正发起查询才付出装箱与传输开销，且网络状态机以 trait object 装箱，未来类型不再携带它的具体类型参数。

`Resolver::resolve_auto` 在开启 `tcp` 特性时可用。它先走同一条 UDP 路径，收到截断标志后自动改用 TCP 查询，并把完整结果写入同一个缓存；内核把超长数据报裁到自身缓冲、因而不带截断标志却无法解析的响应，同样改走 TCP。

`connect_happy` 同样经由 `Resolver::resolve_auto` 解析双栈地址，因此截断的 UDP 响应会先补走 TCP，再进入建连竞速。

`connect_happy_with` 是同一流程的通用形式：除了解析器、域名与端口，还接受 `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`，由调用方决定如何建连，赢家连同其地址一起返回。`connect_happy` 只是用 `NetCore` 打开并接管 TCP 流的内置 `dial`。

`Resolver<D, C = SystemClock>` 的时钟可替换。`Resolver::new` 使用系统时钟和默认缓存；`Resolver::with_cache` 接受自定义时钟的 `Rc<DnsCache<C>>`，便于测试或共享已有结果；`core`、`cfg` 与 `cache` 分别借用网络核心、配置和缓存。

## 编解码接口

`AddrQType` 表示 `A`、`AAAA` 或 `TXT`。`encode_query` 在调用者的 1232 字节数组里写出一条带 EDNS0 OPT 的递归查询并返回长度；主机名按点分标签编码，忽略单个结尾点，空标签、超过 63 字节的标签或线格式超过 255 字节的名字返回 `InvalidName`。`decode_reply` 校验事务号、响应位、唯一问题名称与查询主机是否一致及压缩指针，提取截断标志、响应码、答案 TTL、RFC 2308 负缓存 TTL 与地址记录。`decode_txt_li` 解析同一条报文的 TXT 记录。

## 配置接口

`DnsCfg` 保存名称服务器列表、主机表、单次超时与重试轮数。默认超时 2 秒，重试两轮。主机表以 `HostName` 为键：构造时统一规范化并丢弃 IP 字面量，因此查询与键的拼写不会再失配；`HostSlot` 保存条目及其单地址探针。`with_host_map` 接受任何可解引用为 `str` 的键与能转成 `AddrList` 的值，`HashMap<String, Vec<IpAddr>>` 与 `parse_host_file` 的结果都可直接传入。

`parse_resolv_conf` 与 `parse_host_file` 是纯文本解析函数，不访问文件系统。`load_system_cfg` 读取平台文件并填入配置；文件不存在时保留回环服务器与空主机表。

## 缓存接口

`DnsCache<C = SystemClock>` 以 `QueryKey` 为键保存答案。成功答案与否定答案共用同一套 LRU 与 TTL 上限：`NXDOMAIN` 或空 `NOERROR` 按 RFC 2308 的 SOA TTL 缓存，没有 SOA 的报文不缓存。`new` 使用系统时钟，`with_clock` 接受自定义时钟；两者在已进入核心上下文时都会调用 `enable_reclaim` 注册 1 Hz 回收钩子。钩子经 `hio_exec::WeakReclaim` 持有弱引用，不会延长缓存寿命，`Drop` 时注销。`insert` 按秒级 TTL 写入肯定答案，`get` 读取并刷新 LRU 次序，`evict_expired` 立即清理过期条目；`now_ns`、`len` 与 `is_empty` 用于观测。

## 竞速接口

`interleave_addr_li` 按 IPv6、IPv4 交替生成目标地址列表。

`race_resolve` 并行解析两族地址。`A` 先到时 `AAAA` 获得 50 毫秒追赶时间；`AAAA` 先到时 `A` 继续运行，保留 IPv4 回退列表。开启 `tcp` 特性后还提供 `race_resolve_auto`，在 UDP 截断时自动回退到 TCP 查询。

`race_connect` 按给定间隔逐个启动连接尝试，首个成功结果返回后取消其余任务。

`connect_happy_with` 在开启 `tcp` 特性时可用，把解析、地址交错与建连竞速合成为一次调用，由调用方提供 `dial`，返回获胜的连接与对端地址。`connect_happy` 是它的内置 TCP 版本，直接返回 `D::Sock`。

## 性能评测明细

${ ./bench/detail.md }
