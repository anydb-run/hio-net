//! Integration and edge-case tests for `hio_conn`.

use core::{
  cell::{Cell, RefCell},
  future::Future,
  time::Duration,
};
use std::{
  env, fs,
  net::{Ipv4Addr, SocketAddr},
  process,
  rc::Rc,
  thread,
};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_cert::CertStoreCfg;
use hio_cert_trait::{CertChain, CertLoader, PrivateKey};
use hio_conn::{
  CoreCfg, CoreHook, CoreServer, DehydratedOverlay, Error, FRAME_HEAD_MAX, FrameCfg, FrameCodec,
  FrameHead, FramedStream, HandshakeOutcome, IDLE_SLOT_META_BYTE, IdleConnPool, IdleParkReq,
  IdleSession, IdleSlot, IdleSlotHandle, IdleSlotObserver, IdleTls, InlineOutcome, IoStream,
  ListenerCfg, NetListener, OverlayReader, OverlayWriter, ProtocolServer, RawConn, Result,
  ResumedConn, RunOutcome, Shutdown, TlsSource, TlsSourceTable, decode_be_u32,
};
use hio_exec::{Executor, now_ns, sleep, spawn_local, timeout};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_sync::{AbortSource, AbortToken};
use hio_tcp::TcpStream;
use hio_trait::{
  BufResult, Cap, Domain, DriverCfg, ErrorKind, IdleEvent, IdleKey, IdleParkResult, IdlePollDriver,
  IoBuf, IoBufMut, IoDriver, IoError, IoResult, IoVecBuf, IoVecBufMut, NetDriver, NetExtDriver,
  PathView, Shutdown as TraitShutdown, SockCfg, SockKeepAlive, SockType, TcpDriver, UdsDriver,
};

/// Test codec: `[tag: u8][total_len: be u32][body...]`.
struct TestCodec;

impl FrameCodec for TestCodec {
  const HEAD_LEN: usize = 5;

  fn parse(head: &[u8], max_frame: usize) -> Result<FrameHead> {
    let total = decode_be_u32(Some(head), 1)? as usize;
    if total < Self::HEAD_LEN {
      return Err(Error::FrameLength {
        len: total,
        min: Self::HEAD_LEN,
      });
    }
    if total > max_frame {
      return Err(Error::FrameTooLarge {
        len: total,
        limit: max_frame,
      });
    }
    Ok(FrameHead {
      tag: head[0],
      total,
      body_at: 5,
    })
  }

  fn encode(tag: u8, body_len: usize, head: &mut [u8; FRAME_HEAD_MAX]) {
    head[0] = tag;
    let total = (body_len + Self::HEAD_LEN) as u32;
    head[1..5].copy_from_slice(&total.to_be_bytes());
  }
}

struct TestSession {
  timeout_ms: u64,
  user_id: u32,
  db_name: String,
  rehydrated_cnt: usize,
}

impl IdleSession for TestSession {
  fn idle_timeout_ms(&self) -> u64 {
    self.timeout_ms
  }

  fn dehydrate_overlay(&mut self) -> Option<DehydratedOverlay> {
    let mut w = OverlayWriter::with_capacity(64);
    w.push_u32(self.user_id);
    w.push_str(&self.db_name).ok()?;
    Some(w.finish_reuse())
  }

  fn rehydrate_overlay(&mut self, payload: &[u8]) -> Result<()> {
    let mut r = OverlayReader::new(payload);
    self.user_id = r.u32()?;
    self.db_name = r.str()?.to_owned();
    if !r.is_empty() {
      return Err(Error::State("trailing overlay bytes"));
    }
    self.rehydrated_cnt += 1;
    Ok(())
  }
}

#[test]
fn overlay_codec_roundtrip_and_errors() {
  let mut w = OverlayWriter::with_capacity(64);
  w.push_u8(7);
  w.push_u16(5432);
  w.push_u32(42);
  w.push_u64(0xDEAD_BEEF_CAFE_BABE);
  w.push_str("analytics").expect("str");
  w.push_slice(b"\x01\x02\x03").expect("slice");
  assert!(!w.is_empty());
  let overlay = w.finish_reuse();
  assert!(w.is_empty());

  let mut r = OverlayReader::new(&overlay.payload);
  assert_eq!(r.u8().expect("u8"), 7);
  assert_eq!(r.u16().expect("u16"), 5432);
  assert_eq!(r.u32().expect("u32"), 42);
  assert_eq!(r.u64().expect("u64"), 0xDEAD_BEEF_CAFE_BABE);
  assert_eq!(r.str().expect("str"), "analytics");
  assert_eq!(r.slice().expect("slice"), b"\x01\x02\x03");
  assert!(r.is_empty());
  assert!(matches!(r.u8(), Err(Error::State(_))));

  let builder = OverlayWriter::new().u8(1).str("hi").expect("str").finish();
  let mut r2 = OverlayReader::new(&builder.payload);
  assert_eq!(r2.u8().expect("u8"), 1);
  assert_eq!(r2.str().expect("str"), "hi");

  let invalid_utf8 = OverlayWriter::new()
    .slice(&[0xff, 0xfe])
    .expect("slice")
    .finish();
  let mut r3 = OverlayReader::new(&invalid_utf8.payload);
  assert!(matches!(r3.str(), Err(Error::State(_))));
}

#[test]
fn framed_stream_roundtrip_prelude_idle_and_limits() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let pool = core.shared_pool();
    let (client_sock, server_sock) = driver.tcp_pair().expect("tcp_pair");
    let client_tcp = TcpStream::from_raw_sock(core.clone(), client_sock);
    let server_tcp = TcpStream::from_raw_sock(core, server_sock);

    let cfg = FrameCfg {
      read_chunk: 64,
      flush_threshold: 256,
      max_frame: 1024,
      idle_timeout: Some(Duration::from_millis(500)),
    };
    let mut tx_ch: FramedStream<IoStream<MockDriver>, TestCodec> =
      FramedStream::with_pool(IoStream::Tcp(client_tcp), cfg, Rc::clone(&pool));
    let mut rx_ch: FramedStream<IoStream<MockDriver>, TestCodec> = FramedStream::with_prelude(
      IoStream::Tcp(server_tcp),
      cfg,
      Rc::clone(&pool),
      b"P\0\0\0\x07ok",
    );

    let first = rx_ch.read_frame().await.expect("prelude").expect("frame");
    assert_eq!(first.tag, b'P');
    assert_eq!(first.body, b"ok");

    tx_ch.push_frame(b'A', b"hello").expect("push");
    tx_ch.write_frame(b'B', b"world!").await.expect("write");
    tx_ch.flush().await.expect("flush");

    let f1 = rx_ch.read_frame().await.expect("f1").expect("frame");
    assert_eq!(f1.tag, b'A');
    assert_eq!(f1.body, b"hello");

    let f2 = rx_ch.read_frame().await.expect("f2").expect("frame");
    assert_eq!(f2.tag, b'B');
    assert_eq!(f2.body, b"world!");

    assert!(matches!(
      tx_ch.push_frame(b'X', &[0_u8; 2000]),
      Err(Error::FrameTooLarge { .. })
    ));

    let idle = rx_ch.into_idle().expect("into_idle");
    let mut rebuilt: FramedStream<IoStream<MockDriver>, TestCodec> =
      FramedStream::from_idle_prefixed(idle, b"Q\0\0\0\x09ping");
    let f3 = rebuilt
      .read_frame()
      .await
      .expect("prefixed")
      .expect("frame");
    assert_eq!(f3.tag, b'Q');
    assert_eq!(f3.body, b"ping");

    drop(tx_ch);
    assert!(rebuilt.read_frame().await.expect("eof").is_none());
  });
}

