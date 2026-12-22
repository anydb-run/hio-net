# hio_net

hioネットワークスタックの共通基盤。各トランスポートバックエンドが共有する部分を同一レイヤーに集約する：アドレスリテラルのインプレースパース、コアごとの遅延生成バッファプール、ソケットオプションビルダー、およびまだどのコアにも引き継がれていない線形ソケットハンドル。

インターフェースは単一コアのエベントループ围绕して設計されている。`NetCore<D>` は1つのドライバーと1つのバッファプールを持ち、`Unbound<D>` は設定済み但未登録のソケットを表現し、`ToSockAddr` は数値アドレスの解析のみを行い、ドメイン名ルックアップは行わない。

## パフォーマンス評価

${ ./bench.md }

## コアの特徴

- ゼロアロケーションアドレス解析：`ToSockAddr` の `to_sock_addr` と `first_sock_addr` はテキストをインプレースで `SocketAddr` に解析し、ドメイン名解析は行わない。`SingleAddrIter` は結果をスタック上の `Option<SocketAddr>` に保持し、`size_hint`、`count`、`ExactSizeIterator::len` はすべてこの1つのフィールドから導出される。`str`、`String`、`SocketAddr`、`SocketAddrV4`、`SocketAddrV6`、`(IpAddr, u16)`、`(Ipv4Addr, u16)`、`(Ipv6Addr, u16)`、`([u8; 4], u16)`、`([u8; 16], u16)`、`(&str, u16)`、`(String, u16)`、`[SocketAddr; N]` および `&T` に実装済み。テキストが不正な場合は `NetError::InvalidAddr`、ソースが空の場合は `NetError::EmptyAddr` を返す。
- 遅延バッファプール：`NetBufPool<D>` は2つの `OnceCell` を用いて、ドライバー管理プールとローカルアレーナプールをそれぞれ保持する。`NetBufPool::new` と `NetCore::new` は空のスロットのみを作成し、バッファは割り当てない。`driver_pool` は初回呼び出し時に `NetDriver::buf_pool_new` へ申請し、失敗時はキャッシュせず、次に呼び出し時に再試行する。`local_pool` は初回呼び出し時に `BufPool::with_cfg` でプールを作成する。`alloc(size)` は `size` に収まる最小の `SizeClass` を選択し、`alloc_class(class)` は指定したサイズクラスを直接取得する。
- 1 Hz 回収フック：ローカルプールが作成時にすでに `hio_exec::CoreContext` 内に入っている場合、`hio_exec::try_register_reclaim` 経由で `ReclaimHook` として登録され、エグゼキュータの毎秒回収 tick が `on_reclaim` を呼び出して空き arena を解放する。`is_reclaim_registered` が登録結果を報告する；コンテキスト内にいない場合、プールは未登録のまま残り、起動ループの前にプールを先行作成できる。`trim_idle_rss(now_ns)` はプールが既存の場合に手動で同一の回収フローをトリガーする；未作成のプールはこれにより作成されない；`NetBufPool` の破棄時にフックを解除する。
- 線形ソケットハンドル：`Unbound<D>` は `NetDriver::UnboundSock` をラップし、値としてスレッド間で移動可能；`adopt` はハンドルを消費し、ターゲットコアで `NetDriver::sock_adopt` を呼び出す、同一ディスクリプタはこれにより2回登録できない。`OwnedSock<D>` は登録済みハンドルの所有権者で、ハンドルを `ManuallyDrop` に保持し、破棄時に同期解放する；`close` と `into_parts` は値としてハンドルをドライバーの完了コールバックまたは別のラッパーに渡す。`SockOpt` は `SockCfg` のコピー可能なビルダーで、`with_reuse_addr`、`with_reuse_port`、`with_reuse_addr_port`、`with_nodelay`、`with_snd_buf`、`with_rcv_buf`、`with_buf_size` および `with_v6_only` を提供する；うち2つのバッチ設定メソッドは `SockCfg` の実装を直接再利用する。`NetCore<D>` は2つの `Rc` でドライバーとプールを共有し、`clone` は参照カウントのみを増加する。
- 低結合とスレッド同期なし：crate は `thiserror` を除き `hio_trait`、`hio_buf` および `hio_exec` にのみ依存し、`hio_sync`、`hio_dns` やプロトコル crate に依存しない。`NetBufPool` は `PhantomData<*mut ()>` で `!Send + !Sync` を維持し、`NetCore<D>` は内部の `Rc<NetBufPool<D>>` を経由して同一制約を継承する；スレッド間では `Unbound<D>` の所有権のみを移動する。プール内の状態は `Rc`、`Cell` および `RefCell` で構成され、アトミック命令やロックは使用しない。

## ファイル構成

