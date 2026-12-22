//! Resolver configuration and the two text formats behind it.
//!
//! [`DnsCfg`] holds the upstream name server list, a static host table, the
//! per-attempt timeout and the retry count. The two parsers are pure so they can
//! be tested without touching the file system; [`load_system_cfg`] reads the
//! platform files and falls back to a loopback server so a sandbox always has a
//! deterministic configuration.

#[cfg(all(windows, not(miri)))]
use std::env;
use std::{
  borrow::{Borrow, Cow},
  fmt::{Display, Formatter, Result as FmtResult},
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  num::NonZeroU8,
  time::Duration,
};
#[cfg(not(miri))]
use std::{fs, path::PathBuf};

use ihash::{HashMap, HashMapExt};

use crate::{
  AddrList,
  codec::{AddrQType, MAX_LABEL_LEN, MAX_NAME_LEN},
};

/// Port every plain DNS name server listens on.
const DNS_PORT: u16 = 53;
/// System name server configuration on every Unix platform.
#[cfg(all(not(windows), not(miri)))]
const RESOLV_CONF_PATH: &str = "/etc/resolv.conf";
/// Static host table on every Unix platform.
#[cfg(all(not(windows), not(miri)))]
const HOST_FILE_PATH: &str = "/etc/hosts";
/// Host table location below `%SystemRoot%` on Windows.
#[cfg(all(windows, not(miri)))]
const WINDOWS_HOSTS_REL: &str = r"System32\drivers\etc\hosts";
/// Name the built-in Windows host entry answers.
#[cfg(windows)]
const LOCAL_HOST_NAME: &str = "localhost";
/// Loopback server used when the platform file is absent.
pub const FALLBACK_NAMESERVER: SocketAddr =
  SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), DNS_PORT);
/// Default per-attempt receive timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(2);
/// Default number of retry rounds over the name server list.
pub const DEFAULT_ATTEMPT_CNT: NonZeroU8 = NonZeroU8::new(2).unwrap();
/// Head start given to the `AAAA` query when `A` resolves first.
pub const AAAA_HEAD_START: Duration = Duration::from_millis(50);
/// Delay between two Happy Eyeballs connection attempts.
pub const CONNECT_DELAY: Duration = Duration::from_millis(250);
/// Default number of cached answers.
pub const DEFAULT_CACHE_ENTRY: usize = 256;
/// A normalized, non-literal host name.
///
/// The only constructor runs `normalize_name_into` and rejects an IP literal,
/// so a table keyed by this type can never hold a name the lookup path cannot
/// reach. A borrowed `&str` compares and hashes like the wrapped name, so an
/// already normalized lookup probes the table without allocating.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HostName(Box<str>);

impl HostName {
  /// Normalizes `host` into a key, or `None` when it is malformed or a literal.
  #[inline]
  pub fn new(host: &str) -> Option<Self> {
    let norm = normalize_name_into(host)?;
    // The normalization hint also fires for a digit-leading name such as
    // `3com.example`, so reject only a key that really parses as an address.
    if norm.name.parse::<IpAddr>().is_ok() {
      return None;
    }
    Some(Self(norm.name.into_owned().into_boxed_str()))
  }

  /// Normalized name.
  #[inline]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

impl Borrow<str> for HostName {
  #[inline]
  fn borrow(&self) -> &str {
    &self.0
  }
}

impl AsRef<str> for HostName {
  #[inline]
  fn as_ref(&self) -> &str {
    &self.0
  }
}

impl Display for HostName {
  #[inline]
  fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
    f.write_str(&self.0)
  }
}

/// Static host table entry: its addresses plus the single-address probes.
///
/// Both probes are present only while the entry has exactly one address of a
/// family, so the resolver answers the common single-address host without
/// scanning the list and a multi-address host through the same slot.
#[derive(Debug, Clone, Default)]
pub struct HostSlot {
  /// Sole IPv4 address of the entry, or `None` when absent or ambiguous.
  pub(crate) one_v4: Option<Ipv4Addr>,
  /// Sole IPv6 address of the entry, or `None` when absent or ambiguous.
  pub(crate) one_v6: Option<Ipv6Addr>,
  /// Every address of the entry, in insertion order.
  pub(crate) addr_li: AddrList,
}

