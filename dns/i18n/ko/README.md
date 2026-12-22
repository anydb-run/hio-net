# hio_dns

hio의 DNS 해석 계층입니다. 단일 코어 비동기 런타임에서 도메인 이름 쿼리를 처리하며, `getaddrinfo`와 같은 동기 블로킹 호출을 스레드 풀에 위임하지 않습니다. 소켓은 [hio_net](https://docs.rs/hio_net)에서, 송수신 드라이버 계약은 [hio_trait](https://docs.rs/hio_trait)에서 제공합니다.

쿼리 패킷은 고정 스택 버퍼에 기록되고, 응답은 원본 패킷 위에서 인플레이스로 파싱된다. 파싱 결과는 TTL 기준으로 코어 내 캐시에 저장되며, 동일한 도메인의 동시 쿼리는 네트워크 패킷을 한 번만 전송한다. 듀얼 스택 도메인은 RFC 8305에 따라 `A`와 `AAAA`를 병렬로 해석한 뒤, 교차 주소 목록으로 연결 경합을 수행한다.

기본 동작은 UDP 전용입니다. `tcp` 특성을 활성화하면 `resolve_auto`, `connect_happy`, `connect_happy_with`가 추가되고, 응답이 절단되면 자동으로 TCP 쿼리로 전환됩니다.

## 성능 평가

${ ./bench.md }

## 핵심 기능

- 힙 할당 없는 인코딩/디코딩: `encode_query`는 문제를 1232바이트 스택 배열에 기록하고, 1232바이트 UDP 페이로드를 선언하는 EDNS0 OPT 레코드를 포함합니다. `decode_reply`는 응답을 원 위치에 읽어 OPT를 건너뜁니다. 압축 포인터는 엄격한 후방 점프만 허용하며, 점프 횟수, 대상 경계, 이름 길이에 모두 상한이 있고, 악성 순환 포인터는 `PointerLoop` 또는 `MalformedPkt`를 반환합니다.
- 컴팩트 TTL 캐시: 고정 상한의 이중 연결 LRU로, 슬롯은 빈 대기열에서 재사용되며 캐시가 상한에 도달하면 더 이상 확장되지 않는다. 각 항목은 절대 만료 시각을 기록하고, 1 Hz 회수 훅이 만료 항목을 제거한다.
- 인플라이트 쿼리 병합: 동일한 `(도메인, 유형)`에 대한 동시 쿼리는 하나의 `Notify`를 공유하며, 최초 호출자만 네트워크에 접근하고 나머지 호출자는 웨이크업 후 동일한 결과를 읽는다. 리더가 취소되더라도 타임아웃 결과가 게시되어 후속 호출자가 영구 대기하는 일이 없다.
- 듀얼 스택 경주: `AAAA`와 `A`를 동시에 쿼리합니다. `A`가 먼저 성공하면 `AAAA`에 50밀리초의 추격 시간을 부여합니다. `AAAA`가 먼저 성공하면 `A` 쿼리를 계속 진행하여, IPv6 시도 전체가 실패한 경우 IPv4 목록으로만 되돌릴 수 있도록 합니다. 한 패밀리 실패 또는 공백 시 다른 패밀리는 자체 쿼리 타임아웃까지 대기하며, 단일 패밀리 실패로 조기에 포기하지 않습니다. 연결 시 IPv6, IPv4 교차 순서로 정렬하고 250밀리초 간격으로 시도를 시작합니다. 유일한 진행 중 시도 실패 시 즉시 다음 주소로 진행하고, 첫 성공 연결은 모든 실패한 태스크를 취소하고 해당 소켓을 회수합니다.
- UDP와 TCP 두 경로: 일반 응답은 UDP를 통해 처리되며, 네임서버 소켓과 수신 버퍼를 서버별로 재사용합니다. `tcp` 기능을 활성화하고 드라이버가 `TcpDriver`를 구현한 경우, 절단 플래그가 있는 응답은 자동으로 2바이트 길이 접두어 TCP 쿼리로 전환됩니다.
- 시스템 구성: `load_system_cfg`는 Unix에서 `/etc/resolv.conf`와 `/etc/hosts`를, Windows에서 `%SystemRoot%\System32\drivers\etc\hosts`를 읽고, 항상 `localhost`의 루프백 주소를 추가합니다. 파일이 없을 경우 `127.0.0.1:53`과 빈 호스트 테이블로 대체하며, 샌드박스와 Miri 환경에서 동작이 일관됩니다.

## 파일 레이아웃

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` 및 압축 포인터 방어.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` 및 `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU 슬롯 테이블 및 인플라이트 쿼리 병합.
- `src/resolver/`: `Resolver`는 호스트 테이블, 캐시, UDP 쿼리, TCP 폴백을 담당합니다. `mod.rs`는 공유 상태와 단일 쿼리 진입점, `future.rs`는 준비 또는 미결 반환 타입, `udp.rs`와 `tcp.rs`는 각각 두 전송 경로를 나타냅니다.
- `src/eyeball.rs`: 주소 교차, 듀얼 스택 해석 경합 및 연결 경합.
- `examples/dns_resolve.rs`: 해석, 주소 교차 및 경합의 완전한 데모.

## 사용 및 인터페이스

다음 완전히 실행 가능한 예시는 `examples/dns_resolve.rs`에 해당한다:

```rust
//! 듀얼 스택 도메인 이름을 해석하고 결과 주소로 경주를 시작합니다.
//!
//! 프로그램은 결정론적 메모리 백엔드에서 실행됩니다: 하나의 태스크가 네임서버를 역임하고, 해석기는 시뮬레이션
//! 네트워크를 통해 실제 데이터그램을 송수신하며, 실행기가 시뮬레이션 시계를 진행합니다. 따라서 출력되는 주소 순서는 어떤
//! 플랫폼에서도 동일합니다.
//!
//! `--features tcp` 활성화 시, 예제는 [`hio_dns::connect_happy`]를 통해 해석
//! 및 연결을 수행합니다: 먼저 절단된 UDP 응답을 TCP로 재시도한 후, 동일한 연결 경주를 적용합니다.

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

/// 예제 연결 포트.
const PORT: u16 = 8080;
/// 예제 서버가 각 응답에 반환하는 TTL.
const TTL: u32 = 60;

/// 바인딩되지 않은 스트림 소켓을 열고 제어권을 확보합니다.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// 루프백 임시 포트에 데이터그램 소켓을 바인딩합니다.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// 응답 플래그 단어를 구성하며, 절단 플래그 선택 설정.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query`의 질문을 반환하고, 루프백 주소_ANSWER 하나를 포함합니다.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // 쿼리 말미의 EDNS0 OPT는 응답에 반사되지 않습니다.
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

/// `A`에는 `127.0.0.1`, `AAAA`에는 `::1`으로 응답하며, 루프가 폐기될 때까지 반복합니다.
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

## 해석 인터페이스

`Resolver::resolve`는 호스트 테이블 → TTL 캐시 → 진행 중 병합 → UDP 쿼리의 순서로 값을 조회하며, 요청 타입에 해당하는 주소 목록 `AddrList`(`SmallVec<[IpAddr; 4]>`, 일반적인 1~4개 주소는 힙을 차지하지 않음)를 반환합니다. 도메인 이름은 일괄 소문자 변환 및 끝점 제거가 적용되며, IP 리터럴은 자체를 그대로 반환합니다.

`Resolver::resolve_one`는 동일한 호스트 테이블에 대한 동기 단일 주소 프로브입니다: 이름이 정규화되어 있고 테이블 항목이 요청 패밀리의 주소 하나만 매핑할 때 `IpAddr`을 즉시 반환하며, future를 구성하지 않습니다. 이미 단일 주소만 필요한 호출자에게 적합합니다. 그 외의 경우 `None`을 반환하고, `resolve`가 캐시 및 네트워크로 계속 조회합니다.

`ResolveFuture`를 반환합니다: 단일 주소 호스트 테이블에 매칭되면 이름 정규화를 건너뛰고, 단일 주소만 저장한 뒤 첫 폴링 시점에 조립하여 반환하며, 테이블 조회와 이 조립은 모두 호출 쪽으로 인라인됩니다; 캐시 또는 나머지 호스트 테이블에 매칭되는 경우 역시 첫 폴링 시점에 결과를 직접 반환합니다; 실제로 쿼리를 발동한 경우에만 박싱 및 전송 오버헤드가 발생하며, 네트워크 상태 머신은 trait object로 박싱되므로 Future 타입은 더 이상 그 구체적 타입 매개변수를 포함하지 않습니다.

`Resolver::resolve_auto`는 `tcp` 기능 활성화 시 사용 가능합니다. 먼저 동일한 UDP 경로를 거치고, 절단 플래그 수신 시 자동으로 TCP 쿼리로 전환하며, 완전한 결과를 동일한 캐시에 기록합니다. 커널이 초과 데이터그램을 자체 버퍼로 자르고, 절단 플래그 없이도 파싱할 수 없는 응답은 역시 TCP로 전환합니다.

`connect_happy`도 `Resolver::resolve_auto`를 통해 듀얼 스택 주소를 해석하므로, 절단된 UDP 응답은 먼저 TCP를 완료한 뒤 연결 경합에 진입한다.

`connect_happy_with`는 동일한 플로우의 일반화 형태입니다. 리졸버·도메인·포트 외에 `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`를 함께 받아 연결 수립 방식을 호출 측이 결정하도록 하고, 승리한 연결과 해당 주소를 함께 반환합니다. `connect_happy`는 `NetCore`로 TCP 스트림을 열고 인수하는 내장 `dial`입니다.

`Resolver<D, C = SystemClock>`의 클록은 교체 가능합니다. `Resolver::new`는 시스템 클록과 기본 캐시를 사용하며, `Resolver::with_cache`는 커스텀 클록의 `Rc<DnsCache<C>>`를 받아 테스트나 기존 결과 공유에 유용합니다. `core`, `cfg`, `cache`는 각각 네트워크 코어·설정·캐시를 빌로우합니다.

## 코덱 인터페이스

`QType`은 `A`, `AAAA`, 또는 `TXT`를 나타냅니다. `encode_query`는 호출자의 1232바이트 배열에 EDNS0 OPT가 포함된 재귀 쿼리를 기록하고 길이를 반환합니다. `decode_reply`는 트랜잭션 번호, 응답 비트, 압축 포인터를 검증하고, 절단 플래그, 최소 TTL, 주소 레코드를 추출합니다. `decode_txt_li`는 동일한 패킷의 TXT 레코드를 파싱합니다.

## 설정 인터페이스

`DnsCfg`는 네임서버 목록, 호스트 테이블, 단일 쿼리 타임아웃, 재시도 라운드 수를 저장합니다. 기본 타임아웃은 2초, 재시도는 2라운드입니다. `with_host_map`은 `AddrList`로 변환 가능한 어떤 값도 받아들이며, `HashMap<String, Vec<IpAddr>>`도 `parse_host_file`의 결과도 그대로 전달할 수 있습니다.

`parse_resolv_conf`와 `parse_host_file`은 순수 텍스트 파싱 함수로, 파일시스템에 접근하지 않는다. `load_system_cfg`는 플랫폼 파일을 읽어 설정에 채우며, 파일이 존재하지 않으면 루프백 서버와 빈 호스트 테이블을 유지한다.

## 캐시 인터페이스

`DnsCache<C = SystemClock>`은 `QueryKey`를 키로 주소 목록을 저장합니다. `new`는 시스템 클록을 사용하고, `with_clock`는 커스텀 클록을 받으며, 두 메서드 모두 이미 코어 컨텍스트에 진입한 상태라면 `enable_reclaim`을 호출해 1 Hz 리클레임 훅을 등록합니다. 훅은 `hio_exec::WeakReclaim`을 통해 약 참조를 보유하여 캐시 수명을 연장하지 않고, `Drop` 시 등록이 해제됩니다. `insert`는 초 단위 TTL로 기록하고, `get`은 읽어들이며 LRU 순서를 갱신하고, `evict_expired`는 만료 항목을 즉시 정리합니다. `now_ns`, `len`, `is_empty`는 관찰에 사용됩니다.

## 경합 인터페이스

`interleave_addr_li`는 IPv6, IPv4를 번갈아 목표 주소 목록을 생성한다.

`race_resolve`는 두 주소 패밀리를 병렬로 해석합니다. `A`가 먼저 도착하면 `AAAA`에 50밀리초의 추격 시간을 부여하고; `AAAA`가 먼저 도착하면 `A`는 계속 실행되며 IPv4 폴백 목록을 유지합니다. `tcp` 피처를 활성화하면 `race_resolve_auto`도 제공되며, UDP 잘림 시 자동으로 TCP 쿼리로 폴백합니다.

`race_connect`는 주어진 간격으로 하나씩 연결 시도를 시작하며, 최초 성공 결과가 반환되면 나머지 태스크를 취소한다.

`connect_happy_with`는 `tcp` 특성을 활성화하면 사용 가능하며, 이름 해석·주소 인터리빙·연결 레이스를 한 호출로 통합합니다. `dial`은 호출 측에서 제공하며, 승리한 연결과 상대 주소를 반환합니다. `connect_happy`는 이에 대한 내장 TCP 버전으로 `D::Sock`을 그대로 반환합니다.

## 성능 평가 상세

${ ./bench/detail.md }
