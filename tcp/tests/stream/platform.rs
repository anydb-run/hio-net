use std::{
  future::Future,
  net::TcpListener,
  pin::pin,
  task::{Context, Poll, Waker},
  time::{Duration, Instant},
};

#[cfg(target_os = "linux")]
use hio_linux::LinuxDriver as OsDriver;
#[cfg(target_os = "macos")]
use hio_mac::MacDriver as OsDriver;
use hio_trait::{AsKtlsFd, IoDriver, KtlsCipher, KtlsKey, KtlsVersion};
#[cfg(target_os = "windows")]
use hio_win::WinDriver as OsDriver;

use super::*;

/// Wall-clock bound of one real loopback step.
const OS_TIMEOUT: Duration = Duration::from_secs(10);

/// Maximum time one loop wait may park.
const WAIT_SLICE: Duration = Duration::from_millis(100);

/// Payload echoed through the real loopback connection.
const ECHO_LEN: usize = 8 * 1024;

/// Drives `fut` on the platform loop until it is ready.
fn os_block_on<F: Future>(driver: &OsDriver, fut: F) -> F::Output {
  let mut fut = pin!(fut);
  let mut cx = Context::from_waker(Waker::noop());
  let deadline = Instant::now() + OS_TIMEOUT;
  loop {
    if let Poll::Ready(out) = fut.as_mut().poll(&mut cx) {
      return out;
    }
    assert!(Instant::now() < deadline, "platform stream timed out");
    driver.flush_submit().expect("submit queued operations");
    driver
      .submit_wait(Some(WAIT_SLICE))
      .expect("wait for a completion");
  }
}

/// kTLS key material filled with a fixed test pattern.
fn ktls_key(seq: u64) -> KtlsKey {
  KtlsKey {
    version: KtlsVersion::Tls13,
    cipher: KtlsCipher::Aes128Gcm,
    key: [1u8; 32],
    iv: [2u8; 12],
    salt: [3u8; 4],
    seq,
  }
}

#[test]
fn loopback_echo_from_std_and_into_split() {
  let (driver, _wake) = OsDriver::new(&DriverCfg::new()).expect("create the platform driver");
  // The 32-byte backend handle, one core pointer and one empty window slot
  // leave the idle stream well inside the 128-byte budget.
  const {
    assert!(
      size_of::<TcpStream<OsDriver>>() <= 64,
      "idle platform stream must stay far under 128 bytes"
    );
  }
  let core = NetCore::new(Rc::clone(&driver));
  let std_listener = TcpListener::bind("127.0.0.1:0").expect("bind std listener");
  let addr = std_listener.local_addr().expect("listener address");

  // One side connects through the async stack, the other is adopted from a
  // plain standard stream.
  let client = os_block_on(&driver, TcpStream::connect(core.clone(), addr)).expect("connect");
  let (std_server, _peer) = std_listener.accept().expect("accept std peer");
  let mut server = TcpStream::from_std(core, std_server).expect("adopt std stream");

  // A standalone `hio_tcp` build has no kTLS offload, but a workspace build
  // can unify `hio_linux/ktls` on Linux and expose a descriptor.
  let ktls_fd = client.ktls_raw_fd();
  #[cfg(not(target_os = "linux"))]
  assert!(ktls_fd.is_none());
  if ktls_fd.is_none() {
    let err = client
      .install_ktls(&ktls_key(0), &ktls_key(1))
      .expect_err("no kTLS offload in this build");
    assert_eq!(err.kind(), ErrorKind::Unsupported);
  }

  let (mut rd, wr) = client.into_split();
  // Both owning halves forward the kTLS descriptor view of the shared socket.
  assert_eq!(rd.ktls_raw_fd(), ktls_fd);
  assert_eq!(wr.ktls_raw_fd(), ktls_fd);
  let payload = vec![0x5a; ECHO_LEN];
  {
    let mut wr = &wr;
    let (res, _buf) = os_block_on(&driver, wr.write_all(payload.clone()));
    res.expect("client write");
  }

  let (res, got) = os_block_on(&driver, server.read_exact(vec![0u8; ECHO_LEN]));
  res.expect("server read");
  assert_eq!(got, payload);

  let (res, _buf) = os_block_on(&driver, server.write_all(got));
  res.expect("server echo");

  let (res, back) = os_block_on(&driver, rd.read_exact(vec![0u8; ECHO_LEN]));
  res.expect("client read");
  assert_eq!(back, payload);

  os_block_on(&driver, wr.shutdown(Shutdown::Write)).expect("half close");
  let (res, _buf) = os_block_on(&driver, server.read(vec![0u8; 1]));
  assert_eq!(res.expect("peer sees end of input"), 0);

  // Dropping the last half closes the descriptor without an explicit
  // shutdown, so the peer reads end of input as well.
  let (server_rd, server_wr) = server.into_split();
  drop(server_rd);
  drop(server_wr);
  let (res, _buf) = os_block_on(&driver, rd.read(vec![0u8; 1]));
  assert_eq!(res.expect("client sees the close"), 0);
}
