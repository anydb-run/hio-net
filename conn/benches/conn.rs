//! Microbenchmarks for `hio_conn` (`FramedStream`, `IdleConnPool`, `OverlayWriter`/`OverlayReader`).

use core::hint::black_box;
use std::{
  io::{self, Write},
  rc::Rc,
  time::{Duration, Instant},
};

use hio_buf::BufPool;
use hio_conn::{
  DehydratedOverlay, FRAME_HEAD_MAX, FrameCfg, FrameCodec, FrameHead, FramedStream, IdleConnPool,
  IdleParkReq, IdleSession, IdleTls, IoStream, ManagedFrameRead, OverlayReader, OverlayWriter,
  Result as ConnResult, decode_be_u32,
};
use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_sync::AbortSource;
use hio_tcp::TcpStream;
use hio_trait::{AsyncReadRent, AsyncWriteRentVec, DriverCfg};

/// Simple 5-byte tagged big-endian codec: `[tag: u8][total_len: u32]`.
struct TagLenCodec;

impl FrameCodec for TagLenCodec {
  const HEAD_LEN: usize = 5;

  fn parse(head: &[u8], _max_frame: usize) -> ConnResult<FrameHead> {
    let total = decode_be_u32(Some(head), 1)? as usize;
    Ok(FrameHead {
      tag: head[0],
      total,
      body_at: 5,
    })
  }

  fn encode(tag: u8, body_len: usize, head: &mut [u8; FRAME_HEAD_MAX]) {
    head[0] = tag;
    let total = (body_len + 5) as u32;
    head[1..5].copy_from_slice(&total.to_be_bytes());
  }
}

/// Minimal session implementation for `IdleConnPool` benchmarks.
struct BenchSession {
  timeout_ms: u64,
  tag: u32,
  name: String,
}

impl IdleSession for BenchSession {
  fn idle_timeout_ms(&self) -> u64 {
    self.timeout_ms
  }

  fn dehydrate_overlay(&mut self) -> Option<DehydratedOverlay> {
    let writer = OverlayWriter::with_capacity(32)
      .u32(self.tag)
      .str(&self.name)
      .ok()?;
    Some(writer.finish())
  }

  fn rehydrate_overlay(&mut self, payload: &[u8]) -> ConnResult<()> {
    let mut reader = OverlayReader::new(payload);
    self.tag = reader.u32()?;
    let restored = reader.str()?;
    self.name.clear();
    self.name.push_str(restored);
    Ok(())
  }
}

fn bench_overlay_codec(out: &mut impl Write) -> io::Result<()> {
  const ITERS: usize = 200_000;
  let t0 = Instant::now();
  let mut acc = 0_u64;
  for i in 0..ITERS {
    let overlay = OverlayWriter::with_capacity(64)
      .u8(1)
      .u16(5432)
      .u32(i as u32)
      .u64(0x1122_3344_5566_7788)
      .str("tenant_alpha_prod")
      .expect("str")
      .slice(b"prepared_stmt_payload_1234567890")
      .expect("slice")
      .finish();
    let mut r = OverlayReader::new(&overlay.payload);
    acc = acc.wrapping_add(u64::from(r.u8().expect("u8")));
    acc = acc.wrapping_add(u64::from(r.u16().expect("u16")));
    acc = acc.wrapping_add(u64::from(r.u32().expect("u32")));
    acc = acc.wrapping_add(r.u64().expect("u64"));
    acc = acc.wrapping_add(r.str().expect("str").len() as u64);
    acc = acc.wrapping_add(r.slice().expect("slice").len() as u64);
    black_box(&overlay);
  }
  black_box(acc);
  let ns = t0.elapsed().as_nanos() as f64 / ITERS as f64;
  writeln!(out, "overlay_encode_decode: {ns:.2} ns/op ({ITERS} iters)")?;

  let mut reusable = OverlayWriter::with_capacity(128);
  let t1 = Instant::now();
  let mut acc2 = 0_u64;
  for i in 0..ITERS {
    reusable.push_u8(1);
    reusable.push_u16(5432);
    reusable.push_u32(i as u32);
    reusable.push_u64(0x1122_3344_5566_7788);
    reusable.push_str("tenant_alpha_prod").expect("str");
    reusable
      .push_slice(b"prepared_stmt_payload_1234567890")
      .expect("slice");
    let overlay = reusable.finish_reuse();
    let mut r = OverlayReader::new(&overlay.payload);
    acc2 = acc2.wrapping_add(u64::from(r.u8().expect("u8")));
    acc2 = acc2.wrapping_add(u64::from(r.u16().expect("u16")));
    acc2 = acc2.wrapping_add(u64::from(r.u32().expect("u32")));
    acc2 = acc2.wrapping_add(r.u64().expect("u64"));
    acc2 = acc2.wrapping_add(r.str().expect("str").len() as u64);
    acc2 = acc2.wrapping_add(r.slice().expect("slice").len() as u64);
    black_box(&overlay);
  }
  black_box(acc2);
  let ns_reuse = t1.elapsed().as_nanos() as f64 / ITERS as f64;
  writeln!(
    out,
    "overlay_reuse_encode_decode: {ns_reuse:.2} ns/op ({ITERS} iters)"
  )
}

