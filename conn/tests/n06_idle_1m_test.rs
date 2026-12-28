//! Regression test for N06: one million parked idle slots must sweep and
//! reclaim in O(1) without scanning every parked connection.

use core::{cell::RefCell, mem::size_of, num::NonZeroU64, time::Duration};
use std::{rc::Rc, thread, time::Instant};

use hio_conn::{
  DehydratedOverlay, IDLE_SLOT_META_BYTE, IdleConnPool, IdleParkReq, IdleSession, IdleSlot,
  IdleSlotObserver, IdleSweep, IdleTls, Result,
};
use hio_exec::{Executor, sleep, yield_now};
use hio_mock::{MockDriver, MockSock};
use hio_net::NetCore;
use hio_slab::SlabKey;
use hio_sync::AbortSource;
use hio_tcp::TcpStream;
use hio_trait::DriverCfg;

/// Total number of bulk parked connections in the pool.
const TOTAL: usize = 1_000_000;
/// Relative idle timeout of the nine timed connections parked in Phase 4.
const TIMED_IDLE_MS: u64 = 30;
/// Real time slept so those nine deadlines elapse.
const TIMED_SLEEP_MS: u64 = 45;
/// Number of steady-state sweeps repeated in Phase 2.
const SWEEP_ROUND_CNT: usize = 1_000;
/// Upper bound on 1 Hz reclaim ticks driven to converge the slab watermark.
const MAX_RECLAIM_ROUNDS: usize = 64;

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

const _: () = assert!(size_of::<IdleSlot<SteadySession>>() == IDLE_SLOT_META_BYTE);
const _: () = assert!(IDLE_SLOT_META_BYTE <= 112);

/// Records the generation-checked slot keys of three representative parked ids.
struct CaptureKeys {
  keys: Rc<RefCell<[Option<SlabKey>; 3]>>,
}

impl IdleSlotObserver<SteadySession> for CaptureKeys {
  fn on_insert(&mut self, key: SlabKey, slot: &IdleSlot<SteadySession>) {
    let pos = match slot.id() {
      1 => 0,
      500_000 => 1,
      999_999 => 2,
      _ => return,
    };
    self.keys.borrow_mut()[pos] = Some(key);
  }

  fn on_remove(&mut self, _key: SlabKey, _slot: &IdleSlot<SteadySession>) {}

  fn on_clear(&mut self) {}
}

/// Sorted connection ids resumed by a sweep.
fn resumed_ids(sweep: &IdleSweep<MockDriver, SteadySession>) -> Vec<u64> {
  let mut ids: Vec<u64> = sweep.resumed_li.iter().map(|conn| conn.id).collect();
  ids.sort_unstable();
  ids
}

/// Sorted connection ids expired by a sweep.
fn expired_ids(sweep: &IdleSweep<MockDriver, SteadySession>) -> Vec<u64> {
  let mut ids: Vec<u64> = sweep.expired_li.iter().map(|conn| conn.id).collect();
  ids.sort_unstable();
  ids
}

