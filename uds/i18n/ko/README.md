[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio의 Unix 도메인 소켓 계층입니다. [hio_trait](https://docs.rs/hio_trait)의 `UdsDriver` 경로 인터페이스 위에 연결된 스트림, 리스너, 읽기/쓰기 반부를 제공하고, 로컬 IPC·SSH Agent와 같은 동일 머신 내 통신을 싱글코어 이벤트 루프에 통합합니다.

인터페이스는 `Path`만 인식하며, 디스크립터 유형·주소 구조·플랫폼 상수를 노출하지 않습니다. 저위 기능을 모두 드라이버에 위임하며, crate 내에는 플랫폼 조건 컴파일이 한 줄도 없고, TCP·UDP·DNS·파일·동기 패키지에 의존하지 않습니다.

핸들은 소유권에 따라 관리된다: `connect`, `accept`, `accept_unbound`는 등록되었거나 아직 등록되지 않은 핸들을 교부하며, `close().await`는 드라이버가 닫기를 완료할 때까지 대기한 뒤 에러를 반환하고, 디스트럭터는 `sock_drop`을 통해 호출 스택에서 무할당 동기 해제를 수행한다. 분할된 두 반부는 동일한 가드를 공유하며 마지막 반부가 소멸할 때 비로소 연결을 닫기 때문에 원자 카운터나 잠금이 필요하지 않다.

## 핵심 특징

- 경로 바인딩과 스태일 경로: `UnixListener::bind`와 `bind_with_backlog`는 경로를 `UdsDriver::uds_bind`에만 전달합니다. 스태일 엔트리를 수거할 수 있는지 여부는 드라이버가 판단하며, 이 패키지는 파일을 무작정 삭제하지 않으므로 감시 중인 소켓이나 무관한 파일을 덮어쓰지 않습니다.
- 두 가지 수용 루프: `accept_unbound`는 아직 등록되지 않은 핸들을 반환하며, 호출 대상은 현재 코어에서 인수하거나 먼저 배치 전략에 넘길 수 있습니다. `accept`는 현재 코어에서 인수합니다. `serve`는 제자리에서 연결을 직렬로 처리하고, `serve_concurrent`는 각 연결에 현재 코어 태스크를 파생하여 느린 프로세서가 수용 루프를 막지 않습니다.
- 빌로우와 소유권 분할: `split`은 `ReadHalf`와 `WriteHalf`를 빌로우로 내어주며, 메모리 할당 없이 참조 계수를 증가시키지 않습니다. `into_split`는 각기 공유 가드를 소유하는 두 개의 소유권 반부를 내어주어 읽기와 쓰기를 두 태스크에서 동시 수행할 수 있으며, 핸들은 마지막 반부가 소멸할 때 닫힙니다. `OwnedReadHalf::reunite`는 동일한 스트림의 두 반부를 `UnixStream`으로 복원하고, 다른 스트림의 반부를 페어링할 경우 두 반부를 포함한 `ReuniteError`를 반환합니다.
- 선택적 핸들 전달: 드라이버가 `UdsHandlePassDriver`를 구현하면, `send_with_handle`과 `recv_with_handle`은 단일 메시지에서 네이티브 디스크립터를 원자적으로 수발하여, 열린 파일이나 소켓을 동일 머신의 프로세스에 넘길 수 있습니다.

## 모듈 구조

- `src/lib.rs`: 모듈 선언 및 crate 루트 재수출.
- `src/error.rs`: `UdsError`의 실패 분기 `Net`·`Io`·`Closed`, 그리고 `std::io::Error`로의 변환.
- `src/stream.rs`: `UnixStream`, 연결 및 인계, 닫기, 핸들 전달, 그리고 소멸 시 핸들의 동기 해제.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` 및 두 가지 수용 루프.
- `src/split.rs`: `ReadHalf`·`WriteHalf`·`OwnedReadHalf`·`OwnedWriteHalf`, 내부 공유 가드 및 `ReuniteError`.
- `examples/uds_agent.rs`: 길이 접두사 프레임 기반 시뮬레이션 SSH Agent 요청-응답 데모.

## 사용 예제

아래는 `examples/uds_agent.rs`에 해당하는 완전 실행 가능한 예제로, 결정적 메모리 백엔드에서 동작하며 모든 플랫폼에서 동일한 결과를 보입니다:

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

## 설계 배경

로컬 스트림에는 네트워크 주소가 없고 경로 하나만 있습니다. 주소를 `Path`로 통일한 이후, 호출 대상은 디스크립터 유형·`sockaddr_un` 인코딩 방식·플랫폼 상수를 알 필요가 없습니다. 바인딩·감시·수용·연결은 모두 `UdsDriver`에 위임되며, 이 때문에 crate 내에는 플랫폼 조건 컴파일이 없습니다.

스태일 경로의 의미론을 드라이버에 위하는 이유는,本平台의 바인딩 실패 원인만이 드라이버에 알려져 있기 때문입니다. macOS와 Linux는 탐색용 연결 한 번으로 「수신 대기자가 없음」과 「파일 여전히 사용 중」을 구별할 수 있고, Windows의 `AF_UNIX` 규칙은 다릅니다. `hio_uds`가 스스로 `remove_file`를 호출하면 감시 중인 경로나 무관한 파일을 삭제할 수 있습니다.

닫기는 선형적이다. 명시적 `close().await`는 드라이버가 완료할 때까지 대기한 뒤 에러를 반환하며, 디스트럭터는 `sock_drop`을 통해 호출 스택에서 무할당 동기 해제로 핸들을 해제해 실행기에 의존하지 않고, 두 경로 모두 디스크립터가 누수되지 않는다. 분할은 단일 코어 내에서만 발생한다: 빌로된 반부는 단순히 두 개의 공유 참조일 뿐이며, 소유권 반부는 `Rc`로 하나의 가드를 공유하고 마지막 반부가 소멸할 때 동기 해제가 수행된다. 읽기/쓰기 방향은 각각 독립적이지만, 리디니스트층에서는 각 방향당 대기자를 한 명만 유지하므로 두 태스크가 동시에 같은 방향을 대기할 수 없다.
