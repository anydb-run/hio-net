//! Regression tests for `UR1_26`: `with_pool_table` and `with_pool_sni_cfg` preserve caller
//! `CertStoreCfg::ktls()` without silent override, keeping TLS 1.3 session tickets enabled when
//! `ktls == false` while suppressing them when `ktls == true`.

use core::cell::Cell;
use std::rc::Rc;

use hio_buf::{BufPool, WriteRentExt};
use hio_cert::{
  CertStoreCfg,
  client::{ClientVerifyMode, tls_connector},
};
use hio_conn::{TlsAcceptorSlot, TlsSource, TlsSourceTable};
use hio_exec::{Executor, join};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_tcp::TcpStream;
use hio_tls::TlsConnector;
use hio_trait::{
  AsKtlsFd, AsyncReadRent, AsyncReadRentVec, AsyncReadable, AsyncWriteRent, AsyncWriteRentVec,
  BufResult, DriverCfg, IoBuf, IoBufMut, IoResult, IoVecBuf, IoVecBufMut, KtlsKey, TcpDriver,
};

const CERT_DER: &[u8] = include_bytes!("../../../core/test/fixture/certs/localhost.der");
const KEY_DER: &[u8] = include_bytes!("../../../core/test/fixture/certs/key.der");

struct CountingTcp<D: TcpDriver> {
  inner: TcpStream<D>,
  tx_bytes: Rc<Cell<usize>>,
}

impl<D: TcpDriver> AsyncReadRent for CountingTcp<D> {
  async fn read<B: IoBufMut>(&mut self, buf: B) -> BufResult<usize, B> {
    self.inner.read(buf).await
  }
}

impl<D: TcpDriver> AsyncReadRentVec for CountingTcp<D> {
  async fn read_vec<B: IoVecBufMut>(&mut self, buf: B) -> BufResult<usize, B> {
    self.inner.read_vec(buf).await
  }
}

impl<D: TcpDriver> AsyncWriteRent for CountingTcp<D> {
  async fn write<B: IoBuf>(&mut self, buf: B) -> BufResult<usize, B> {
    let (res, buf) = self.inner.write(buf).await;
    if let Ok(n) = res {
      self.tx_bytes.set(self.tx_bytes.get().saturating_add(n));
    }
    (res, buf)
  }

  async fn flush(&mut self) -> IoResult<()> {
    self.inner.flush().await
  }

  async fn shutdown(&mut self) -> IoResult<()> {
    AsyncWriteRent::shutdown(&mut self.inner).await
  }
}

impl<D: TcpDriver> AsyncWriteRentVec for CountingTcp<D> {
  async fn write_vec<B: IoVecBuf>(&mut self, buf: B) -> BufResult<usize, B> {
    let (res, buf) = self.inner.write_vec(buf).await;
    if let Ok(n) = res {
      self.tx_bytes.set(self.tx_bytes.get().saturating_add(n));
    }
    (res, buf)
  }
}

impl<D: TcpDriver> AsyncReadable for CountingTcp<D> {
  fn has_buffered_read(&self) -> bool {
    self.inner.has_buffered_read()
  }

  async fn readable(&self) -> IoResult<()> {
    self.inner.readable().await
  }
}

impl<D: TcpDriver> AsKtlsFd for CountingTcp<D>
where
  D::Sock: AsKtlsFd,
{
  fn ktls_supported(&self) -> bool {
    self.inner.ktls_supported()
  }

  fn ktls_raw_fd(&self) -> Option<i32> {
    self.inner.ktls_raw_fd()
  }

  fn install_ktls(&self, tx: &KtlsKey, rx: &KtlsKey) -> IoResult<()> {
    self.inner.install_ktls(tx, rx)
  }

  fn ktls_consume_close_notify(&self) -> bool {
    self.inner.ktls_consume_close_notify()
  }
}

async fn exchange_once(
  driver: &Rc<MockDriver>,
  core: &NetCore<MockDriver>,
  connector: &TlsConnector,
  slot: &TlsAcceptorSlot,
  host: &str,
) -> Result<usize, String> {
  let (c, s) = driver
    .tcp_pair()
    .map_err(|err| format!("tcp_pair: {err}"))?;
  let c_tcp = TcpStream::from_raw_sock(core.clone(), c);
  let tx_bytes = Rc::new(Cell::new(0_usize));
  let s_tcp = CountingTcp {
    inner: TcpStream::from_raw_sock(core.clone(), s),
    tx_bytes: Rc::clone(&tx_bytes),
  };
  let acceptor = slot.get();
  let cli_fut = async {
    let mut tls = connector
      .connect(host, c_tcp)
      .await
      .map_err(|err| format!("client connect: {err}"))?;
    let (res, buf) = tls.read(vec![0_u8; 2]).await;
    let n = res.map_err(|err| format!("client read: {err}"))?;
    if &buf[..n] != b"ok" {
      return Err(format!("unexpected payload: {:?}", &buf[..n]));
    }
    Ok::<(), String>(())
  };
  let srv_fut = async {
    let (mut tls, _) = acceptor
      .accept_with_sni(s_tcp)
      .await
      .map_err(|err| format!("server accept: {err}"))?;
    let (res, _) = tls.write_all(b"ok".to_vec()).await;
    res.map_err(|err| format!("server write: {err}"))?;
    tls
      .flush()
      .await
      .map_err(|err| format!("server flush: {err}"))?;
    Ok::<(), String>(())
  };
  let (c_res, s_res) = join(cli_fut, srv_fut).await;
  c_res?;
  s_res?;
  Ok(tx_bytes.get())
}