impl HostSlot {
  /// Builds a slot from every address that converts into an [`AddrList`].
  pub fn new<A>(addr_li: A) -> Self
  where
    A: IntoIterator<Item = IpAddr>,
  {
    let mut slot = Self::default();
    for addr in addr_li {
      slot.push(addr);
    }
    slot
  }

  /// Adds `addr` unless already present, updating the single-address probes.
  pub fn push(&mut self, addr: IpAddr) {
    if self.addr_li.contains(&addr) {
      return;
    }
    // A second address of a family clears the probe and keeps it clear, even
    // when a later address of the same family arrives.
    match addr {
      IpAddr::V4(v4) => {
        self.one_v4 = if self.addr_li.iter().any(IpAddr::is_ipv4) {
          None
        } else {
          Some(v4)
        };
      }
      IpAddr::V6(v6) => {
        self.one_v6 = if self.addr_li.iter().any(IpAddr::is_ipv6) {
          None
        } else {
          Some(v6)
        };
      }
    }
    self.addr_li.push(addr);
  }

  /// Every address of the entry.
  #[inline]
  pub fn addr_li(&self) -> &AddrList {
    &self.addr_li
  }

  /// Sole address of `qtype`, or `None` when the entry has zero or several.
  #[inline]
  pub(crate) fn one(&self, qtype: AddrQType) -> Option<IpAddr> {
    match qtype {
      AddrQType::A => self.one_v4.map(IpAddr::V4),
      AddrQType::Aaaa => self.one_v6.map(IpAddr::V6),
    }
  }
}

/// Resolver configuration.
#[derive(Debug, Clone)]
pub struct DnsCfg {
  /// Upstream name servers, tried in order for every retry round.
  pub nameserver_li: Vec<SocketAddr>,
  /// Static host table keyed by a normalized, non-literal [`HostName`].
  pub host_map: HashMap<HostName, HostSlot>,
  /// Receive timeout of one UDP attempt.
  pub timeout: Duration,
  /// Retry rounds over [`Self::nameserver_li`].
  pub attempt_cnt: NonZeroU8,
}

impl DnsCfg {
  /// Creates a configuration pointed at the loopback fallback server.
  #[inline]
  pub fn new() -> Self {
    Self {
      nameserver_li: vec![FALLBACK_NAMESERVER],
      host_map: HashMap::new(),
      timeout: DEFAULT_TIMEOUT,
      attempt_cnt: DEFAULT_ATTEMPT_CNT,
    }
  }

  /// Replaces the name server list.
  #[inline]
  pub fn with_nameserver_li(mut self, nameserver_li: Vec<SocketAddr>) -> Self {
    self.nameserver_li = nameserver_li;
    self
  }

  /// Replaces the static host table.
  ///
  /// Every key is normalized through [`HostName::new`], so a malformed or
  /// literal key is dropped instead of poisoning the whole table; every value
  /// that converts into an [`AddrList`] is accepted. A table built as
  /// `HashMap<String, Vec<IpAddr>>` and one parsed by [`parse_host_file`] both
  /// fit without an intermediate copy at the call site.
  #[inline]
  pub fn with_host_map<M, K, L>(mut self, host_map: M) -> Self
  where
    M: IntoIterator<Item = (K, L)>,
    K: AsRef<str>,
    L: Into<AddrList>,
  {
    self.host_map = host_map
      .into_iter()
      .filter_map(|(host, addr_li)| {
        let host = HostName::new(host.as_ref())?;
        Some((host, HostSlot::new(addr_li.into())))
      })
      .collect();
    self
  }

  /// Replaces the per-attempt timeout.
  #[inline]
  pub fn with_timeout(mut self, timeout: Duration) -> Self {
    self.timeout = timeout;
    self
  }

