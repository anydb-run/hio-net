//! Behaviour of the local stream layer on the deterministic mock backend, plus
//! loopback runs on the real platform drivers.
//!
//! Mock tests drive every future with the tiny single-thread loop below, which
//! alternates one poll with one `tick` until the operation completes, so no
//! executor crate is needed and the whole suite runs unchanged under Miri.
//! The concurrent accept loop path uses the executor; a dropped handle closes
//! synchronously and needs neither an executor nor a core.
//!
//! The simulated protocol mirrors an SSH agent exchange: every request and
//! response travels as a `u32` big-endian length followed by that many payload
//! bytes, which exercises a short frame and one frame beyond 4 KiB.

use std::{
  cell::Cell,
  future::poll_fn,
  io,
  path::Path,
  pin::pin,
  ptr,
  rc::Rc,
  task::{Context, Poll, Waker},
};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{CoreContext, Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::{Acceptor, NetCore};
use hio_test_support::{block_on_steps, join_steps2, join_steps3};
use hio_trait::{
  AsDriverSock, AsyncReadRent, AsyncWriteRent, DriverCfg, IoError, IoResult, Shutdown,
};
use hio_uds::{OwnedReadHalf, OwnedWriteHalf, UnixListener, UnixStream};

/// Payload length above the 4 KiB threshold of a single receive operation.
const LONG_FRAME_LEN: usize = 8 * 1024;

/// Number of frames moved by one duplex run.
const FRAME_CNT: usize = 16;

/// Payload echoed through the duplex runs.
const FRAME: &[u8] = b"hio-uds-agent-frame";

/// Big-endian length prefix of every simulated agent frame.
const HEAD_LEN: usize = 4;

/// Path used by the in-memory fabric; the mock never touches the file system.
fn sock_path() -> &'static Path {
  Path::new("/tmp/hio_uds_mock.sock")
}

/// Creates one in-memory driver and the network core that shares it.
fn setup() -> (Rc<MockDriver>, NetCore<MockDriver>) {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let core = NetCore::new(Rc::clone(&driver));
  (driver, core)
}

/// Unwraps a result whose success value need not implement `Debug`.
fn expect_ok<T>(res: IoResult<T>, msg: &str) -> T {
  match res {
    Ok(val) => val,
    Err(err) => panic!("{msg}: {err}"),
  }
}

/// Writes one length-prefixed frame.
async fn write_frame<S: AsyncWriteRent>(sink: &mut S, payload: &[u8]) -> IoResult<()> {
  let len = u32::try_from(payload.len()).expect("frame length fits u32");
  let mut framed = Vec::with_capacity(HEAD_LEN + payload.len());
  framed.extend_from_slice(&len.to_be_bytes());
  framed.extend_from_slice(payload);
  let (res, _buf) = sink.write_all(framed).await;
  res
}

/// Reads one length-prefixed frame.
async fn read_frame<S: AsyncReadRent>(src: &mut S) -> IoResult<Vec<u8>> {
  let (res, head) = src.read_exact(vec![0u8; HEAD_LEN]).await;
  res?;
  let len = usize::try_from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]))
    .expect("frame length fits usize");
  let (res, body) = src.read_exact(vec![0u8; len]).await;
  res?;
  Ok(body)
}

/// Payload of the frame that exceeds one 4 KiB receive.
fn long_payload() -> Vec<u8> {
  vec![0xa5; LONG_FRAME_LEN]
}

/// Handler outcome that ends a `serve` loop after the tested connection.
fn stop_err() -> IoError {
  IoError::from(io::Error::new(
    io::ErrorKind::ConnectionAborted,
    "handler stop",
  ))
}

/// Connects a client to the mock path and accepts it on `listener` in order.
fn connected_pair(
  driver: &MockDriver,
  core: &NetCore<MockDriver>,
  listener: &UnixListener<MockDriver>,
) -> (UnixStream<MockDriver>, UnixStream<MockDriver>) {
  block_on_steps(
    async {
      let client = UnixStream::connect(core.clone(), sock_path()).await?;
      let server = listener.accept().await?;
      Ok::<_, IoError>((client, server))
    },
    || {
      let _ = driver.tick();
    },
  )
  .expect("connected pair")
}

