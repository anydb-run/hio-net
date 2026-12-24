//! Three-way (`Tcp`, `Tls`, `Uds`) half-frame, cancellation, zero-idle-buffer,
//! and single-submission vectored-write verification for `FramedStream` (`N05`).

use core::{
  cell::Cell,
  pin::pin,
  task::{Context, Poll, Waker},
  time::Duration,
};
use std::{env::temp_dir, fs::remove_file, process, rc::Rc};

use hio_buf::{BufPool, WriteRentExt};
use hio_cert::client::{ClientVerifyMode, tls_connector};
use hio_conn::{
  Error, FRAME_HEAD_MAX, FrameCfg, FrameCodec, FrameHead, FramedStream, IoStream, ListenerCfg,
  ManagedFrameRead, NetListener, Result, TlsAcceptorSlot, TlsSource, decode_be_u32,
};
use hio_exec::{Executor, join, sleep, spawn_local, yield_now};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_tcp::TcpStream;
use hio_trait::{
  AsyncReadRent, AsyncReadable, AsyncWriteRent, AsyncWriteRentVec, BufResult, DriverCfg, IoBuf,
  IoBufMut, IoResult, IoVecBuf,
};
use hio_uds::UnixStream;

const CERT_DER: &[u8] = include_bytes!("../../../core/test/fixture/certs/localhost.der");
const KEY_DER: &[u8] = include_bytes!("../../../core/test/fixture/certs/key.der");

struct Codec;

