//! Regression tests for `R5L2_13` (`IdleConnPool` O(aborted + expired) sweep)
//! and `R5L2_14` (`TlsAcceptorSlot` SNI kTLS config, async PEM reload, and
//! targeted wildcard invalidation).

use core::{
  cell::Cell, error::Error as CoreError, num::NonZeroU64, result::Result as CoreResult,
  time::Duration,
};
use std::{
  env::temp_dir,
  fs,
  process::id,
  rc::Rc,
  thread,
  time::{Instant, SystemTime, UNIX_EPOCH},
};

use hio_buf::BufPool;
use hio_cert::{
  CertStoreCfg,
  client::{ClientVerifyMode, tls_connector},
};
use hio_conn::{
  DehydratedOverlay, IdleConnPool, IdleParkReq, IdleSession, IdleSlot, IdleSlotObserver, IdleTake,
  IdleTls, Result, TlsAcceptorSlot, TlsSource, TlsSourceTable,
};
use hio_exec::{Executor, join, sleep, spawn_local, yield_now};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_slab::SlabKey;
use hio_sync::{AbortSource, TryRecvError, mpsc};
use hio_tcp::TcpStream;
use hio_trait::{DriverCfg, IdleEvent, SignalKind};

const CERT_DER: &[u8] = include_bytes!("../../../core/test/fixture/certs/localhost.der");
const ALT_CERT_DER: &[u8] =
  include_bytes!("../../../core/test/fixture/certs/expires_2027_01_01.der");
const KEY_DER: &[u8] = include_bytes!("../../../core/test/fixture/certs/key.der");
const CERT_PEM: &str = include_str!("../../../core/test/fixture/certs/localhost.pem");
const KEY_PEM: &str = include_str!("../../../core/test/fixture/certs/key.pem");

struct SteadySession;

impl IdleSession for SteadySession {
  fn idle_timeout_ms(&self) -> u64 {
    0
  }

  fn dehydrate_overlay(&mut self) -> Option<DehydratedOverlay> {
    None
  }

  fn rehydrate_overlay(&mut self, _payload: &[u8]) -> Result<()> {
    Ok(())
  }
}