  /// Replaces the retry round count.
  #[inline]
  pub fn with_attempt_cnt(mut self, attempt_cnt: NonZeroU8) -> Self {
    self.attempt_cnt = attempt_cnt;
    self
  }
}

impl Default for DnsCfg {
  #[inline]
  fn default() -> Self {
    Self::new()
  }
}

/// A normalized name plus the facts the next lookup step needs.
pub(crate) struct NormName<'a> {
  /// Trimmed, lower-case name without its trailing dot. Borrowed straight from
  /// the input unless folding was needed, then owned by the fold.
  pub(crate) name: Cow<'a, str>,
  /// Whether the name may be an IP literal: it starts with a digit or holds a
  /// colon. Detected during the same pass that validates the labels, so the
  /// resolver never rescans the bytes.
  pub(crate) literal: bool,
}

/// Trims a dotted name, removes one trailing dot and lower-cases it.
///
/// Returns `None` for an empty name, a label longer than [`MAX_LABEL_LEN`], a
/// name whose wire form exceeds [`MAX_NAME_LEN`], or an empty label such as a
/// second trailing dot.
///
/// A name without an upper-case ASCII byte is returned as a borrow of `host`;
/// only the rare folding path allocates a lower-cased copy, so a lookup of a
/// lower-case name never writes a buffer and never allocates.
pub(crate) fn normalize_name_into(host: &str) -> Option<NormName<'_>> {
  let name = host.trim();
  let name = name.strip_suffix('.').unwrap_or(name);
  if name.is_empty() {
    return None;
  }
  // One pass rejects an empty or oversized label, bounds the wire form and
  // records both the folding need and the literal hint.
  let mut wire = 1;
  let mut upper = false;
  let mut colon = false;
  for label in name.split('.') {
    let len = label.len();
    if len == 0 || len > MAX_LABEL_LEN {
      return None;
    }
    wire += 1 + len;
    for &byte in label.as_bytes() {
      upper |= byte.is_ascii_uppercase();
      colon |= byte == b':';
    }
  }
  if wire > MAX_NAME_LEN {
    return None;
  }
  let first_is_digit = name.as_bytes().first().is_some_and(u8::is_ascii_digit);
  let literal = first_is_digit || colon;
  if !upper {
    return Some(NormName {
      name: Cow::Borrowed(name),
      literal,
    });
  }
  Some(NormName {
    name: Cow::Owned(name.to_ascii_lowercase()),
    literal,
  })
}

/// Parses the `nameserver` lines of a `resolv.conf` document.
///
/// Comments start with `#` or `;` and every other directive is ignored. A line
/// whose address does not parse is skipped instead of failing the whole file.
pub fn parse_resolv_conf(text: &str) -> Vec<SocketAddr> {
  let mut out = Vec::new();
  for line in text.lines() {
    let line = line.split_once(['#', ';']).map_or(line, |(head, _)| head);
    let mut word_li = line.split_whitespace();
    if word_li.next() != Some("nameserver") {
      continue;
    }
    let Some(word) = word_li.next() else {
      continue;
    };
    let Ok(ip) = word.parse::<IpAddr>() else {
      continue;
    };
    let addr = SocketAddr::new(ip, DNS_PORT);
    if !out.contains(&addr) {
      out.push(addr);
    }
  }
  out
}

/// Parses an `/etc/hosts` document into a lower-case name table.
///
/// The first field is an address and every remaining field is a name that maps
/// to it. Comments start with `#`. A line is skipped when its address is not an
/// IP literal, so a malformed row never hides the rows after it.
pub fn parse_host_file(text: &str) -> HashMap<HostName, AddrList> {
  let mut map: HashMap<HostName, AddrList> = HashMap::new();
  for line in text.lines() {
    let line = line.split_once('#').map_or(line, |(head, _)| head);
    let mut word_li = line.split_whitespace();
    let Some(ip_word) = word_li.next() else {
      continue;
    };
    let Ok(ip) = ip_word.parse::<IpAddr>() else {
      continue;
    };
    for name in word_li {
      let Some(key) = HostName::new(name) else {
        continue;
      };
      let addr_li = map.entry(key).or_default();
      if !addr_li.contains(&ip) {
        addr_li.push(ip);
      }
    }
  }
  map
}

