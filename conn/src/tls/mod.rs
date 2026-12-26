//! Per-core TLS acceptor with ALPN negotiation, shared buffer pool, and reload watch.

mod sweep;
mod table;

use core::{
  cell::{Cell, RefCell},
  future::Future,
  result::Result as CoreResult,
};
use std::rc::Rc;

use hio_buf::BufPool;
use hio_cert::{
  CertStore, CertStoreCfg, ExecClock,
  bundle::build_ktls_server_cfg,
  host::{norm_host, wildcard_suffix},
};
use hio_cert_trait::{CertBundle, CertLoader, CertScope, ExpiredCert};
use hio_exec::try_spawn_local;
use hio_signal::{SignalWatch, watch_reload_with};
use hio_tls::{SniFuture, SniResolve, TlsAcceptor};
use hio_trait::SignalDriver;
use sweep::SweepTask;
use table::{DEFAULT_KEY, async_bundle, host_key, parse_wild_id, sync_bundle, wild_cache_key};
pub use table::{TlsSource, TlsSourceTable, table_from};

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

/// Where a slot takes its certificate material from.
#[derive(Clone)]
enum SlotSource {
  /// One certificate serves every connection.
  Single(TlsSource),
  /// The client SNI selects a certificate from the store.
  Sni {
    /// Host-scoped sources.
    table: TlsSourceTable,
    /// Store policy including the ALPN list and kTLS setting.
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
  /// Monotonic generation preventing stale async reloads from overwriting newer installs.
  reload_gen: Cell<u64>,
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

/// Cache loader forwarding exact, wildcard, and default matches from [`TlsSourceTable`].
struct SlotLoader(TlsSourceTable);

impl CertLoader for SlotLoader {
  type Err = Error;

  async fn load(&self, key: Option<&str>) -> CoreResult<Option<CertBundle>, Self::Err> {
    if let Some(key) = key {
      if self.0.has_exact(key) {
        return Ok(
          self
            .0
            .load(Some(key))
            .await?
            .map(|bundle| bundle.with_scope(CertScope::Exact)),
        );
      }
      if key == DEFAULT_KEY {
        return Ok(
          self
            .0
            .load(None)
            .await?
            .map(|bundle| bundle.with_scope(CertScope::Exact)),
        );
      }
      if let Some(id) = parse_wild_id(key) {
        return Ok(
          self
            .0
            .load_wild_id(id)
            .await?
            .map(|bundle| bundle.with_scope(CertScope::Exact)),
        );
      }
    }
    let res = self.0.load(key).await?;
    if res.is_none()
      && let Some(host) = key
      && let Some(suffix) = wildcard_suffix(host)
    {
      self.0.record_wild_miss(suffix, host);
    }
    Ok(res.map(|bundle| bundle.with_scope(CertScope::Exact)))
  }

  fn remove(&self, cert: &ExpiredCert<'_>) -> impl Future<Output = CoreResult<(), Self::Err>> {
    self.0.remove(cert)
  }
}

impl SlotInner {
  /// Advances and returns the slot reload generation.
  #[inline]
  fn bump_gen(&self) -> u64 {
    let next = self.reload_gen.get().wrapping_add(1);
    self.reload_gen.set(next);
    next
  }

  /// Re-reads the material synchronously and installs a fresh acceptor.
  fn reload(&self) -> Result<()> {
    let _gen = self.bump_gen();
    let acceptor = match &*self.source.borrow() {
      SlotSource::Single(source) => build_acceptor(source, &self.pool, &self.alpn_li)?,
      SlotSource::Sni { table, cfg } => self.install_store(table, cfg),
    };
    *self.cur.borrow_mut() = acceptor;
    Ok(())
  }

  /// Re-reads the material asynchronously on the off-core blocking pool and
  /// installs a fresh acceptor when no newer install superseded it.
  async fn reload_async(&self) -> Result<()> {
    let epoch = self.bump_gen();
    let source = self.source.borrow().clone();
    match source {
      SlotSource::Single(source) => {
        let acceptor = build_acceptor_async(&source, &self.pool, &self.alpn_li).await?;
        if self.reload_gen.get() == epoch {
          *self.cur.borrow_mut() = acceptor;
        }
      }
      SlotSource::Sni { table, cfg } => {
        let acceptor = self.install_store(&table, &cfg);
        if self.reload_gen.get() == epoch {
          *self.cur.borrow_mut() = acceptor;
        }
      }
    }
    Ok(())
  }

  /// Builds a fresh SNI acceptor and store, replacing the previous pair.
  fn install_store(&self, table: &TlsSourceTable, cfg: &CertStoreCfg) -> Rc<TlsAcceptor> {
    let build = build_store(table, cfg, &self.pool);
    *self.sni.borrow_mut() = build.sni;
    build.acceptor
  }

  /// Installs new material synchronously and makes it the source of later reloads.
  fn install(&self, source: TlsSource) -> Result<()> {
    let _gen = self.bump_gen();
    let table = match &*self.source.borrow() {
      SlotSource::Single(_) => None,
      SlotSource::Sni { table, .. } => Some(table.clone()),
    };
    match table {
      Some(table) => {
        table.set_default(source);
        if let SniState::Sni { store, .. } = &*self.sni.borrow() {
          store.invalidate(DEFAULT_KEY);
        }
      }
      None => {
        let acceptor = build_acceptor(&source, &self.pool, &self.alpn_li)?;
        *self.source.borrow_mut() = SlotSource::Single(source);
        *self.cur.borrow_mut() = acceptor;
      }
    }
    Ok(())
  }

  /// Installs new material asynchronously without blocking the event loop on PEM disk I/O.
  async fn install_async(&self, source: TlsSource) -> Result<()> {
    let epoch = self.bump_gen();
    let table = match &*self.source.borrow() {
      SlotSource::Single(_) => None,
      SlotSource::Sni { table, .. } => Some(table.clone()),
    };
    match table {
      Some(table) => {
        table.set_default(source);
        if let SniState::Sni { store, .. } = &*self.sni.borrow() {
          store.invalidate(DEFAULT_KEY);
        }
      }
      None => {
        let acceptor = build_acceptor_async(&source, &self.pool, &self.alpn_li).await?;
        if self.reload_gen.get() == epoch {
          *self.source.borrow_mut() = SlotSource::Single(source);
          *self.cur.borrow_mut() = acceptor;
        }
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
        reload_gen: Cell::new(0),
      }),
    })
  }