#[test]
fn idle_pool_10000_steady_sweeps_reclaim_aborts_without_full_scan() {
  const TOTAL: usize = 10_000;
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let mut pool = IdleConnPool::<MockDriver, SteadySession>::new(core.clone(), 64).expect("pool");

    let target_slot_key = Rc::new(Cell::new(None::<SlabKey>));
    struct CaptureFirst(Rc<Cell<Option<SlabKey>>>);
    impl IdleSlotObserver<SteadySession> for CaptureFirst {
      fn on_insert(&mut self, key: SlabKey, slot: &IdleSlot<SteadySession>) {
        if slot.id() == 5000 {
          self.0.set(Some(key));
        }
      }

      fn on_remove(&mut self, _key: SlabKey, _slot: &IdleSlot<SteadySession>) {}

      fn on_clear(&mut self) {}
    }
    let slots = pool.slot_handle();
    slots.set_observer(CaptureFirst(Rc::clone(&target_slot_key)));

    let t1 = NonZeroU64::new(1).expect("tenant 1");
    let t2 = NonZeroU64::new(2).expect("tenant 2");
    let abort_src = AbortSource::new();
    let mut clients = Vec::with_capacity(TOTAL);
    for idx in 1..=TOTAL {
      let (c, s) = driver.tcp_pair().expect("tcp_pair");
      clients.push(TcpStream::from_raw_sock(core.clone(), c));
      let tenant_id = match idx {
        10 | 20 | 30 => Some(t1),
        40 | 50 => Some(t2),
        _ => None,
      };
      pool
        .park_keyed(
          idx as u64,
          IdleParkReq {
            io: TcpStream::from_raw_sock(core.clone(), s),
            tls: IdleTls::Plain,
            abort: abort_src.token(),
            session: SteadySession,
            idle_timeout_ms: 0,
            deep_delay_ms: 0,
            tenant_id,
            deadline_ms: None,
          },
        )
        .expect("park steady");
    }
    assert_eq!(pool.len(), TOTAL);

    // Repeated sweeps with no triggered aborts and no expired deadlines leave
    // all 10,000 connections parked.
    for _ in 0..100 {
      let out = pool.sweep();
      assert!(out.resumed_li.is_empty());
      assert!(out.expired_li.is_empty());
      assert!(out.lost_id_li.is_empty());
      assert!(out.first_err.is_none());
    }
    assert_eq!(pool.len(), TOTAL);

    // O(1) single-slot abort via `abort_slot`.
    let sk = target_slot_key.get().expect("captured target slab key");
    assert!(slots.abort_slot(sk));
    let out_slot = pool.sweep();
    assert_eq!(out_slot.resumed_li.len(), 1);
    assert_eq!(out_slot.resumed_li[0].id, 5000);
    assert_eq!(pool.len(), TOTAL - 1);

    // Tenant-scoped abort reclaims only `t1` slots while leaving `t2` intact.
    assert_eq!(slots.abort_tenant(t1), 3);
    let out_tenant = pool.sweep();
    let mut ids: Vec<u64> = out_tenant.resumed_li.iter().map(|c| c.id).collect();
    ids.sort_unstable();
    assert_eq!(ids, vec![10, 20, 30]);
    assert_eq!(slots.count_tenant(t2), 2);
    assert_eq!(pool.len(), TOTAL - 4);

    // Parking with an already-aborted token enqueues immediately for the next sweep.
    let pre_aborted = AbortSource::new();
    pre_aborted.abort();
    let (c_pre, s_pre) = driver.tcp_pair().expect("tcp_pair pre");
    clients.push(TcpStream::from_raw_sock(core.clone(), c_pre));
    pool
      .park_keyed(
        (TOTAL + 1) as u64,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core, s_pre),
          tls: IdleTls::Plain,
          abort: pre_aborted.token(),
          session: SteadySession,
          idle_timeout_ms: 0,
          deep_delay_ms: 0,
          tenant_id: None,
          deadline_ms: None,
        },
      )
      .expect("park pre_aborted");
    let out_pre = pool.sweep();
    assert_eq!(out_pre.resumed_li.len(), 1);
    assert_eq!(out_pre.resumed_li[0].id, (TOTAL + 1) as u64);

    let _ = pool.close_remaining();
    let _ = pool.reclaim_idle();
  });
}

#[test]
fn idle_pool_10000_post_park_external_abort_source_reclaims_targeted_slots()
-> CoreResult<(), Box<dyn CoreError>> {
  const TOTAL: usize = 10_000;
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let mut pool = IdleConnPool::<MockDriver, SteadySession>::new(core.clone(), 64)?;

    let steady_abort = AbortSource::new();
    let target_abort = AbortSource::new();
    let mut clients = Vec::with_capacity(TOTAL);
    for idx in 1..=TOTAL {
      let (c, s) = driver.tcp_pair()?;
      clients.push(TcpStream::from_raw_sock(core.clone(), c));
      let abort = if matches!(idx, 100 | 5000 | 9999) {
        target_abort.token()
      } else {
        steady_abort.token()
      };
      pool.park_keyed(
        idx as u64,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core.clone(), s),
          tls: IdleTls::Plain,
          abort,
          session: SteadySession,
          idle_timeout_ms: 0,
          deep_delay_ms: 0,
          tenant_id: None,
          deadline_ms: None,
        },
      )?;
    }
    assert_eq!(pool.len(), TOTAL);
    // Deduplicated watchers spawn only 2 tasks for all 10,000 slots, so a single
    // root yield (`COOP_BUDGET = 61`) guarantees every watcher parks on its AbortToken.
    yield_now().await;

    // Steady sweeps with zero aborts leave every slot parked.
    for _ in 0..100 {
      let out = pool.sweep();
      assert!(out.resumed_li.is_empty());
      assert!(out.expired_li.is_empty());
    }

    // Triggering the external AbortSource after parking must enqueue only its
    // 3 bound slots without scanning the remaining 9,997 steady slots.
    target_abort.abort();
    yield_now().await;
    yield_now().await;
    let out = pool.sweep();
    let mut ids: Vec<u64> = out.resumed_li.iter().map(|conn| conn.id).collect();
    ids.sort_unstable();
    assert_eq!(ids, vec![100, 5000, 9999]);
    assert_eq!(pool.len(), TOTAL - 3);

    // Subsequent sweeps keep all remaining 9,997 connections parked.
    let after = pool.sweep();
    assert!(after.resumed_li.is_empty());
    assert_eq!(pool.len(), TOTAL - 3);

    let _ = pool.close_remaining();
    let _ = pool.reclaim_idle();
    Ok(())
  })
}