#[test]
fn with_pool_table_and_sni_cfg_preserve_ktls_and_tls13_tickets() -> Result<(), String> {
  let (driver, _wake) =
    MockDriver::new(&DriverCfg::new()).map_err(|err| format!("mock driver: {err}"))?;
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(Rc::clone(&driver));
    let pool = Rc::new(BufPool::new());
    let src = TlsSource::der(CERT_DER.to_vec(), KEY_DER.to_vec());

    // 1. `with_pool_table(..., with_ktls(false))` keeps TLS 1.3 tickets enabled, so the second
    // connection resumes via PSK without re-sending server certificates.
    let table_no_ktls = TlsSourceTable::new();
    table_no_ktls.insert("localhost", src.clone());
    let slot_no_ktls = TlsAcceptorSlot::with_pool_table(
      table_no_ktls,
      Rc::clone(&pool),
      vec![b"h2".to_vec()],
      CertStoreCfg::new().with_ktls(false),
    )
    .map_err(|err| format!("with_pool_table ktls=false: {err}"))?;
    let conn_a = tls_connector(ClientVerifyMode::NoVerify, Rc::clone(&pool))
      .map_err(|err| format!("connector a: {err}"))?;
    let first_no_ktls = exchange_once(&driver, &core, &conn_a, &slot_no_ktls, "localhost").await?;
    let second_no_ktls =
      exchange_once(&driver, &core, &conn_a, &slot_no_ktls, "localhost").await?;
    assert!(
      second_no_ktls + 200 < first_no_ktls,
      "ktls=false must emit TLS 1.3 tickets and resume on second handshake ({second_no_ktls} vs {first_no_ktls})"
    );

    // 2. `with_pool_table(..., with_ktls(true))` disables TLS 1.3 tickets, forcing full handshake.
    let table_ktls = TlsSourceTable::new();
    table_ktls.insert("localhost", src.clone());
    let slot_ktls = TlsAcceptorSlot::with_pool_table(
      table_ktls,
      Rc::clone(&pool),
      vec![b"h2".to_vec()],
      CertStoreCfg::new().with_ktls(true),
    )
    .map_err(|err| format!("with_pool_table ktls=true: {err}"))?;
    let conn_b = tls_connector(ClientVerifyMode::NoVerify, Rc::clone(&pool))
      .map_err(|err| format!("connector b: {err}"))?;
    let first_ktls = exchange_once(&driver, &core, &conn_b, &slot_ktls, "localhost").await?;
    let second_ktls = exchange_once(&driver, &core, &conn_b, &slot_ktls, "localhost").await?;
    assert!(
      second_ktls >= 1500 && second_ktls.abs_diff(first_ktls) <= 16,
      "ktls=true must suppress TLS 1.3 tickets so no resumption occurs ({second_ktls} vs {first_ktls})"
    );

    // 3. `with_pool_sni` applies default `ktls=true`, while `with_pool_sni_cfg` respects `ktls=false`.
    let slot_sni_default = TlsAcceptorSlot::with_pool_sni(
      vec![("localhost".into(), src.clone())],
      Rc::clone(&pool),
      vec![b"h2".to_vec()],
    )
    .map_err(|err| format!("with_pool_sni: {err}"))?;
    let conn_c = tls_connector(ClientVerifyMode::NoVerify, Rc::clone(&pool))
      .map_err(|err| format!("connector c: {err}"))?;
    let sni_first =
      exchange_once(&driver, &core, &conn_c, &slot_sni_default, "localhost").await?;
    let sni_second =
      exchange_once(&driver, &core, &conn_c, &slot_sni_default, "localhost").await?;
    assert!(
      sni_second >= 1500 && sni_second.abs_diff(sni_first) <= 16,
      "with_pool_sni default ktls=true must suppress TLS 1.3 tickets ({sni_second} vs {sni_first})"
    );

    let slot_sni_cfg = TlsAcceptorSlot::with_pool_sni_cfg(
      vec![("localhost".into(), src)],
      Rc::clone(&pool),
      vec![b"h2".to_vec()],
      CertStoreCfg::new().with_ktls(false),
    )
    .map_err(|err| format!("with_pool_sni_cfg: {err}"))?;
    let conn_d = tls_connector(ClientVerifyMode::NoVerify, Rc::clone(&pool))
      .map_err(|err| format!("connector d: {err}"))?;
    let cfg_first = exchange_once(&driver, &core, &conn_d, &slot_sni_cfg, "localhost").await?;
    let cfg_second = exchange_once(&driver, &core, &conn_d, &slot_sni_cfg, "localhost").await?;
    assert!(
      cfg_second + 200 < cfg_first,
      "with_pool_sni_cfg ktls=false must preserve TLS 1.3 tickets ({cfg_second} vs {cfg_first})"
    );
    Ok(())
  })
}
