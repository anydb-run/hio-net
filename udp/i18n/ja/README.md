[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio の UDP レイヤ。[hio_net](https://docs.rs/hio_net) のソケット基盤と [hio_trait](https://docs.rs/hio_trait) のデータグラムドライバ契約の上に、ポートプールバインド、接続済みソケット、64 パケットのバッチ送受信、分割・結合オフロードのチューニング、およびホットバースト下でコルーチン切換なしのノンブロッキング・ファストパスを提供する。

データグラムスタックには 2 つの速度がある。非同期インターフェースはタスクをサスペンドし、カーネルに進行があるまで待ってからウェイクアップする。`try_` シリーズはシステムコールを 1 回だけ発行し、ソケットが空なら即座に `None` を返す。同一のハンドルが両方を同時に提供するため、リアクタはまず数十個の `try_` を連発してキューを排空し、本当に空になった場合のみ非同期待機にフォールバックできる。

## 主な機能

- 連続ポートプール：`UdpSock::bind_pool` は `cnt` 個分の連続ポートをバインドする。ポート `P` を指定した場合は `P, P+1, …` の順にバインドする。ポートが 0 の場合はまず一時的なポートをバインドし、その後カーネルが割り当てたポートで残りのスロットを順次バインドするため、プール内のポートは常に連続する。ポートが枯渇した、あるいはいずれかのスロットのバインドに失敗した場合は、すでにバインドされているソケットをすべて同期的に解放し、記述子を残留させない。
- ハンドル引き継ぎとホールパンチング：`UdpSock::from_std` はバインド済みの標準ソケットを直接引き継ぎ、ディスクリプタを再オープンしない。ホールパンチング段階で選定されたポートとカーネル状態を原状で保持する。`from_unbound` は未レジストのハンドルを引き継ぐ。`connect` が既定のピアを固定し、`into_connected` は同一ハンドルを保持する `ConnectedUdp` を渡す。後者はピアアドレスを保存しており、以降の送受信ではアドレス引数を省略できる。
- システムコール 1 回のバッチ処理：`UdpSendBatch` は `BATCH_CAP`（64）を上限に、ペイロードと宛先アドレスをペアで保存する。`UdpRecvBatch` は各スロットに書き込み可能なバッファ 1 枚とメタデータ 1 条を用意する。両者はそれぞれ `UdpBatch` と `UdpBatchMut` の所有権契約を実装し、カーネルがペイロードを保持している間もバッチコンテナを安全に返せる。返されるカウント数はカーネルが受け付けたパケット数であり、キュー長より少なくてもよい。`drain_front` で送信済みプレフィックスを除去すれば残りの送信を続けられ、空キューのバッチ送信は `EmptyBatch` で拒否されドライバに下層伝達されない。
- プール化受信スロット：`UdpRecvBatch::from_net_pool` はカーネル内の `NetBufPool` から `SizeClass::K2`（2KB、エーサネットフレーム 1 個分＋プロトコルヘッダ）クラスのブロックを借用する。安定したバースト下ではプールブロックの回収のみで追加アロケーションが不要。各スロットは装入時に一度だけゼロクリアされるため、`try_recv_batch` は安全にブロック全体の容量をカーネルに渡せる。
- オフロードチューニング：`set_gro` で受信結合（GRO）をオン/オフし、`gso_max_seg` が 1 セグメントの最大ペイロードを報告する（1 は非サポートを示す）。`set_tos_ecn` は ECN ビットを乗せた TOS バイトを設定する。非対応プラットフォームはリクエストを受け入れても従来動作を維持するため、呼び出し側はプラットフォーム探査を不要とする。
- ノンブロッキング排空：`try_recv_from`、`try_send_to`、`try_recv_batch`、`try_send_batch`、`try_send_gso` は `WouldBlock` または `EAGAIN` の場合のみ `None` を返し、その他の結果（ハードエラー含む）はすべて `Some` に格納する。これによりリアクタはハードエラーを「一時的にデータなし」と誤認して再試行しない。`send_gso` と `try_send_gso` はセグメント長が 0 の場合 `InvalidSegSize` で拒否しバッファを返却する。1 回の `try_send_gso` は最大 `BATCH_CAP` セグメントまでカバーし、より長いバッファは返されたバイト数分だけ残して継続送信する。

## モジュール構成

- `src/lib.rs`：モジュール宣言と crate ルートのフラットな再エクスポート。
- `src/error.rs`：`UdpError` の失敗分岐 `Net`、`Io`、`Closed`、`ZeroPoolCnt`、`InvalidSegSize`、`EmptyBatch`、`BatchFull`、`PortOverflow`、および `std::io::Error` への変換。
- `src/batch.rs`：`BATCH_CAP`、`UdpSendBatch`、`UdpRecvBatch` および 2 つのバッチ所有権実装。
- `src/sock.rs`：`UdpSock`、`ConnectedUdp`、クローズガードおよび全送受信パス。
- `examples/udp_batch.rs`：64 パケットのバッチ送信、バッチ排空、分割送信の完全デモ。

## 使用例

以下、完全に実行可能な例は `examples/udp_batch.rs` に対応する：

```rust
//! Moves a burst of datagrams through one batched system call and drains the
//! replies through the non-blocking path.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, net::Ipv4Addr, rc::Rc};

use hio_buf::{PooledBuf, SizeClass};
use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{DriverCfg, IoBufMut};
use hio_udp::{BATCH_CAP, UdpRecvBatch, UdpSendBatch, UdpSock};

/// Datagrams one burst moves.
const PKT_CNT: usize = BATCH_CAP;

/// Payload length of one datagram.
const PKT_LEN: usize = 64;

/// Segment payload size of the coalesced send.
const SEG_LEN: u16 = 256;

/// Bytes the coalesced send carries, spread over several segments.
const GSO_LEN: usize = SEG_LEN as usize * 4;

/// Rents one 2 KB pool block holding `len` bytes of `seq`.
fn payload_block(core: &NetCore<MockDriver>, seq: u8, len: usize) -> PooledBuf {
  let mut buf = core.pool().alloc_class(SizeClass::K2);
  for slot in &mut buf.as_uninit()[..len] {
    slot.write(seq);
  }
  // SAFETY: the loop above initialized exactly the first `len` bytes, which never
  // exceeds the block capacity.
  unsafe { buf.set_len(len) };
  buf
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Both sockets bind an ephemeral loopback port.
  let sender = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let receiver = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let peer = receiver.local_addr()?;

  exec.block_on(async move {
    // One batch queues one datagram per block rented from the core pool, and the
    // whole queue goes out in a single system call.
    let mut batch = UdpSendBatch::new();
    for seq in 0..PKT_CNT {
      batch.push(payload_block(&core, seq as u8, PKT_LEN), peer)?;
    }
    let (res, _batch) = sender.send_batch(batch).await;
    assert_eq!(res?, PKT_CNT);

    // The receiver drains the burst with one batched receive, then reads the
    // metadata of every datagram it published.
    let mut burst = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP);
    let cnt = receiver
      .try_recv_batch(&mut burst)
      .expect("a queued burst never waits")
      .expect("batched receive");
    assert_eq!(cnt, PKT_CNT);
    for idx in 0..cnt {
      let (payload, meta) = burst.pkt(idx).expect("published datagram");
      assert_eq!(payload.len(), meta.len);
      assert_eq!(meta.addr, sender.local_addr()?);
    }

    // A coalesced send splits one buffer into fixed segments, and the receiver
    // reports one metadata entry per datagram the kernel delivered.
    let payload = payload_block(&core, 0xA5, GSO_LEN);
    let (res, _buf) = sender.send_gso(payload, peer, SEG_LEN).await;
    assert_eq!(res?, GSO_LEN);
    let mut got = 0;
    while got < GSO_LEN {
      match receiver.try_recv_batch(&mut burst) {
        Some(Ok(seg_cnt)) => {
          for idx in 0..seg_cnt {
            let (part, _meta) = burst.pkt(idx).expect("published datagram");
            got += part.len();
          }
        }
        Some(Err(err)) => return Err(err.into()),
        None => break,
      }
    }
    assert_eq!(got, GSO_LEN);

    sender.close().await?;
    receiver.close().await?;
    println!("moved {PKT_CNT} datagrams in one batch and drained {got} segmented bytes");
    Ok::<_, Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## 設計背景

マルチパス集積のスループットは 2 つの要素に依存する：1 回のウェイクアップで何本のデータグラムを持ち出せるか、および 1 回のシステムコールでどれだけコミットできるか。パケット単位の非同期送受信ではホットバースト下でパケットごとに状態機械ウェイクアップ 1 回のコストが発生する。バッチインターフェースは 64 のデータグラムを 1 回のシステムコールに圧縮し、ハードウェア分割（Linux の GSO、Windows の USO、macOS の `sendmsg_x`）と受信結合（GRO/URO/`recvmsg_x`）を組み合わせることで、ウェイクアップ 1 回あたりの搬送バイト数を倍数に向上させる。

バッチコンテナは固定上限で設計される。`BATCH_CAP` はコンパイル時定数であり、2 つのコンテナのテーブル長はこれを超えない。バースト規模は 1 箇所のみで制約する。送信バッチはペイロードと宛先アドレスを 2 つの並行テーブルに配置し、インデックスでアドレスを取得するため、構造間のジャンプが不要。受信バッチは各スロットにメタデータ 1 条を割り当て、送信元アドレス、ペイロード長、オフロードセグメント長、ECN ビットを 1 回で持ち帰る。

受信スロットはカーネルプールの 2KB クラスから直接取得する。1500 バイトの MTU にプロトコルヘッダを足してもちょうど 1 ブロックに収まり、プールブロックはバースト間を跨いで繰り返し回収されるため、定常状態で受信にヒープアロケーションが発生しない。スロットは装入時にゼロクリアされるため、ブロック全体が初期化済みバイトとなり、ノンブロッキング・バッチ受信は生スライスをカーネルに渡しても未初期化読み込みを心配しなくてよい。

ノンブロッキングと非同期は同一のハンドルを共用し、違いはセマンティックのみ。`try_` シリーズは「`WouldBlock`/`EAGAIN` のみ `None`」を厳格に守り、リアクタが実エラーに遭遇した際に誤って再試行へ誘導されない。非同期インターフェースはサスペンドとウェイクアップを引き続き担当する。呼び出し側はまず排空してから待機し、ウェイクアップ回数をバースト回数次に圧縮できる。

ハンドルは線形である。`bind`、`bind_with_cfg`、`bind_pool`、`from_std`、`from_unbound` が唯一的所有者を譲渡し、`close` と `into_connected` が値渡しで取得する。デストラクタは `sock_drop` 経由で呼び出しスレッド上アロケーションゼロで同期的に解放され、明示的な `close().await` のみドライバーの非同期クローズを待ってエラーを返す。どちらのパスでも記述子はリークしない。