#[test]
fn idle_pool_park_without_executor_returns_error_and_rolls_back()
-> CoreResult<(), Box<dyn CoreError>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let mut pool = IdleConnPool::<MockDriver, SteadySession>::new(core.clone(), 16)?;
  let (_client, server) = driver.tcp_pair()?;
  let abort_src = AbortSource::new();

  let res = pool.park_keyed(
    77,
    IdleParkReq {
      io: TcpStream::from_raw_sock(core, server),
      tls: IdleTls::Plain,
      abort: abort_src.token(),
      session: SteadySession,
      idle_timeout_ms: 0,
      deep_delay_ms: 0,
      tenant_id: None,
      deadline_ms: None,
    },
  );
  assert!(res.is_err());
  assert!(pool.is_empty());
  Ok(())
}

#[test]
fn idle_pool_abort_watch_detach_keeps_group_alive_until_last_slot_leaves()
-> CoreResult<(), Box<dyn CoreError>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let mut pool = IdleConnPool::<MockDriver, SteadySession>::new(core.clone(), 16)?;

    let shared_abort = AbortSource::new();
    let detached_abort = AbortSource::new();
    let mut clients = Vec::new();
    let mut park_one = |id: u64, abort| -> CoreResult<_, Box<dyn CoreError>> {
      let (c, s) = driver.tcp_pair()?;
      clients.push(TcpStream::from_raw_sock(core.clone(), c));
      let key = pool.park_keyed(
        id,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core.clone(), s),
          tls: IdleTls::Plain,
          abort,
          session: SteadySession,
          idle_timeout_ms: 0,
          deep_delay_ms: 0,
          tenant_id: None,
          deadline_ms: None,
        },
      )?;
      Ok(key)
    };

    let k1 = park_one(1, shared_abort.token())?;
    let k2 = park_one(2, shared_abort.token())?;
    let _k3 = park_one(3, shared_abort.token())?;
    let k4 = park_one(4, detached_abort.token())?;
    yield_now().await;

    // Detach k1 and k2 (leaving k3 in `shared_abort`) and detach k4 (last in `detached_abort`).
    assert_eq!(pool.close_key(k1), Some(1));
    let resumed = pool.resume_event(IdleEvent {
      key: k2,
      hup: false,
    });
    assert!(matches!(resumed.take, Some(IdleTake::Resumed(conn)) if conn.id == 2));
    assert_eq!(pool.close_key(k4), Some(4));

    detached_abort.abort();
    shared_abort.abort();
    yield_now().await;
    yield_now().await;

    let out = pool.sweep();
    assert_eq!(out.resumed_li.len(), 1);
    assert_eq!(out.resumed_li[0].id, 3);
    assert!(pool.is_empty());
    Ok(())
  })
}

