//! Per-core TLS acceptor with ALPN negotiation, shared buffer pool, and reload watch.

mod sweep;

use core::{
  cell::{Cell, RefCell},
  future::{Future, ready},
  result::Result as CoreResult,
};
use std::{borrow::Cow, fs, io::Error as StdIoError, rc::Rc};

use hio_buf::BufPool;
use hio_cert::{
  CertStore, CertStoreCfg, ExecClock,
  bundle::build_ktls_server_cfg,
  host::{norm_host, wildcard_suffix},
};
use hio_cert_trait::{CertBundle, CertLoader, CertScope, ExpiredCert};
use hio_signal::{SignalWatch, watch_reload_with};
use hio_sync::mpsc;
use hio_tls::{SniFuture, SniResolve, TlsAcceptor};
use hio_trait::{IoError, SignalDriver};
use ihash::HashMap;
use sweep::SweepTask;

use crate::error::{Error, Result};

/// Transport security policy a listener enforces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TlsMode {
  /// Accept both plaintext and TLS on one listener when certificates exist.
  #[default]
  Allow,
  /// Plaintext only; every TLS upgrade request is declined.
  Disabled,
  /// TLS only; plaintext sessions are rejected.
  Require,
}

/// Where the server certificate and key come from.
#[derive(Debug, Clone)]
pub enum TlsSource {
  /// PEM certificate chain and private key files.
  Pem {
    /// Certificate chain path.
    cert: Box<str>,
    /// Private key path.
    key: Box<str>,
  },
  /// DER certificate and PKCS#8 private key bytes.
  Der {
    /// Leaf certificate, DER encoded.
    cert: Vec<u8>,
    /// Private key, PKCS#8 DER encoded.
    key: Vec<u8>,
  },
}

impl TlsSource {
  /// Builds a PEM source from a certificate chain and key path.
  pub fn pem(cert: impl Into<Box<str>>, key: impl Into<Box<str>>) -> Self {
    Self::Pem {
      cert: cert.into(),
      key: key.into(),
    }
  }

  /// Builds a DER source from a certificate and a PKCS#8 private key.
  #[must_use]
  pub fn der(cert: Vec<u8>, key: Vec<u8>) -> Self {
    Self::Der { cert, key }
  }
}

/// Host-scoped certificate table behind a [`CertStore`].
#[derive(Clone, Default)]
pub struct TlsSourceTable {
  /// Shared table state.
  inner: Rc<TableInner>,
}

/// Stored certificate source inside [`TlsSourceTable`].
#[derive(Clone)]
enum TableSource {
  /// PEM paths loaded off-core during handshake misses.
  Pem { cert: Box<str>, key: Box<str> },
  /// Shared single-core DER slices so repeated loads never clone payloads.
  Der { cert: Rc<[u8]>, key: Rc<[u8]> },
}

impl From<TlsSource> for TableSource {
  fn from(source: TlsSource) -> Self {
    match source {
      TlsSource::Pem { cert, key } => Self::Pem { cert, key },
      TlsSource::Der { cert, key } => Self::Der {
        cert: Rc::from(cert),
        key: Rc::from(key),
      },
    }
  }
}

/// A wildcard shares one registration key across all matching children.
struct WildSource {
  /// Certificate material for every matching child.
  source: TableSource,
  /// Full normalized pattern including the leading wildcard.
  key: Box<str>,
}

/// State shared by every clone of one source table.
#[derive(Default)]
struct TableInner {
  /// Exact host entries.
  exact: RefCell<HashMap<Box<str>, TableSource>>,
  /// Wildcards indexed by suffix.
  wild: RefCell<HashMap<Box<str>, WildSource>>,
  /// Fallback source of a host-less or unknown request.
  default: RefCell<Option<TableSource>>,
  /// Certificate loads served so far.
  load_cnt: Cell<u64>,
  /// Wakes the lazy sweep of the installed store after a load.
  sweep_wake: RefCell<Option<mpsc::Sender<()>>>,
}

