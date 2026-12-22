[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio の TCP レイヤー。[hio_net](https://docs.rs/hio_net) のソケット基盤の上に、線形ソケットビルダー、リスナー、接続済みストリーム、スプリット半部を提供し、バインド・接続・受信・送信を単一コアのイベントループに収める。

インターフェースは所有権で設計されている。設定メソッドはビルダーを消費して返し、`bind`、`listen`、`connect` はハンドルを値渡しで受け取り、スプリットした両半部は同一ディスクリプタを共有し、最後の半部がデストロイ時に接続をクローズする。これにより、同一ソケットが二重登録されることはなく、半部の間で原子カウントやロックも不要となる。

閉じ方には2つの経路がある。明示的な `close().await` はドライバの完了を待機してクローズエラーを返す一方、析構は `sock_drop` 経由でメインスレッド上ゼロ割り当てのままハンドルを同期解放し、イベントループをブロックしない。

## コア特徴

- 穴開け型のリユースバインド：`TcpSock` は `set_reuse_addr`、`set_reuse_port` でリユースオプションを設定し、`bind` がローカルアドレスを開いてバインド、`connect` がバインド済みハンドル上で直接接続を行う。ローカルポートは接続前後で不変。未バインド時、`connect` は候補アドレスごとに新ハンドルを順次開き、失敗した回は同期解放してから次へ進む。`connect_with` は最初のペイロードをハンドシェイクに伴わせて送出し、全失敗パスでバッファを返還する。
- デュアルモードリスニング：`TcpListener::bind_reused` はアドレスとポートのリユースを同時に有効化し、複数コアが同一アドレスにバインドでき、カーネルが新規接続を各キューへ振り分ける；`TcpListener::bind` はアドレスリユースのみを有効化し、再起動したサーバーが元のポートを直接取得するのに用いる。`accept_unbound` は未登録のハンドルを返し、`accept` は当該コアで引き継ぎ、`serve` はその場で逐次的に処理し、`serve_concurrent` は各接続に対して当該コアのタスクを 1 個派生する。`mesh` 機能を有効化すると、`serve_dispatch` は未バインドのハンドルを `SockCorePort` に渡し、配置ポリシーが最も負荷の少ないワーカーコアへ送る。
- コンパクトストリームと管理型受信：`TcpStream` はアイドル時にカーネルバッファを保持せず、ハンドル、共有ドライバーとプールの所有者、およびオプションの受信ウィンドウを 128 バイト未満の状態に収める。`recv_managed` はドライバープールからブロックを借り出し、`AsyncReadManaged::fill_buf` と `consume` はそのブロック上で直接読み取り、ウィンドウが空になると即座に返す。
- オンデマンドゼロコピー書き込み：`AsyncWriteRent::write` は常に通常の送信パスを辿る。`write_zc` はゼロコピーを明示的に選択し、ペイロードが `SEND_ZC_THRESHOLD`（4096 バイト）に達した時点でドライバのゼロコピー送信に委譲する。それ未満のペイロードは従来どおりカーネルへコピーし、小フレームに対するメモリ登録と完了コールバックのコストを回避する。
- 零原子デュアルハーフフルデプレックス：`split` は `ReadHalf` と `WriteHalf` を借用で貸し出し、アロケーションも参照カウント増加もしない；`into_split` はそれぞれ共有ガードを所有する 2 つの所有権半部を返し、読み書きが同時に進行でき、ハンドルは最後の半部がデストロイ時にクローズされる。`OwnedReadHalf::reunite` は同一ストリームの両半部を `TcpStream` に統合し、未消費の受信ウィンドウも引き継ぐ；クロスストリームペアリングには 2 つの半部を含む `ReuniteError` が返される。

## 機能ゲート

| 機能     | 状態   | 役割                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| デフォルトビルド | 機能なし | ローカルバインド、接続、リスニング、スプリットと送受信、[hio_mesh](https://docs.rs/hio_mesh) に非依存                          |
| `mesh`   | 非デフォルト | `TcpListener::serve_dispatch` と `TcpError::Mesh` を追加し、[hio_mesh](https://docs.rs/hio_mesh) の依存を導入 |

## モジュール構成

- `src/lib.rs`：モジュール宣言と crate ルートの再エクスポート。
- `src/error.rs`：`TcpError` の失敗分岐 `Net`、`Io`、`Closed`、`ManagedPending`、`Mesh`、および `std::io::Error` への変換。
- `src/sock.rs`：`TcpSock` ビルダーとバインド・接続フロー。
- `src/listener.rs`：`TcpListener`、`DEFAULT_BACKLOG` と 3 種の accept ループ。
- `src/stream.rs`：`TcpStream`、`SEND_ZC_THRESHOLD`、管理型受信ウィンドウと適応型送信。
- `src/split.rs`：`ReadHalf`、`WriteHalf`、`OwnedReadHalf`、`OwnedWriteHalf`、内部共有ガード、`ReuniteError`。
- `examples/tcp_echo.rs`：リユースリスニング、ホールパンチ風バインド、スプリット半部エコー、管理型読みの完全デモ。

## 使用例

以下の完全実行可能例は `examples/tcp_echo.rs` に対応する：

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

## デザイン背景

ディスクリプタは一度のみ登録できるという制約が、インターフェースの形を決定する。`TcpSock` の `bind` は自身を消費して返し、既にバインド済みの値を再度バインドすると `InvalidInput` が得られる；`listen` と `connect` はハンドルを値渡しで取り去り、呼び出し側は引き継ぎ後に引き続き使用できない。ホールパンチに必要な 3 ステップは、リユースオプション設定・ローカルアドレスバインド・対側接続に固定化される。

リスナーが同一アドレスにバインドすると、カーネルが新規接続を異なるキューへ振り分け、コア間分散によるデータ移動は一切発生しない。`accept_unbound` は未登録のハンドルを返すため、配置ポリシーはどのコアも引き継ぐ前にターゲットアドレスを把握できる；`serve_dispatch` はハンドルを直接ワーカーコアに渡し、受信コアで先に登録して移行する往復を省略する。

ストリームはカーネルバッファの確保を実際に必要になった時まで遅延する。マネージド受信はプールブロックで1回のリードを保持し、ウィンドウが消費されると即座に返還するため、アイドル接続はブロックを占有しない。通常のリードは引き続き呼び出し元バッファを借用する。ゼロコピー送信はメモリ登録と完了待機を要し、その固定オーバーヘッドが小ペイロードに対して割に合わないため、`write_zc` は `SEND_ZC_THRESHOLD` を基準にゼロコピーとコピーの切替を行う。`AsyncWriteRent::write` はこの切替に関与せず、常に通常送信を用いる。

分割は単一コア内でのみ発生する。借用側の半分は参照カウントを持たず、所有権側の半分は `Rc` で1つのガードを共有し、最後の半分が析構する際に同期解放される。読み・書きの方向はそれぞれ独立しているが、レディネス層では各方向につき待機者を1つしか保持しないため、2つのタスクが同時に同じ方向を待機することはできない。ガードは `sock_drop` 経由で呼び出し元スレッド上にてハンドルを同期解放し、タスクを割り当てず、エグゼクタに依存せず、リークもしない。