#[test]
fn idle_pool_drop_cancels_abort_watch_tasks() -> CoreResult<(), Box<dyn CoreError>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let (wake, mut wake_rx) = mpsc::channel(1);
    let mut pool =
      IdleConnPool::<MockDriver, SteadySession>::new_with_wake(core.clone(), 16, wake)?;

    let abort_a = AbortSource::new();
    let abort_b = AbortSource::new();
    let mut clients = Vec::with_capacity(3);
    for id in 1..=3_u64 {
      let (c, s) = driver.tcp_pair()?;
      clients.push(TcpStream::from_raw_sock(core.clone(), c));
      let abort = if id <= 2 {
        abort_a.token()
      } else {
        abort_b.token()
      };
      pool.park_keyed(
        id,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core.clone(), s),
          tls: IdleTls::Plain,
          abort,
          session: SteadySession,
          idle_timeout_ms: 0,
          deep_delay_ms: 0,
          tenant_id: None,
          deadline_ms: None,
        },
      )?;
    }
    assert_eq!(pool.len(), 3);

    // Two deduplicated watcher groups (two slots on `abort_a`, one on `abort_b`)
    // are spawned; one executor round parks both tasks on their abort tokens.
    yield_now().await;

    let slots = pool.slot_handle();
    // Drop the pool without `close_remaining()`, then check the external
    // read-only handle still observes every parked slot.
    drop(pool);
    assert_eq!(slots.live_cnt(), 3);

    // The root future resumed inside the previous turn's post-drive `poll_root`,
    // so the first yield returns at the next turn's pre-drive `poll_root` and
    // yields again before `drive_budget_entered` runs in that same turn. Only
    // then does the scheduler poll the cancelled watcher tasks and drop their
    // futures, releasing the wake senders, shared inbox, and abort tokens.
    yield_now().await;
    yield_now().await;
    assert!(wake_rx.is_closed());
    assert!(matches!(wake_rx.try_recv(), Err(TryRecvError::Closed)));

    // Firing both sources after the pool is gone emits no stray wakeup because
    // every deduplicated watcher task has already been torn down.
    abort_a.abort();
    abort_b.abort();
    yield_now().await;
    yield_now().await;
    assert_eq!(slots.live_cnt(), 3);
    assert!(wake_rx.is_closed());
    assert!(matches!(wake_rx.try_recv(), Err(TryRecvError::Closed)));
    Ok(())
  })
}

#[test]
fn wild_neg_index_dedup_and_bounded_eviction_via_acceptor_slot()
-> CoreResult<(), Box<dyn CoreError>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let pool = Rc::new(BufPool::new());

    let table = TlsSourceTable::new();
    let slot = TlsAcceptorSlot::with_pool_table(
      table,
      Rc::clone(&pool),
      vec![b"h2".to_vec()],
      CertStoreCfg::new().with_max_neg_cnt(64),
    )?;

    // 40 distinct misses under `victim.example` plus duplicate retries keep neg_cnt == 40
    // and never re-invoke the loader for already negative-cached child hosts.
    for idx in 0..40_usize {
      let host = format!("sub-{idx}.victim.example");
      assert!(!tls_handshake_sni(&driver, &core, &slot, &pool, &host).await);
    }
    assert_eq!(slot.load_cnt(), Some(40));
    assert_eq!(slot.neg_cnt(), Some(40));

    for idx in 0..10_usize {
      let host = format!("sub-{idx}.victim.example");
      assert!(!tls_handshake_sni(&driver, &core, &slot, &pool, &host).await);
    }
    assert_eq!(slot.load_cnt(), Some(40));
    assert_eq!(slot.neg_cnt(), Some(40));

    // Record 10 misses under `stay.example`, then insert `*.victim.example`:
    // targeted invalidation must evict all 40 `victim.example` entries while
    // preserving every `stay.example` negative entry.
    for idx in 0..10_usize {
      let host = format!("keep-{idx}.stay.example");
      assert!(!tls_handshake_sni(&driver, &core, &slot, &pool, &host).await);
    }
    assert_eq!(slot.load_cnt(), Some(50));
    assert_eq!(slot.neg_cnt(), Some(50));

    slot.insert(
      "*.victim.example",
      TlsSource::der(CERT_DER.to_vec(), KEY_DER.to_vec()),
    )?;
    assert_eq!(slot.neg_cnt(), Some(10));

    // `victim.example` children now handshake cleanly (`load_cnt` loads wildcard once),
    // whereas `stay.example` remains negatively cached without triggering a load.
    assert!(tls_handshake_sni(&driver, &core, &slot, &pool, "sub-0.victim.example").await);
    assert_eq!(slot.load_cnt(), Some(51));
    assert!(tls_handshake_sni(&driver, &core, &slot, &pool, "sub-1.victim.example").await);
    assert_eq!(slot.load_cnt(), Some(51));
    assert!(!tls_handshake_sni(&driver, &core, &slot, &pool, "keep-0.stay.example").await);
    assert_eq!(slot.load_cnt(), Some(51));

    // Flooding past `max_neg_cnt = 64` enforces bounded negative cache size.
    for idx in 0..90_usize {
      let host = format!("flood-{idx}.other.example");
      assert!(!tls_handshake_sni(&driver, &core, &slot, &pool, &host).await);
    }
    assert!(slot.neg_cnt().is_some_and(|cnt| cnt <= 64));

    // Inserting `*.stay.example` clears any remaining `stay.example` negatives and serves them.
    slot.insert(
      "*.stay.example",
      TlsSource::der(CERT_DER.to_vec(), KEY_DER.to_vec()),
    )?;
    assert!(tls_handshake_sni(&driver, &core, &slot, &pool, "keep-0.stay.example").await);
    assert!(tls_handshake_sni(&driver, &core, &slot, &pool, "keep-9.stay.example").await);
    Ok(())
  })
}

