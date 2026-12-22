# hio_net

hio 네트워크 스택의 공통 기반입니다. 각 전송 백엔드가 공유하는 부분을 동일한 계층에 배치합니다: 주소 리터럴의 인라인 해석, 코어별 게으르게 생성되는 버퍼 풀, 소켓 옵션 빌더, 그리고 아직 어떤 코어에도 인계되지 않은 선형 소켓 핸들.

인터페이스는 싱글코어 이벤트 루프를 중심으로 설계되었습니다. `NetCore<D>`는 드라이버 하나와 버퍼 풀 하나를 보유하며, `Unbound<D>`는 구성은 되었으나 등록되지 않은 소켓을 나타내고, `ToSockAddr`는 숫자 주소만 파싱하며 도메인 이름 조회를 수행하지 않습니다.

## 성능 평가

${ ./bench.md }

## 핵심 특징

- 제로 할당 주소 파싱: `ToSockAddr`의 `to_sock_addr`와 `first_sock_addr`는 텍스트를 인플레이스로 `SocketAddr`으로 파싱하며 도메인 이름을 해석하지 않습니다. `SingleAddrIter`는 결과를 스택 위의 `Option<SocketAddr>`에 저장하고, `size_hint`, `count`, `ExactSizeIterator::len` 모두 이 한 필드에서 유도됩니다. 구현된 소스: `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]`, `&T`; 텍스트가 불법이면 `NetError::InvalidAddr`를 반환하고, 소스가 비어 있으면 `NetError::EmptyAddr`를 반환합니다.
- 지연 버퍼 풀: `NetBufPool<D>`는 두 개의 `OnceCell`을 사용해 각각 드라이버 관리 풀과 로컬 아레나 풀을 저장합니다. `NetBufPool::new`와 `NetCore::new`는 빈 슬롯만 생성하고 버퍼를 할당하지 않습니다; `driver_pool`는 최초 호출 시 `NetDriver::buf_pool_new`에 요청하며, 실패 시 캐시하지 않고 다음 호출 시 다시 시도합니다; `local_pool`는 최초 호출 시 `BufPool::with_cfg`로 풀을 생성합니다. `alloc(size)`는 `size`를容纳할 수 있는 최소 `SizeClass`를 선택하고, `alloc_class(class)`는 지정된 크기 클래스를 직접 가져옵니다.
- 1 Hz 리클레임 훅: 로컬 풀 생성 시 이미 `hio_exec::CoreContext`에 진입했다면 `hio_exec::try_register_reclaim`를 통해 `ReclaimHook`으로 등록되며, 실행자의 초당 리클레임 틱이 이후 `on_reclaim`를 호출하여 유휴 아레나를 해제합니다. `is_reclaim_registered`가 등록 결과를 보고하며, 컨텍스트에 진입하지 않은 경우 풀은 미등록 상태로 유지되어 시작 루프 전에 먼저 풀을 생성할 수 있습니다. `trim_idle_rss(now_ns)`는 풀이 이미 존재할 때 동일한 리클레임 프로세스를 수동으로 트리거하며, 생성되지 않은 풀은 이 때문에 생성되지 않습니다. `NetBufPool` 해체 시 훅이 등록 해제됩니다.
- 선형 소켓 핸들: `Unbound<D>`는 `NetDriver::UnboundSock`을 랩핑하며 값 단위로 스레드 간 이동됩니다. `adopt`는 핸들을 소모하고 대상 코어에서 `NetDriver::sock_adopt`를 호출하므로, 동일한 디스크립터는 두 번 등록될 수 없습니다. `OwnedSock<D>`는 등록된 핸들의 소유자로, 핸들을 `ManuallyDrop`에 보관하고 해체 시 동기적으로 해제하며, `close`와 `into_parts`는 값 단위로 핸들을 드라이버의 완료 콜백 또는 다른 랩퍼에 전달합니다. `SockOpt`는 `SockCfg`의 복사 가능한 빌더로, `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size`, `with_v6_only`를 제공합니다. 이 중 두 개의 배치 설정 메서드는 `SockCfg`의 구현을 직접 재사용합니다. `NetCore<D>`는 두 개의 `Rc`로 드라이버와 풀을 공유하며, `clone`은 레퍼런스 카운트만 증가시킵니다.
- 낮은 결합도와 무 스레드 동기화: 크레이트는 `thiserror`를 제외하고 `hio_trait`, `hio_buf`, `hio_exec`에만 의존하며, `hio_sync`, `hio_dns` 또는 프로토콜 크레이트에는 의존하지 않습니다. `NetBufPool`은 `PhantomData<*mut ()>`을 사용하여 `!Send + !Sync`를 유지하고, `NetCore<D>`는 그 안의 `Rc<NetBufPool<D>>`를 통해 동일한 제약을 상속합니다. 스레드 간에는 `Unbound<D>`의 소유권만 이동됩니다. 풀 내 상태는 `Rc`, `Cell`, `RefCell`로 구성되며, 원자 명령과 잠금이 없습니다.

## 파일 레이아웃

- `src/lib.rs`: 모듈 선언, crate 레벨 문서, 전역 lint 제약사항 및 crate 루트 재수출.
- `src/error.rs`: `NetError`의 실패 변종, `Result<T>` 별칭 및 `std::io::Error`로의 변환.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` 및 모든 주소 소스 구현.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` 및 `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>`, `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, 범용 `ReuniteError<R, W>` 및 `forward_half!`, `split_io!` 매크로 2개. TCP와 UDS의 차용/소유권 반분과 읽기/쓰기 트레이트 구현이 이를 재사용합니다.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent`, `DEFAULT_BACKLOG`. TCP와 UDS 리스너가 공유합니다. 직렬 루프는 수락 실패 시에만 종료되며, 프로세서 실패는 해당 연결에만 영향을 미칩니다. `serve_with`는 각 프로세서 실패를 콜백에 전달합니다.
- `examples/net_base.rs`: 주소 파싱, 지연 버퍼 풀 및 미바인드 소켓에 대한 완전한 데모.