#[test]
fn idle_conn_pool_park_inline_deep_sleep_expiry_and_hup() {
  const { assert!(IDLE_SLOT_META_BYTE <= 112) };

  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let mut pool =
      IdleConnPool::<MockDriver, TestSession>::new(core.clone(), Duration::from_millis(50), 16)
        .expect("pool");

    let (client_sock, server_sock) = driver.tcp_pair().expect("tcp_pair");
    let mut client_raw = TcpStream::from_raw_sock(core.clone(), client_sock);
    let server_raw = TcpStream::from_raw_sock(core.clone(), server_sock);
    let abort_src = AbortSource::new();
    let k1 = pool
      .park_keyed(
        1,
        IdleParkReq {
          io: server_raw,
          tls: IdleTls::Plain,
          abort: abort_src.token(),
          session: TestSession {
            timeout_ms: 5_000,
            user_id: 99,
            db_name: "db1".to_owned(),
            rehydrated_cnt: 0,
          },
          idle_timeout_ms: 0,
          deep_delay_ms: 60_000,
          tenant_id: None,
          deadline_ms: None,
        },
      )
      .expect("park k1");
    assert_eq!(pool.len(), 1);
    assert!(pool.overlay_byte() > 0);

    let (wres, _) = client_raw.write_all(b"PING".to_vec()).await;
    wres.expect("write PING");
    let mut rx_buf = [0_u8; 16];
    assert_eq!(pool.try_recv(k1, &mut rx_buf).expect("try_recv"), 4);
    assert_eq!(&rx_buf[..4], b"PING");
    assert_eq!(pool.try_send(k1, b"PONG").expect("try_send"), 4);
    pool.rearm(k1).expect("rearm");

    let (rres, pong) = client_raw.read_exact(vec![0_u8; 4]).await;
    rres.expect("read PONG");
    assert_eq!(&pong, b"PONG");

    let resumed = pool.resume_event(IdleEvent {
      key: k1,
      hup: false,
    });
    match resumed.take {
      Some(hio_conn::IdleTake::Resumed(conn)) => {
        assert_eq!(conn.id, 1);
        assert_eq!(conn.session.user_id, 99);
        assert_eq!(conn.session.db_name, "db1");
        assert_eq!(conn.session.rehydrated_cnt, 1);
      }
      _ => panic!("expected resumed connection"),
    }
    assert!(pool.is_empty());

    let (_c2, s2) = driver.tcp_pair().expect("tcp_pair 2");
    let (_c3, s3) = driver.tcp_pair().expect("tcp_pair 3");
    let (_c4, s4) = driver.tcp_pair().expect("tcp_pair 4");
    let k_deep = pool
      .park_keyed(
        2,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core.clone(), s2),
          tls: IdleTls::Plain,
          abort: abort_src.token(),
          session: TestSession {
            timeout_ms: 5_000,
            user_id: 202,
            db_name: "deep_db".to_owned(),
            rehydrated_cnt: 0,
          },
          idle_timeout_ms: 0,
          deep_delay_ms: 15,
          tenant_id: None,
          deadline_ms: None,
        },
      )
      .expect("park deep");
    let k_exp = pool
      .park_keyed(
        3,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core.clone(), s3),
          tls: IdleTls::Plain,
          abort: abort_src.token(),
          session: TestSession {
            timeout_ms: 20,
            user_id: 303,
            db_name: "exp_db".to_owned(),
            rehydrated_cnt: 0,
          },
          idle_timeout_ms: 0,
          deep_delay_ms: 0,
          tenant_id: None,
          deadline_ms: None,
        },
      )
      .expect("park exp");
    let k_hup = pool
      .park_keyed(
        4,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core.clone(), s4),
          tls: IdleTls::Plain,
          abort: abort_src.token(),
          session: TestSession {
            timeout_ms: 5_000,
            user_id: 404,
            db_name: "hup_db".to_owned(),
            rehydrated_cnt: 0,
          },
          idle_timeout_ms: 0,
          deep_delay_ms: 0,
          tenant_id: None,
          deadline_ms: None,
        },
      )
      .expect("park hup");

    let hup_res = pool.resume_event(IdleEvent {
      key: k_hup,
      hup: true,
    });
    assert!(matches!(hup_res.take, Some(hio_conn::IdleTake::Closed(4))));

    let slots = pool.slot_handle();
    assert_eq!(slots.count_where(|slot| slot.session.user_id == 202), 1);

    thread::sleep(Duration::from_millis(40));
    let sweep = pool.sweep();
    assert_eq!(sweep.expired_li.len(), 1);
    assert_eq!(sweep.expired_li[0].id, 3);

    assert_eq!(slots.abort_where(|slot| slot.session.user_id == 202), 1);
    let sweep2 = pool.sweep();
    assert_eq!(sweep2.resumed_li.len(), 1);
    assert_eq!(sweep2.resumed_li[0].id, 2);
    assert_eq!(sweep2.resumed_li[0].session.db_name, "deep_db");
    assert_eq!(sweep2.resumed_li[0].session.rehydrated_cnt, 1);

    let _ = k_deep;
    let _ = k_exp;
    pool.reclaim_idle();
    assert_eq!(pool.len(), 0);
  });
}

#[test]
fn tls_source_table_matching_and_shutdown_child() {
  let table = TlsSourceTable::new();
  let cert = vec![1_u8, 2, 3];
  let key = vec![4_u8, 5, 6];
  table.insert("API.Example.COM", TlsSource::der(cert.clone(), key.clone()));
  table.insert(
    "*.wild.example.com",
    TlsSource::der(cert.clone(), key.clone()),
  );
  table.set_default(TlsSource::der(cert, key));

  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(driver);
  exec.block_on(async move {
    let res = CertLoader::load(&table, Some("api.example.com"))
      .await
      .expect("load exact");
    assert!(res.is_some());
    assert_eq!(table.load_cnt(), 1);
    assert!(
      CertLoader::load(&table, Some("a.wild.example.com"))
        .await
        .expect("load wild")
        .is_some()
    );
    assert!(
      CertLoader::load(&table, None)
        .await
        .expect("load default")
        .is_some()
    );
    assert_eq!(table.load_cnt(), 3);

    let _ = CertStoreCfg::default();

    let parent = Shutdown::new();
    let child = parent.child();
    assert!(!parent.hit());
    assert!(!child.hit());
    parent.trigger();
    assert!(parent.hit());
    child.wait().await;
    assert!(child.hit());
  });
}

