use super::*;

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
    let mut pool = IdleConnPool::<MockDriver, EchoSession>::new(core.clone(), 16).expect("pool");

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
