//! Observable verification tests for `IdleParkReq.{idle_timeout_ms, tenant_id, deadline_ms}` in `hio_conn`.

use core::{mem::size_of, num::NonZeroU64, time::Duration};
use std::{rc::Rc, thread};

use hio_conn::{
  DehydratedOverlay, IDLE_SLOT_META_BYTE, IdleConnPool, IdleParkReq, IdleSession, IdleSlot,
  IdleTls, Result,
};
use hio_exec::{Executor, sleep, try_now_ms};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_sync::AbortSource;
use hio_tcp::TcpStream;
use hio_trait::DriverCfg;

/// Session whose `IdleSession::idle_timeout_ms()` can differ from `IdleParkReq::idle_timeout_ms`.
struct ReqSession {
  session_timeout_ms: u64,
}

impl IdleSession for ReqSession {
  fn idle_timeout_ms(&self) -> u64 {
    self.session_timeout_ms
  }

  fn dehydrate_overlay(&mut self) -> Option<DehydratedOverlay> {
    None
  }

  fn rehydrate_overlay(&mut self, _payload: &[u8]) -> Result<()> {
    Ok(())
  }
}

#[test]
fn idle_slot_respects_112_byte_meta_limit() {
  let slot_byte = size_of::<IdleSlot<()>>();
  const { assert!(IDLE_SLOT_META_BYTE <= 112) };
  assert_eq!(slot_byte, IDLE_SLOT_META_BYTE);
  assert!(slot_byte <= 112, "IdleSlot<()> grew to {slot_byte} bytes");
}

