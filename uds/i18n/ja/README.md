[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio の Unix ドメインソケット層。それは [hio_trait](https://docs.rs/hio_trait) の `UdsDriver` パスインターフェースの上に接続済みストリーム、リスナー、読み書きハーフを提供し、ローカル IPC や SSH Agent といった同一マシン内の通信を単一コアのイベントループに集約する。

インターフェースは `Path` のみを認識し、記述子の型、アドレス構造体やプラットフォーム定数を公開しない；下層の機能はすべてドライバに委譲され、crate 内にプラットフォーム条件コンパイルの一行もなく、TCP、UDP、DNS、ファイル、同期パッケージにも依存しない。

ハンドルは所有権に基づいて管理される。`connect`、`accept`、`accept_unbound` は登録済みまたは未登録のハンドルを返す。`close().await` はドライバーによるクローズ完了を待機し、エラーを返す。デストラクタは `sock_drop` 経由で呼び出しスレッド上でゼロ割り当ての同期的解放を行う。分割された2つの半部は同一のガードを共有し、最後の半部が破棄された時点で接続がクローズされるため、アトミックカウンタやロックは不要である。

## 主な特徴

- パスバインドと stale パス：`UnixListener::bind` と `bind_with_backlog` はパスを `UdsDriver::uds_bind` に渡すのみ。stale エントリの回収可否はドライバが判定し、本パッケージはファイルを盲目的に削除しないため、リスニング中のソケットや無関係なファイルを上書きすることはない。
- 2 種の accept ループ：`accept_unbound` は未登録のハンドルを返し、呼び出し側は現在の核で引き継ぐことも、まず配置ポリシーに渡すこともできる；`accept` は現在の核で引き継ぎ；`serve` はその場で接続を直列処理；`serve_concurrent` は各接続に現在の核のタスクを 1 つ派生するため、低速ハンドラが accept ループを詰まらせることはない。
- 借用と所有権の分割：`split` は `ReadHalf` と `WriteHalf` を借用で引き渡し、割当も参照カウント増も伴わない；`into_split` は共有ガードを各自が持つ 2 つの所有権ハーフを引き渡し、読み書きをそれぞれ異なるタスクで並行実行でき、ハンドルのクローズは最後のハーフが破棄されたときに行われる。`OwnedReadHalf::reunite` は同一ストリームの 2 ハーフを `UnixStream` に結合し、ストリーム横断のペアリングには 2 ハーフを伴う `ReuniteError` が返る。
- オプションのハンドル渡り：ドライバが `UdsHandlePassDriver` を実装すると、`send_with_handle` と `recv_with_handle` が 1 メッセージ内でネイティブ記述子の送受信をアトミックに行い、オープン済みのファイルやソケットを同一マシンのプロセスへ渡す用途に使う。

## モジュール構成

- `src/lib.rs`：モジュール宣言と crate ルートの再エクスポート。
- `src/error.rs`：`UdsError` の失敗分岐 `Net`、`Io`、`Closed`、および `std::io::Error` への変換。
- `src/stream.rs`：`UnixStream`、接続と引き継ぎ、クローズ、ハンドルの受け渡し、およびデストラクタでのハンドルの同期的解放。
- `src/listener.rs`：`UnixListener`、`DEFAULT_BACKLOG`、2 種の accept ループ。
- `src/split.rs`：`ReadHalf`、`WriteHalf`、`OwnedReadHalf`、`OwnedWriteHalf`、内部共有ガード、`ReuniteError`。
- `examples/uds_agent.rs`：長さ前置フレームによる模擬 SSH Agent の要求・応答デモ。

## 使用例

以下の完全実行可能な例は `examples/uds_agent.rs` に対応し、決定的なメモリバックエンド上で動作し、各プラットフォームで挙動は同一：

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

## デザイン背景

ローカルストリームにネットワークアドレスは存在せず、パスのみがある。アドレスを `Path` に統一したことで、呼び出し側は記述子の型、`sockaddr_un` のエンコーディングやプラットフォーム定数を知る必要がない；バインド、リスニング、accept、接続はすべて `UdsDriver` に落とし込まれ、crate 内にはプラットフォーム条件コンパイルが存在しない。

stale パスのセマンティクスをドライバに委譲するのは、プラットフォーム固有のバインド失敗理由をドライバだけが知っているため。macOS と Linux では先に探査接続で「誰も聞いていない」と「ファイルがまだ使用中」を区別できるが、Windows の `AF_UNIX` のルールは異なる；`hio_uds` が自分で `remove_file` を呼ぶと、リスニング中のパスや無関係なファイルを削除する可能性がある。

クローズは線形である。明示的な `close().await` はドライバーの完了を待ってエラーを返す。デストラクタは `sock_drop` 経由で呼び出しスレッド上でゼロ割り当ての同期的解放を行い、エグゼキュータに依存しない。どちらの経路でもディスクリプタのリークは起きない。分割は単一コア内でのみ発生する：借用半部は2つの共有参照に過ぎず、所有権半部は `Rc` で一つのガードを共有し、最後の半部が破棄されたときに同期的に解放される。読み・書き方向はそれぞれ独立しているが、レディネスレイヤでは各方向につき1つの待機者を保持するのみであり、2つのタスクが同時に同じ方向を待機することはできない。