struct EchoProtocol {
  inline_cnt: Rc<Cell<u32>>,
  cancel_hit: Rc<Cell<u32>>,
}

struct EchoSession {
  tag: u8,
}

impl IdleSession for EchoSession {
  fn idle_timeout_ms(&self) -> u64 {
    10_000
  }

  fn dehydrate_overlay(&mut self) -> Option<DehydratedOverlay> {
    Some(OverlayWriter::with_capacity(4).u8(self.tag).finish())
  }

  fn rehydrate_overlay(&mut self, payload: &[u8]) -> Result<()> {
    let mut r = OverlayReader::new(payload);
    self.tag = r.u8()?;
    Ok(())
  }
}

impl ProtocolServer<MockDriver> for EchoProtocol {
  type Conn = TcpStream<MockDriver>;
  type Idle = EchoSession;

  async fn handshake(
    &self,
    raw: RawConn<MockDriver>,
    _abort: AbortToken,
  ) -> Result<HandshakeOutcome<Self::Conn>> {
    match raw {
      RawConn::Tcp(io, _) => Ok(HandshakeOutcome::Conn(io)),
      RawConn::Uds(_) => Err(Error::NotTcp),
    }
  }

  async fn run_active(
    &self,
    conn: Self::Conn,
    _abort: AbortToken,
    _idle_park_delay: Duration,
  ) -> RunOutcome<MockDriver, Self::Idle> {
    RunOutcome::Idle(Box::new(IdleParkReq {
      io: conn,
      tls: IdleTls::Plain,
      abort: AbortSource::new().token(),
      session: EchoSession { tag: 9 },
      idle_timeout_ms: 0,
      deep_delay_ms: 0,
      tenant_id: None,
      deadline_ms: None,
    }))
  }

  async fn resume(
    &self,
    mut idle: ResumedConn<MockDriver, Self::Idle>,
    _abort: AbortToken,
  ) -> Result<Self::Conn> {
    if !idle.rx_prefix.is_empty() {
      let (res, _) = idle.io.write_all(idle.rx_prefix).await;
      res?;
    }
    Ok(idle.io)
  }

  fn try_inline_idle(
    &self,
    slot: &mut Self::Idle,
    rx_buf: &[u8],
    tx_buf: &mut Vec<u8>,
  ) -> InlineOutcome {
    if rx_buf.starts_with(b"PING") {
      self.inline_cnt.set(self.inline_cnt.get() + 1);
      tx_buf.push(b'P');
      tx_buf.push(slot.tag);
      return InlineOutcome::Handled { consumed: 4 };
    }
    InlineOutcome::Unpark
  }

  fn handle_cancel(&self, id: u64, secret: &[u8]) -> bool {
    if id == 77 && secret == b"sec" {
      self.cancel_hit.set(self.cancel_hit.get() + 1);
      return true;
    }
    false
  }
}

struct EchoHook {
  closed_cnt: Rc<Cell<u32>>,
  shutdown_cnt: Rc<Cell<u32>>,
  idle_shutdown_li: Rc<RefCell<Vec<u64>>>,
}

impl CoreHook<MockDriver, EchoProtocol> for EchoHook {
  type Lease = ();

  fn conn_accept(&self, _id: u64) -> Result<Self::Lease> {
    Ok(())
  }

  fn conn_started(&self, _id: u64, _conn: &mut TcpStream<MockDriver>) {}

  async fn conn_closed(&self, _id: u64) {
    self.closed_cnt.set(self.closed_cnt.get() + 1);
  }

  fn shutdown_started(&self) {
    self.shutdown_cnt.set(self.shutdown_cnt.get() + 1);
  }

  async fn shutdown_idle(&self, conn: ResumedConn<MockDriver, EchoSession>) {
    self.idle_shutdown_li.borrow_mut().push(conn.id);
  }
}

#[test]
fn core_server_inline_unpark_cancel_and_shutdown() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(driver);
    let listener =
      NetListener::bind_tcp(core.clone(), "127.0.0.1:0", ListenerCfg::default()).expect("bind");
    let addr = listener.tcp_addr().expect("addr");

    let stop = Shutdown::new();
    let inline_cnt = Rc::new(Cell::new(0));
    let cancel_hit = Rc::new(Cell::new(0));
    let closed_cnt = Rc::new(Cell::new(0));
    let shutdown_cnt = Rc::new(Cell::new(0));
    let idle_shutdown_li = Rc::new(RefCell::new(Vec::new()));

    let proto = EchoProtocol {
      inline_cnt: Rc::clone(&inline_cnt),
      cancel_hit: Rc::clone(&cancel_hit),
    };
    let hook = EchoHook {
      closed_cnt: Rc::clone(&closed_cnt),
      shutdown_cnt: Rc::clone(&shutdown_cnt),
      idle_shutdown_li: Rc::clone(&idle_shutdown_li),
    };

    let srv =
      CoreServer::build(listener, proto, hook, CoreCfg::default(), stop.clone()).expect("build");
    let stat = srv.stat();
    let waker = srv.idle_sweep_waker();

    let srv_task = spawn_local(async move {
      srv.run().await.expect("run");
    });

    waker.wake();

    let mut sock = TcpStream::connect(core, addr).await.expect("connect");
    sleep(Duration::from_millis(10)).await;

    let (w1, _) = sock.write_all(b"PING".to_vec()).await;
    w1.expect("write PING");
    let (r1, pong) = sock.read_exact(vec![0_u8; 2]).await;
    r1.expect("read pong");
    assert_eq!(&pong, b"P\x09");

    let (w2, _) = sock.write_all(b"ECHO".to_vec()).await;
    w2.expect("write ECHO");
    let (r2, echo) = sock.read_exact(vec![0_u8; 4]).await;
    r2.expect("read echo");
    assert_eq!(&echo, b"ECHO");

    sleep(Duration::from_millis(10)).await;
    stop.trigger();
    srv_task.await.expect("srv task");

    assert_eq!(inline_cnt.get(), 1);
    assert_eq!(cancel_hit.get(), 0);
    assert_eq!(shutdown_cnt.get(), 1);
    assert_eq!(closed_cnt.get(), 1);
    assert_eq!(idle_shutdown_li.borrow().len(), 1);
    assert_eq!(stat.active(), 0);
    assert_eq!(stat.idle(), 0);
  });
}

struct AdmissionLease {
  dropped_cnt: Rc<Cell<u32>>,
}