impl TlsSourceTable {
  /// Builds an empty table.
  #[must_use]
  pub fn new() -> Self {
    Self::default()
  }

  /// Registers an ASCII case-insensitive host or a single-label wildcard.
  pub fn insert(&self, host: impl Into<Box<str>>, source: TlsSource) {
    self.insert_key(host_key(host.into()), source);
  }

  /// Keeps the backing storage of a normalized host, including long suffixes.
  fn insert_key(&self, host: Box<str>, source: TlsSource) {
    let source = TableSource::from(source);
    if let Some(suffix) = host.strip_prefix("*.") {
      let suffix: Box<str> = suffix.into();
      self
        .inner
        .wild
        .borrow_mut()
        .insert(suffix, WildSource { source, key: host });
    } else {
      self.inner.exact.borrow_mut().insert(host, source);
    }
  }

  /// Sets the source served without SNI or for an unknown host.
  pub fn set_default(&self, source: TlsSource) {
    *self.inner.default.borrow_mut() = Some(TableSource::from(source));
  }

  /// Certificate loads served so far.
  #[inline]
  #[must_use]
  pub fn load_cnt(&self) -> u64 {
    self.inner.load_cnt.get()
  }

  /// Resolves the source and scope of one request without loading it.
  fn source_of(&self, host: Option<&str>) -> Option<(TableSource, Option<CertScope>)> {
    if let Some(host) = host {
      let host = norm_host(Some(host));
      if let Some(source) = self.inner.exact.borrow().get(host.as_ref()) {
        return Some((source.clone(), None));
      }
      if let Some(suffix) = wildcard_suffix(&host)
        && let Some(entry) = self.inner.wild.borrow().get(suffix)
      {
        return Some((entry.source.clone(), Some(CertScope::Wildcard)));
      }
    }
    self
      .inner
      .default
      .borrow()
      .clone()
      .map(|source| (source, Some(CertScope::Default)))
  }

  /// Installs the wake channel of the lazy sweep task.
  fn set_wake(&self, wake: mpsc::Sender<()>) {
    *self.inner.sweep_wake.borrow_mut() = Some(wake);
  }

  /// Asks the lazy sweep to schedule a pass after the next load.
  fn wake_sweep(&self) {
    if let Some(wake) = self.inner.sweep_wake.borrow().as_ref() {
      let _ = wake.try_send(());
    }
  }
}

/// Reuses a lowercase key without copying its bytes when already normalized.
fn host_key(host: Box<str>) -> Box<str> {
  match norm_host(Some(&host)) {
    Cow::Borrowed(_) => host,
    Cow::Owned(key) => key.into_boxed_str(),
  }
}

impl CertLoader for TlsSourceTable {
  type Err = Error;

  fn load(
    &self,
    host: Option<&str>,
  ) -> impl Future<Output = CoreResult<Option<CertBundle>, Self::Err>> {
    self.inner.load_cnt.set(self.inner.load_cnt.get() + 1);
    self.wake_sweep();
    let resolved = self.source_of(host);
    async move {
      let Some((source, scope)) = resolved else {
        return Ok(None);
      };
      let bundle = match source {
        TableSource::Der { cert, key } => CertBundle::shared_der(vec![cert], key),
        TableSource::Pem { cert, key } => {
          load_pem_async(cert.into_string(), key.into_string()).await?
        }
      };
      Ok(Some(with_scope(bundle, scope)))
    }
  }

  fn remove(&self, _cert: &ExpiredCert<'_>) -> impl Future<Output = CoreResult<(), Self::Err>> {
    ready(Ok(()))
  }
}

/// Attaches a resolved scope to a loaded bundle when present.
#[inline]
fn with_scope(bundle: CertBundle, scope: Option<CertScope>) -> CertBundle {
  match scope {
    Some(scope) => bundle.with_scope(scope),
    None => bundle,
  }
}

