//! Host-scoped TLS certificate source table and off-core PEM loader.

use core::{
  cell::{Cell, RefCell},
  future::{Future, ready},
  result::Result as CoreResult,
};
use std::{borrow::Cow, collections::VecDeque, fs, io::Error as StdIoError, rc::Rc};

use hio_cert::host::{norm_host, wildcard_suffix};
use hio_cert_trait::{CertBundle, CertLoader, CertScope, ExpiredCert};
use hio_exec::try_spawn_blocking;
use hio_sync::mpsc;
use hio_trait::IoError;
use ihash::{HashMap, HashSet};

use crate::error::{Error, Result};

/// Maximum missed wildcard-child hosts retained for targeted invalidation.
const MAX_TRACKED_WILD_NEG: usize = 100_000;

/// Suffix of synthetic cache keys representing wildcard entries inside `CertStore`.
pub(super) const WILD_KEY_SUFFIX: &str = ".wild.hio.invalid";

/// Reserved synthetic cache key for the default/fallback certificate.
pub(super) const DEFAULT_KEY: &str = "d.hio.invalid";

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

/// Host-scoped certificate table behind a [`hio_cert::CertStore`].
#[derive(Clone, Default)]
pub struct TlsSourceTable {
  /// Shared table state.
  pub(super) inner: Rc<TableInner>,
}

/// Stored certificate source inside [`TlsSourceTable`].
#[derive(Clone)]
pub(super) enum TableSource {
  /// PEM paths loaded off-core during handshake misses or async reloads.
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

/// A wildcard shares one synthetic cache identifier across all matching children.
pub(super) struct WildSource {
  /// Stable cache identifier mapped to `w{id}.wild.hio.invalid` inside `CertStore`.
  pub(super) id: u64,
  /// Certificate material for every matching child.
  source: TableSource,
}

/// One tracked negative miss recorded under a wildcard suffix.
struct WildMissEntry {
  /// Normalized wildcard suffix shared with `by_wild`.
  suffix: Rc<str>,
  /// Missed child hostname shared with `by_wild`.
  host: Rc<str>,
}

/// Bounded index of missed wildcard-child hosts for targeted invalidation.
#[derive(Default)]
struct WildNegIndex {
  /// Missed child hosts grouped by wildcard suffix.
  by_wild: HashMap<Rc<str>, HashSet<Rc<str>>>,
  /// Insertion order for bounded FIFO eviction.
  order: VecDeque<WildMissEntry>,
  /// Live unique `(suffix, host)` count inside `by_wild`.
  live_cnt: usize,
}

/// Compacts ghost entries left in `order` by prior `take_wild_misses` calls.
fn compact_wild_order(neg: &mut WildNegIndex) {
  let by_wild = &neg.by_wild;
  neg.order.retain(|entry| {
    by_wild
      .get(entry.suffix.as_ref())
      .is_some_and(|set| set.contains(entry.host.as_ref()))
  });
}

/// State shared by every clone of one source table.
#[derive(Default)]
pub(super) struct TableInner {
  /// Exact host entries.
  pub(super) exact: RefCell<HashMap<Box<str>, TableSource>>,
  /// Wildcards indexed by suffix.
  pub(super) wild: RefCell<HashMap<Box<str>, WildSource>>,
  /// Reverse index from wildcard identifier to suffix for O(1) cache loads.
  wild_by_id: RefCell<HashMap<u64, Box<str>>>,
  /// Monotonic identifier source for wildcard registrations.
  next_wild_id: Cell<u64>,
  /// Missed child hosts grouped by wildcard suffix so inserting `*.suffix`
  /// invalidates prior negative cache entries without rebuilding the whole store.
  wild_neg: RefCell<WildNegIndex>,
  /// Fallback source of a host-less or unknown request.
  pub(super) default: RefCell<Option<TableSource>>,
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
    let _ = self.insert_key(host_key(host.into()), source);
  }

