//! Deterministic deadline boundaries for the actual idle-pool sweep.

use core::time::Duration;
use std::rc::Rc;

use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_sync::AbortSource;
use hio_tcp::TcpStream;
use hio_trait::DriverCfg;

use crate::{DehydratedOverlay, IdleConnPool, IdleParkReq, IdleSession, IdleTls, Result};

struct Timeout(u64);

impl IdleSession for Timeout {
  fn idle_timeout_ms(&self) -> u64 {
    self.0
  }

  fn dehydrate_overlay(&mut self) -> Option<DehydratedOverlay> {
    None
  }

  fn rehydrate_overlay(&mut self, _payload: &[u8]) -> Result<()> {
    Ok(())
  }
}

#[test]
fn session_timeout_expires_once_from_nonzero_origin() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let mut pool = IdleConnPool::new(core.clone(), 16).expect("pool");
    pool.start -= Duration::from_millis(500);
    let abort = AbortSource::new();
    let park = |pool: &mut IdleConnPool<MockDriver, Timeout>, id, delay| {
      let (_peer, socket) = driver.tcp_pair().expect("pair");
      pool
        .park_keyed(
          id,
          IdleParkReq {
            io: TcpStream::from_raw_sock(core.clone(), socket),
            tls: IdleTls::Plain,
            abort: abort.token(),
            session: Timeout(delay),
            idle_timeout_ms: 0,
            deep_delay_ms: 0,
            tenant_id: None,
            deadline_ms: None,
          },
        )
        .expect("park")
    };
    let before = pool.now_ms();
    let finite = park(&mut pool, 1, 30);
    let after = pool.now_ms();
    let unlimited = park(&mut pool, 2, 0);
    let deadline = pool
      .with_slot(finite, |s| s.idle_deadline_ms())
      .expect("finite");
    assert!(before >= 500);
    assert!((before + 30..=after + 30).contains(&deadline));
    assert_eq!(pool.with_slot(unlimited, |s| s.idle_deadline_ms()), Some(0));
    assert!(pool.sweep_at(deadline - 1).expired_li.is_empty());
    assert_eq!(pool.with_slot(finite, |s| s.id()), Some(1));
    let expired = pool.sweep_at(deadline);
    assert!(expired.first_err.is_none());
    assert_eq!(expired.expired_li.len(), 1);
    assert_eq!(expired.expired_li[0].id, 1);
    assert!(pool.sweep_at(deadline).expired_li.is_empty());
    assert!(pool.with_slot(finite, |s| s.id()).is_none());
    assert_eq!(pool.with_slot(unlimited, |s| s.id()), Some(2));
  });
}