/// Reads PEM files on the off-core blocking pool so the event loop never stalls on disk IO.
async fn load_pem_async(cert: String, key: String) -> Result<CertBundle> {
  let handle = hio_exec::try_spawn_blocking(move || -> CoreResult<(String, String), StdIoError> {
    let cert_pem = fs::read_to_string(&cert)?;
    let key_pem = fs::read_to_string(&key)?;
    Ok((cert_pem, key_pem))
  })
  .map_err(|_| Error::State("async PEM load requires an active hio executor"))?;
  let (cert_pem, key_pem) = handle
    .await
    .map_err(|_| Error::State("async PEM load task cancelled"))?
    .map_err(IoError::from)?;
  Ok(CertBundle::pem(cert_pem, key_pem))
}

/// Converts one control-plane source into an initial encoded bundle.
fn sync_bundle(source: &TlsSource) -> Result<CertBundle> {
  Ok(match source {
    TlsSource::Der { cert, key } => CertBundle::der(
      vec![cert.clone().into_boxed_slice()],
      key.clone().into_boxed_slice(),
    ),
    TlsSource::Pem { cert, key } => CertBundle::pem(
      fs::read_to_string(cert.as_ref()).map_err(IoError::from)?,
      fs::read_to_string(key.as_ref()).map_err(IoError::from)?,
    ),
  })
}

/// Where a slot takes its certificate material from.
enum SlotSource {
  /// One certificate serves every connection.
  Single(TlsSource),
  /// The client SNI selects a certificate from the store.
  Sni {
    /// Host-scoped sources.
    table: TlsSourceTable,
    /// Store policy including the ALPN list.
    cfg: CertStoreCfg,
  },
}

/// Current acceptor of one core.
///
/// Cloning shares the slot, so a reload is visible to every task on that core
/// while a handshake that already began keeps the acceptor it started with.
#[derive(Clone)]
pub struct TlsAcceptorSlot {
  /// Shared slot state.
  inner: Rc<SlotInner>,
}

/// State shared by every clone of one slot.
struct SlotInner {
  /// Acceptor used by the next handshake.
  cur: RefCell<Rc<TlsAcceptor>>,
  /// Material every reload re-reads.
  source: RefCell<SlotSource>,
  /// Installed SNI store and its sweep task.
  sni: RefCell<SniState>,
  /// Pool every TLS record window is leased from.
  pool: Rc<BufPool>,
  /// ALPN protocols offered in preference order.
  alpn_li: Vec<Vec<u8>>,
  /// Installed SIGHUP watch, cancelled when the slot is re-armed or dropped.
  watch: RefCell<Option<SignalWatch>>,
}

/// Installed SNI resolution state of one slot.
enum SniState {
  /// The slot serves a single certificate.
  Single,
  /// The client SNI selects a certificate from the shared store.
  Sni {
    /// Cache the acceptor resolves through.
    store: SniStore,
    /// Lazy sweep task of the store, held for its stop-on-drop contract.
    _sweep: SweepTask,
  },
}

/// Concrete store type of an SNI slot.
type SniStore = CertStore<SlotLoader, ExecClock>;

/// Reserved internal registration key, never a DNS server name.
const DEFAULT_KEY: &str = "*";

/// Cache loader forwarding exact/wildcard matches from [`TlsSourceTable`].
struct SlotLoader(TlsSourceTable);

impl CertLoader for SlotLoader {
  type Err = Error;

  async fn load(&self, key: Option<&str>) -> CoreResult<Option<CertBundle>, Self::Err> {
    let host = key.filter(|key| *key != DEFAULT_KEY);
    Ok(
      self
        .0
        .load(host)
        .await?
        .map(|bundle| bundle.with_scope(CertScope::Exact)),
    )
  }

  fn remove(&self, cert: &ExpiredCert<'_>) -> impl Future<Output = CoreResult<(), Self::Err>> {
    self.0.remove(cert)
  }
}

