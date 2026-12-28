use std::{
  env, fs, io,
  path::{Path, PathBuf},
  process,
  rc::Rc,
};

use hio_exec::{Executor, spawn_local};
#[cfg(target_os = "linux")]
use hio_linux::LinuxDriver as OsDriver;
#[cfg(target_os = "macos")]
use hio_mac::MacDriver as OsDriver;
use hio_net::NetCore;
use hio_trait::{AsyncWriteRent, DriverCfg, ErrorKind, IoError};
#[cfg(target_os = "windows")]
use hio_win::WinDriver as OsDriver;

use super::{Shutdown, UnixListener, UnixStream, expect_ok, long_payload, read_frame, write_frame};

/// Removes the socket file when the test ends, whatever the outcome.
struct PathGuard {
  /// File created by the listener.
  path: PathBuf,
}

impl PathGuard {
  /// Builds a short, unique path inside the system temporary directory.
  ///
  /// A custom `TMPDIR` can push the path past the macOS `SUN_LEN` bound of
  /// 104 bytes, so a long temporary directory falls back to `/tmp`.
  fn new(idx: u32) -> Self {
    let name = format!("hio_uds_{}_{}.sock", process::id(), idx);
    let mut path = env::temp_dir().join(&name);
    if path.as_os_str().len() >= 96 {
      path = Path::new("/tmp").join(&name);
    }
    assert!(path.as_os_str().len() < 100, "socket path is too long");
    Self { path }
  }

  /// Socket path the listener binds.
  fn path(&self) -> &Path {
    &self.path
  }
}

impl Drop for PathGuard {
  fn drop(&mut self) {
    let _ = fs::remove_file(&self.path);
  }
}

#[test]
fn listener_serves_agent_frame() {
  let (driver, _wake) = OsDriver::new(&DriverCfg::new()).expect("platform driver");
  let core = NetCore::new(Rc::clone(&driver));
  let guard = PathGuard::new(0);
  let listener = UnixListener::bind(core.clone(), guard.path()).expect("bind listener");
  let payload = long_payload();
  let exec = Executor::new(Rc::clone(&driver));

  let got = expect_ok(
    exec.block_on(async {
      // The server drains the frame while the client writes it, so the
      // exchange never depends on the kernel send buffer holding a whole
      // long frame.
      let echo_task = spawn_local(async move {
        let mut server = listener.accept().await?;
        let body = read_frame(&mut server).await?;
        write_frame(&mut server, &body).await
      });
      let mut client = UnixStream::connect(core.clone(), guard.path()).await?;
      write_frame(&mut client, &payload).await?;
      let body = read_frame(&mut client).await?;
      echo_task.await??;
      Ok::<_, IoError>(body)
    }),
    "platform agent frame",
  );
  assert_eq!(got, payload);
}

#[test]
fn into_split_duplex_over_real_path() {
  let (driver, _wake) = OsDriver::new(&DriverCfg::new()).expect("platform driver");
  let core = NetCore::new(Rc::clone(&driver));
  let guard = PathGuard::new(1);
  let listener = UnixListener::bind(core.clone(), guard.path()).expect("bind listener");
  let exec = Executor::new(Rc::clone(&driver));

  expect_ok(
    exec.block_on(async {
      let client = UnixStream::connect(core.clone(), guard.path()).await?;
      let server = listener.accept().await?;
      let (rd, wr) = client.into_split();
      let (srd, swr) = server.into_split();
      let payload = long_payload();

      let echo_task = spawn_local(async move {
        let (mut srd, mut swr) = (srd, swr);
        let body = read_frame(&mut srd).await?;
        write_frame(&mut swr, &body).await?;
        swr.shutdown(Shutdown::Write).await
      });

      // The shared-reference halves let one direction write while the
      // other reads the echo.
      let mut out = &wr;
      write_frame(&mut out, &payload).await?;
      AsyncWriteRent::shutdown(&mut out).await?;
      let mut src = &rd;
      let got = read_frame(&mut src).await?;
      echo_task.await??;
      assert_eq!(got, payload);
      Ok::<_, IoError>(())
    }),
    "platform duplex",
  );
}

#[test]
fn close_then_connect_fails() {
  let (driver, _wake) = OsDriver::new(&DriverCfg::new()).expect("platform driver");
  let core = NetCore::new(Rc::clone(&driver));
  let guard = PathGuard::new(2);
  let listener = UnixListener::bind(core.clone(), guard.path()).expect("bind listener");
  let exec = Executor::new(Rc::clone(&driver));

  exec.block_on(listener.close()).expect("close listener");
  let err = match exec.block_on(UnixStream::connect(core, guard.path())) {
    Ok(_) => panic!("connect after close must fail"),
    Err(err) => err,
  };
  // A path left behind refuses the connection; a platform that removes the
  // file on close reports it missing instead.
  assert!(matches!(
    err.kind(),
    ErrorKind::ConnectionRefused | ErrorKind::NotFound
  ));
}

#[test]
fn stale_path_rebinds() {
  let (driver, _wake) = OsDriver::new(&DriverCfg::new()).expect("platform driver");
  let core = NetCore::new(Rc::clone(&driver));
  let guard = PathGuard::new(3);
  let exec = Executor::new(Rc::clone(&driver));

  let listener = UnixListener::bind(core.clone(), guard.path()).expect("bind listener");
  exec.block_on(listener.close()).expect("close listener");
  // The driver reclaims the stale entry left by the closed listener.
  let listener = UnixListener::bind(core.clone(), guard.path()).expect("rebind stale path");
  let client = exec
    .block_on(UnixStream::connect(core, guard.path()))
    .expect("connect rebound listener");
  let server = exec.block_on(listener.accept()).expect("accept connection");
  drop((client, server));
}

#[test]
fn missing_path_connect_fails() {
  let (driver, _wake) = OsDriver::new(&DriverCfg::new()).expect("platform driver");
  let core = NetCore::new(Rc::clone(&driver));
  let guard = PathGuard::new(4);
  let exec = Executor::new(Rc::clone(&driver));

  let err = match exec.block_on(UnixStream::connect(core, guard.path())) {
    Ok(_) => panic!("connect to a missing path must fail"),
    Err(err) => err,
  };
  // Unix platforms report the missing file; a backend that rejects the
  // connect earlier may report a refusal instead.
  assert!(matches!(
    err.kind(),
    ErrorKind::NotFound | ErrorKind::ConnectionRefused
  ));
}

#[test]
fn regular_file_bind_fails() {
  let (driver, _wake) = OsDriver::new(&DriverCfg::new()).expect("platform driver");
  let core = NetCore::new(Rc::clone(&driver));
  let guard = PathGuard::new(5);
  fs::write(guard.path(), b"occupied").expect("write ordinary file");

  let err = match UnixListener::bind(core, guard.path()) {
    Ok(_) => panic!("binding an ordinary file must fail"),
    Err(err) => err,
  };
  assert_eq!(err.kind(), io::ErrorKind::AddrInUse);
}