#[test]
fn idle_park_req_fields_drive_expiry_and_tenant_isolation() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let mut pool =
      IdleConnPool::<MockDriver, ReqSession>::new(core.clone(), Duration::from_millis(20), 16)
        .expect("pool");
    let slots = pool.slot_handle();

    let t1 = NonZeroU64::new(101).expect("tenant 1");
    let t2 = NonZeroU64::new(202).expect("tenant 2");

    // Advance both executor clock and pool Instant clock before parking to prove
    // `deadline_ms` (in `try_now_ms()` domain) translates cleanly into pool time.
    sleep(Duration::from_millis(25)).await;
    thread::sleep(Duration::from_millis(25));

    let (_c1, s1) = driver.tcp_pair().expect("tcp_pair 1");
    let (_c2, s2) = driver.tcp_pair().expect("tcp_pair 2");
    let (_c3, s3) = driver.tcp_pair().expect("tcp_pair 3");
    let (_c4, s4) = driver.tcp_pair().expect("tcp_pair 4");
    let (_c5, s5) = driver.tcp_pair().expect("tcp_pair 5");

    let abort_src = AbortSource::new();

    // 1. `req.idle_timeout_ms` drives expiry even when `session.idle_timeout_ms()` is 0.
    let k1 = pool
      .park_keyed(
        1,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core.clone(), s1),
          tls: IdleTls::Plain,
          abort: abort_src.token(),
          session: ReqSession {
            session_timeout_ms: 0,
          },
          idle_timeout_ms: 20,
          deep_delay_ms: 0,
          tenant_id: Some(t1),
          deadline_ms: None,
        },
      )
      .expect("park 1");

    // 2. `req.deadline_ms` tighter than `req.idle_timeout_ms` drives earlier expiry.
    let now_exec_ms = try_now_ms().expect("executor clock");
    let k2 = pool
      .park_keyed(
        2,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core.clone(), s2),
          tls: IdleTls::Plain,
          abort: abort_src.token(),
          session: ReqSession {
            session_timeout_ms: 60_000,
          },
          idle_timeout_ms: 60_000,
          deep_delay_ms: 0,
          tenant_id: Some(t2),
          deadline_ms: Some(now_exec_ms.saturating_add(20)),
        },
      )
      .expect("park 2");

    // 3. Already-expired `req.deadline_ms` expires on the next sweep without waiting 60 s.
    let k3 = pool
      .park_keyed(
        3,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core.clone(), s3),
          tls: IdleTls::Plain,
          abort: abort_src.token(),
          session: ReqSession {
            session_timeout_ms: 60_000,
          },
          idle_timeout_ms: 60_000,
          deep_delay_ms: 0,
          tenant_id: Some(t1),
          deadline_ms: Some(now_exec_ms.saturating_sub(5)),
        },
      )
      .expect("park 3");

    // 4 & 5. Unlimited idle connections belonging to distinct tenants.
    let k4 = pool
      .park_keyed(
        4,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core.clone(), s4),
          tls: IdleTls::Plain,
          abort: abort_src.token(),
          session: ReqSession {
            session_timeout_ms: 0,
          },
          idle_timeout_ms: 0,
          deep_delay_ms: 0,
          tenant_id: Some(t1),
          deadline_ms: None,
        },
      )
      .expect("park 4");
    let k5 = pool
      .park_keyed(
        5,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core.clone(), s5),
          tls: IdleTls::Plain,
          abort: abort_src.token(),
          session: ReqSession {
            session_timeout_ms: 0,
          },
          idle_timeout_ms: 0,
          deep_delay_ms: 0,
          tenant_id: Some(t2),
          deadline_ms: None,
        },
      )
      .expect("park 5");

    assert_eq!(pool.with_slot(k1, |slot| slot.tenant_id()), Some(Some(t1)));
    assert_eq!(pool.with_slot(k2, |slot| slot.tenant_id()), Some(Some(t2)));
    assert!(
      pool
        .with_slot(k1, |slot| slot.idle_deadline_ms() > 0)
        .unwrap_or(false)
    );
    assert!(
      pool
        .with_slot(k2, |slot| slot.idle_deadline_ms() > 0)
        .unwrap_or(false)
    );
    assert!(
      pool
        .with_slot(k3, |slot| slot.idle_deadline_ms() > 0)
        .unwrap_or(false)
    );
    assert_eq!(
      pool.with_slot(k4, |slot| slot.idle_deadline_ms()),
      Some(0)
    );
    assert_eq!(slots.count_tenant(t1), 3);
    assert_eq!(slots.count_tenant(t2), 2);

    thread::sleep(Duration::from_millis(35));
    let sweep = pool.sweep();
    assert!(sweep.first_err.is_none());
    assert!(sweep.resumed_li.is_empty());
    let mut expired_id_li: Vec<u64> = sweep.expired_li.iter().map(|c| c.id).collect();
    expired_id_li.sort_unstable();
    assert_eq!(expired_id_li, vec![1, 2, 3]);

    // Only unlimited slots 4 (t1) and 5 (t2) remain parked.
    assert_eq!(pool.len(), 2);
    assert_eq!(slots.count_tenant(t1), 1);
    assert_eq!(slots.count_tenant(t2), 1);

    // Tenant isolation: aborting `t1` must leave `t2` untouched.
    assert_eq!(slots.abort_tenant(t1), 1);
    let tenant_sweep = pool.sweep();
    assert!(tenant_sweep.expired_li.is_empty());
    assert_eq!(tenant_sweep.resumed_li.len(), 1);
    assert_eq!(tenant_sweep.resumed_li[0].id, 4);
    assert_eq!(slots.count_tenant(t1), 0);
    assert_eq!(slots.count_tenant(t2), 1);
    assert_eq!(
      pool.with_slot(k5, |slot| (slot.id(), slot.tenant_id())),
      Some((5, Some(t2)))
    );

    // 6. Boundary: deadline_ms = Some(0) with idle_timeout_ms = 0 must NOT mean unlimited (0),
    //    and double abort_tenant must be idempotent while absent tenant returns 0.
    let (_c6, s6) = driver.tcp_pair().expect("tcp_pair 6");
    let t3 = NonZeroU64::new(303).expect("tenant 3");
    let k6 = pool
      .park_keyed(
        6,
        IdleParkReq {
          io: TcpStream::from_raw_sock(core.clone(), s6),
          tls: IdleTls::Plain,
          abort: abort_src.token(),
          session: ReqSession {
            session_timeout_ms: 0,
          },
          idle_timeout_ms: 0,
          deep_delay_ms: 0,
          tenant_id: Some(t3),
          deadline_ms: Some(0),
        },
      )
      .expect("park 6");
    assert!(
      pool
        .with_slot(k6, |slot| slot.idle_deadline_ms() >= 1)
        .unwrap_or(false),
      "Some(0) deadline_ms must clamp to >= 1 instead of 0 (unlimited)"
    );
    thread::sleep(Duration::from_millis(5));
    let sweep_zero = pool.sweep();
    assert_eq!(sweep_zero.expired_li.len(), 1);
    assert_eq!(sweep_zero.expired_li[0].id, 6);
    assert_eq!(slots.abort_tenant(t3), 0);
    assert_eq!(slots.abort_tenant(t2), 1);
    assert_eq!(slots.abort_tenant(t2), 1);
    let final_sweep = pool.sweep();
    assert_eq!(final_sweep.resumed_li.len(), 1);
    assert_eq!(final_sweep.resumed_li[0].id, 5);
    assert_eq!(slots.abort_tenant(t2), 0);
  });
}