impl SlotInner {
  /// Re-reads the material and installs a fresh acceptor.
  fn reload(&self) -> Result<()> {
    let acceptor = match &*self.source.borrow() {
      SlotSource::Single(source) => build_acceptor(source, &self.pool, &self.alpn_li)?,
      SlotSource::Sni { table, cfg } => self.install_store(table, cfg),
    };
    *self.cur.borrow_mut() = acceptor;
    Ok(())
  }

  /// Builds a fresh SNI acceptor and store, replacing the previous pair.
  fn install_store(&self, table: &TlsSourceTable, cfg: &CertStoreCfg) -> Rc<TlsAcceptor> {
    let build = build_store(table, cfg, &self.pool);
    *self.sni.borrow_mut() = build.sni;
    build.acceptor
  }

  /// Installs new material and makes it the source of later reloads.
  fn install(&self, source: TlsSource) -> Result<()> {
    let table = match &*self.source.borrow() {
      SlotSource::Single(_) => None,
      SlotSource::Sni { table, .. } => Some(table.clone()),
    };
    match table {
      Some(table) => {
        table.set_default(source);
        self.reload()?;
      }
      None => {
        let acceptor = build_acceptor(&source, &self.pool, &self.alpn_li)?;
        *self.source.borrow_mut() = SlotSource::Single(source);
        *self.cur.borrow_mut() = acceptor;
      }
    }
    Ok(())
  }
}

impl Drop for SlotInner {
  fn drop(&mut self) {
    if let Some(watch) = self.watch.get_mut().take() {
      watch.cancel();
    }
  }
}

impl TlsAcceptorSlot {
  /// Builds a slot with an explicit per-core buffer pool.
  ///
  /// # Errors
  ///
  /// Returns a material or rustls configuration failure.
  pub fn with_pool(source: TlsSource, pool: Rc<BufPool>) -> Result<Self> {
    Self::with_pool_alpn(source, pool, Vec::new())
  }

  /// Builds a slot with an explicit buffer pool and ALPN protocol list.
  ///
  /// # Errors
  ///
  /// Returns a material or rustls configuration failure.
  pub fn with_pool_alpn(
    source: TlsSource,
    pool: Rc<BufPool>,
    alpn_li: Vec<Vec<u8>>,
  ) -> Result<Self> {
    let acceptor = build_acceptor(&source, &pool, &alpn_li)?;
    Ok(Self {
      inner: Rc::new(SlotInner {
        cur: RefCell::new(acceptor),
        source: RefCell::new(SlotSource::Single(source)),
        sni: RefCell::new(SniState::Single),
        pool,
        alpn_li,
        watch: RefCell::new(None),
      }),
    })
  }

  /// Builds an SNI slot with an explicit pool, table, and store policy.
  ///
  /// # Errors
  ///
  /// Returns a store or rustls configuration failure.
  pub fn with_pool_table(
    table: TlsSourceTable,
    pool: Rc<BufPool>,
    alpn_li: Vec<Vec<u8>>,
    cfg: CertStoreCfg,
  ) -> Result<Self> {
    let cfg = cfg.with_alpn_tcp(alpn_li.clone());
    let build = build_store(&table, &cfg, &pool);
    Ok(Self {
      inner: Rc::new(SlotInner {
        cur: RefCell::new(build.acceptor),
        source: RefCell::new(SlotSource::Sni { table, cfg }),
        sni: RefCell::new(build.sni),
        pool,
        alpn_li,
        watch: RefCell::new(None),
      }),
    })
  }

  /// Builds an SNI slot with explicit pool and host list using the default store policy.
  ///
  /// # Errors
  ///
  /// Returns a store or rustls configuration failure.
  pub fn with_pool_sni(
    source_li: Vec<(Box<str>, TlsSource)>,
    pool: Rc<BufPool>,
    alpn_li: Vec<Vec<u8>>,
  ) -> Result<Self> {
    Self::with_pool_table(table_from(source_li), pool, alpn_li, CertStoreCfg::new())
  }