async fn tls_handshake_sni(
  driver: &Rc<MockDriver>,
  core: &NetCore<MockDriver>,
  slot: &TlsAcceptorSlot,
  pool: &Rc<BufPool>,
  host: &str,
) -> bool {
  let connector = tls_connector(ClientVerifyMode::NoVerify, Rc::clone(pool)).expect("connector");
  let (c, s) = driver.tcp_pair().expect("tcp_pair");
  let c_tcp = TcpStream::from_raw_sock(core.clone(), c);
  let s_tcp = TcpStream::from_raw_sock(core.clone(), s);
  let acceptor = slot.get();
  let (cli_res, srv_res) = join(
    connector.connect(host, c_tcp),
    acceptor.accept_with_sni(s_tcp),
  )
  .await;
  cli_res.is_ok() && srv_res.is_ok()
}

#[test]
fn tls_acceptor_slot_wildcard_insert_keeps_unrelated_cache_and_sni_accepts() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let pool = Rc::new(BufPool::new());

    let table = TlsSourceTable::new();
    table.insert(
      "b.example",
      TlsSource::der(CERT_DER.to_vec(), KEY_DER.to_vec()),
    );
    table.insert(
      "*.a.example",
      TlsSource::der(CERT_DER.to_vec(), KEY_DER.to_vec()),
    );

    let slot = TlsAcceptorSlot::with_pool_table(
      table,
      Rc::clone(&pool),
      vec![b"h2".to_vec()],
      CertStoreCfg::new(),
    )
    .expect("sni table slot");

    assert!(tls_handshake_sni(&driver, &core, &slot, &pool, "b.example").await);
    assert_eq!(slot.load_cnt(), Some(1));

    assert!(tls_handshake_sni(&driver, &core, &slot, &pool, "one.a.example").await);
    assert_eq!(slot.load_cnt(), Some(2));
    assert!(tls_handshake_sni(&driver, &core, &slot, &pool, "two.a.example").await);
    assert_eq!(slot.load_cnt(), Some(2));

    // Cache a negative answer for an unregistered domain, plus a child under a new wildcard.
    assert!(!tls_handshake_sni(&driver, &core, &slot, &pool, "unknown.c.example").await);
    assert_eq!(slot.load_cnt(), Some(3));
    assert_eq!(slot.neg_cnt(), Some(1));

    assert!(!tls_handshake_sni(&driver, &core, &slot, &pool, "late.d.example").await);
    assert_eq!(slot.load_cnt(), Some(4));
    assert_eq!(slot.neg_cnt(), Some(2));

    // Updating `*.a.example` must invalidate only `*.a.example`, preserving
    // `b.example` and unrelated negative answers without rebuilding the store.
    slot
      .insert(
        "*.a.example",
        TlsSource::der(ALT_CERT_DER.to_vec(), KEY_DER.to_vec()),
      )
      .expect("insert wildcard update");
    assert_eq!(slot.neg_cnt(), Some(2));
    assert!(tls_handshake_sni(&driver, &core, &slot, &pool, "b.example").await);
    assert_eq!(slot.load_cnt(), Some(4));

    assert!(tls_handshake_sni(&driver, &core, &slot, &pool, "one.a.example").await);
    assert_eq!(slot.load_cnt(), Some(5));
    assert!(tls_handshake_sni(&driver, &core, &slot, &pool, "two.a.example").await);
    assert_eq!(slot.load_cnt(), Some(5));

    // Inserting `*.d.example` clears `late.d.example`'s negative entry while leaving
    // `unknown.c.example`'s negative entry and `b.example` intact.
    slot
      .insert(
        "*.d.example",
        TlsSource::der(CERT_DER.to_vec(), KEY_DER.to_vec()),
      )
      .expect("insert *.d.example");
    assert_eq!(slot.neg_cnt(), Some(1));
    assert!(tls_handshake_sni(&driver, &core, &slot, &pool, "b.example").await);
    assert_eq!(slot.load_cnt(), Some(5));
    assert!(tls_handshake_sni(&driver, &core, &slot, &pool, "late.d.example").await);
    assert_eq!(slot.load_cnt(), Some(6));

    // Verify `with_pool_sni` convenience constructor also serves wildcards.
    let sni_slot = TlsAcceptorSlot::with_pool_sni(
      vec![(
        "*.a.example".into(),
        TlsSource::der(CERT_DER.to_vec(), KEY_DER.to_vec()),
      )],
      Rc::clone(&pool),
      vec![b"http/1.1".to_vec()],
    )
    .expect("with_pool_sni");
    assert!(tls_handshake_sni(&driver, &core, &sni_slot, &pool, "sub.a.example").await);
  });
}