#[test]
fn stream_listener_frame_exchange() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let short = b"request-identities".to_vec();
  let long = long_payload();

  let (got_short, got_long) = expect_ok(
    block_on_steps(
      async {
        let mut client = UnixStream::connect(core.clone(), sock_path()).await?;
        let mut server = listener.accept().await?;
        assert!(Rc::ptr_eq(client.net_core().driver_rc(), &driver));

        write_frame(&mut client, &short).await?;
        let first = read_frame(&mut server).await?;
        write_frame(&mut server, &first).await?;
        let first_echo = read_frame(&mut client).await?;

        write_frame(&mut client, &long).await?;
        let second = read_frame(&mut server).await?;
        write_frame(&mut server, &second).await?;
        let second_echo = read_frame(&mut client).await?;

        Ok::<_, IoError>((first_echo, second_echo))
      },
      || {
        let _ = driver.tick();
      },
    ),
    "frame exchange",
  );
  assert_eq!(got_short, short);
  assert_eq!(got_long, long);
}

#[test]
fn serve_keeps_accepting_after_a_handler_stop() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let long = long_payload();
  let stop_cnt = Cell::new(0u32);
  let mut cx = Context::from_waker(Waker::noop());

  let mut serve = pin!(listener.serve_with(
    async |mut stream: UnixStream<MockDriver>| -> IoResult<()> {
      loop {
        match read_frame(&mut stream).await {
          Ok(body) => write_frame(&mut stream, &body).await?,
          Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => return Err(stop_err()),
          Err(err) => return Err(err),
        }
      }
    },
    |_err| stop_cnt.set(stop_cnt.get() + 1),
  ));
  let payload = long.clone();
  let mut client = pin!(async move {
    let mut client = UnixStream::connect(core, sock_path()).await?;
    write_frame(&mut client, b"short-request").await?;
    let short = read_frame(&mut client).await?;
    write_frame(&mut client, &payload).await?;
    let echoed = read_frame(&mut client).await?;
    client.shutdown(Shutdown::Write).await?;
    Ok::<_, IoError>((short, echoed))
  });
  let mut client_out = None;
  // Stop once the client finished and the handler error was reported; the
  // accept loop itself never ends and stays parked on the next accept.
  block_on_steps(
    poll_fn(|_| {
      let _ = serve.as_mut().poll(&mut cx);
      if client_out.is_none()
        && let Poll::Ready(out) = client.as_mut().poll(&mut cx)
      {
        client_out = Some(out);
      }
      if client_out.is_some() && stop_cnt.get() > 0 {
        Poll::Ready(())
      } else {
        Poll::Pending
      }
    }),
    || {
      let _ = driver.tick();
    },
  );
  let (short, echoed) = expect_ok(
    client_out.expect("client exchange finished"),
    "client exchange",
  );
  assert_eq!(short.as_slice(), b"short-request");
  assert_eq!(echoed, long);
  assert_eq!(stop_cnt.get(), 1, "the handler stop must be reported once");
}

#[test]
fn serve_concurrent_echoes_frame() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let payload = long_payload();
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  let got = expect_ok(
    exec.block_on(async move {
      let _serve = spawn_local(async move {
        let _ = listener
          .serve_concurrent(async |mut stream: UnixStream<MockDriver>| -> IoResult<()> {
            let body = read_frame(&mut stream).await?;
            write_frame(&mut stream, &body).await
          })
          .await;
      });
      let mut client = UnixStream::connect(core, sock_path()).await?;
      write_frame(&mut client, &payload).await?;
      read_frame(&mut client).await
    }),
    "concurrent client exchange",
  );
  assert_eq!(got, long_payload());
}

#[test]
fn split_borrowed_full_duplex() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let (mut client, mut server) = connected_pair(&driver, &core, &listener);
  let payload = long_payload();

  let (mut crd, mut cwr) = client.split();
  let (mut srd, mut swr) = server.split();

  let (write_res, echo_res) = join_steps2(
    async {
      for _ in 0..FRAME_CNT {
        write_frame(&mut cwr, &payload).await?;
      }
      cwr.shutdown(Shutdown::Write).await
    },
    async {
      loop {
        match read_frame(&mut srd).await {
          Ok(body) => write_frame(&mut swr, &body).await?,
          Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
          Err(err) => return Err(err),
        }
      }
    },
    || {
      let _ = driver.tick();
    },
  );
  write_res.expect("client write half");
  echo_res.expect("server echo half");

  block_on_steps(
    async {
      for _ in 0..FRAME_CNT {
        assert_eq!(read_frame(&mut crd).await?, payload);
      }
      Ok::<_, IoError>(())
    },
    || {
      let _ = driver.tick();
    },
  )
  .expect("client read half");
}