  /// Keeps the backing storage of a normalized host and returns the wildcard
  /// identifier when a wildcard pattern was registered.
  pub(super) fn insert_key(&self, host: Box<str>, source: TlsSource) -> Option<u64> {
    let source = TableSource::from(source);
    if let Some(suffix) = host.strip_prefix("*.") {
      let suffix: Box<str> = suffix.into();
      let mut wild = self.inner.wild.borrow_mut();
      if let Some(entry) = wild.get_mut(suffix.as_ref()) {
        entry.source = source;
        return Some(entry.id);
      }
      let id = self.inner.next_wild_id.get().wrapping_add(1);
      self.inner.next_wild_id.set(id);
      wild.insert(suffix.clone(), WildSource { id, source });
      self.inner.wild_by_id.borrow_mut().insert(id, suffix);
      Some(id)
    } else {
      self.inner.exact.borrow_mut().insert(host, source);
      None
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

  /// Whether `host` is registered as an exact entry.
  pub(super) fn has_exact(&self, host: &str) -> bool {
    self.inner.exact.borrow().contains_key(host)
  }

  /// Records a negative cache miss under `suffix` so inserting `*.suffix` later
  /// invalidates only affected child keys.
  #[doc(hidden)]
  pub fn record_wild_miss(&self, suffix: &str, host: &str) {
    let mut neg = self.inner.wild_neg.borrow_mut();
    let WildNegIndex {
      by_wild,
      order,
      live_cnt,
    } = &mut *neg;
    if by_wild.get(suffix).is_some_and(|set| set.contains(host)) {
      return;
    }
    while *live_cnt >= MAX_TRACKED_WILD_NEG {
      let Some(old) = order.pop_front() else {
        break;
      };
      let remove_suffix = if let Some(hosts) = by_wild.get_mut(old.suffix.as_ref()) {
        if hosts.remove(old.host.as_ref()) {
          *live_cnt = live_cnt.saturating_sub(1);
        }
        hosts.is_empty()
      } else {
        false
      };
      if remove_suffix {
        by_wild.remove(old.suffix.as_ref());
      }
    }
    if order.len() >= MAX_TRACKED_WILD_NEG.saturating_mul(2) {
      compact_wild_order(&mut neg);
    }
    let WildNegIndex {
      by_wild,
      order,
      live_cnt,
    } = &mut *neg;
    let host_rc: Rc<str> = Rc::from(host);
    let existing_suffix = by_wild.get_key_value(suffix).map(|(key, _)| Rc::clone(key));
    let suffix_rc = match existing_suffix {
      Some(existing) => {
        if let Some(set) = by_wild.get_mut(existing.as_ref()) {
          set.insert(Rc::clone(&host_rc));
        }
        existing
      }
      None => {
        let fresh: Rc<str> = Rc::from(suffix);
        let mut set = HashSet::default();
        set.insert(Rc::clone(&host_rc));
        by_wild.insert(Rc::clone(&fresh), set);
        fresh
      }
    };
    *live_cnt = live_cnt.saturating_add(1);
    order.push_back(WildMissEntry {
      suffix: suffix_rc,
      host: host_rc,
    });
  }

  /// Drains missed child hosts previously recorded under `suffix`.
  #[doc(hidden)]
  pub fn take_wild_misses(&self, suffix: &str) -> Vec<Rc<str>> {
    let mut neg = self.inner.wild_neg.borrow_mut();
    let Some(removed) = neg.by_wild.remove(suffix) else {
      return Vec::new();
    };
    neg.live_cnt = neg.live_cnt.saturating_sub(removed.len());
    if neg.by_wild.is_empty() {
      neg.order.clear();
    } else if neg.order.len() >= MAX_TRACKED_WILD_NEG.saturating_mul(2) {
      compact_wild_order(&mut neg);
    }
    removed.into_iter().collect()
  }

  /// Live tracked wildcard-miss count and FIFO queue length for diagnostics.
  #[doc(hidden)]
  #[must_use]
  pub fn wild_neg_stat(&self) -> (usize, usize) {
    let neg = self.inner.wild_neg.borrow();
    (neg.live_cnt, neg.order.len())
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

  /// Loads the wildcard source identified by `id` asynchronously.
  pub(super) fn load_wild_id(
    &self,
    id: u64,
  ) -> impl Future<Output = CoreResult<Option<CertBundle>, Error>> {
    self.inner.load_cnt.set(self.inner.load_cnt.get() + 1);
    self.wake_sweep();
    let source = self.inner.wild_by_id.borrow().get(&id).and_then(|suffix| {
      self
        .inner
        .wild
        .borrow()
        .get(suffix.as_ref())
        .map(|w| w.source.clone())
    });
    async move {
      let Some(source) = source else {
        return Ok(None);
      };
      let bundle = load_table_source(source).await?;
      Ok(Some(bundle.with_scope(CertScope::Wildcard)))
    }
  }

  /// Installs the wake channel of the lazy sweep task.
  pub(super) fn set_wake(&self, wake: mpsc::Sender<()>) {
    *self.inner.sweep_wake.borrow_mut() = Some(wake);
  }

  /// Asks the lazy sweep to schedule a pass after the next load.
  fn wake_sweep(&self) {
    if let Some(wake) = self.inner.sweep_wake.borrow().as_ref() {
      let _ = wake.try_send(());
    }
  }
}

/// Builds the synthetic cache key for wildcard identifier `id`.
#[inline]
pub(super) fn wild_cache_key(id: u64) -> Box<str> {
  format!("w{id}{WILD_KEY_SUFFIX}").into_boxed_str()
}

/// Extracts the wildcard identifier from a synthetic cache key, if present.
#[inline]
pub(super) fn parse_wild_id(key: &str) -> Option<u64> {
  let prefix = key.strip_suffix(WILD_KEY_SUFFIX)?;
  let digits = prefix.strip_prefix('w')?;
  digits.parse::<u64>().ok()
}

/// Reuses a lowercase key without copying its bytes when already normalized.
pub(super) fn host_key(host: Box<str>) -> Box<str> {
  match norm_host(Some(&host)) {
    Cow::Borrowed(_) => host,
    Cow::Owned(key) => key.into_boxed_str(),
  }
}

/// Loads one [`TableSource`] without blocking the event loop on PEM disk I/O.
async fn load_table_source(source: TableSource) -> Result<CertBundle> {
  match source {
    TableSource::Der { cert, key } => Ok(CertBundle::shared_der(vec![cert], key)),
    TableSource::Pem { cert, key } => load_pem_async(cert.into_string(), key.into_string()).await,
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
      let bundle = load_table_source(source).await?;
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

/// Reads PEM files on the off-core blocking pool so the event loop never stalls on disk I/O.
pub(super) async fn load_pem_async(cert: String, key: String) -> Result<CertBundle> {
  let handle = try_spawn_blocking(move || -> CoreResult<(String, String), StdIoError> {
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

/// Loads one [`TlsSource`] asynchronously, offloading PEM disk reads to the blocking pool.
pub(super) async fn async_bundle(source: &TlsSource) -> Result<CertBundle> {
  match source {
    TlsSource::Der { cert, key } => Ok(CertBundle::der(
      vec![cert.clone().into_boxed_slice()],
      key.clone().into_boxed_slice(),
    )),
    TlsSource::Pem { cert, key } => {
      load_pem_async(cert.as_ref().to_owned(), key.as_ref().to_owned()).await
    }
  }
}

/// Converts one cold-start source into an initial encoded bundle synchronously.
pub(super) fn sync_bundle(source: &TlsSource) -> Result<CertBundle> {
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

/// Builds a table from an initial host list.
#[must_use]
pub fn table_from(source_li: Vec<(Box<str>, TlsSource)>) -> TlsSourceTable {
  let table = TlsSourceTable::new();
  for (host, source) in source_li {
    table.insert(host, source);
  }
  table
}