  /// Builds an SNI slot with explicit pool, host list, and store policy.
  ///
  /// # Errors
  ///
  /// Returns a store or rustls configuration failure.
  pub fn with_pool_sni_cfg(
    source_li: Vec<(Box<str>, TlsSource)>,
    pool: Rc<BufPool>,
    alpn_li: Vec<Vec<u8>>,
    cfg: CertStoreCfg,
  ) -> Result<Self> {
    Self::with_pool_table(table_from(source_li), pool, alpn_li, cfg)
  }

  /// Configured ALPN protocol list in preference order.
  #[inline]
  #[must_use]
  pub fn alpn_li(&self) -> &[Vec<u8>] {
    &self.inner.alpn_li
  }

  /// Acceptor the next handshake must use.
  #[inline]
  #[must_use]
  pub fn get(&self) -> Rc<TlsAcceptor> {
    Rc::clone(&self.inner.cur.borrow())
  }

  /// Re-reads the material and installs a fresh acceptor.
  ///
  /// # Errors
  ///
  /// Returns a material or rustls configuration failure; the previous acceptor
  /// stays installed.
  pub fn reload(&self) -> Result<()> {
    self.inner.reload()
  }

  /// Installs new material and makes it the source of later reloads.
  ///
  /// # Errors
  ///
  /// Returns a material or rustls configuration failure; the previous acceptor
  /// and source stay installed.
  pub fn install(&self, source: TlsSource) -> Result<()> {
    self.inner.install(source)
  }

  /// Replaces the host table of an SNI slot and drops every cached answer.
  ///
  /// # Errors
  ///
  /// Returns [`Error::State`] when the slot serves a single certificate.
  pub fn install_table(&self, table: TlsSourceTable) -> Result<()> {
    let (cfg, table) = {
      let source = self.inner.source.borrow();
      match &*source {
        SlotSource::Sni { cfg, .. } => (cfg.clone(), table),
        SlotSource::Single(_) => return Err(Error::State("slot is not SNI driven")),
      }
    };
    let acceptor = self.inner.install_store(&table, &cfg);
    *self.inner.source.borrow_mut() = SlotSource::Sni { table, cfg };
    *self.inner.cur.borrow_mut() = acceptor;
    Ok(())
  }

  /// Registers one host in an SNI slot and invalidates its cached answer.
  ///
  /// # Errors
  ///
  /// Returns [`Error::State`] when the slot serves a single certificate.
  pub fn insert(&self, host: impl Into<Box<str>>, source: TlsSource) -> Result<()> {
    let source_ref = self.inner.source.borrow();
    let SlotSource::Sni { table, .. } = &*source_ref else {
      return Err(Error::State("slot is not SNI driven"));
    };
    let host = host_key(host.into());
    if host.starts_with("*.") {
      table.insert_key(host, source);
      drop(source_ref);
      return self.reload();
    }
    table.insert_key(host.clone(), source);
    if let SniState::Sni { store, .. } = &*self.inner.sni.borrow() {
      store.invalidate(&host);
    }
    Ok(())
  }

  /// Cached negative answers of an SNI slot, or `None` for a single slot.
  #[inline]
  #[must_use]
  pub fn neg_cnt(&self) -> Option<usize> {
    match &*self.inner.sni.borrow() {
      SniState::Single => None,
      SniState::Sni { store, .. } => Some(store.neg_cnt()),
    }
  }

  /// Certificate loads served by an SNI slot, or `None` for a single slot.
  #[inline]
  #[must_use]
  pub fn load_cnt(&self) -> Option<u64> {
    match &*self.inner.source.borrow() {
      SlotSource::Sni { table, .. } => Some(table.load_cnt()),
      SlotSource::Single(_) => None,
    }
  }

  /// Runs one immediate eviction pass of an SNI slot.
  ///
  /// # Errors
  ///
  /// Returns [`Error::State`] when the slot serves a single certificate.
  pub async fn sweep(&self) -> Result<()> {
    let store = match &*self.inner.sni.borrow() {
      SniState::Single => return Err(Error::State("slot is not SNI driven")),
      SniState::Sni { store, .. } => store.clone(),
    };
    store.sweep().await;
    Ok(())
  }