#[test]
fn into_split_owned_half_duplex() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let (client, server) = connected_pair(&driver, &core, &listener);

  let (rd, wr): (OwnedReadHalf<MockDriver>, OwnedWriteHalf<MockDriver>) = client.into_split();
  let (srd, swr) = server.into_split();

  let (write_res, read_res, echo_res) = join_steps3(
    {
      let wr = &wr;
      async move {
        let mut out = wr;
        for _ in 0..FRAME_CNT {
          write_frame(&mut out, FRAME).await?;
        }
        AsyncWriteRent::shutdown(&mut out).await
      }
    },
    {
      let rd = &rd;
      async move {
        let mut src = rd;
        for _ in 0..FRAME_CNT {
          assert_eq!(read_frame(&mut src).await?.as_slice(), FRAME);
        }
        Ok::<_, IoError>(())
      }
    },
    async move {
      let (mut srd, mut swr) = (srd, swr);
      for _ in 0..FRAME_CNT {
        let body = read_frame(&mut srd).await?;
        write_frame(&mut swr, &body).await?;
      }
      swr.shutdown(Shutdown::Write).await
    },
    || {
      let _ = driver.tick();
    },
  );
  write_res.expect("owned write half");
  read_res.expect("owned read half");
  echo_res.expect("server echo");
}

#[test]
fn owned_write_half_drop_keeps_read_side() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let (client, mut server) = connected_pair(&driver, &core, &listener);

  expect_ok(
    block_on_steps(
      async {
        let (mut rd, wr) = client.into_split();
        {
          let mut wr = wr;
          write_frame(&mut wr, b"tail").await?;
          wr.shutdown(Shutdown::Write).await?;
        }
        // The write half is gone, but its share of the guard kept the socket
        // alive for the read half.
        assert_eq!(read_frame(&mut server).await?.as_slice(), b"tail");
        let (res, _buf) = server.read(vec![0u8; 1]).await;
        assert_eq!(res?, 0);

        write_frame(&mut server, b"reply").await?;
        assert_eq!(read_frame(&mut rd).await?.as_slice(), b"reply");
        Ok::<_, IoError>(())
      },
      || {
        let _ = driver.tick();
      },
    ),
    "write-half drop",
  );
}

#[test]
fn owned_read_half_drop_keeps_write_side() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let (client, mut server) = connected_pair(&driver, &core, &listener);

  expect_ok(
    block_on_steps(
      async {
        let (rd, mut wr) = client.into_split();
        drop(rd);
        write_frame(&mut wr, b"after-drop").await?;
        wr.shutdown(Shutdown::Write).await?;

        assert_eq!(read_frame(&mut server).await?.as_slice(), b"after-drop");
        let (res, _buf) = server.read(vec![0u8; 1]).await;
        assert_eq!(res?, 0);
        Ok::<_, IoError>(())
      },
      || {
        let _ = driver.tick();
      },
    ),
    "read-half drop",
  );
}

#[test]
fn owned_half_last_drop_closes_socket() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  expect_ok(
    exec.block_on(async move {
      let client = UnixStream::connect(core, sock_path()).await?;
      let mut server = listener.accept().await?;
      let (rd, wr) = client.into_split();
      drop(rd);
      // The last share releases the descriptor synchronously.
      drop(wr);
      let (res, _buf) = server.read(vec![0u8; 1]).await;
      assert_eq!(res?, 0);
      Ok::<_, IoError>(())
    }),
    "last-half close",
  );
}

#[test]
fn reunite_rebuilds_stream() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let (client, mut server) = connected_pair(&driver, &core, &listener);

  expect_ok(
    block_on_steps(
      async {
        let (rd, wr) = client.into_split();
        let mut stream = rd.reunite(wr).expect("halves of one stream");
        write_frame(&mut stream, b"reunited").await?;
        assert_eq!(read_frame(&mut server).await?.as_slice(), b"reunited");
        stream.shutdown(Shutdown::Write).await?;
        Ok::<_, IoError>(())
      },
      || {
        let _ = driver.tick();
      },
    ),
    "reunite",
  );
}