#[test]
fn idle_pool_1m_slots_o1_sweep_and_reclaim_without_full_scan() {
  const _: () = assert!(IDLE_SLOT_META_BYTE <= 112);
  let slot_bytes = size_of::<IdleSlot<SteadySession>>();
  assert_eq!(slot_bytes, IDLE_SLOT_META_BYTE);
  assert!(
    slot_bytes <= 112,
    "IdleSlot metadata grew to {slot_bytes} bytes"
  );

  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let mut pool = IdleConnPool::<MockDriver, SteadySession>::new(core.clone(), 64).expect("pool");
    let slots = pool.slot_handle();

    let captured = Rc::new(RefCell::new([None::<SlabKey>; 3]));
    slots.set_observer(CaptureKeys {
      keys: Rc::clone(&captured),
    });

    let steady_abort = AbortSource::new();
    let target_abort = AbortSource::new();
    let steady_token = steady_abort.token();
    let target_token = target_abort.token();
    let t1 = NonZeroU64::new(1).expect("tenant t1");
    let t2 = NonZeroU64::new(2).expect("tenant t2");

    // UDS pairs avoid the mock driver's bounded TCP ephemeral port range.
    // The peer handles stay alive until Phase 5 so the parked side keeps a
    // live, quiet peer.
    let mut clients: Vec<MockSock> = Vec::with_capacity(TOTAL + 9);

    // Phase 1: park one million connections sharing a constant number of
    // abort watcher groups.
    for idx in 1..=TOTAL {
      let id = idx as u64;
      let (client, server) = driver.uds_pair().expect("uds_pair");
      clients.push(client);
      let (abort, tenant_id) = match id {
        10 | 500_010 | 999_990 => (target_token.clone(), None),
        20 | 30 | 40 => (steady_token.clone(), Some(t1)),
        50 | 60 => (steady_token.clone(), Some(t2)),
        _ => (steady_token.clone(), None),
      };
      pool
        .park_keyed(
          id,
          IdleParkReq {
            io: TcpStream::from_raw_sock(core.clone(), server),
            tls: IdleTls::Plain,
            abort,
            session: SteadySession,
            idle_timeout_ms: 0,
            deep_delay_ms: 0,
            tenant_id,
            deadline_ms: None,
          },
        )
        .expect("park bulk slot");
    }

    // One executor round parks the two deduplicated abort watcher tasks on
    // their tokens before any abort is triggered.
    yield_now().await;

    assert_eq!(clients.len(), TOTAL);
    assert_eq!(pool.len(), TOTAL);
    assert_eq!(slots.live_cnt(), TOTAL);
    assert_eq!(pool.slot_page_cnt(), 1_000_000_usize.div_ceil(64));
    assert_eq!(pool.wheel_node_stat().0, 0);
    assert!(!pool.reclaim_pending());

    let (captured_1, captured_mid, captured_last) = {
      let keys = captured.borrow();
      (
        keys[0].expect("captured slot 1"),
        keys[1].expect("captured slot 500000"),
        keys[2].expect("captured slot 999999"),
      )
    };

    // Phase 2: a thousand sweeps must each be O(1). A full scan of one million
    // slots per sweep would amount to a billion slot visits and take far longer
    // than the one-second budget.
    let sweep_start = Instant::now();
    for _ in 0..SWEEP_ROUND_CNT {
      assert!(!pool.take_sweep_due());
      let sweep = pool.sweep();
      assert!(sweep.resumed_li.is_empty());
      assert!(sweep.expired_li.is_empty());
      assert!(sweep.lost_id_li.is_empty());
      assert!(sweep.first_err.is_none());
      assert!(!pool.reclaim_tick());
    }
    let sweep_elapsed = sweep_start.elapsed();
    assert!(
      sweep_elapsed < Duration::from_secs(1),
      "1000 sweeps over 1,000,000 slots took {sweep_elapsed:?}, indicating a full-slot scan"
    );
    assert_eq!(pool.len(), TOTAL);

    // Phase 3a: direct per-slot cancellation by captured slab key.
    for slot_key in [captured_1, captured_mid, captured_last] {
      assert!(slots.abort_slot(slot_key));
    }
    let slot_sweep = pool.sweep();
    assert!(slot_sweep.expired_li.is_empty());
    assert!(slot_sweep.lost_id_li.is_empty());
    assert!(slot_sweep.first_err.is_none());
    assert_eq!(resumed_ids(&slot_sweep), vec![1, 500_000, 999_999]);
    assert_eq!(pool.len(), TOTAL - 3);
    drop(slot_sweep);

    // Phase 3b: an external abort source bound to three parked slots.
    target_abort.abort();
    yield_now().await;
    yield_now().await;
    let target_sweep = pool.sweep();
    assert!(target_sweep.expired_li.is_empty());
    assert!(target_sweep.lost_id_li.is_empty());
    assert!(target_sweep.first_err.is_none());
    assert_eq!(resumed_ids(&target_sweep), vec![10, 500_010, 999_990]);
    assert_eq!(pool.len(), TOTAL - 6);
    drop(target_sweep);

    // Phase 3c: tenant-scoped cancellation leaves the other tenant intact.
    assert_eq!(slots.abort_tenant(t1), 3);
    let tenant_sweep = pool.sweep();
    assert!(tenant_sweep.expired_li.is_empty());
    assert!(tenant_sweep.lost_id_li.is_empty());
    assert!(tenant_sweep.first_err.is_none());
    assert_eq!(resumed_ids(&tenant_sweep), vec![20, 30, 40]);
    assert_eq!(slots.count_tenant(t1), 0);
    assert_eq!(slots.count_tenant(t2), 2);
    assert_eq!(pool.len(), 999_991);
    drop(tenant_sweep);

    // Phase 4: nine timed connections restore the pool to one million slots
    // and arm nine wheel nodes.
    let timed_ids: Vec<u64> = (1..=9_u64).map(|offset| TOTAL as u64 + offset).collect();
    for &id in &timed_ids {
      let (client, server) = driver.uds_pair().expect("uds_pair timed");
      clients.push(client);
      pool
        .park_keyed(
          id,
          IdleParkReq {
            io: TcpStream::from_raw_sock(core.clone(), server),
            tls: IdleTls::Plain,
            abort: steady_token.clone(),
            session: SteadySession,
            idle_timeout_ms: TIMED_IDLE_MS,
            deep_delay_ms: 0,
            tenant_id: None,
            deadline_ms: None,
          },
        )
        .expect("park timed slot");
    }
    assert_eq!(pool.len(), TOTAL);
    assert_eq!(pool.wheel_node_stat().0, 9);

    // An immediate sweep must not expire a still-fresh deadline.
    let immediate = pool.sweep();
    assert!(immediate.expired_li.is_empty());
    assert!(immediate.resumed_li.is_empty());
    assert!(immediate.lost_id_li.is_empty());
    assert!(immediate.first_err.is_none());
    assert_eq!(pool.wheel_node_stat().0, 9);
    drop(immediate);

    thread::sleep(Duration::from_millis(TIMED_SLEEP_MS));
    assert!(pool.take_sweep_due());
    let expired = pool.sweep();
    assert!(expired.resumed_li.is_empty());
    assert!(expired.lost_id_li.is_empty());
    assert!(expired.first_err.is_none());
    assert_eq!(expired_ids(&expired), timed_ids);
    assert_eq!(pool.wheel_node_stat().0, 0);
    assert_eq!(pool.len(), 999_991);
    drop(expired);

    // Phase 5: closing every remaining connection re-arms the 1 Hz reclaim.
    let closed_ids = pool.close_remaining();
    assert_eq!(closed_ids.len(), 999_991);
    assert!(pool.is_empty());
    assert!(pool.reclaim_pending());

    // The slab keeps a burst's pages up to its smoothed watermark, so the
    // watermark contracts by a fixed fraction on each reclaim pass. Drive real
    // 1 Hz reclaim ticks until the estimate reaches zero and the final page is
    // released, bounding the loop so a regression cannot hang the test.
    let mut reclaim_rounds = 0usize;
    while pool.reclaim_pending() && reclaim_rounds < MAX_RECLAIM_ROUNDS {
      driver.advance_clock(Duration::from_secs(2));
      sleep(Duration::from_millis(1)).await;
      assert!(pool.reclaim_tick());
      reclaim_rounds += 1;
    }
    assert!((1..=MAX_RECLAIM_ROUNDS).contains(&reclaim_rounds));
    assert!(!pool.reclaim_pending());
    assert_eq!(pool.slot_page_cnt(), 0);
    assert!(!pool.reclaim_tick());

    drop(clients);
  });
}