impl Drop for AdmissionLease {
  fn drop(&mut self) {
    self.dropped_cnt.set(self.dropped_cnt.get() + 1);
  }
}

struct GuardedHook {
  admit_remaining: Rc<Cell<u32>>,
  accept_cnt: Rc<Cell<u32>>,
  started_cnt: Rc<Cell<u32>>,
  resumed_cnt: Rc<Cell<u32>>,
  closed_cnt: Rc<Cell<u32>>,
  lease_drop_cnt: Rc<Cell<u32>>,
  idle_shutdown_li: Rc<RefCell<Vec<u64>>>,
}

impl CoreHook<MockDriver, GuardedProto> for GuardedHook {
  type Lease = AdmissionLease;

  fn conn_accept(&self, _id: u64) -> Result<Self::Lease> {
    self.accept_cnt.set(self.accept_cnt.get() + 1);
    let rem = self.admit_remaining.get();
    if rem == 0 {
      return Err(Error::State("admission rejected"));
    }
    self.admit_remaining.set(rem - 1);
    Ok(AdmissionLease {
      dropped_cnt: Rc::clone(&self.lease_drop_cnt),
    })
  }

  fn conn_started(&self, _id: u64, _conn: &mut TcpStream<MockDriver>) {
    self.started_cnt.set(self.started_cnt.get() + 1);
  }

  fn conn_resumed(&self, _id: u64, _conn: &mut TcpStream<MockDriver>) {
    self.resumed_cnt.set(self.resumed_cnt.get() + 1);
  }

  async fn conn_closed(&self, _id: u64) {
    self.closed_cnt.set(self.closed_cnt.get() + 1);
  }

  async fn shutdown_idle(&self, conn: ResumedConn<MockDriver, EchoSession>) {
    self.idle_shutdown_li.borrow_mut().push(conn.id);
  }
}

struct GuardedProto {
  handshake_cnt: Rc<Cell<u32>>,
}

impl ProtocolServer<MockDriver> for GuardedProto {
  type Conn = TcpStream<MockDriver>;
  type Idle = EchoSession;

  async fn handshake(
    &self,
    raw: RawConn<MockDriver>,
    _abort: AbortToken,
  ) -> Result<HandshakeOutcome<Self::Conn>> {
    self.handshake_cnt.set(self.handshake_cnt.get() + 1);
    match raw {
      RawConn::Tcp(io, _) => Ok(HandshakeOutcome::Conn(io)),
      RawConn::Uds(_) => Err(Error::NotTcp),
    }
  }

  async fn run_active(
    &self,
    conn: Self::Conn,
    _abort: AbortToken,
    _idle_park_delay: Duration,
  ) -> RunOutcome<MockDriver, Self::Idle> {
    RunOutcome::Idle(Box::new(IdleParkReq {
      io: conn,
      tls: IdleTls::Plain,
      abort: AbortSource::new().token(),
      session: EchoSession { tag: 7 },
      idle_timeout_ms: 0,
      deep_delay_ms: 0,
      tenant_id: None,
      deadline_ms: None,
    }))
  }

  async fn resume(
    &self,
    mut idle: ResumedConn<MockDriver, Self::Idle>,
    _abort: AbortToken,
  ) -> Result<Self::Conn> {
    if !idle.rx_prefix.is_empty() {
      let (res, _) = idle.io.write_all(idle.rx_prefix).await;
      res?;
    }
    Ok(idle.io)
  }
}

#[test]
fn core_server_admission_failure_skips_handshake_and_resume_does_not_double_start() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(driver);
    let listener =
      NetListener::bind_tcp(core.clone(), "127.0.0.1:0", ListenerCfg::default()).expect("bind");
    let addr = listener.tcp_addr().expect("addr");

    let stop = Shutdown::new();
    let admit_remaining = Rc::new(Cell::new(1));
    let accept_cnt = Rc::new(Cell::new(0));
    let handshake_cnt = Rc::new(Cell::new(0));
    let started_cnt = Rc::new(Cell::new(0));
    let resumed_cnt = Rc::new(Cell::new(0));
    let closed_cnt = Rc::new(Cell::new(0));
    let lease_drop_cnt = Rc::new(Cell::new(0));
    let idle_shutdown_li = Rc::new(RefCell::new(Vec::new()));

    let proto = GuardedProto {
      handshake_cnt: Rc::clone(&handshake_cnt),
    };
    let hook = GuardedHook {
      admit_remaining: Rc::clone(&admit_remaining),
      accept_cnt: Rc::clone(&accept_cnt),
      started_cnt: Rc::clone(&started_cnt),
      resumed_cnt: Rc::clone(&resumed_cnt),
      closed_cnt: Rc::clone(&closed_cnt),
      lease_drop_cnt: Rc::clone(&lease_drop_cnt),
      idle_shutdown_li: Rc::clone(&idle_shutdown_li),
    };

    let srv =
      CoreServer::build(listener, proto, hook, CoreCfg::default(), stop.clone()).expect("build");
    let srv_task = spawn_local(async move {
      srv.run().await.expect("run");
    });

    // First connection is admitted, parked, then unparked by client payload -> conn_resumed (not conn_started).
    let mut sock1 = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect1");
    sleep(Duration::from_millis(10)).await;
    let (w1, _) = sock1.write_all(b"WAKE".to_vec()).await;
    w1.expect("write WAKE");
    let (r1, echo) = sock1.read_exact(vec![0_u8; 4]).await;
    r1.expect("read WAKE");
    assert_eq!(&echo, b"WAKE");

    // Second connection hits admission failure before handshake.
    if let Ok(mut sock2) = TcpStream::connect(core, addr).await {
      let (res, _) = sock2.read_exact(vec![0_u8; 1]).await;
      assert!(
        res.is_err(),
        "rejected connection must close cleanly without payload"
      );
    }
    sleep(Duration::from_millis(10)).await;

    stop.trigger();
    srv_task.await.expect("srv task");

    assert_eq!(accept_cnt.get(), 2);
    assert_eq!(handshake_cnt.get(), 1);
    assert_eq!(started_cnt.get(), 1);
    assert_eq!(resumed_cnt.get(), 1);
    assert_eq!(closed_cnt.get(), 1);
    assert_eq!(lease_drop_cnt.get(), 1);
    assert_eq!(idle_shutdown_li.borrow().len(), 1);
  });
}