#[test]
fn reunite_rejects_foreign_half() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");

  let (a, sa, b, sb) = expect_ok(
    block_on_steps(
      async {
        let a = UnixStream::connect(core.clone(), sock_path()).await?;
        let sa = listener.accept().await?;
        let b = UnixStream::connect(core.clone(), sock_path()).await?;
        let sb = listener.accept().await?;
        Ok::<_, IoError>((a, sa, b, sb))
      },
      || {
        let _ = driver.tick();
      },
    ),
    "two connections",
  );

  let (rd_a, wr_a) = a.into_split();
  let (rd_b, wr_b) = b.into_split();
  let err = match rd_a.reunite(wr_b) {
    Ok(_) => panic!("halves of different streams must not reunite"),
    Err(err) => err,
  };
  let stream_a = err.rd.reunite(wr_a).expect("reunite first stream");
  let stream_b = rd_b.reunite(err.wr).expect("reunite second stream");
  drop((stream_a, stream_b, sa, sb));
}

#[test]
fn accept_unbound_adopts_stream() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let client_core = core.clone();

  let (got, client_res) = join_steps2(
    async move {
      let unbound = listener.accept_unbound().await?;
      let mut server = UnixStream::from_unbound(core, unbound)?;
      let body = read_frame(&mut server).await?;
      write_frame(&mut server, &body).await?;
      Ok::<_, IoError>(body)
    },
    async move {
      let mut client = UnixStream::connect(client_core, sock_path()).await?;
      write_frame(&mut client, b"unbound").await?;
      assert_eq!(read_frame(&mut client).await?.as_slice(), b"unbound");
      client.shutdown(Shutdown::Write).await
    },
    || {
      let _ = driver.tick();
    },
  );
  expect_ok(client_res, "client exchange");
  assert_eq!(expect_ok(got, "adopted server").as_slice(), b"unbound");
}

#[test]
fn connect_refused_and_bind_in_use() {
  let (driver, core) = setup();

  let err = match block_on_steps(UnixStream::connect(core.clone(), sock_path()), || {
    let _ = driver.tick();
  }) {
    Ok(_) => panic!("connect without a listener must fail"),
    Err(err) => err,
  };
  assert_eq!(err.kind(), io::ErrorKind::ConnectionRefused);

  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let err = match UnixListener::bind(core.clone(), sock_path()) {
    Ok(_) => panic!("binding a live path must fail"),
    Err(err) => err,
  };
  assert_eq!(err.kind(), io::ErrorKind::AddrInUse);

  block_on_steps(listener.close(), || {
    let _ = driver.tick();
  })
  .expect("close listener");
  let err = match block_on_steps(UnixStream::connect(core, sock_path()), || {
    let _ = driver.tick();
  }) {
    Ok(_) => panic!("connect after listener close must fail"),
    Err(err) => err,
  };
  assert_eq!(err.kind(), io::ErrorKind::ConnectionRefused);
}

#[test]
fn listener_drop_releases_the_path_at_once() {
  let (_driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  // The drop releases the endpoint on this thread instead of queueing a close
  // task on the core.
  let ctx = CoreContext::new();
  {
    let _guard = ctx.enter();
    drop(listener);
    assert!(
      !ctx.has_active(),
      "a synchronous drop must not schedule work on the core"
    );
  }
  // The released endpoint no longer holds the path, so a fresh listener binds it.
  let listener = UnixListener::bind(core, sock_path()).expect("rebind after drop");
  drop(listener);
}

#[test]
fn shutdown_write_then_write_error() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let (mut client, mut server) = connected_pair(&driver, &core, &listener);

  block_on_steps(client.shutdown(Shutdown::Write), || {
    let _ = driver.tick();
  })
  .expect("half close");
  let (res, _buf) = block_on_steps(client.write(vec![7u8; 4]), || {
    let _ = driver.tick();
  });
  let err = match res {
    Ok(_) => panic!("write after half close must fail"),
    Err(err) => err,
  };
  assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);

  // The peer sees end of input once the queued bytes are drained.
  let (res, _buf) = block_on_steps(server.read(vec![0u8; 4]), || {
    let _ = driver.tick();
  });
  assert_eq!(res.expect("peer end of input"), 0);
}

#[test]
fn close_notifies_peer() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let (client, mut server) = connected_pair(&driver, &core, &listener);

  block_on_steps(
    async {
      client.close().await?;
      let (res, _buf) = server.read(vec![0u8; 1]).await;
      assert_eq!(res?, 0);
      Ok::<_, IoError>(())
    },
    || {
      let _ = driver.tick();
    },
  )
  .expect("close notifies peer");
}