#[test]
fn tls_acceptor_slot_arm_reload_on_loads_pem_off_core() {
  let stamp = SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .unwrap_or_default()
    .as_nanos();
  let dir = temp_dir();
  let cert_path = dir.join(format!("hio_conn_r5l2_14_{}_{stamp}.crt", id()));
  let key_path = dir.join(format!("hio_conn_r5l2_14_{}_{stamp}.key", id()));
  fs::write(&cert_path, CERT_PEM).expect("write cert pem");
  fs::write(&key_path, KEY_PEM).expect("write key pem");

  let cert_str = cert_path.to_string_lossy().into_owned();
  let key_str = key_path.to_string_lossy().into_owned();

  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let pool = Rc::new(BufPool::new());
    let slot = TlsAcceptorSlot::with_pool(TlsSource::pem(cert_str, key_str), Rc::clone(&pool))
      .expect("pem slot");

    let initial = slot.get();
    slot.arm_reload_on(Rc::clone(&driver)).expect("arm reload");

    let ticks = Rc::new(Cell::new(0_u32));
    let ticks_bg = Rc::clone(&ticks);
    let ticker = spawn_local(async move {
      for _ in 0..4 {
        sleep(Duration::from_millis(1)).await;
        ticks_bg.set(ticks_bg.get() + 1);
      }
    });

    driver.inject_signal(SignalKind::Hangup);
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline && Rc::ptr_eq(&initial, &slot.get()) {
      sleep(Duration::from_millis(2)).await;
      if Rc::ptr_eq(&initial, &slot.get()) {
        thread::sleep(Duration::from_millis(1));
      }
    }
    ticker.await.expect("ticker");
    assert_eq!(ticks.get(), 4);
    assert!(
      !Rc::ptr_eq(&initial, &slot.get()),
      "SIGHUP reload must install a fresh acceptor via async blocking pool"
    );

    assert!(tls_handshake_sni(&driver, &core, &slot, &pool, "localhost").await);
    slot.reload_async().await.expect("explicit reload_async");
    slot
      .install_async(TlsSource::der(ALT_CERT_DER.to_vec(), KEY_DER.to_vec()))
      .await
      .expect("explicit install_async");
    assert!(tls_handshake_sni(&driver, &core, &slot, &pool, "localhost").await);
  });

  let _ = fs::remove_file(&cert_path);
  let _ = fs::remove_file(&key_path);
}