#[test]
fn tls_source_table_async_pem_offload_and_zero_clone_der() {
  let dir = env::temp_dir();
  let pid = process::id();
  let cert_path = dir.join(format!("hio_conn_rv2_06_{pid}.crt"));
  let key_path = dir.join(format!("hio_conn_rv2_06_{pid}.key"));
  fs::write(
    &cert_path,
    "-----BEGIN CERTIFICATE-----\nTEST\n-----END CERTIFICATE-----\n",
  )
  .expect("write cert");
  fs::write(
    &key_path,
    "-----BEGIN PRIVATE KEY-----\nTEST\n-----END PRIVATE KEY-----\n",
  )
  .expect("write key");

  let table = TlsSourceTable::new();
  table.insert(
    "pem.example.com",
    TlsSource::pem(
      cert_path.to_string_lossy().into_owned(),
      key_path.to_string_lossy().into_owned(),
    ),
  );
  table.insert(
    "missing.example.com",
    TlsSource::pem(
      dir
        .join(format!("hio_conn_rv2_06_missing_{pid}.crt"))
        .to_string_lossy()
        .into_owned(),
      key_path.to_string_lossy().into_owned(),
    ),
  );
  table.insert(
    "der.example.com",
    TlsSource::der(vec![7_u8; 64], vec![9_u8; 32]),
  );

  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(driver);
  exec.block_on(async move {
    let ticks = Rc::new(Cell::new(0_u32));
    let ticks_bg = Rc::clone(&ticks);
    let ticker = spawn_local(async move {
      for _ in 0..3 {
        sleep(Duration::from_millis(1)).await;
        ticks_bg.set(ticks_bg.get() + 1);
      }
    });

    let pem_bundle = CertLoader::load(&table, Some("pem.example.com"))
      .await
      .expect("load pem")
      .expect("pem bundle");
    assert!(matches!(pem_bundle.chain, CertChain::Pem(_)));
    assert!(matches!(pem_bundle.key, PrivateKey::Pem(_)));

    let missing_err = CertLoader::load(&table, Some("missing.example.com"))
      .await
      .expect_err("missing pem must return io error");
    assert!(matches!(missing_err, Error::Io(_)));

    ticker.await.expect("ticker");
    assert_eq!(ticks.get(), 3);

    let first = CertLoader::load(&table, Some("der.example.com"))
      .await
      .expect("load first der")
      .expect("der bundle");
    let (first_cert, first_key) = match (first.chain, first.key) {
      (CertChain::SharedDer(mut chain), PrivateKey::SharedDer(key)) => {
        (chain.pop().expect("leaf der"), key)
      }
      _ => panic!("expected SharedDer bundle"),
    };

    for _ in 0..1000 {
      let next = CertLoader::load(&table, Some("der.example.com"))
        .await
        .expect("load repeated der")
        .expect("der bundle");
      match (next.chain, next.key) {
        (CertChain::SharedDer(chain), PrivateKey::SharedDer(key)) => {
          assert_eq!(chain.len(), 1);
          assert!(Rc::ptr_eq(&first_cert, &chain[0]));
          assert!(Rc::ptr_eq(&first_key, &key));
        }
        _ => panic!("expected SharedDer bundle"),
      }
    }
  });

  let _ = fs::remove_file(&cert_path);
  let _ = fs::remove_file(&key_path);
}

#[test]
fn idle_slot_observer_tracks_insert_and_remove() {
  type ObsEvent = (u8, Option<hio_slab::SlabKey>, u64);
  #[derive(Default)]
  struct Log {
    events: Vec<ObsEvent>,
  }
  struct Obs(Rc<RefCell<Log>>);
  impl IdleSlotObserver<EchoSession> for Obs {
    fn on_insert(&mut self, key: hio_slab::SlabKey, slot: &IdleSlot<EchoSession>) {
      self.0.borrow_mut().events.push((1, Some(key), slot.id()));
    }

    fn on_remove(&mut self, key: hio_slab::SlabKey, slot: &IdleSlot<EchoSession>) {
      self.0.borrow_mut().events.push((2, Some(key), slot.id()));
    }

    fn on_clear(&mut self) {
      self.0.borrow_mut().events.push((3, None, 0));
    }
  }

  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let mut pool =
      IdleConnPool::<MockDriver, EchoSession>::new(core.clone(), Duration::from_millis(50), 16)
        .expect("pool");

    let (_c1, s1) = driver.tcp_pair().expect("tcp_pair 1");
    let (_c2, s2) = driver.tcp_pair().expect("tcp_pair 2");
    let (_c3, s3) = driver.tcp_pair().expect("tcp_pair 3");
    let abort_src = AbortSource::new();

    let _k1 = pool
      .park_keyed(
        11,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core.clone(), s1),
          tls: IdleTls::Plain,
          abort: abort_src.token(),
          session: EchoSession { tag: 1 },
          idle_timeout_ms: 0,
          deep_delay_ms: 0,
          tenant_id: None,
          deadline_ms: None,
        },
      )
      .expect("park 11");

    let log = Rc::new(RefCell::new(Log::default()));
    let handle: IdleSlotHandle<EchoSession> = pool.slot_handle();
    handle.set_observer(Obs(Rc::clone(&log)));
    let sk1 = log.borrow().events[0].1.expect("replayed slab key for 11");

    let k2 = pool
      .park_keyed(
        22,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core.clone(), s2),
          tls: IdleTls::Plain,
          abort: abort_src.token(),
          session: EchoSession { tag: 2 },
          idle_timeout_ms: 0,
          deep_delay_ms: 0,
          tenant_id: None,
          deadline_ms: None,
        },
      )
      .expect("park 22");
    let sk2 = log.borrow().events[1].1.expect("inserted slab key for 22");

    assert!(handle.abort_slot(sk1));
    let swept = pool.sweep();
    assert_eq!(swept.resumed_li.len(), 1);
    assert_eq!(swept.resumed_li[0].id, 11);
    assert_eq!(pool.close_key(k2), Some(22));

    let _k3 = pool
      .park_keyed(
        33,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core, s3),
          tls: IdleTls::Plain,
          abort: abort_src.token(),
          session: EchoSession { tag: 3 },
          idle_timeout_ms: 0,
          deep_delay_ms: 0,
          tenant_id: None,
          deadline_ms: None,
        },
      )
      .expect("park 33");
    let sk3 = log.borrow().events[4].1.expect("inserted slab key for 33");
    assert_eq!(pool.close_remaining(), vec![33]);

    assert_eq!(
      log.borrow().events,
      vec![
        (1, Some(sk1), 11),
        (1, Some(sk2), 22),
        (2, Some(sk1), 11),
        (2, Some(sk2), 22),
        (1, Some(sk3), 33),
        (2, Some(sk3), 33),
        (3, None, 0),
      ]
    );
  });
}

