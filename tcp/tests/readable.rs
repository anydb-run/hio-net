//! Socket tuning options and `TcpStream::readable` across mock and kernel loops.

use std::{
  net::SocketAddr,
  pin::pin,
  rc::Rc,
  task::{Context, Poll, Waker},
};

use hio_exec::{Executor, spawn_local, yield_now};
use hio_mock::MockDriver;
use hio_net::{NetCore, Unbound};
use hio_tcp::TcpStream;
use hio_test_support::{any_addr, block_on_steps};
use hio_trait::{
  AsyncWriteRent, Domain, DriverCfg, NetDriver, SockCfg, SockKeepAlive, SockType, TcpDriver,
};

/// Listener backlog used by every mock listener.
const BACKLOG: i32 = 128;

/// Opens one listener on the mock fabric.
fn open_listener(driver: &Rc<MockDriver>) -> (hio_mock::MockSock, SocketAddr) {
  let unbound = driver
    .sock_open(Domain::V4, SockType::Stream, &SockCfg::new())
    .expect("open listener handle");
  let listener = driver.sock_adopt(unbound).expect("adopt listener");
  driver
    .tcp_bind(&listener, any_addr())
    .expect("bind listener");
  driver.tcp_listen(&listener, BACKLOG).expect("listen");
  let addr = driver.tcp_local_addr(&listener).expect("listener address");
  (listener, addr)
}

/// Creates one connected client/server pair over the mock fabric.
fn open_pair(driver: &Rc<MockDriver>) -> (TcpStream<MockDriver>, TcpStream<MockDriver>) {
  let (listener, addr) = open_listener(driver);
  let core = NetCore::new(Rc::clone(driver));
  let client = block_on_steps(TcpStream::connect(core.clone(), addr), || {
    let _ = driver.tick();
  })
  .expect("connect client");
  let (raw, _peer) = block_on_steps(driver.tcp_accept_unbound(&listener), || {
    let _ = driver.tick();
  })
  .expect("accept connection");
  let server = TcpStream::from_unbound(core, Unbound::from_raw(raw)).expect("adopt server");
  (client, server)
}

#[test]
fn socket_options_carry_the_new_tuning_fields() {
  let cfg = SockCfg::new().with_tcp_defer_accept(Some(30));
  assert_eq!(cfg.tcp_defer_accept, Some(30));
  assert_eq!(SockCfg::new().tcp_defer_accept, None);

  let keepalive = SockKeepAlive::default().with_probe_cnt(Some(4));
  assert_eq!(keepalive.probe_cnt, Some(4));
  assert_eq!(SockKeepAlive::default().probe_cnt, None);
}

#[test]
fn mock_readable_wakes_under_the_executor() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let (mut client, server) = open_pair(&driver);

  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let waiter = spawn_local(async move { server.readable().await });
    yield_now().await;
    let (res, _back) = client.write(b"x".to_vec()).await;
    res.expect("client write");
    waiter.await.expect("waiter joins").expect("readable");
  });
}

#[test]
fn mock_readable_waits_for_data_and_answers_after_a_write() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let (mut client, server) = open_pair(&driver);

  let mut readable = pin!(server.readable());
  let mut cx = Context::from_waker(Waker::noop());
  assert!(matches!(readable.as_mut().poll(&mut cx), Poll::Pending));

  let (res, _back) = block_on_steps(client.write(b"x".to_vec()), || {
    let _ = driver.tick();
  });
  res.expect("client write");
  assert!(
    block_on_steps(readable, || {
      let _ = driver.tick();
    })
    .is_ok()
  );
}

#[cfg(all(
  not(miri),
  any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
mod real_loop {
  use std::{
    future::Future,
    io::Write,
    net::{TcpListener as StdListener, TcpStream as StdStream},
    time::Duration,
  };

  use hio_trait::{AsDriverSock, AsyncReadRent, IoDriver, NetExtDriver, NetStdDriver};

  use super::*;

  /// Loop steps one real-loop future may spend before the test fails.
  const REAL_STEP_MAX: usize = 2_000;

