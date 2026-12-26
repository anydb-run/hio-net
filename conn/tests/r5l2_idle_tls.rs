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
  DehydratedOverlay, IdleConnPool, IdleParkReq, IdleSession, IdleSlot, IdleSlotObserver, IdleTls,
  Result, TlsAcceptorSlot, TlsSource, TlsSourceTable,
};
use hio_exec::{Executor, join, sleep, spawn_local, yield_now};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_slab::SlabKey;
use hio_sync::AbortSource;
use hio_tcp::TcpStream;
use hio_trait::{DriverCfg, SignalKind};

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
    // Let all newly spawned AbortToken watcher tasks complete their initial poll
    // (`COOP_BUDGET = 61` per root yield) so they park on their AbortTokens before `abort()`.
    for _ in 0..400 {
      yield_now().await;
    }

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
fn wild_neg_index_100k_dedup_and_ghost_eviction_preserve_live_entries() {
  let table = TlsSourceTable::new();

  // 100,000 distinct misses under one suffix deduplicate in O(1) amortized time.
  for idx in 0..100_000_usize {
    let host = format!("sub-{idx}.victim.example");
    table.record_wild_miss("victim.example", &host);
  }
  assert_eq!(table.wild_neg_stat(), (100_000, 100_000));

  // Duplicate misses allocate nothing new and keep capacity at 100,000.
  for idx in 0..1_000_usize {
    let host = format!("sub-{idx}.victim.example");
    table.record_wild_miss("victim.example", &host);
  }
  assert_eq!(table.wild_neg_stat(), (100_000, 100_000));

  let drained = table.take_wild_misses("victim.example");
  assert_eq!(drained.len(), 100_000);
  assert_eq!(table.wild_neg_stat(), (0, 0));

  // Mixed workload: 90,000 under `a.example` + 10,000 under `b.example`, then
  // `take_wild_misses("a.example")` leaves ghosts in FIFO while live_cnt drops
  // to 10,000. Adding 90,000 under `c.example` must NOT prematurely evict `b.example`.
  for idx in 0..90_000_usize {
    table.record_wild_miss("a.example", &format!("x-{idx}.a.example"));
  }
  for idx in 0..10_000_usize {
    table.record_wild_miss("b.example", &format!("keep-{idx}.b.example"));
  }
  assert_eq!(table.take_wild_misses("a.example").len(), 90_000);
  assert_eq!(table.wild_neg_stat().0, 10_000);

  for idx in 0..90_000_usize {
    table.record_wild_miss("c.example", &format!("c-{idx}.c.example"));
  }
  assert_eq!(table.wild_neg_stat().0, 100_000);
  assert_eq!(table.take_wild_misses("b.example").len(), 10_000);
  assert_eq!(table.wild_neg_stat().0, 90_000);

  // Pushing back past 100,000 live entries bounds both live_cnt and order queue.
  for idx in 0..20_000_usize {
    table.record_wild_miss("d.example", &format!("d-{idx}.d.example"));
  }
  let (live_cnt, order_len) = table.wild_neg_stat();
  assert_eq!(live_cnt, 100_000);
  assert!(order_len <= 200_000);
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