#[test]
fn core_server_transient_accept_errors_retry_without_backoff_sleep() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let listener =
      NetListener::bind_tcp(core.clone(), "127.0.0.1:0", ListenerCfg::default()).expect("bind");
    let addr = listener.tcp_addr().expect("addr");

    let stop = Shutdown::new();
    let proto = EchoProtocol {
      inline_cnt: Rc::new(Cell::new(0)),
      cancel_hit: Rc::new(Cell::new(0)),
    };
    let hook = EchoHook {
      closed_cnt: Rc::new(Cell::new(0)),
      shutdown_cnt: Rc::new(Cell::new(0)),
      idle_shutdown_li: Rc::new(RefCell::new(Vec::new())),
    };
    let cfg = CoreCfg {
      idle_sweep: Duration::from_secs(60),
      ..CoreCfg::default()
    };
    let srv = CoreServer::build(listener, proto, hook, cfg, stop.clone()).expect("build");

    // Inject consecutive transient handshake-reset/abort errors before any connection arrives.
    driver.inject_accept_err(ErrorKind::ConnectionAborted);
    driver.inject_accept_err(ErrorKind::ConnectionReset);
    let start_ns = now_ns();

    let srv_task = spawn_local(async move { srv.run().await });
    let mut sock = TcpStream::connect(core, addr).await.expect("connect");
    let (wres, _) = sock.write_all(b"ECHO".to_vec()).await;
    wres.expect("write ECHO");
    let (rres, echo) = sock.read_exact(vec![0_u8; 4]).await;
    rres.expect("read ECHO");
    assert_eq!(&echo, b"ECHO");

    let elapsed_ns = now_ns().saturating_sub(start_ns);
    assert!(
      elapsed_ns < 50_000_000,
      "transient accept errors must retry without 100ms sleep (elapsed_ns={elapsed_ns})"
    );

    stop.trigger();
    srv_task.await.expect("join").expect("clean shutdown");
  });
}

#[test]
fn core_server_fatal_accept_error_exits_and_surfaces_io_error() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let listener =
      NetListener::bind_tcp(core, "127.0.0.1:0", ListenerCfg::default()).expect("bind");
    let stop = Shutdown::new();
    let proto = EchoProtocol {
      inline_cnt: Rc::new(Cell::new(0)),
      cancel_hit: Rc::new(Cell::new(0)),
    };
    let closed_cnt = Rc::new(Cell::new(0));
    let hook = EchoHook {
      closed_cnt: Rc::clone(&closed_cnt),
      shutdown_cnt: Rc::new(Cell::new(0)),
      idle_shutdown_li: Rc::new(RefCell::new(Vec::new())),
    };
    let srv = CoreServer::build(listener, proto, hook, CoreCfg::default(), stop).expect("build");

    driver.inject_accept_err(ErrorKind::InvalidInput);
    let outcome = timeout(Duration::from_millis(50), srv.run())
      .await
      .expect("fatal accept error must exit server loop immediately");
    match outcome {
      Err(Error::Io(io_err)) => assert_eq!(io_err.kind(), ErrorKind::InvalidInput),
      other => panic!("expected Err(Error::Io(InvalidInput)), got {other:?}"),
    }
    assert_eq!(closed_cnt.get(), 0);
  });
}

#[test]
fn core_server_exits_immediately_on_other_without_os_code() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let listener =
      NetListener::bind_tcp(core, "127.0.0.1:0", ListenerCfg::default()).expect("bind");
    let stop = Shutdown::new();
    let proto = EchoProtocol {
      inline_cnt: Rc::new(Cell::new(0)),
      cancel_hit: Rc::new(Cell::new(0)),
    };
    let closed_cnt = Rc::new(Cell::new(0));
    let hook = EchoHook {
      closed_cnt: Rc::clone(&closed_cnt),
      shutdown_cnt: Rc::new(Cell::new(0)),
      idle_shutdown_li: Rc::new(RefCell::new(Vec::new())),
    };
    let srv = CoreServer::build(listener, proto, hook, CoreCfg::default(), stop).expect("build");

    driver.inject_accept_err(ErrorKind::Other);
    let outcome = timeout(Duration::from_millis(50), srv.run())
      .await
      .expect("codeless ErrorKind::Other accept error must exit server loop immediately");
    match outcome {
      Err(Error::Io(io_err)) => {
        assert_eq!(io_err.kind(), ErrorKind::Other);
        assert_eq!(io_err.raw_os_error(), None);
      }
      other => panic!("expected Err(Error::Io(Other)), got {other:?}"),
    }
    assert_eq!(closed_cnt.get(), 0);
  });
}

struct EnotsockCoreDriver {
  inner: Rc<MockDriver>,
  accept_err: Cell<Option<IoError>>,
}

impl EnotsockCoreDriver {
  fn new(inner: Rc<MockDriver>, os_code: i32) -> Rc<Self> {
    Rc::new(Self {
      inner,
      accept_err: Cell::new(Some(IoError::from_os(ErrorKind::Other, os_code))),
    })
  }
}

impl IoDriver for EnotsockCoreDriver {
  type Wake = <MockDriver as IoDriver>::Wake;

  const CAP: Cap = <MockDriver as IoDriver>::CAP;

  fn cap(&self) -> Cap {
    self.inner.cap()
  }

  fn local_wake(&self) -> Self::Wake {
    self.inner.local_wake()
  }

  fn flush_submit(&self) -> IoResult<usize> {
    self.inner.flush_submit()
  }

  fn submit_wait(&self, timeout: Option<Duration>) -> IoResult<usize> {
    self.inner.submit_wait(timeout)
  }

  fn reclaim_idle(&self) {
    self.inner.reclaim_idle();
  }

  fn has_dirty_reclaim(&self) -> bool {
    self.inner.has_dirty_reclaim()
  }
}

impl NetDriver for EnotsockCoreDriver {
  type UnboundSock = <MockDriver as NetDriver>::UnboundSock;
  type Sock = <MockDriver as NetDriver>::Sock;
  type BufPool = <MockDriver as NetDriver>::BufPool;
  type ManagedBuf = <MockDriver as NetDriver>::ManagedBuf;

  fn sock_open(&self, domain: Domain, ty: SockType, cfg: &SockCfg) -> IoResult<Self::UnboundSock> {
    self.inner.sock_open(domain, ty, cfg)
  }

  fn sock_adopt(&self, unbound: Self::UnboundSock) -> IoResult<Self::Sock> {
    self.inner.sock_adopt(unbound)
  }

  fn buf_pool_new(&self, buf_cap: u16, buf_len: u32) -> IoResult<Self::BufPool> {
    self.inner.buf_pool_new(buf_cap, buf_len)
  }

  fn buf_acquire(&self, pool: &Self::BufPool) -> IoResult<Self::ManagedBuf> {
    self.inner.buf_acquire(pool)
  }

  fn sock_close<'a>(&'a self, sock: Self::Sock) -> impl Future<Output = IoResult<()>> + use<'a> {
    self.inner.sock_close(sock)
  }

  fn sock_drop(&self, sock: Self::Sock) {
    self.inner.sock_drop(sock);
  }
}

impl NetExtDriver for EnotsockCoreDriver {
  fn sock_keepalive(&self, sock: &Self::Sock) -> IoResult<SockKeepAlive> {
    self.inner.sock_keepalive(sock)
  }