fn bench_framed_throughput(out: &mut impl Write) -> io::Result<()> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let pool = core.shared_pool();
    let (client_sock, server_sock) = driver.tcp_pair().expect("tcp_pair");
    let client_tcp = TcpStream::from_raw_sock(core.clone(), client_sock);
    let server_tcp = TcpStream::from_raw_sock(core, server_sock);

    let cfg = FrameCfg::default();
    let mut tx_ch: FramedStream<IoStream<MockDriver>, TagLenCodec> =
      FramedStream::with_pool(IoStream::Tcp(client_tcp), cfg, Rc::clone(&pool));
    let mut rx_ch: FramedStream<IoStream<MockDriver>, TagLenCodec> =
      FramedStream::with_pool(IoStream::Tcp(server_tcp), cfg, pool);

    const FRAMES: usize = 20_000;
    const BATCH: usize = 64;
    let payload = [0xABu8; 128];

    let t0 = Instant::now();
    let mut tag_sum = 0_u64;
    for _ in 0..(FRAMES / BATCH) {
      for _ in 0..BATCH {
        tx_ch.push_frame(b'Q', &payload).expect("push");
      }
      tx_ch.flush().await.expect("flush");
      for _ in 0..BATCH {
        let frame = rx_ch.read_frame().await.expect("read").expect("eof");
        tag_sum = tag_sum.wrapping_add(u64::from(frame.tag) + frame.body.len() as u64);
      }
    }
    black_box(tag_sum);
    let elapsed = t0.elapsed();
    let ns = elapsed.as_nanos() as f64 / FRAMES as f64;
    let mb_s = (FRAMES * (payload.len() + 5)) as f64 / elapsed.as_secs_f64() / (1024.0 * 1024.0);
    writeln!(
      out,
      "framed_roundtrip_128b_batch64: {ns:.2} ns/frame ({mb_s:.2} MiB/s, {FRAMES} frames)"
    )
  })
}

fn bench_idle_pool_cycle(out: &mut impl Write) -> io::Result<()> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let mut pool =
      IdleConnPool::<MockDriver, BenchSession>::new(core.clone(), Duration::from_secs(1), 64)
        .expect("pool");
    let abort_src = AbortSource::new();
    const ITERS: usize = 10_000;

    let t0 = Instant::now();
    let mut resumed_sum = 0_u64;
    for i in 0..ITERS {
      let (client_sock, server_sock) = driver.tcp_pair().expect("tcp_pair");
      let _keep_client = TcpStream::from_raw_sock(core.clone(), client_sock);
      let server_tcp = TcpStream::from_raw_sock(core.clone(), server_sock);
      let key = pool
        .park_keyed(
          i as u64 + 1,
          IdleParkReq {
            io: server_tcp,
            tls: IdleTls::Plain,
            abort: abort_src.token(),
            session: BenchSession {
              timeout_ms: 5_000,
              tag: i as u32,
              name: "postgres".to_owned(),
            },
            idle_timeout_ms: 0,
            deep_delay_ms: 60_000,
            tenant_id: None,
            deadline_ms: None,
          },
        )
        .expect("park");
      let res = pool.resume_event(hio_trait::IdleEvent { key, hup: false });
      resumed_sum = resumed_sum.wrapping_add(u64::from(res.take.is_some()));
    }
    black_box(resumed_sum);
    let ns_cycle = t0.elapsed().as_nanos() as f64 / ITERS as f64;
    writeln!(
      out,
      "idle_park_resume_cycle: {ns_cycle:.2} ns/op ({ITERS} cycles)"
    )?;

    // Measure sweep overhead across N steady parked connections with no aborts/expiries.
    const PARKED: usize = 2_000;
    let mut clients = Vec::with_capacity(PARKED);
    for i in 0..PARKED {
      let (client_sock, server_sock) = driver.tcp_pair().expect("tcp_pair");
      clients.push(TcpStream::from_raw_sock(core.clone(), client_sock));
      let server_tcp = TcpStream::from_raw_sock(core.clone(), server_sock);
      pool
        .park_keyed(
          i as u64 + 1,
          IdleParkReq {
            io: server_tcp,
            tls: IdleTls::Plain,
            abort: abort_src.token(),
            session: BenchSession {
              timeout_ms: 300_000,
              tag: i as u32,
              name: "steady".to_owned(),
            },
            idle_timeout_ms: 0,
            deep_delay_ms: 300_000,
            tenant_id: None,
            deadline_ms: None,
          },
        )
        .expect("park steady");
    }
    const SWEEPS: usize = 500;
    let t1 = Instant::now();
    let mut swept = 0_usize;
    for _ in 0..SWEEPS {
      let res = pool.sweep();
      swept += res.resumed_li.len() + res.expired_li.len();
    }
    black_box(swept);
    let ns_sweep = t1.elapsed().as_nanos() as f64 / SWEEPS as f64;
    writeln!(
      out,
      "idle_pool_sweep_2000_steady: {ns_sweep:.2} ns/sweep ({SWEEPS} sweeps)"
    )
  })
}

fn ensure_used<S: AsyncReadRent + AsyncWriteRentVec + ManagedFrameRead>(
  _ch: &FramedStream<S, TagLenCodec>,
) {
}
fn ensure_pool_used(_p: &BufPool) {}

fn main() -> io::Result<()> {
  let _ = ensure_used::<IoStream<MockDriver>>;
  let _ = ensure_pool_used;
  let mut out = io::stdout().lock();
  bench_overlay_codec(&mut out)?;
  bench_framed_throughput(&mut out)?;
  bench_idle_pool_cycle(&mut out)?;
  Ok(())
}