impl FrameCodec for Codec {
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

fn encode_wire(tag: u8, body: &[u8]) -> Vec<u8> {
  let mut head = [0_u8; FRAME_HEAD_MAX];
  Codec::encode(tag, body.len(), &mut head);
  let mut out = Vec::with_capacity(Codec::HEAD_LEN + body.len());
  out.extend_from_slice(&head[..Codec::HEAD_LEN]);
  out.extend_from_slice(body);
  out
}

fn cfg() -> FrameCfg {
  FrameCfg {
    read_chunk: 64,
    flush_threshold: 16 * 1024,
    max_frame: 8192,
    idle_timeout: Some(Duration::from_millis(500)),
  }
}

/// Sends a frame in three fragments (partial header, remainder+partial body, tail)
/// and verifies the receiver reassembles it cleanly and returns buffers to the pool.
async fn verify_half_frame<W, R>(raw_tx: &mut W, rx_ch: &mut FramedStream<R, Codec>)
where
  W: AsyncWriteRent,
  R: AsyncReadRent + AsyncWriteRentVec + AsyncReadable + ManagedFrameRead,
{
  assert_eq!(rx_ch.buffered_in(), 0);
  assert_eq!(rx_ch.pending_out(), 0);

  let body = b"half-frame-payload-check";
  let wire = encode_wire(b'H', body);
  // Split inside the 5-byte header (2 bytes), then middle of body, then remainder.
  for chunk in [&wire[..2], &wire[2..10], &wire[10..]] {
    let (res, _) = raw_tx.write_all(chunk.to_vec()).await;
    res.expect("write half-frame slice");
    yield_now().await;
  }
  raw_tx.flush().await.expect("flush half-frame");

  let frame = rx_ch
    .read_frame()
    .await
    .expect("read reassembled frame")
    .expect("frame present");
  assert_eq!(frame.tag, b'H');
  assert_eq!(frame.body, body);

  // Consumed channel reports zero buffered bytes; dropping/dehydrating releases
  // any empty staging block back to the pool.
  assert_eq!(rx_ch.buffered_in(), 0);
  assert_eq!(rx_ch.pending_out(), 0);
}

/// Starts a `read_frame` with only a partial frame available, cancels it by
/// dropping the future mid-read, and verifies poisoning prevents corruption.
async fn verify_cancel_mid_frame<W, R>(raw_tx: &mut W, rx_ch: &mut FramedStream<R, Codec>)
where
  W: AsyncWriteRent,
  R: AsyncReadRent + AsyncWriteRentVec + AsyncReadable + ManagedFrameRead,
{
  let wire = encode_wire(b'C', b"cancelled-body");
  // Deliver only 3 bytes of the 5-byte header so `read_frame` blocks mid-frame.
  let (res, _) = raw_tx.write_all(wire[..3].to_vec()).await;
  res.expect("write partial frame");
  raw_tx.flush().await.expect("flush partial frame");

  {
    let mut fut = pin!(rx_ch.read_frame());
    let mut cx = Context::from_waker(Waker::noop());
    for _ in 0..8 {
      if matches!(fut.as_mut().poll(&mut cx), Poll::Ready(_)) {
        panic!("partial frame must not complete");
      }
      yield_now().await;
    }
    // Dropping `fut` cancels the in-flight frame read.
  }

  assert!(
    rx_ch.is_poisoned(),
    "cancelled mid-frame read must poison channel"
  );
  assert!(matches!(rx_ch.read_frame().await, Err(Error::Cancelled)));
}

#[test]
fn framed_stream_half_frame_and_cancel_across_tcp_uds_and_tls() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));

    // 1. Plain TCP: half-frame + zero idle buffer + mid-frame cancel.
    {
      let rx_pool = Rc::new(BufPool::new());
      let (c, s) = driver.tcp_pair().expect("tcp_pair");
      let mut tx_io = IoStream::Tcp(TcpStream::from_raw_sock(core.clone(), c));
      let mut rx_ch: FramedStream<IoStream<MockDriver>, Codec> = FramedStream::with_pool(
        IoStream::Tcp(TcpStream::from_raw_sock(core.clone(), s)),
        cfg(),
        Rc::clone(&rx_pool),
      );
      assert_eq!(rx_pool.total_live_block_cnt(), 0);
      verify_half_frame(&mut tx_io, &mut rx_ch).await;
      let idle = rx_ch.into_idle().expect("tcp into_idle");
      assert_eq!(rx_pool.total_live_block_cnt(), 0);
      let mut rx_ch: FramedStream<IoStream<MockDriver>, Codec> = FramedStream::from_idle(idle);
      verify_cancel_mid_frame(&mut tx_io, &mut rx_ch).await;
      drop(rx_ch);
      drop(tx_io);
      sleep(Duration::from_millis(1)).await;
      assert_eq!(rx_pool.total_live_block_cnt(), 0);
    }

    // 2. Unix domain socket: half-frame + zero idle buffer + mid-frame cancel.
    {
      let rx_pool = Rc::new(BufPool::new());
      let uds_path = temp_dir().join(format!("hio_n05_3way_{}.sock", process::id()));
      let _ = remove_file(&uds_path);
      let listener =
        NetListener::bind_uds(core.clone(), &uds_path, ListenerCfg::default()).expect("bind_uds");
      let (cli_res, srv_res) = join(
        UnixStream::connect(core.clone(), &uds_path),
        listener.accept_plain(),
      )
      .await;
      let mut tx_io = IoStream::Uds(cli_res.expect("uds connect"));
      let srv_conn = srv_res.expect("uds accept");
      let mut rx_ch: FramedStream<IoStream<MockDriver>, Codec> =
        FramedStream::with_pool(srv_conn.io, cfg(), Rc::clone(&rx_pool));
      assert_eq!(rx_pool.total_live_block_cnt(), 0);
      verify_half_frame(&mut tx_io, &mut rx_ch).await;
      verify_cancel_mid_frame(&mut tx_io, &mut rx_ch).await;
      drop(rx_ch);
      drop(tx_io);
      sleep(Duration::from_millis(1)).await;
      assert_eq!(rx_pool.total_live_block_cnt(), 0);
      let _ = remove_file(&uds_path);
    }

    // 3. TLS over TCP: half-frame + zero idle buffer + mid-frame cancel.
    {
      let tx_pool = Rc::new(BufPool::new());
      let rx_pool = Rc::new(BufPool::new());
      let connector =
        tls_connector(ClientVerifyMode::NoVerify, Rc::clone(&tx_pool)).expect("connector");
      let acceptor = TlsAcceptorSlot::with_pool(
        TlsSource::der(CERT_DER.to_vec(), KEY_DER.to_vec()),
        Rc::clone(&rx_pool),
      )
      .expect("acceptor");
      let (c, s) = driver.tcp_pair().expect("tls tcp_pair");
      let c_tcp = TcpStream::from_raw_sock(core.clone(), c);
      let s_tcp = TcpStream::from_raw_sock(core, s);
      let tls_acceptor = acceptor.get();
      let (c_tls, s_tls) = join(
        connector.connect("localhost", c_tcp),
        tls_acceptor.accept(s_tcp),
      )
      .await;
      let mut tx_io = IoStream::Tls(c_tls.expect("client handshake"));
      let mut rx_ch: FramedStream<IoStream<MockDriver>, Codec> = FramedStream::with_pool(
        IoStream::Tls(s_tls.expect("server handshake")),
        cfg(),
        Rc::clone(&rx_pool),
      );
      assert_eq!(rx_pool.total_live_block_cnt(), 0);
      verify_half_frame(&mut tx_io, &mut rx_ch).await;
      let idle = rx_ch.into_idle().expect("tls into_idle");
      assert_eq!(rx_pool.total_live_block_cnt(), 0);
      let mut rx_ch: FramedStream<IoStream<MockDriver>, Codec> = FramedStream::from_idle(idle);
      verify_cancel_mid_frame(&mut tx_io, &mut rx_ch).await;
      drop(rx_ch);
      drop(tx_io);
      sleep(Duration::from_millis(1)).await;
      assert_eq!(rx_pool.total_live_block_cnt(), 0);
    }
  });
}