## 사용 및 인터페이스

다음 완전한 실행 가능 예제는 `examples/net_base.rs`에 해당합니다:

```rust
//! 소켓 주소를 인라인으로 해석하고, 게으르게 생성된 풀 버퍼를 차용하며, 단일 코어에서 선형 미바인딩 소켓을 인계합니다.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// 텍스트와 값 소스를 해석하며 힙에 접근하지 않습니다.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // 텍스트 리터럴 인라인 해석: DNS 쿼리를 수행하지 않고 중간 문자열을 생성하지 않습니다. IPv4와 IPv6
  // 리터럴은 동일한 진입점을 공유합니다.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // 주소 값과 포트가 이미 메모리에 존재하는 경우, 튜플 소스는 이를 `SocketAddr`로만 포장합니다.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// 최초 사용 시 두 개의 풀을 생성하고, 미바인딩 소켓 하나를 인계합니다.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new`는 초기화되지 않은 풀을 포장합니다: 두 개의 백업 풀이 모두 존재하지 않으므로, 커널 구성 시
  // 버퍼 스토리지를 할당하지 않습니다.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // 첫 번째 로컬 차용 시에야 아레나 풀이 생성됩니다. 이 시점에 이미 진입한 커널 컨텍스트에 있으므로, 풀은 또한
  // 1 Hz 리클레임 훅을 등록합니다.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc`는 요청 크기를 담을 수 있는 가장 작은 크기 클래스를 선택합니다.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // 드라이버가 관리하는 수신 풀은 백엔드가 최초 차용 시 생성한 후 캐시되며, 생성 실패 결과는 캐시되지 않습니다.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // 옵션은 복사 가능한 빌더로, 계약의 `SockCfg`를 포장합니다.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound`는 선형 핸들입니다: 인계 시 소모되어 현재 코어에 등록되므로, 동일한 디스크립터는
  // 두 번 인계될 수 없습니다.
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

## 설계 배경

표준 라이브러리의 `ToSocketAddrs`는 텍스트를 도메인 이름 해석에 위임하며, 할당이 일어날 수도 있고 블로킹될 수도 있으며, 수치 해석과 이름 해석을 동일한 경로에 묶어둡니다. `hio_net`는 수치 주소만 담당합니다: 텍스트는 인라인으로 `SocketAddr::parse`에 전달되고, 도메인 이름 문자열은 상층의 `hio_dns`에 위임됩니다. `ToSockAddr`는 트레이트로 텍스트, `SocketAddr`, 주소와 포트 튜플, 배열 등 다양한 소스를 통일하므로, 프로토콜 코드는 호출자가 어떤 타입을 전달하는지 구분할 필요가 없습니다. `SingleAddrIter`는 단일 결과도 반복자 형태로 반환할 수 있게 하여, 박싱이나 `Vec` 할당이 필요 없도록 합니다.

버퍼 풀의 선택은 연결이 실제로 관리형 수신 여부를 사용하느냐에 달려 있습니다. 일반 소켓만 송수신하는 프로그램은 드라이버 풀이 필요 없으며, 소량의 프로토콜 파싱만 하는 프로그램도 대규모 아레나가 필요 없습니다. 두 개의 `OnceCell`은 생성 시점을 첫 번째 빌까지 지연시키고, `NetBufPool::new` 자체는 힙 할당을 발생시키지 않으며, `NetCore::new`는 공유 핸들을 위한 `Rc` 하나만 할당합니다; `driver_pool`의 실패 결과는 슬롯에 기록되지 않아 일시적 오류 한 번으로 풀이 영구적으로 사용할 수 없게 되는 것을 방지합니다. 드라이버 풀은 백엔드가 고정 블록 수로 할당하고, 로컬 풀은 크기 클래스로 아레나를 매핑하며, 둘의 용도가 다르므로 서로를 트리거하지 않습니다.

아레나는 트래픽 서지 시 확장되며, 서지 종료 후 유휴 블록이 여전히 매핑된 페이지를 점유합니다. 각 코어에는 실행자의 회수 tick이 이미 있으므로, 풀은 `ReclaimHook`으로 등록하기만 하면 되고 자체 타이머나 백그라운드 스레드를 가질 필요가 없습니다; 1초의 해상도는 유휴 메모리 회수에 충분하면서도 회수 자체를 부하로 만들지 않습니다. 회수는 풀이 아닌 실행자에 연결됩니다: 유휴 판정에 통일된 시계 출처가 있고, 풀 자체는 타이머를 보유할 필요가 없으며, 자신이 어떤 실행 중 루프에 있다고 가정할 필요도 없습니다.

소켓 디스크립터는 한 번만 등록할 수 있으며, `Unbound`는 소비형 `adopt`로 이 제약사항을 타입 시스템에 반영합니다: 핸들은 값 기반으로 전달되며, 인수 후 원래 값은 더 이상 존재하지 않습니다. 풀 상태는 단일 코어에 속하고, `NetBufPool`의 `!Send + !Sync`는 스레드 간 공유를 컴파일 오류로 만듭니다; 코어 간에는 `Unbound`만 이동하며, 그 내장 원시 핸들은 `Send`입니다. 이렇게 하면 원자 카운터나 잠금 없이, 정확성은 동시성 원어리가 아닌 소유권으로 보장됩니다.

## 성능 평가 상세

${ ./bench/detail.md }
