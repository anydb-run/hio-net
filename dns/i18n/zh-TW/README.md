# hio_dns

hio 的 DNS 解析層。它在單核非同步執行環境中完成網域查詢，不再把 `getaddrinfo` 這種同步阻塞呼叫丟進執行緒池。套接字來自 [hio_net](https://docs.rs/hio_net)，收發驅動契約來自 [hio_trait](https://docs.rs/hio_trait)。

查詢封包寫入固定的堆疊緩衝區，回應在原封包上解析；解析結果依 TTL 快取於核心內，同名稱之並行查詢僅發送一次網路封包。雙棧網域依 RFC 8305 並行解析 `A` 與 `AAAA`，再以交錯的地址清單競速建連。

預設只走 UDP。開啟 `tcp` 特性後增加 `resolve_auto`、`connect_happy` 與 `connect_happy_with`，截斷回應自動改為 TCP 查詢。

## 效能評測

${ ./bench.md }

## 核心特點

- 無堆疊拼接的編解碼：`encode_query` 把問題寫入 1232 位元組堆棧陣列，並附帶 EDNS0 OPT 記錄聲明 1232 位元組 UDP 負載；`decode_reply` 原地讀取回應並跳過 OPT。壓縮指標只允許嚴格向後跳轉，跳轉次數、目標邊界與名稱長度都有上限，惡意循環指標會得到 `PointerLoop` 或 `MalformedPkt`。
- 緊湊 TTL 快取：固定上限的雙向鏈結 LRU，槽位自閒置鏈結串列重用，快取達上限後不再增長。每個項目記錄絕對過期時刻，1 Hz 回收鉤子會清除過期項目。
- 在途查詢合併：同一 `(網域, 類型)` 的並行查詢共享一個 `Notify`，只有第一個呼叫者存取網路，其餘呼叫者在喚醒後讀取同一結果。領跑者被取消時也會發布逾時結果，後續者不會永久掛起。
- 雙棧競賽：同時查詢 `AAAA` 與 `A`。`A` 先成功時 `AAAA` 獲得 50 毫秒追趕時間；`AAAA` 先成功時 `A` 繼續查詢，因為全部 IPv6 嘗試失敗後只有 IPv4 清單可回退。一族失敗或為空時另一族繼續等到自身查詢超時，不會因單族失敗提前放棄。建連時按 IPv6、IPv4 交替排序，以 250 毫秒間隔啟動嘗試；唯一在途嘗試失敗時立即啟動下一個位址，首個成功連線會取消全部落敗任務並回收其套接字。
- UDP 與 TCP 兩條路徑：普通回應走 UDP，名稱伺服器套接字與接收緩衝依伺服器重用；開啟 `tcp` 特性且驅動實作 `TcpDriver` 時，帶截斷標記的回應自動改為兩位元組長度前綴的 TCP 查詢。
- 系統設定：`load_system_cfg` 在 Unix 讀取 `/etc/resolv.conf` 與 `/etc/hosts`；在 Windows 讀取 `%SystemRoot%\System32\drivers\etc\hosts`，並始終補上 `localhost` 的迴環位址。檔案缺失時回落到 `127.0.0.1:53` 與空主機表，沙箱與 Miri 環境下行為保持一致。

## 檔案布局

- `src/codec.rs`：`QType`、`encode_query`、`decode_reply`、`DnsReply` 與壓縮指標防護。
- `src/conf.rs`：`DnsCfg`、`parse_resolv_conf`、`parse_host_file` 與 `load_system_cfg`。
- `src/cache.rs`：`DnsCache`、`QueryKey`、LRU 槽位表與在途查詢合併。
- `src/resolver/`：`Resolver`，負責主機表、快取、UDP 查詢與 TCP 回退；`mod.rs` 共享狀態與單一查詢入口，`future.rs` 就緒或未決的回傳型別，`udp.rs` 與 `tcp.rs` 分別為兩條傳輸路徑。
- `src/eyeball.rs`：地址交錯、雙棧解析競速與建連競速。
- `examples/dns_resolve.rs`：完整示範解析、地址交錯與競速。

## 使用與介面

以下完整可執行範例對應 `examples/dns_resolve.rs`：

```rust
//! 解析一個雙棧網域並對得到的位址發起競賽。
//!
//! 程式執行在確定性記憶體後端上：一個任務扮演名稱伺服器，解析器透過模擬
//! 網路收發真實資料報，執行器推進模擬時鐘。因此印出的位址順序在任何
//! 平台上都一致。
//!
//! 開啟 `--features tcp` 後，範例還會透過 [`hio_dns::connect_happy`] 解析
//! 並建連：它先用 TCP 重試被截斷的 UDP 應答，再套用同樣的建連競賽。

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  rc::Rc,
  time::Duration,
};

use hio_buf::{LocalBuf, LocalBufMut};
#[cfg(feature = "tcp")]
use hio_dns::connect_happy;
use hio_dns::{
  DnsCfg, EDNS_OPT_LEN, MAX_PKT_LEN, QType, Resolver, interleave_addr_li, race_connect,
};
use hio_exec::Executor;
use hio_mock::{MockDriver, MockSock};
use hio_net::{NetCore, SockOpt};
use hio_trait::{Domain, DriverCfg, IoResult, SockType, TcpDriver, UdpDriver};

/// 範例連線的埠號。
const PORT: u16 = 8080;
/// 範例伺服器端回傳的每條應答的 TTL。
const TTL: u32 = 60;

/// 開啟並接管一個未綁定的串流式套接字。
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// 在迴環臨時埠號上綁定一個資料報套接字。
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// 組建應答標記字，可選設定截斷標記。
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// 回顯 `query` 的問題，並附帶一條迴環位址答案。
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // 查詢末尾的 EDNS0 OPT 不會回顯到應答中。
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

/// 對 `A` 應答 `127.0.0.1`，對 `AAAA` 應答 `::1`，直到循環被丟棄。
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
    let ip = if qtype == QType::Aaaa.code() {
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
    .with_attempt_cnt(1);
  let resolver = Resolver::new(core.clone(), cfg);

  let listener = open_stream(&core)?;
  core
    .driver()
    .tcp_bind(&listener, SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)))?;
  core.driver().tcp_listen(&listener, 16)?;

  exec.block_on(async {
    let v4_li = resolver.resolve("example.com", QType::A).await?;
    let v6_li = resolver.resolve("example.com", QType::Aaaa).await?;
    println!("A    {v4_li:?}");
    println!("AAAA {v6_li:?}");

    let addr_li = interleave_addr_li(&v6_li, &v4_li, PORT);
    println!("race {addr_li:?}");
    let dial_core = core.clone();
    let sock = race_connect(addr_li, Duration::from_millis(250), move |addr| {
      let core = dial_core.clone();
      async move {
        let unbound =
          core.open_unbound(Domain::from_addr(addr), SockType::Stream, &SockOpt::new())?;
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

## 解析介面

`Resolver::resolve` 依主機表、TTL 快取、在途併合、UDP 查詢的順序取價，回傳請求型別的位址清單 `AddrList`（`SmallVec<[IpAddr; 4]>`，常規的一到四條位址不佔堆疊）。網域會統一轉為小寫並去掉末尾點；IP 常數直接回傳自身。

`Resolver::resolve_one` 是同一主機表的同步單位址偵測：名稱已正規化、且表項只映射一個請求族位址時直接回傳 `IpAddr`，不組建 future，適合已知只需要一個位址的呼叫端；其餘情況回傳 `None`，由 `resolve` 繼續查快取與網路。

它回傳 `ResolveFuture`：單位址主機表命中跳過名稱正規化，僅儲存單位址並在首次輪詢時組建回傳，查表與這次組建都內聯進呼叫端；快取或其餘主機表命中同樣在首次輪詢時直接給出結果；只有真正發起查詢才付出裝箱與傳輸開銷，且網路狀態機以 trait object 裝箱，未來型別不再攜帶它的具體型別參數。

`Resolver::resolve_auto` 在開啟 `tcp` 特性時可用。它先走同一條 UDP 路徑，收到截斷標記後自動改用 TCP 查詢，並把完整結果寫入同一個快取；核心把超長資料報裁到自身緩衝、因而不帶截斷標記卻無法解析的回應，同樣改走 TCP。

`connect_happy` 同樣經由 `Resolver::resolve_auto` 解析雙棧地址，因此截斷的 UDP 回應會先補走 TCP，再進入建連競速。

`connect_happy_with` 是同一流程的通用形式：除了解析器、域名與 port，還接受 `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`，由呼叫方決定如何建立連線，贏家連同其位址一起返回。`connect_happy` 只是用 `NetCore` 開啟並接管 TCP 流的內建 `dial`。

`Resolver<D, C = SystemClock>` 的時鐘可替換。`Resolver::new` 使用系統時鐘和預設快取；`Resolver::with_cache` 接受自訂時鐘的 `Rc<DnsCache<C>>`，便於測試或共享既有結果；`core`、`cfg` 與 `cache` 分別借用網路核心、配置與快取。

## 編解碼介面

`QType` 表示 `A`、`AAAA` 或 `TXT`。`encode_query` 在呼叫者的 1232 位元組陣列裡寫出一條帶 EDNS0 OPT 的遞迴查詢並回傳長度；`decode_reply` 校驗交易號、回應位元與壓縮指標，提取截斷標記、最小 TTL 與位址記錄。`decode_txt_li` 解析同一條報文的 TXT 記錄。

## 設定介面

`DnsCfg` 儲存名稱伺服器清單、主機表、單次逾時與重試輪數。預設逾時 2 秒，重試兩輪。`with_host_map` 接受任何能轉成 `AddrList` 的值，`HashMap<String, Vec<IpAddr>>` 與 `parse_host_file` 的結果皆可直接傳入。

`parse_resolv_conf` 與 `parse_host_file` 是純文字解析函式，不存取檔案系統。`load_system_cfg` 讀取平台檔案並填入設定；檔案不存在時保留環回伺服器與空主機表。

## 快取介面

`DnsCache<C = SystemClock>` 以 `QueryKey` 為鍵保存位址列表。`new` 使用系統時鐘，`with_clock` 接受自訂時鐘；兩者在已進入核心上下文時都會呼叫 `enable_reclaim` 註冊 1 Hz 回收掛鉤。掛鉤經 `hio_exec::WeakReclaim` 持有弱引用，不會延長快取壽命，`Drop` 時註銷。`insert` 按秒級 TTL 寫入，`get` 讀取並刷新 LRU 次序，`evict_expired` 立即清理過期條目；`now_ns`、`len` 與 `is_empty` 用於觀測。

## 競速介面

`interleave_addr_li` 依 IPv6、IPv4 交錯產生目標地址清單。

`race_resolve` 並行解析兩族地址。`A` 先到時 `AAAA` 獲得 50 毫秒追趕時間；`AAAA` 先到時 `A` 繼續執行，保留 IPv4 回退清單。開啟 `tcp` 特性後另提供 `race_resolve_auto`，在 UDP 截斷時自動回退至 TCP 查詢。

`race_connect` 依指定間隔逐個啟動連線嘗試，首個成功結果回傳後取消其餘任務。

`connect_happy_with` 在開啟 `tcp` 特性時可用，把解析、位址交錯與建立連線競速合成為一次呼叫，由呼叫方提供 `dial`，返回獲勝的連線與對端位址。`connect_happy` 是它的內建 TCP 版本，直接返回 `D::Sock`。

## 效能評測明細

${ ./bench/detail.md }