/// Path of the platform host table.
///
/// Windows keeps the table under `%SystemRoot%\System32\drivers\etc\hosts`
/// and reports `None` when `SystemRoot` is absent or empty, because a broken
/// environment must not invent a drive path. Every Unix platform uses
/// `/etc/hosts`.
#[cfg(not(miri))]
fn host_file_path() -> Option<PathBuf> {
  #[cfg(windows)]
  {
    let root = env::var_os("SystemRoot").filter(|root| !root.is_empty())?;
    Some(PathBuf::from(root).join(WINDOWS_HOSTS_REL))
  }
  #[cfg(not(windows))]
  {
    Some(PathBuf::from(HOST_FILE_PATH))
  }
}

/// Seeds the loopback entries a Windows system always resolves.
///
/// Windows has no `/etc/resolv.conf`, so a host table that is missing or empty
/// would otherwise leave `localhost` unresolvable on a fresh machine.
#[cfg(windows)]
fn seed_local_host(cfg: &mut DnsCfg) {
  let Some(host) = HostName::new(LOCAL_HOST_NAME) else {
    return;
  };
  let slot = cfg.host_map.entry(host).or_default();
  for ip in [
    IpAddr::V6(Ipv6Addr::LOCALHOST),
    IpAddr::V4(Ipv4Addr::LOCALHOST),
  ] {
    slot.push(ip);
  }
}

/// Merges the hosts-file text into the static table without dropping caller entries.
///
/// Each address is appended to the slot of its host through [`HostSlot::push`],
/// so a host already present keeps its caller addresses first, a conflicting
/// address is deduplicated, and merging the same text twice is idempotent.
///
/// The production caller is guarded by `not(miri)` because Miri cannot read the
/// host file; the unit tests still exercise the merge itself.
#[cfg(any(not(miri), test))]
fn merge_host_file(cfg: &mut DnsCfg, text: &str) {
  for (host, addr_li) in parse_host_file(text) {
    let slot = cfg.host_map.entry(host).or_default();
    for addr in addr_li {
      slot.push(addr);
    }
  }
}

/// Loads the platform name server list and host table into `cfg`.
///
/// This is a cold-start call and performs synchronous file I/O, so it belongs
/// before the core loop starts rather than on a request path. A missing or
/// unreadable file is not an error: it leaves the caller configuration in
/// place, so sandboxed and Miri runs stay deterministic.
///
/// The name server list is replaced only when the system file yields a
/// non-empty list; an empty, missing or unreadable list keeps whatever the
/// caller configured, or [`FALLBACK_NAMESERVER`]. The host table is merged
/// instead: every system address is appended to the slot of its host, so the
/// caller keeps its own entries, a conflicting host ends up with both address
/// lists in insertion order (caller addresses first), and the same address is
/// never stored twice.
///
/// Windows has no `resolv.conf`; the name server list therefore keeps whatever
/// the caller configured, or [`FALLBACK_NAMESERVER`], while the hosts file is
/// read from the system directory and `localhost` is always answered locally.
pub fn load_system_cfg(cfg: &mut DnsCfg) {
  #[cfg(all(not(windows), not(miri)))]
  if let Ok(text) = fs::read_to_string(RESOLV_CONF_PATH) {
    let nameserver_li = parse_resolv_conf(&text);
    if !nameserver_li.is_empty() {
      cfg.nameserver_li = nameserver_li;
    }
  }
  if cfg.nameserver_li.is_empty() {
    cfg.nameserver_li.push(FALLBACK_NAMESERVER);
  }
  #[cfg(not(miri))]
  if let Some(text) = host_file_path().and_then(|path| fs::read_to_string(path).ok()) {
    merge_host_file(cfg, &text);
  }
  #[cfg(windows)]
  seed_local_host(cfg);
}

#[cfg(test)]
#[path = "../tests/unit/host_merge.rs"]
mod host_merge;