- `src/lib.rs`：モジュール宣言、crate レベルのドキュメント、グローバル lint 制約、crate ルートの再エクスポート。
- `src/error.rs`：`NetError` の失敗分岐、`Result<T>` 別名、`std::io::Error` への変換。
- `src/addr.rs`：`ToSockAddr`、`SingleAddrIter` およびすべてのアドレスソースの実装。
- `src/pool.rs`：`NetBufPool`、`NetBufPoolCfg`、`DEFAULT_DRIVER_BUF_CAP` および `DEFAULT_DRIVER_BUF_LEN`。
- `src/sock.rs`：`SockOpt`、`Unbound<D>`、`OwnedSock<D>` および `NetCore<D>`。
- `src/split.rs`：`SockDropGuard<D>`、汎用的な `ReuniteError<R, W>`、および `forward_half!`、`split_io!` の2つのマクロ；TCP と UDS の借用/所有半部と読み書き trait の実装はこれらで共有される。
- `src/serve.rs`：`Acceptor`、`serve`、`serve_with`、`serve_concurrent` および `DEFAULT_BACKLOG`、TCP と UDS リスナーで共有。シリアルループは受け取り失敗時のみ終了し、ハンドラー失敗はその接続のみに影響する；`serve_with` は各ハンドラー失敗をコールバックに渡す。
- `examples/net_base.rs`：アドレス解析、遅延バッファプール、未バインドソケットの完全デモ。

## 使用とインターフェース

以下の完全実行可能サンプルは `examples/net_base.rs` に対応：

```rust
//! ソケットアドレスをインプレースパースし、遅延生成されたプールのバッファを借用し、単一コアで線形未バインドソケットを引き継ぐ。

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// テキストと値ソースをパースし、ヒープにアクセスしない。
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // テキストラテラルのインプレースパース：DNS クエリを行わず、中間文字列も生成しない。IPv4 と IPv6
  // リテラルは同一エントリポイントを使用。
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // アドレス値とポートがメモリに既に存在する場合、タプルソースはそれを `SocketAddr` にラップするのみ。
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// 初回使用時に2つのプールを作成し、未バインドソケットを引き継ぐ。
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` は初期化されていないプールをラップする：2つのフォールバックプールはまだ存在しないため、コアの構築
  // はバッファストレージを割り当てない。
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // 初回ローカル借用時に初めて arena プールが作成される。この時点で既にコアコンテキスト内に入っているため、プールは
  // その 1 Hz 回収フックも登録する。
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` はリクエストサイズを収容可能な最小サイズクラスを選択する。
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // ドライバー管理の受信プールはバックエンドが初回借用時に作成し、以降はキャッシュする；作成失敗の結果はキャッシュされない。
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // オプションはコピー可能なビルダーで、コントラクトの `SockCfg` をラップする。
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` は線形ハンドル：adopt はそれを消費し現在のコアに登録するため、同一ディスクリプタは
  // 2回 adopt できない。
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

標準ライブラリの `ToSocketAddrs` はテキストをドメイン名解決に渡すため、割り当てが発生し、ブロックする可能性があり、数値パースと名前解決を同一パスに結合してしまう。`hio_net` は数値アドレスのみを担当する：テキストはインプレースで `SocketAddr::parse` に渡され、ドメイン名文字列は上位の `hio_dns` に委ねられる。`ToSockAddr` は trait でテキスト、`SocketAddr`、アドレスとポートのタプル、および配列などのソースを統一し、プロトコルコードは呼び出し側がどの種類のソースを渡したかを区別する必要がない；`SingleAddrIter` は単一の結果もイテレータ形式で返すことを可能にし、装箱や `Vec` の割り当てを不要にする。

バッファプールの選択は接続が実際にホスト受信を使用するかに依存する。通常のソケットの送受信のみを行うプログラムはドライバープールを必要とせず、少量のプロトコル解析のみを行うプログラムも大規模アレーナを必要としない。2つの `OnceCell` が作成タイミングを初回借用まで遅延し、`NetBufPool::new` 自体はヒープ割り当てを発生せず、`NetCore::new` は共有ハンドルに1つの `Rc` を割り当てるのみ。`driver_pool` の失敗結果はスロットに書き込まれず、一過性のエラーでプールが永続的に不可用になることを防ぐ。ドライバープールはバックエンドが固定ブロック数で割り当て、ローカルプールはサイズクラスでアレーナをマップし、用途が異なるため互いにトリガーしない。

アレーナはトラフィックが急増時に拡張し、急増終了後も空闲ブロックがマップページを占有したままになる。各コアには既にエクゼキュータのリクルーム tick があり、プールは `ReclaimHook` として登録するだけで、独自のタイマーやバックグラウンドスレッドは不要。1秒の粒度で空闲メモリをリクルームする十分な解像度であり、リクルーム自体が負荷になることもない。リクルームはプールではなくエクゼキュータに掛ける：空闲判定に統一されたクロックソースがあり、プール自体はタイマーを持たず、特定の動作中のループ内にあると仮定する必要もない。

ソケットデスクリプタは1回のみ登録可能であり、`Unbound` は消費型 `adopt` でこの制約を型システムに書き込む：ハンドルは値で渡し、引き継ぎ後は元の値は存在しなくなる。プール状態は単一コアに属し、`NetBufPool` の `!Send + !Sync` がスレッド間共有をコンパイルエラーにする。コア間では `Unbound` のみ移動し、その保持する生ハンドルは `Send`。これでアトミックカウントやロックが不要であり、正確性は同期原語ではなく所有権で保証される。

## パフォーマンス評価明細

${ ./bench/detail.md }