  fn set_keepalive(&self, sock: &Self::Sock, cfg: SockKeepAlive) -> IoResult<()> {
    self.inner.set_keepalive(sock, cfg)
  }

  fn sock_linger(&self, sock: &Self::Sock) -> IoResult<Option<Duration>> {
    self.inner.sock_linger(sock)
  }

  fn set_linger(&self, sock: &Self::Sock, dur: Option<Duration>) -> IoResult<()> {
    self.inner.set_linger(sock, dur)
  }

  fn sock_broadcast(&self, sock: &Self::Sock) -> IoResult<bool> {
    self.inner.sock_broadcast(sock)
  }

  fn set_broadcast(&self, sock: &Self::Sock, enabled: bool) -> IoResult<()> {
    self.inner.set_broadcast(sock, enabled)
  }

  fn sock_ip_ttl(&self, sock: &Self::Sock) -> IoResult<u32> {
    self.inner.sock_ip_ttl(sock)
  }

  fn set_ip_ttl(&self, sock: &Self::Sock, ttl: u32) -> IoResult<()> {
    self.inner.set_ip_ttl(sock, ttl)
  }

  fn sock_join_multicast_v4(
    &self,
    sock: &Self::Sock,
    group: Ipv4Addr,
    iface: Ipv4Addr,
  ) -> IoResult<()> {
    self.inner.sock_join_multicast_v4(sock, group, iface)
  }

  fn sock_leave_multicast_v4(
    &self,
    sock: &Self::Sock,
    group: Ipv4Addr,
    iface: Ipv4Addr,
  ) -> IoResult<()> {
    self.inner.sock_leave_multicast_v4(sock, group, iface)
  }

  fn sock_fionread(&self, sock: &Self::Sock) -> IoResult<usize> {
    self.inner.sock_fionread(sock)
  }

  fn sock_recv_peek<'a, B: IoBufMut>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.sock_recv_peek(sock, buf)
  }

  fn udp_recv_vec_from<'a, B: IoVecBufMut>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<(usize, SocketAddr), B>> + use<'a, B> {
    self.inner.udp_recv_vec_from(sock, buf)
  }

  fn udp_send_vec_to<'a, B: IoVecBuf>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
    addr: SocketAddr,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.udp_send_vec_to(sock, buf, addr)
  }
}

impl TcpDriver for EnotsockCoreDriver {
  fn tcp_bind(&self, sock: &Self::Sock, addr: SocketAddr) -> IoResult<()> {
    self.inner.tcp_bind(sock, addr)
  }

  fn tcp_listen(&self, sock: &Self::Sock, backlog: i32) -> IoResult<()> {
    self.inner.tcp_listen(sock, backlog)
  }

  fn tcp_local_addr(&self, sock: &Self::Sock) -> IoResult<SocketAddr> {
    self.inner.tcp_local_addr(sock)
  }

  fn tcp_peer_addr(&self, sock: &Self::Sock) -> IoResult<SocketAddr> {
    self.inner.tcp_peer_addr(sock)
  }

  fn tcp_set_nodelay(&self, sock: &Self::Sock, nodelay: bool) -> IoResult<()> {
    self.inner.tcp_set_nodelay(sock, nodelay)
  }

  fn tcp_accept_unbound<'a>(
    &'a self,
    listener: &'a Self::Sock,
  ) -> impl Future<Output = IoResult<(Self::UnboundSock, SocketAddr)>> + use<'a> {
    let err = self.accept_err.take();
    async move {
      if let Some(err) = err {
        return Err(err);
      }
      self.inner.tcp_accept_unbound(listener).await
    }
  }

  fn tcp_connect<'a>(
    &'a self,
    sock: &'a Self::Sock,
    addr: SocketAddr,
  ) -> impl Future<Output = IoResult<()>> + use<'a> {
    self.inner.tcp_connect(sock, addr)
  }

  fn tcp_connect_with<'a, B: IoBuf>(
    &'a self,
    sock: &'a Self::Sock,
    addr: SocketAddr,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_connect_with(sock, addr, buf)
  }

  fn tcp_recv<'a, B: IoBufMut>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_recv(sock, buf)
  }

  fn tcp_recv_managed<'a>(
    &'a self,
    sock: &'a Self::Sock,
    pool: &'a Self::BufPool,
  ) -> impl Future<Output = IoResult<Self::ManagedBuf>> + use<'a> {
    self.inner.tcp_recv_managed(sock, pool)
  }

  fn tcp_recv_vec<'a, B: IoVecBufMut>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_recv_vec(sock, buf)
  }

  fn tcp_send<'a, B: IoBuf>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_send(sock, buf)
  }

  fn tcp_send_vec<'a, B: IoVecBuf>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_send_vec(sock, buf)
  }

  fn tcp_send_zc<'a, B: IoBuf>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.tcp_send_zc(sock, buf)
  }

  fn tcp_shutdown<'a>(
    &'a self,
    sock: &'a Self::Sock,
    how: TraitShutdown,
  ) -> impl Future<Output = IoResult<()>> + use<'a> {
    self.inner.tcp_shutdown(sock, how)
  }
}

impl UdsDriver for EnotsockCoreDriver {
  fn uds_bind(&self, path: PathView<'_>) -> IoResult<Self::Sock> {
    self.inner.uds_bind(path)
  }

  fn uds_listen(&self, sock: &Self::Sock, backlog: i32) -> IoResult<()> {
    self.inner.uds_listen(sock, backlog)
  }

  fn uds_accept_unbound<'a>(
    &'a self,
    listener: &'a Self::Sock,
  ) -> impl Future<Output = IoResult<Self::UnboundSock>> + use<'a> {
    self.inner.uds_accept_unbound(listener)
  }

  fn uds_connect<'a, 'b>(
    &'a self,
    path: PathView<'b>,
  ) -> impl Future<Output = IoResult<Self::Sock>> + use<'a, 'b> {
    self.inner.uds_connect(path)
  }

  fn uds_recv<'a, B: IoBufMut>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.uds_recv(sock, buf)
  }

  fn uds_send<'a, B: IoBuf>(
    &'a self,
    sock: &'a Self::Sock,
    buf: B,
  ) -> impl Future<Output = BufResult<usize, B>> + use<'a, B> {
    self.inner.uds_send(sock, buf)
  }

  fn uds_shutdown<'a>(
    &'a self,
    sock: &'a Self::Sock,
    how: TraitShutdown,
  ) -> impl Future<Output = IoResult<()>> + use<'a> {
    self.inner.uds_shutdown(sock, how)
  }
}

impl IdlePollDriver for EnotsockCoreDriver {
  type IdleSet<T> = <MockDriver as IdlePollDriver>::IdleSet<T>;

  fn idle_set_new<T>(&self) -> IoResult<Self::IdleSet<T>> {
    self.inner.idle_set_new()
  }