/// Wrapper around `IoStream<MockDriver>` that counts `write_vec` submissions.
struct CountingVecIo {
  inner: IoStream<MockDriver>,
  vec_submit_cnt: Rc<Cell<usize>>,
}

impl AsyncReadable for CountingVecIo {
  async fn readable(&self) -> IoResult<()> {
    self.inner.readable().await
  }

  fn has_buffered_read(&self) -> bool {
    self.inner.has_buffered_read()
  }
}

impl ManagedFrameRead for CountingVecIo {}

impl AsyncReadRent for CountingVecIo {
  async fn read<B: IoBufMut>(&mut self, buf: B) -> BufResult<usize, B> {
    self.inner.read(buf).await
  }
}

impl AsyncWriteRent for CountingVecIo {
  async fn write<B: IoBuf>(&mut self, buf: B) -> BufResult<usize, B> {
    self.inner.write(buf).await
  }

  async fn flush(&mut self) -> IoResult<()> {
    self.inner.flush().await
  }

  async fn shutdown(&mut self) -> IoResult<()> {
    self.inner.shutdown().await
  }
}

impl AsyncWriteRentVec for CountingVecIo {
  async fn write_vec<B: IoVecBuf>(&mut self, buf: B) -> BufResult<usize, B> {
    self.vec_submit_cnt.set(self.vec_submit_cnt.get() + 1);
    self.inner.write_vec(buf).await
  }
}

#[test]
fn two_segment_write_submits_once_and_idle_buffers_drop_to_zero() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let pool = Rc::new(BufPool::new());
    let (c, s) = driver.tcp_pair().expect("tcp_pair");

    let vec_submit_cnt = Rc::new(Cell::new(0_usize));
    let tx_io = CountingVecIo {
      inner: IoStream::Tcp(TcpStream::from_raw_sock(core.clone(), c)),
      vec_submit_cnt: Rc::clone(&vec_submit_cnt),
    };
    let rx_io = IoStream::Tcp(TcpStream::from_raw_sock(core, s));

    // Segment 1 holds up to 4 KiB (minimum pool block); two 3 KiB frames split
    // into `wbuf` + `wbuf_b` and must flush in one vectored submission.
    let small_cfg = FrameCfg {
      read_chunk: 64,
      flush_threshold: 16 * 1024,
      max_frame: 8192,
      idle_timeout: None,
    };
    let mut tx_ch: FramedStream<CountingVecIo, Codec> =
      FramedStream::with_pool(tx_io, small_cfg, Rc::clone(&pool));
    let mut rx_ch: FramedStream<IoStream<MockDriver>, Codec> =
      FramedStream::with_pool(rx_io, small_cfg, Rc::clone(&pool));

    assert_eq!(pool.total_live_block_cnt(), 0);

    let p1 = vec![0x11_u8; 3072];
    let p2 = vec![0x22_u8; 3072];
    tx_ch.push_frame(b'1', &p1).expect("push 1");
    tx_ch.push_frame(b'2', &p2).expect("push 2");
    assert_eq!(tx_ch.write_segment_cnt(), 2);

    let rx_task = spawn_local(async move {
      let f1 = rx_ch.read_frame().await.expect("f1").expect("some");
      assert_eq!(f1.tag, b'1');
      assert_eq!(f1.body, p1.as_slice());
      let f2 = rx_ch.read_frame().await.expect("f2").expect("some");
      assert_eq!(f2.tag, b'2');
      assert_eq!(f2.body, p2.as_slice());
      assert_eq!(rx_ch.buffered_in(), 0);
      rx_ch
    });

    tx_ch.flush().await.expect("vectored flush");
    assert_eq!(vec_submit_cnt.get(), 1);
    assert_eq!(tx_ch.pending_out(), 0);
    assert_eq!(tx_ch.write_segment_cnt(), 0);

    let rx_ch = rx_task.await.expect("rx task");
    drop(tx_ch);
    drop(rx_ch);
    assert_eq!(pool.total_live_block_cnt(), 0);
  });
}