  /// Drives one future while a real kernel loop harvests readiness or IOCP events.
  fn block_on_real<D: IoDriver, F: Future>(driver: &D, fut: F) -> F::Output {
    let mut fut = pin!(fut);
    let mut cx = Context::from_waker(Waker::noop());
    for _ in 0..REAL_STEP_MAX {
      if let Poll::Ready(out) = fut.as_mut().poll(&mut cx) {
        return out;
      }
      let _ = driver.submit_wait(Some(Duration::from_millis(5)));
    }
    panic!("real-loop readable operation did not finish");
  }

  /// Opens one connected loopback pair and wraps the server side in `TcpStream`.
  fn open_std_pair<D: TcpDriver + NetStdDriver>(core: &NetCore<D>) -> (StdStream, TcpStream<D>) {
    let listener = StdListener::bind("127.0.0.1:0").expect("bind std listener");
    let addr = listener.local_addr().expect("listener address");
    let client = StdStream::connect(addr).expect("connect std client");
    let (server_std, _peer) = listener.accept().expect("accept std server");
    let server = TcpStream::from_std(core.clone(), server_std).expect("adopt server");
    (client, server)
  }

  /// Verifies `readable()` and `probe_cnt` keep-alive tuning on `driver`.
  fn verify_driver_readable<D>(driver: &Rc<D>)
  where
    D: IoDriver + TcpDriver + NetStdDriver + NetExtDriver + 'static,
  {
    let core = NetCore::new(Rc::clone(driver));
    let (mut client, mut server) = open_std_pair(&core);
    {
      let mut readable = pin!(server.readable());
      let mut cx = Context::from_waker(Waker::noop());
      assert!(matches!(readable.as_mut().poll(&mut cx), Poll::Pending));
      client.write_all(b"z").expect("write readable");
      block_on_real(driver.as_ref(), readable).expect("readable completes");
    }
    let (res, buf) = block_on_real(driver.as_ref(), server.read(vec![0u8; 4]));
    assert_eq!(res.expect("read after readable"), 1);
    assert_eq!(buf[0], b'z');

    let keepalive = SockKeepAlive {
      enabled: true,
      idle_sec: 15,
      interval_sec: 3,
      probe_cnt: Some(4),
    };
    if driver
      .set_keepalive(server.driver_sock(), keepalive)
      .is_ok()
    {
      let got = driver
        .sock_keepalive(server.driver_sock())
        .expect("read keepalive");
      assert!(got.enabled);
      if let Some(cnt) = got.probe_cnt {
        assert_eq!(cnt, 4);
      }
    }
  }

  #[cfg(target_os = "linux")]
  mod linux {
    use hio_linux::{LinuxBackend, LinuxDriver};
    use hio_tcp::TcpListener;

    use super::*;

    fn run_backend(backend: LinuxBackend) {
      let Ok((driver, _wake)) = LinuxDriver::with_backend(&DriverCfg::new(), backend) else {
        return;
      };
      verify_driver_readable(&driver);

      let core = NetCore::new(Rc::clone(&driver));
      let cfg = SockCfg::new().with_tcp_defer_accept(Some(5));
      let listener =
        TcpListener::bind_with_opt(core, "127.0.0.1:0", &cfg, BACKLOG).expect("defer_accept bind");
      let addr = listener.local_addr().expect("listener addr");
      let mut client = StdStream::connect(addr).expect("connect defer_accept");
      client.write_all(b"u").expect("write initial payload");
      let (server, _peer) = block_on_real(driver.as_ref(), listener.accept()).expect("accept");
      server
        .set_tcp_user_timeout(Duration::from_secs(30))
        .expect("set TCP_USER_TIMEOUT");
      block_on_real(driver.as_ref(), server.readable()).expect("readable");
    }

    #[test]
    fn io_uring_readable_suite() {
      run_backend(LinuxBackend::IoUring);
    }

    #[test]
    fn epoll_readable_suite() {
      run_backend(LinuxBackend::Epoll);
    }
  }

  #[cfg(target_os = "macos")]
  #[test]
  fn mac_readable_suite() {
    let (driver, _wake) = hio_mac::MacDriver::new(&DriverCfg::new()).expect("mac driver");
    verify_driver_readable(&driver);
  }

  #[cfg(target_os = "windows")]
  #[test]
  fn win_readable_suite() {
    let (driver, _wake) = hio_win::WinDriver::new(&DriverCfg::new()).expect("win driver");
    verify_driver_readable(&driver);
  }
}
