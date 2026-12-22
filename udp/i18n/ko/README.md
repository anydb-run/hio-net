[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio의 UDP 계층입니다. [hio_net](https://docs.rs/hio_net)의 소켓 기반과 [hio_trait](https://docs.rs/hio_trait)의 데이터그램 구동 계약 위에 구축되어, 포트 풀 바인딩, 연결済み 소켓, 64패킷 배치 송수신, 세그먼테이션 및 병합 오프로드 튜닝, 그리고 핫 버스트 시 코루틴 전환 없는 비블로킹 패스트패스를 제공합니다.

데이터그램 스택에는 두 가지 속도가 있습니다. 비동기 인터페이스는 태스크를 일시중지한 뒤 커널에 진전이 있을 때 다시 활성화합니다. `try_` 시리즈는 시스템 호출을 한 번만 내보내고, 소켓에 데이터가 없으면 즉시 `None`을 반환합니다. 동일한 핸들이 이 둘을 동시에 제공하므로, 리액터는 `try_`를 수십 개 연속 발사해 큐를 비운 뒤, 실제로 비었을 때만 비동기 대기 상태로 폴백합니다.

## 핵심 특징

- 연속 포트 풀: `UdpSock::bind_pool` 은 `cnt`에 따라 연속된 포트를 바인딩한다. 포트 `P`를 지정하면 `P, P+1, …` 순서로 바인딩하고, 포트가 0이면 먼저 임시 포트 하나를 바인딩한 뒤 커널이 선택한 포트 번호로 후속 슬롯을 이어서 바인딩한다. 이 때문에 풀 내 포트는 항상 연속적이다. 포트가 모두 소진되거나 슬롯 중 하나에서 실패하면 이미 바인딩된 모든 소켓을 동기적으로 해제하여 디스크립터를 남기지 않는다.
- 핸들 인계 및 드릴홀: `UdpSock::from_std`는 이미 바인딩된 표준 소켓을 직접 인계하며 디스크립터를 재개하지 않습니다. 드릴홀 단계에서 선택된 포트와 커널 상태가 원상태로 보존됩니다. `from_unbound`는 아직 등록되지 않은 핸들을 인계합니다. `connect`는 기본 피어(상대 주소)를 고정하고, `into_connected`는 동일한 핸들을 보유하는 `ConnectedUdp`를 넘겨줍니다. 후자는 피어 주소를 저장하므로 이후 송수신 시 주소를 별도로 전달할 필요가 없습니다.
- 단일 시스템 호출 배치 처리: `UdpSendBatch`는 `BATCH_CAP`(64)을 상한으로 페이로드와 대상 주소를 쌍으로 저장하고, `UdpRecvBatch`는 각 슬롯에 writable 버퍼 하나와 메타데이터 하나를 준비합니다. 두 컨테이너는 각각 `UdpBatch`와 `UdpBatchMut`의 소유권 계약을 구현하며, 커널이 페이로드를 보유하는 동안에도 배치 컨테이너는 안전하게 반환할 수 있습니다. 반환되는 카운트는 커널이 수락한 패킷 수로 큐 길이보다 작을 수 있습니다. `drain_front`로 해당 전송済み 접두부를 제거한 뒤 나머지 부분을 계속 전송할 수 있으며, 빈 큐의 배치 송신은 `EmptyBatch`로 거부되고 드라이버로 하위 전달되지 않습니다.
- 풀된 수신 슬롯: `UdpRecvBatch::from_net_pool`은 커널 내 `NetBufPool`에서 `SizeClass::K2`(2KB, 이더넷 프레임 하나 + 프로토콜 헤더) 등급의 블록을 빌립니다. 안정적 버스트 시에는 풀 블록만 반복 회수되고 추가 할당이 일어나지 않습니다. 각 슬롯은 적재 시 한 번만 제로 초기화되므로, `try_recv_batch`는 블록 전체 용량을 커널에 안전하게 전달할 수 있습니다.
- 오프로드 튜닝: `set_gro`로 수신 병합을 토글하고, `gso_max_seg`로 단일 세그먼트 최대 페이로드를 보고합니다(1이면 미지원). `set_tos_ecn`은 ECN 비트를 포함하는 트래픽 클래스 바이트를 설정합니다. 미지원 플랫폼은 요청을 수락하되 기존 동작을 유지하므로, 호출부는 플랫폼 탐지가 불필요합니다.
- 비블로킹 드레인: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso`는 `WouldBlock` 또는 `EAGAIN`일 때만 엄격하게 `None`을 반환하며, 그 외 결과(하드 에러 포함)는 모두 `Some`에 포장됩니다. 리액터는 하드 에러를 "일시적 데이터 없음"으로 착각하여 재시도하지 않습니다. `send_gso`와 `try_send_gso`는 세그먼트 길이가 0이면 `InvalidSegSize`로 거부하고 버퍼를 반환합니다. 한 번의 `try_send_gso`는 최대 `BATCH_CAP`개 세그먼트를 커버하며, 더 긴 버퍼는 반환된 바이트 수만큼 연속 전송합니다.

## 모듈 구조

- `src/lib.rs`: 모듈 선언 및 crate 루트 플랫 재내보내기.
- `src/error.rs`: `UdpError`의 실패 변종 `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` 및 `std::io::Error`로의 변환.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` 및 두 배치 소유권 구현.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, 클로즈 가드 및 모든 송수신 경로.
- `examples/udp_batch.rs`: 64패킷 배치 송신, 배치 드레인, 세그먼트 송신의 완전한 데모.

## 사용 예

아래 완전하게 실행 가능한 예제는 `examples/udp_batch.rs`에 해당합니다:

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

## 설계 배경

멀티패스 어그리게이션의 스루풋은 두 가지에 좌우됩니다. 한 번의 wake로 얼마나 많은 데이터그램을 가져갈 수 있는지, 그리고 한 번의 시스템 호출로 얼마나 많은 것을 제출할 수 있는지입니다. 패킷별 비동기 송수신은 핫 버스트 시 패킷마다 상태머신 wake를 한 번씩 지불합니다. 배치 인터페이스는 64개 데이터그램을 한 번의 시스템 호출에 압축하여, 하드웨어 세그먼테이션(Linux GSO, Windows USO, macOS `sendmsg_x`) 및 수신 병합(GRO/URO/`recvmsg_x`)과 결합하면 wake당 수송 바이트 수가 여러 배로 증가합니다.

따라서 배치 컨테이너는 고정 상한 기준으로 설계됩니다. `BATCH_CAP`은 컴파일 시 상수이며, 두 컨테이너의 테이블 길이를 초과하지 않습니다. 버스트 규모는 한 곳에서만 제約됩니다. 송신 배치는 페이로드와 대상 주소를 두 개의 병렬 테이블에 저장하고 인덱스로 주소를 조회하므로 구조체 간 점프가 불필요합니다. 수신 배치는 각 슬롯에 메타데이터 하나를 배정하여 소스 주소, 페이로드 길이, 오프로드 세그먼트 길이, ECN 비트를 한 번에 가져옵니다.

수신 슬롯은 커널 내 풀의 2KB 등급에서 직접 제공됩니다. 1500바이트 MTU에 프로토콜 헤더를 더하면 정확히 하나의 블록에 들어맞습니다. 풀 블록은 버스트 사이를 오가며 반복 회수되므로 정상 상태에서는 수신 시 힙 할당이 발생하지 않습니다. 슬롯은 적재 시 제로 초기화되어 블록 전체 용량이 초기화済み 바이트이므로, 비블로킹 배치 수신은 raw 슬라이스를 커널에 전달할 때 초기화되지 않은 읽기가 발생하지 않습니다.

비블로킹과 비동기는 동일한 핸들 세트를 공유하며 차이는 의미론에만 있습니다. `try_` 시리즈는 "오직 `WouldBlock`/`EAGAIN`만 `None`"을 엄격히 준수하여 리액터가 실제 에러를 만나도 재시도로 오도되지 않습니다. 비동기 인터페이스는 여전히 일시중지와 활성화를 담당합니다. 호출부는 먼저 드레인한 후 대기하여 wake 횟수를 버스트 횟수와 같은 등급으로 낮출 수 있습니다.

핸들은 선형이다. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` 는 유일한 소유자를 넘기고, `close`와 `into_connected`는 값으로 소비한다. 소멸자는 `sock_drop`을 통해 호출 스레드에서 할당 없이 동기적으로 해제하며, 명시적으로 `close().await`를 호출해야만 드라이버의 비동기 닫기를 대기하고 에러를 반환한다. 두 경로 모두 디스크립터를 누출하지 않는다.
