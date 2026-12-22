# hio_dns

hio の DNS 解決レイヤー。単一コアの非同期ランタイム内でドメイン名クエリを完結し、`getaddrinfo` といった同期ブロッキング呼び出しをスレッドプールのみに委ねることはなくなった。ソケットは [hio_net](https://docs.rs/hio_net) から、送受信ドライバー契約は [hio_trait](https://docs.rs/hio_trait) から提供する。

クエリパケットは固定のスタックバッファに書き込まれ、応答は元パケット上でパースされる。パース結果は TTL ごとにコア内でキャッシュされ、同名の並行クエリはネットワークパケットを一度だけ送信する。デュアルスタックのドメイン名は RFC 8305 に基づき `A` と `AAAA` を並行解決し、交互排列されたアドレスリストで接続レースを行う。

既定では UDP のみを使用する。`tcp` 機能を有効化すると `resolve_auto`、`connect_happy`、`connect_happy_with` が追加され、切り詰められた応答は自動的に TCP クエリに切り替わる。

## 性能評価

${ ./bench.md }

## コア機能

- ヒープなし結合のエンコード/デコード：`encode_query` は質問を 1232 バイトのスタック配列に書き込み、EDNS0 OPT レコードで 1232 バイトの UDP 負荷を宣言する；`decode_reply` はその場で応答を読み取り OPT をスキップする。圧縮ポインタは厳密に後方ジャンプのみを許可し、ジャンプ回数、ターゲット境界、名前長にそれぞれ上限を設けている。悪意ある循環ポインタには `PointerLoop` または `MalformedPkt` が返される。
- コンパクトな TTL キャッシュ：固定上限の doubly-linked LRU で、スロットは空きリンクリストから再利用され、キャッシュが上限に達した後は増加しない。各エントリは絶対期限時刻を記録し、1 Hz 回収フックが期限切れエントリを削除する。
- 進行中クエリマージ：同一 `(ドメイン名, 種別)` の並行クエリは一つの `Notify` を共有し、最初の呼び出し元のみがネットワークにアクセスし、残りの呼び出し元はウェイクアップ後に同一の結果を読み取る。リーダーがキャンセルされた際もタイムアウト結果が公開され、後続の呼び出し元は永久に停止しない。
- デュアルスタックレース：`AAAA` と `A` を同時にクエリする。`A` が先に成功した場合、`AAAA` に 50 ミリ秒の追いつき猶予を与える；`AAAA` が先に成功した場合、`A` はクエリを継続する。全 IPv6 試行が失敗した後、フォールバックに使えるのは IPv4 リストのみだからだ。片方の族が失敗または空の場合、もう片方の族は自身のクエリタイムアウトまで待機し、片方の失敗で早期に諦めることはない。コネクト時は IPv6、IPv4 を交互に並べ、250 ミリ秒間隔で試行を開始する；唯一の進行中試行が失敗した場合は即座に次のアドレスを開始し、最初に成功した接続は全敗れたタスクをキャンセルしてそのソケットを回収する。
- UDP と TCP の 2 つのパス：通常の応答は UDP を通し、ネームサーバーのソケットと受信バッファはサーバーごとに再利用する；`tcp` 機能を有効にし、ドライバーが `TcpDriver` を実装している場合、トランケーションフラグ付きの応答は自動的に 2 バイト長プレフィックスの TCP クエリに切り替わる。
- システム設定：`load_system_cfg` は Unix 環境で `/etc/resolv.conf` と `/etc/hosts` を読み込む；Windows 環境では `%SystemRoot%\System32\drivers\etc\hosts` を読み込み、常に `localhost` のループバックアドレスを補完する。ファイルが存在しない場合は `127.0.0.1:53` と空のホストテーブルにフォールバックし、サンドボックスおよび Miri 環境でも動作を一致させる。

## ファイル構成

- `src/codec.rs`：`QType`、`encode_query`、`decode_reply`、`DnsReply` と圧縮ポインタ防御。
- `src/conf.rs`：`DnsCfg`、`parse_resolv_conf`、`parse_host_file` と `load_system_cfg`。
- `src/cache.rs`：`DnsCache`、`QueryKey`、LRU スロットテーブルと進行中クエリマージ。
- `src/resolver/`：`Resolver` はホストテーブル、キャッシュ、UDP クエリ、TCP フォールバックを担当する；`mod.rs` が共有状態と単一クエリエントリポイント、`future.rs` が ready または pending の戻り型、`udp.rs` と `tcp.rs` がそれぞれ 2 つの送信パス。
- `src/eyeball.rs`：アドレスの交互配置、デュアルスタック解決レースと接続レース。
- `examples/dns_resolve.rs`：解決、アドレスの交互配置、レースの完全デモ。

## 使い方とインターフェース

以下の完全実行可能な例は `examples/dns_resolve.rs` に対応する：

```rust
//! デュアルスタックのドメイン名を解決し、得られたアドレスでレースを開始する。
//!
//! プログラムは決定論的なインメモリバックエンド上で動作する：1 つのタスクがネームサーバーを演じ、解決器はシミュレーション
//! ネットワーク経由で実データグラムを送受信し、実行器がシミュレーション時計を推進する。そのため印刷されるアドレス順序はどの
//! プラットフォームでも一致する。
//!
//! `--features tcp` を有効にすると、例は [`hio_dns::connect_happy`] 経由で解決
//! しコネクトする：まず TCP でトランケーションされた UDP 応答をリトライし、同じコネクトレースを適用する。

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

/// 例のコネクト用ポート。
const PORT: u16 = 8080;
/// 例のサーバーが各応答で返す TTL。
const TTL: u32 = 60;

/// 未バインドのストリームソケットを開き引き継ぐ。
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// ループバックの一時ポートにデータグラムソケットをバインドする。
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// 応答フラグワードを組み立て、オプションでトランケーションフラグを立てる。
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` の質問をエコーし、ループバックアドレスの答を 1 つ付帯する。
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // クエリ末尾の EDNS0 OPT は応答にエコーされない。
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

/// `A` には `127.0.0.1`、`AAAA` には `::1` を応答し、ループがドロップされるまで続ける。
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

## 解決インターフェース

`Resolver::resolve` はホストテーブル、TTL キャッシュ、進行中マージ、UDP クエリの順で値を取得し、要求タイプのアドレスリスト `AddrList`（`SmallVec<[IpAddr; 4]>`、通常の 1〜4 アドレスではヒープを占有しない）を返す。ドメイン名は一括小文字化され末尾のドットが除去される；IP リテラルは自身をそのまま返す。

`Resolver::resolve_one` は同一ホストテーブルの同期単一アドレスプローブ：名前が正規化済みかつテーブルエントリが要求族のアドレスを 1 つにのみマッピングしている場合、`IpAddr` を直接返し future を構築しない。単一アドレスで十分とわかっている呼び出し側に適する；その他の場合は `None` を返し、`resolve` がキャッシュとネットワークを継続して参照する。

`ResolveFuture` を返す。単一アドレスのホストテーブルヒットでは名前正規化をスキップし、単一アドレスのみを保持して初回ポーリング時に組み立てて返す。テーブル参照とこの組み立ては呼び出し側にインライン展開される；キャッシュまたはその他のホストテーブルヒットも同様に初回ポーリングで即座に結果を返す；実際にクエリを発行した場合のみ、ボックス化と伝送のコストを支払う。ネットワーク状態機械は trait object でボックス化され、将来型はその具体的型パラメータを保持しなくなる。

`Resolver::resolve_auto` は `tcp` 機能を有効にした場合に利用可能になる。まず同じ UDP パスを通り、トランケーションフラグを受信すると自動的に TCP クエリに切り替え、完全な結果を同じキャッシュに書き込む；カーネルが長すぎるデータグラムを自身のバッファに切り詰め、トランケーションフラグなしではあるが解析不能な応答も、同様に TCP に切り替える。

`connect_happy` も `Resolver::resolve_auto` 経由でデュアルスタックアドレスを解決するため、切り詰められた UDP 応答はまず TCP を経由して補完し、その後接続レースに入る。

`connect_happy_with` は同一フローの汎用形式であり、リゾルバ、ドメイン名、ポートに加えて `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` を受け取る。接続の確立方法は呼び出し側が決定し、勝者とそのアドレスを返す。`connect_happy` は `NetCore` で TCP ストリームを開いて引き継ぐ組み込み `dial` に過ぎない。

`Resolver<D, C = SystemClock>` のクロックは差し替え可能である。`Resolver::new` はシステムクロックとデフォルトキャッシュを使用する。`Resolver::with_cache` はカスタムクロックの `Rc<DnsCache<C>>` を受け取り、テストや既存結果の共有に便利である。`core`、`cfg`、`cache` はそれぞれネットワークコア、設定、キャッシュへの借用を返す。

## 符号化・復号化インターフェース

`QType` は `A`、`AAAA`、または `TXT` を表す。`encode_query` は呼び出し側の 1232 バイト配列に EDNS0 OPT 付き再帰クエリを書き込み長さを返す；`decode_reply` はトランザクション ID、レスポンスビット、圧縮ポインタを検証し、トランケーションフラグ、最小 TTL、アドレスレコードを抽出する。`decode_txt_li` は同一パケットの TXT レコードを解析する。

## 設定インターフェース

`DnsCfg` は DNS サーバーのリスト、ホストテーブル、1 回あたりのタイムアウト、およびリトライ回数を保持します。デフォルトのタイムアウトは 2 秒、リトライは 2 回です。`with_host_map` は `AddrList` に変換可能な任意の値を受け取ります。`HashMap<String, Vec<IpAddr>>` および `parse_host_file` の結果を直接渡すことができます。

`parse_resolv_conf` と `parse_host_file` は純粋なテキストパーサーで、ファイルシステムにアクセスしない。`load_system_cfg` はプラットフォームファイルを読み込み設定に埋め込む。ファイルが存在しない場合、ループバックサーバーと空ホストテーブルを維持する。

## キャッシュインターフェース

`DnsCache<C = SystemClock>` は `QueryKey` をキーとしてアドレスリストを保持する。`new` はシステムクロックを使用し、`with_clock` はカスタムクロックを受け取る。両者は既にコアコンテキストにいる場合、`enable_reclaim` を呼び出して 1 Hz のリクレームフックを登録する。フックは `hio_exec::WeakReclaim` 経由で弱参照を持ち、キャッシュの生存期間を延ばさず、`Drop` 時に登録を解除する。`insert` は秒単位の TTL で書き込み、`get` は読み取りつつ LRU 順序を更新し、`evict_expired` は失効エントリを即座に破棄する。`now_ns`、`len`、`is_empty` は監視用に用意されている。

## レースインターフェース

`interleave_addr_li` は IPv6・IPv4 を交互にターゲットアドレスリストを生成する。

`race_resolve` は 2 つのアドレスファミリーを並行して解決します。`A` が先に返答した場合、`AAAA` に 50 ミリ秒のキャッチアップ時間を与えます。`AAAA` が先に返答した場合、`A` は引き続き実行され、IPv4 のフォールバックリストを保持します。`tcp` 機能を有効にすると、UDP の切り詰め時に TCP クエリへ自動的にフォールバックする `race_resolve_auto` も利用できます。

`race_connect` は指定間隔で接続試行を 1 つずつ開始し、最初の成功結果が返された後残りのタスクをキャンセルする。

`connect_happy_with` は `tcp` 機能を有効化すると利用可能になる。リゾルブ、アドレスのインターリーブ、接続レースを単一の呼び出しに統合し、呼び出し側が `dial` を提供して、勝利した接続と対先アドレスを返す。`connect_happy` はその組み込み TCP バージョンであり、`D::Sock` を直接返す。

## 性能評価明細

${ ./bench/detail.md }