  /// Arms a SIGHUP watch on `driver` that reloads this slot after every delivery.
  ///
  /// # Errors
  ///
  /// Returns the signal watch failure.
  pub fn arm_reload_on<D: SignalDriver + 'static>(&self, driver: Rc<D>) -> Result<()> {
    let weak = Rc::downgrade(&self.inner);
    let watch = watch_reload_with(driver, move || {
      let Some(inner) = weak.upgrade() else {
        return;
      };
      if let Err(err) = inner.reload() {
        log::error!("hio_conn: TLS certificate reload failed: {err}");
      }
    })?;
    let previous = self.inner.watch.replace(Some(watch));
    if let Some(previous) = previous {
      previous.cancel();
    }
    Ok(())
  }

  /// Resolves the ALPN identifier the transport actually observed.
  #[inline]
  pub(crate) fn negotiated_alpn(reported: Option<&[u8]>) -> Option<Box<[u8]>> {
    reported.map(Box::from)
  }
}

/// Builds a table from an initial host list.
#[must_use]
pub fn table_from(source_li: Vec<(Box<str>, TlsSource)>) -> TlsSourceTable {
  let table = TlsSourceTable::new();
  for (host, source) in source_li {
    table.insert(host, source);
  }
  table
}

/// One freshly built SNI acceptor and its store state.
struct StoreBuild {
  /// Acceptor handed to the next handshake.
  acceptor: Rc<TlsAcceptor>,
  /// Store and lazy sweep installed beside the acceptor.
  sni: SniState,
}

/// Selects the registration before cache lookup so an exact entry beats wildcards.
struct SlotResolver {
  /// Registered names and their certificate sources.
  table: TlsSourceTable,
  /// Shared cache, including negative answers for unmatched hosts.
  store: SniStore,
}

impl SniResolve for SlotResolver {
  fn resolve<'a>(&'a self, sni: Option<&'a str>) -> SniFuture<'a> {
    let inner = &self.table.inner;
    if let Some(host) = sni {
      let key = norm_host(Some(host));
      if inner.exact.borrow().contains_key(key.as_ref()) {
        return self.store.resolve(sni);
      }
      if let Some(suffix) = wildcard_suffix(&key)
        && let Some(entry) = inner.wild.borrow().get(suffix)
      {
        let pattern = entry.key.clone();
        return Box::pin(async move { self.store.resolve_tcp(Some(&pattern)).await });
      }
    }
    if inner.default.borrow().is_some() {
      return self.store.resolve(Some(DEFAULT_KEY));
    }
    self.store.resolve(sni)
  }
}

/// Builds a store, its acceptor, and a lazy sweep when a runtime exists.
fn build_store(table: &TlsSourceTable, cfg: &CertStoreCfg, pool: &Rc<BufPool>) -> StoreBuild {
  let store = CertStore::new(SlotLoader(table.clone()), ExecClock, cfg.clone());
  let resolver = SlotResolver {
    table: table.clone(),
    store: store.clone(),
  };
  let acceptor = Rc::new(TlsAcceptor::with_resolver(resolver, Rc::clone(pool)));
  let sweep = SweepTask::arm(store.clone(), table);
  StoreBuild {
    acceptor,
    sni: SniState::Sni {
      store,
      _sweep: sweep,
    },
  }
}

/// Builds an acceptor over one loaded key pair and ALPN protocol list.
fn build_acceptor(
  source: &TlsSource,
  pool: &Rc<BufPool>,
  alpn_li: &[Vec<u8>],
) -> Result<Rc<TlsAcceptor>> {
  let bundle = sync_bundle(source)?;
  let cfg = build_ktls_server_cfg(bundle, alpn_li.to_vec())?;
  Ok(Rc::new(TlsAcceptor::new(cfg, Rc::clone(pool))))
}
