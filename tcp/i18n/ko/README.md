[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio의 TCP 레이어. [hio_net](https://docs.rs/hio_net)의 소켓 기반 위에 선형 소켓 빌더, 리스너, 연결된 스트림 및 분할 하프를 제공하며 바인딩·연결·수신·전송을 단일 코어 이벤트 루프로 통합합니다.

인터페이스는 소유권 기반으로 설계되었습니다. 구성 메서드는 빌더를 소비하고 반환하며, `bind`·`listen`·`connect`는 핸들을 값으로 전달합니다. 분할된 두 하프는 동일한 설명자를 공유하고 마지막 하프가 해체될 때 연결을 닫습니다. 이로 인해 동일한 소켓이 두 번 등록되지 않으며, 하프 간에 원자 카운터나 잠금이 필요하지 않습니다.

닫기에는 두 가지 경로가 있다. 명시적 `close().await`는 드라이버가 완료할 때까지 대기한 뒤 닫기 오류를 반환하고, 소멸자는 `sock_drop`을 통해 메인 스레드에서 할당 없이 핸들을 동기적으로 해제하여 이벤트 루프를 차단하지 않는다.

## 핵심 특징

- 펀칭 방식 재사용 바인딩: `TcpSock`는 `set_reuse_addr`와 `set_reuse_port`로 재사용 옵션을 설정하고, `bind`는 로컬 주소를 열어서 바인딩하며, `connect`는 이미 바인딩된 핸들에서 바로 연결한다. 로컬 포트는 연결 전후로 변하지 않는다. 바인딩되지 않은 상태에서는 `connect`가 후보 주소를 차례로 새 핸들을 열어서 시도하고, 실패한 경우 먼저 동기적으로 해제한 뒤 다음을 시도한다. `connect_with`는 첫 페이로드를 핸드셰이크와 함께 외부로 내보내고, 모든 실패 경로에서 버퍼를 반환한다.
- 듀얼 모드 리스닝: `TcpListener::bind_reused`는 주소와 포트 재사용을 동시에 활성화하여 여러 코어가 동일한 주소를 바인딩할 수 있고, 커널이 새 연결을 각 큐에 배정합니다. `TcpListener::bind`는 주소 재사용만 활성화하여 재시작한 서버가 원 포트에 직접 재바인딩할 수 있게 합니다. `accept_unbound`는 미등록 핸들을 반환하고, `accept`는 현재 코어가 인수하며, `serve`는 해당 자리에서 직렬 처리를 수행하고, `serve_concurrent`는 각 연결마다 현재 코어 태스크를 파생합니다. `mesh` 기능이 활성화되면 `serve_dispatch`가 미바인딩 핸들을 `SockCorePort`에 전달하고, 배치 정책이 가장 부하가 적은 워크 코어로 보냅니다.
- 컴팩트 스트림 및 매니지드 수신: `TcpStream`은 유휴 시 커널 버퍼를 보유하지 않으며, 핸들·공유 드라이버·풀 소유자 및 선택적 수신 윈도우를 128바이트 미만 상태로 패키징합니다. `recv_managed`는 드라이버 풀에서 블록을 대여하고, `AsyncReadManaged::fill_buf`와 `consume`은 해당 블록에서 직접 읽으며, 윈도우가 비면 즉시 반환합니다.
- 필요 기반 제로카피 쓰기: `AsyncWriteRent::write`는 항상 일반 전송 경로를 따르고, `write_zc`는 제로카피를 명시적으로 선택하여 페이로드가 `SEND_ZC_THRESHOLD`(4096 바이트)에 도달하면 드라이버의 제로카피 전송에 위임한다. 더 작은 페이로드는 여전히 커널에 복사되므로, 작은 프레임에 대해 등록 및 완료 콜백 오버헤드를 피한다.
- 무원자 더블 하프 풀듀플렉스: `split`은 `ReadHalf`와 `WriteHalf`를 빌려 주며, 할당도 참조 카운터 증가도 하지 않습니다. `into_split`은 공유 가드를 각각 소유하는 두 소유권 하프를 전달하며, 읽기와 쓰기가 동시에 수행될 수 있고, 마지막 하프가 해체될 때 핸들이 닫힙니다. `OwnedReadHalf::reunite`는 동일 스트림의 두 하프를 `TcpStream`으로 복귀시키고, 아직 소비되지 않은 수신 윈도우를 함께 이동합니다. 크로스 스트림 페어링은 두 하프를 포함하는 `ReuniteError`를 반환합니다.

## 기능 게이팅

| 기능     | 상태   | 역할                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| 기본 빌드 | 기능 없음 | 로컬 바인딩·연결·리스닝·분할 및 송수신, [hio_mesh](https://docs.rs/hio_mesh) 의존성 없음                          |
| `mesh`   | 비기본 | `TcpListener::serve_dispatch`와 `TcpError::Mesh` 추가, [hio_mesh](https://docs.rs/hio_mesh) 의존성 도입 |

## 모듈 구조

- `src/lib.rs`: 모듈 선언 및 crate 루트 재수출.
- `src/error.rs`: `TcpError`의 실패 브랜치 `Net`·`Io`·`Closed`·`ManagedPending`·`Mesh` 및 `std::io::Error`로의 변환.
- `src/sock.rs`: `TcpSock` 빌더 및 바인딩·연결 플로우.
- `src/listener.rs`: `TcpListener`·`DEFAULT_BACKLOG` 및 세 가지 어셉트 루프.
- `src/stream.rs`: `TcpStream`·`SEND_ZC_THRESHOLD`·매니지드 수신 윈도우 및 적응형 전송.
- `src/split.rs`: `ReadHalf`·`WriteHalf`·`OwnedReadHalf`·`OwnedWriteHalf`·내부 공유 가드 및 `ReuniteError`.
- `examples/tcp_echo.rs`: 재사용 리스닝·재사용 바인딩·분할 하프 에코 및 매니지드 읽기의 완전한 데모.

## 사용 예시

다음 완전하게 실행 가능한 예시는 `examples/tcp_echo.rs`에 해당합니다:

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

## 설계 배경

설명자는 한 번만 등록할 수 있으며, 이 제약이 인터페이스의 형태를 결정합니다. `TcpSock`의 `bind`는 자신을 소비하여 반환하고, 이미 바인딩된 값이 다시 바인딩되면 `InvalidInput`을 반환합니다. `listen`과 `connect`는 핸들을 값으로 가져가고, 호출자는 이양 후 더 이상 사용할 수 없습니다. 재사용 바인딩에 필요한 세 단계는 재사용 옵션 설정·로컬 주소 바인딩·원격 단 연결로 고정됩니다.

리스너가 동일한 주소를 바인딩할 때, 커널이 새 연결을 서로 다른 큐에 배정하므로 코어 간 분담에 데이터 복사 한 번도 발생하지 않습니다. `accept_unbound`는 미등록 핸들을 반환하므로 배치 정책이 어떤 코어가 인수하기 전에 대상 주소를 확인할 수 있습니다. `serve_dispatch`는 핸들을 워크 코어로 직접 전달하여 수신 코어에서 먼저 등록하고 이관하는 왕복을 생략합니다.

스트림은 커널 버퍼를 실제로 필요할 때까기 지연한다. 관리형 수신은 풀 블록으로 한 번의 읽기를 처리하고, 윈도우가 소비되면 즉시 반환하며, 유휴 연결은 블록을 차지하지 않는다. 일반 읽기는 호출자 버퍼를 계속 빌려 쓴다. 제로카피 전송은 메모리 등록과 완료 대기를 필요로 하므로 고정 오버헤드가 작은 페이로드에는 비효율적이다. 따라서 `write_zc`는 `SEND_ZC_THRESHOLD` 기준으로 제로카피와 복사 간에 전환한다. `AsyncWriteRent::write`는 해당 전환에 참여하지 않고 항상 일반 전송을 따른다.

분할은 단일 코어 내에서만 일어난다. 빌려쓴 쪽은 참조 카운트를 보유하지 않으며, 소유권 쪽은 `Rc`로 가드를 공유하고 마지막 쪽이 소멸할 때 동기적으로 해제한다. 읽기·쓰기 방향은 각각 독립적이지만, 레디 계층에서는 각 방향에 대기자를 한 명만 유지하여 두 태스크가 동시에 같은 방향을 대기하지 못하도록 한다. 가드는 `sock_drop`을 통해 호출 스레드에서 핸들을 동기적으로 해제하며, 태스크를 할당하지 않고 실행기에 의존하지 않아 누수되지 않는다.