  /// Builds an SNI slot with an explicit pool, table, and store policy.
  ///
  /// Preserves `cfg.ktls()` without silent override. Under
  /// [`CertStoreCfg::new()`], `ktls` defaults to `false` (keeping TLS 1.3
  /// session tickets enabled); callers requiring kTLS offload must set
  /// [`CertStoreCfg::with_ktls(true)`](hio_cert::CertStoreCfg::with_ktls).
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
        reload_gen: Cell::new(0),
      }),
    })
  }

  /// Builds an SNI slot with explicit pool and host list using the default
  /// kTLS-enabled store policy (`CertStoreCfg::new().with_ktls(true)`).
  ///
  /// # Errors
  ///
  /// Returns a store or rustls configuration failure.
  pub fn with_pool_sni(
    source_li: Vec<(Box<str>, TlsSource)>,
    pool: Rc<BufPool>,
    alpn_li: Vec<Vec<u8>>,
  ) -> Result<Self> {
    Self::with_pool_table(
      table_from(source_li),
      pool,
      alpn_li,
      CertStoreCfg::new().with_ktls(true),
    )
  }

  /// Builds an SNI slot with explicit pool, host list, and store policy,
  /// respecting `cfg.ktls()` verbatim.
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

  /// Re-reads the material synchronously and installs a fresh acceptor.
  ///
  /// # Errors
  ///
  /// Returns a material or rustls configuration failure; the previous acceptor
  /// stays installed.
  pub fn reload(&self) -> Result<()> {
    self.inner.reload()
  }

  /// Re-reads the material asynchronously on the off-core blocking pool and
  /// installs a fresh acceptor without stalling the event loop.
  ///
  /// # Errors
  ///
  /// Returns a material, executor, or rustls configuration failure; the previous
  /// acceptor stays installed.
  pub async fn reload_async(&self) -> Result<()> {
    self.inner.reload_async().await
  }

  /// Installs new material synchronously and makes it the source of later reloads.
  ///
  /// # Errors
  ///
  /// Returns a material or rustls configuration failure; the previous acceptor
  /// and source stay installed.
  pub fn install(&self, source: TlsSource) -> Result<()> {
    self.inner.install(source)
  }

  /// Installs new material asynchronously on the off-core blocking pool and makes
  /// it the source of later reloads.
  ///
  /// # Errors
  ///
  /// Returns a material, executor, or rustls configuration failure; the previous
  /// acceptor and source stay installed.
  pub async fn install_async(&self, source: TlsSource) -> Result<()> {
    self.inner.install_async(source).await
  }

  /// Replaces the host table of an SNI slot and drops every cached answer.
  ///
  /// # Errors
  ///
  /// Returns [`Error::State`] when the slot serves a single certificate.
  pub fn install_table(&self, table: TlsSourceTable) -> Result<()> {
    let _gen = self.inner.bump_gen();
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

  /// Registers one host or wildcard pattern in an SNI slot and invalidates
  /// only the affected cache keys without rebuilding the whole store.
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
    if let Some(suffix) = host.strip_prefix("*.") {
      let suffix: Box<str> = suffix.into();
      let wild_id = table.insert_key(host, source);
      if let SniState::Sni { store, .. } = &*self.inner.sni.borrow() {
        if let Some(id) = wild_id {
          store.invalidate(&wild_cache_key(id));
        }
        for child in table.take_wild_misses(suffix.as_ref()) {
          store.invalidate(child.as_ref());
        }
      }
      return Ok(());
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

  /// Arms a SIGHUP watch on `driver` that asynchronously reloads this slot
  /// after every delivery without blocking the event loop on disk reads.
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
      if let Err(err) = try_spawn_local(async move {
        if let Err(err) = inner.reload_async().await {
          log::error!("hio_conn: TLS certificate reload failed: {err}");
        }
      }) {
        log::error!("hio_conn: failed to spawn TLS certificate reload: {err}");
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
        let cache_key = wild_cache_key(entry.id);
        return Box::pin(async move { self.store.resolve_tcp(Some(&cache_key)).await });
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

/// Builds an acceptor synchronously for cold-start construction or sync callers.
fn build_acceptor(
  source: &TlsSource,
  pool: &Rc<BufPool>,
  alpn_li: &[Vec<u8>],
) -> Result<Rc<TlsAcceptor>> {
  let bundle = sync_bundle(source)?;
  let cfg = build_ktls_server_cfg(bundle, alpn_li.to_vec())?;
  Ok(Rc::new(TlsAcceptor::new(cfg, Rc::clone(pool))))
}

/// Builds an acceptor asynchronously, offloading PEM file reads to the blocking pool.
async fn build_acceptor_async(
  source: &TlsSource,
  pool: &Rc<BufPool>,
  alpn_li: &[Vec<u8>],
) -> Result<Rc<TlsAcceptor>> {
  let bundle = async_bundle(source).await?;
  let cfg = build_ktls_server_cfg(bundle, alpn_li.to_vec())?;
  Ok(Rc::new(TlsAcceptor::new(cfg, Rc::clone(pool))))
}