#[test]
fn handle_pass_round_trip() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let (sender, receiver) = connected_pair(&driver, &core, &listener);
  let handle_li = [7u64, 9u64];

  let (res, _buf) = block_on_steps(sender.send_with_handle(vec![1u8; 3], &handle_li), || {
    let _ = driver.tick();
  });
  res.expect("send with handle");

  let mut out_handle_li = Vec::new();
  let (res, buf) = block_on_steps(
    receiver.recv_with_handle(vec![0u8; 8], &mut out_handle_li),
    || {
      let _ = driver.tick();
    },
  );
  assert_eq!(res.expect("receive with handle"), 3);
  assert!(buf[..3].iter().all(|byte| *byte == 1));
  assert_eq!(out_handle_li, handle_li);
}

#[test]
fn read_half_shutdown_read_ends_input() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let (mut client, mut server) = connected_pair(&driver, &core, &listener);

  expect_ok(
    block_on_steps(
      async {
        let (mut rd, mut wr) = client.split();
        rd.shutdown(Shutdown::Read).await?;
        // The opposite direction stays usable after the read half closes.
        write_frame(&mut wr, b"to-server").await?;
        assert_eq!(read_frame(&mut server).await?.as_slice(), b"to-server");
        let (res, _buf) = rd.read(vec![0u8; 4]).await;
        assert_eq!(res?, 0);
        Ok::<_, IoError>(())
      },
      || {
        let _ = driver.tick();
      },
    ),
    "read half shutdown",
  );
}

#[test]
fn owned_read_half_shutdown_write_ends_output() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let (client, mut server) = connected_pair(&driver, &core, &listener);

  expect_ok(
    block_on_steps(
      async {
        let (rd, mut wr) = client.into_split();
        rd.shutdown(Shutdown::Write).await?;
        let (res, _buf) = wr.write(vec![1u8; 4]).await;
        assert_eq!(
          res
            .expect_err("write after read half shutdown must fail")
            .kind(),
          io::ErrorKind::BrokenPipe
        );
        let (res, _buf) = server.read(vec![0u8; 1]).await;
        assert_eq!(res?, 0);
        Ok::<_, IoError>(())
      },
      || {
        let _ = driver.tick();
      },
    ),
    "owned read half shutdown",
  );
}

#[test]
fn bind_with_backlog_exposes_core() {
  let (driver, core) = setup();
  let listener =
    UnixListener::bind_with_backlog(core.clone(), sock_path(), 8).expect("bind listener");
  assert!(Rc::ptr_eq(listener.net_core().driver_rc(), &driver));

  let (client, server) = connected_pair(&driver, &core, &listener);
  drop((client, server));
}

#[test]
fn driver_sock_shared_across_half() {
  let (driver, core) = setup();
  let listener = UnixListener::bind(core.clone(), sock_path()).expect("bind listener");
  let (mut client, server) = connected_pair(&driver, &core, &listener);
  assert!(Rc::ptr_eq(
    AsDriverSock::<MockDriver>::driver(&client),
    &driver
  ));

  {
    let (rd, wr) = client.split();
    assert!(Rc::ptr_eq(AsDriverSock::<MockDriver>::driver(&rd), &driver));
    assert!(Rc::ptr_eq(AsDriverSock::<MockDriver>::driver(&wr), &driver));
    assert!(ptr::eq(
      AsDriverSock::<MockDriver>::driver_sock(&rd),
      AsDriverSock::<MockDriver>::driver_sock(&wr),
    ));
  }

  let (rd, wr) = client.into_split();
  assert!(Rc::ptr_eq(AsDriverSock::<MockDriver>::driver(&rd), &driver));
  assert!(Rc::ptr_eq(AsDriverSock::<MockDriver>::driver(&wr), &driver));
  assert!(ptr::eq(
    AsDriverSock::<MockDriver>::driver_sock(&rd),
    AsDriverSock::<MockDriver>::driver_sock(&wr),
  ));
  drop((rd, wr, server));
}

/// Loopback runs on the real platform backend.
#[cfg(all(
  not(miri),
  any(target_os = "macos", target_os = "linux", target_os = "windows")
))]
mod os_loopback {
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

  use super::{
    Shutdown, UnixListener, UnixStream, expect_ok, long_payload, read_frame, write_frame,
  };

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
}