  fn idle_len<T>(set: &Self::IdleSet<T>) -> usize {
    MockDriver::idle_len(set)
  }

  fn idle_page_cnt<T>(set: &Self::IdleSet<T>) -> usize {
    MockDriver::idle_page_cnt(set)
  }

  fn idle_park<T>(
    &self,
    set: &mut Self::IdleSet<T>,
    sock: Self::Sock,
    meta: T,
  ) -> IdleParkResult<(Self::Sock, T)> {
    self.inner.idle_park(set, sock, meta)
  }

  fn idle_get<T>(set: &Self::IdleSet<T>, key: IdleKey) -> Option<&T> {
    MockDriver::idle_get(set, key)
  }

  fn idle_get_mut<T>(set: &mut Self::IdleSet<T>, key: IdleKey) -> Option<&mut T> {
    MockDriver::idle_get_mut(set, key)
  }

  fn idle_try_recv<T>(
    &self,
    set: &mut Self::IdleSet<T>,
    key: IdleKey,
    buf: &mut [u8],
  ) -> IoResult<usize> {
    self.inner.idle_try_recv(set, key, buf)
  }

  fn idle_try_send<T>(
    &self,
    set: &mut Self::IdleSet<T>,
    key: IdleKey,
    buf: &[u8],
  ) -> IoResult<usize> {
    self.inner.idle_try_send(set, key, buf)
  }

  fn idle_rearm<T>(&self, set: &mut Self::IdleSet<T>, key: IdleKey) -> IoResult<()> {
    self.inner.idle_rearm(set, key)
  }

  fn idle_unpark<T>(&self, set: &mut Self::IdleSet<T>, key: IdleKey) -> IoResult<(Self::Sock, T)> {
    self.inner.idle_unpark(set, key)
  }

  fn idle_close<T>(&self, set: &mut Self::IdleSet<T>, key: IdleKey) -> Option<T> {
    self.inner.idle_close(set, key)
  }

  fn idle_reclaim<T>(&self, set: &mut Self::IdleSet<T>) -> usize {
    self.inner.idle_reclaim(set)
  }

  fn idle_has_reclaim<T>(set: &Self::IdleSet<T>) -> bool {
    MockDriver::idle_has_reclaim(set)
  }

  fn idle_rearm_batch<T>(&self, set: &mut Self::IdleSet<T>, key_li: &[IdleKey]) -> IoResult<()> {
    self.inner.idle_rearm_batch(set, key_li)
  }

  fn idle_close_batch<T>(
    &self,
    set: &mut Self::IdleSet<T>,
    key_li: &[IdleKey],
    on_meta: impl FnMut(T),
  ) -> usize {
    self.inner.idle_close_batch(set, key_li, on_meta)
  }

  fn idle_wait<'a, T>(
    &'a self,
    set: &'a mut Self::IdleSet<T>,
    out: &'a mut [IdleEvent],
  ) -> impl Future<Output = IoResult<usize>> + use<'a, T> {
    self.inner.idle_wait(set, out)
  }
}

impl ProtocolServer<EnotsockCoreDriver> for EchoProtocol {
  type Conn = TcpStream<EnotsockCoreDriver>;
  type Idle = EchoSession;

  async fn handshake(
    &self,
    raw: RawConn<EnotsockCoreDriver>,
    _abort: AbortToken,
  ) -> Result<HandshakeOutcome<Self::Conn>> {
    match raw {
      RawConn::Tcp(io, _) => Ok(HandshakeOutcome::Conn(io)),
      RawConn::Uds(_) => Err(Error::NotTcp),
    }
  }

  async fn run_active(
    &self,
    conn: Self::Conn,
    _abort: AbortToken,
    _idle_park_delay: Duration,
  ) -> RunOutcome<EnotsockCoreDriver, Self::Idle> {
    RunOutcome::Idle(Box::new(IdleParkReq {
      io: conn,
      tls: IdleTls::Plain,
      abort: AbortSource::new().token(),
      session: EchoSession { tag: 9 },
      idle_timeout_ms: 0,
      deep_delay_ms: 0,
      tenant_id: None,
      deadline_ms: None,
    }))
  }

  async fn resume(
    &self,
    mut idle: ResumedConn<EnotsockCoreDriver, Self::Idle>,
    _abort: AbortToken,
  ) -> Result<Self::Conn> {
    if !idle.rx_prefix.is_empty() {
      let (res, _) = idle.io.write_all(idle.rx_prefix).await;
      res?;
    }
    Ok(idle.io)
  }
}

impl CoreHook<EnotsockCoreDriver, EchoProtocol> for EchoHook {
  type Lease = ();

  fn conn_accept(&self, _id: u64) -> Result<Self::Lease> {
    Ok(())
  }

  fn conn_started(&self, _id: u64, _conn: &mut TcpStream<EnotsockCoreDriver>) {}

  async fn conn_closed(&self, _id: u64) {
    self.closed_cnt.set(self.closed_cnt.get() + 1);
  }
}

#[test]
fn core_server_exits_immediately_on_enotsock() {
  #[cfg(any(
    target_os = "macos",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd",
    target_os = "dragonfly"
  ))]
  const ENOTSOCK: i32 = 38;
  #[cfg(target_os = "windows")]
  const ENOTSOCK: i32 = 10038;
  #[cfg(not(any(
    target_os = "macos",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd",
    target_os = "dragonfly",
    target_os = "windows"
  )))]
  const ENOTSOCK: i32 = 88;

  let (mock, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&mock));
  exec.block_on(async move {
    let driver = EnotsockCoreDriver::new(Rc::clone(&mock), ENOTSOCK);
    let core = NetCore::new(driver);
    let listener =
      NetListener::bind_tcp(core, "127.0.0.1:0", ListenerCfg::default()).expect("bind");
    let stop = Shutdown::new();
    let proto = EchoProtocol {
      inline_cnt: Rc::new(Cell::new(0)),
      cancel_hit: Rc::new(Cell::new(0)),
    };
    let closed_cnt = Rc::new(Cell::new(0));
    let hook = EchoHook {
      closed_cnt: Rc::clone(&closed_cnt),
      shutdown_cnt: Rc::new(Cell::new(0)),
      idle_shutdown_li: Rc::new(RefCell::new(Vec::new())),
    };
    let srv = CoreServer::build(listener, proto, hook, CoreCfg::default(), stop).expect("build");

    let outcome = timeout(Duration::from_millis(50), srv.run())
      .await
      .expect("ENOTSOCK accept error must exit CoreServer immediately without 100ms retry");
    match outcome {
      Err(Error::Io(io_err)) => {
        assert_eq!(io_err.kind(), ErrorKind::Other);
        assert_eq!(io_err.raw_os_error(), Some(ENOTSOCK));
      }
      other => panic!("expected Err(Error::Io(ENOTSOCK)), got {other:?}"),
    }
    assert_eq!(closed_cnt.get(), 0);
  });
}
