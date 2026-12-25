//! Direct per-core DNS client built on `dns_wire`.
//!
//! Unlike [`crate::Resolver`], which targets configured upstream resolvers for
//! `A`/`AAAA` lookups, [`DnsClient`] sends queries for any [`QType`] to an
//! explicit authoritative or upstream [`SocketAddr`]. Callers may choose
//! [`QueryMode::Cached`] for TTL-bounded reuse or [`QueryMode::DirectNoCache`]
//! to bypass both cache reads and writes.
//!
//! Queries advertise EDNS0 1232-byte UDP payloads. When the `tcp` feature is
//! enabled, a truncated UDP reply (`TC=1`) retries over TCP automatically using
//! two-byte big-endian length framing. Every reply is checked against the
//! source address, transaction identifier, response flag and exact question
//! section before returning.

use core::cell::{Cell, RefCell};
use std::{
  mem,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  time::Duration,
};

use dns_wire::{
  CLASS_IN, EDNS_UDP_MAX, FLAG_AD, FLAG_RD, HEADER_LEN, Header, Message, QType, Question, RCode,
  RData, ResourceRecord, normalize_name,
};
#[cfg(feature = "tcp")]
use dns_wire::{decode_tcp_frame_len, encode_tcp_frame};
use fastrand::Rng;
use hio_buf::LocalBufMut;
#[cfg(feature = "tcp")]
use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{timeout, try_now_ns};
use hio_net::NetCore;
#[cfg(feature = "tcp")]
use hio_tcp::TcpStream;
#[cfg(feature = "tcp")]
use hio_trait::{IoResult, TcpDriver};
use hio_trait::{NS_PER_SEC, UdpDriver};
use hio_udp::UdpSock;
use ihash::{HashMap, HashMapExt};

use crate::{
  codec::{EDNS_FLAG_DO, TlsaReply, full_rcode, tlsa_reply_from_msg},
  error::{DnsError, Result},
};

/// Default number of cached responses kept by [`DnsClient`].
pub const DEFAULT_CLIENT_CACHE_ENTRY: usize = 256;
/// Fixed mixing constant of the transaction identifier seed.
const SEED_FALLBACK: u64 = 0x9E37_79B9_7F4A_7C15;
/// First multiplier of the SplitMix64 finalizer.
const MIX_A: u64 = 0xBF58_476D_1CE4_E5B9;
/// Second multiplier of the SplitMix64 finalizer.
const MIX_B: u64 = 0x94D0_49BB_1331_11EB;

/// Caching policy for a single [`DnsClient`] lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QueryMode {
  /// Reuse and populate the per-client TTL cache.
  Cached,
  /// Send directly to the target server and bypass both cache reads and writes.
  DirectNoCache,
}

/// Owned descriptor for a single direct DNS query.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClientQuery {
  /// Target authoritative or upstream server address.
  pub server: SocketAddr,
  /// Queried domain name.
  pub name: String,
  /// Requested record type.
  pub qtype: QType,
  /// Cache policy for this lookup.
  pub mode: QueryMode,
  /// Whether to request DNSSEC validation (`FLAG_AD` and EDNS0 `DO`).
  pub dnssec: bool,
}

impl ClientQuery {
  /// Builds a new direct query descriptor with DNSSEC validation disabled.
  #[inline]
  pub fn new(server: SocketAddr, name: impl Into<String>, qtype: QType, mode: QueryMode) -> Self {
    Self {
      server,
      name: name.into(),
      qtype,
      mode,
      dnssec: false,
    }
  }

  /// Sets whether the query sets `FLAG_AD` and the EDNS0 `DO` (`0x8000`) bit.
  #[inline]
  #[must_use]
  pub const fn with_dnssec(mut self, dnssec: bool) -> Self {
    self.dnssec = dnssec;
    self
  }
}

/// Cache key scoped to one target server, normalized name, record type, and DNSSEC mode.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ClientCacheKey {
  server: SocketAddr,
  name: String,
  qtype: u16,
  dnssec: bool,
}

/// Cached DNS message paired with its monotonic expiry timestamp.
struct ClientCacheEntry {
  msg: Message,
  expire_ns: u64,
}

/// Per-core bounded TTL cache for direct DNS messages.
struct ClientCache {
  entry_map: HashMap<ClientCacheKey, ClientCacheEntry>,
  max_entry: usize,
}

impl ClientCache {
  fn new(max_entry: usize) -> Self {
    Self {
      entry_map: HashMap::new(),
      max_entry,
    }
  }

  fn get(&mut self, key: &ClientCacheKey, now_ns: u64) -> Option<Message> {
    let expired = self
      .entry_map
      .get(key)
      .is_some_and(|entry| entry.expire_ns <= now_ns);
    if expired {
      self.entry_map.remove(key);
      return None;
    }
    self.entry_map.get(key).map(|entry| entry.msg.clone())
  }

  fn insert(&mut self, key: ClientCacheKey, msg: Message, ttl_sec: u32, now_ns: u64) {
    if self.max_entry == 0 || ttl_sec == 0 {
      return;
    }
    let expire_ns = now_ns.saturating_add(u64::from(ttl_sec).saturating_mul(NS_PER_SEC));
    if !self.entry_map.contains_key(&key) && self.entry_map.len() >= self.max_entry {
      self.entry_map.retain(|_, entry| entry.expire_ns > now_ns);
      if self.entry_map.len() >= self.max_entry
        && let Some(evict_key) = self.entry_map.keys().next().cloned()
      {
        self.entry_map.remove(&evict_key);
      }
    }
    self
      .entry_map
      .insert(key, ClientCacheEntry { msg, expire_ns });
  }
}

/// Mixes a clock reading with SplitMix64 to seed the transaction identifier generator.
#[inline]
fn seed_state(val: u64) -> u64 {
  let mut z = val.wrapping_add(SEED_FALLBACK);
  z = (z ^ (z >> 30)).wrapping_mul(MIX_A);
  z = (z ^ (z >> 27)).wrapping_mul(MIX_B);
  z ^ (z >> 31)
}

/// Current monotonic reading in nanoseconds when an executor context is active.
#[inline]
fn clock_now_ns() -> Option<u64> {
  try_now_ns().ok()
}

/// Extracts the cacheable TTL from a validated reply message.
fn reply_ttl_sec(msg: &Message) -> u32 {
  let Ok(rcode) = full_rcode(msg) else {
    return 0;
  };
  if (rcode != u16::from(RCode::NoError.code()) && rcode != u16::from(RCode::NxDomain.code()))
    || msg.header.is_tc()
  {
    return 0;
  }
  let mut min_ttl = u32::MAX;
  let mut seen = false;
  for rr in &msg.answer_li {
    if rr.rtype() != QType::Opt.code() {
      seen = true;
      min_ttl = min_ttl.min(rr.ttl);
    }
  }
  if seen {
    return min_ttl;
  }
  // RFC 2308 negative TTL derived from the authority SOA when present.
  let mut neg_ttl = u32::MAX;
  let mut soa_seen = false;
  for rr in &msg.authority_li {
    if rr.rclass == CLASS_IN
      && let RData::Soa { minimum, .. } = rr.rdata
    {
      soa_seen = true;
      neg_ttl = neg_ttl.min(rr.ttl.min(minimum));
    }
  }
  if soa_seen { neg_ttl } else { 0 }
}

/// Builds a wire-encoded recursive query with EDNS0 `OPT` advertising [`EDNS_UDP_MAX`].
fn build_query_wire(id: u16, norm_name: &str, qtype: QType, dnssec: bool) -> Result<Vec<u8>> {
  let flags = if dnssec { FLAG_RD | FLAG_AD } else { FLAG_RD };
  let ext_rcode_flags = if dnssec { EDNS_FLAG_DO } else { 0 };
  let msg = Message {
    header: Header {
      id,
      flags,
      qdcount: 1,
      ancount: 0,
      nscount: 0,
      arcount: 1,
    },
    question_li: vec![Question {
      name: norm_name.to_owned(),
      qtype: qtype.code(),
      qclass: CLASS_IN,
    }],
    answer_li: Vec::new(),
    authority_li: Vec::new(),
    additional_li: vec![ResourceRecord::opt(
      EDNS_UDP_MAX,
      ext_rcode_flags,
      Vec::new(),
    )],
  };
  msg.encode().map_err(|_| DnsError::InvalidName)
}

/// Validates that a decoded message matches the issued transaction and question.
fn validate_reply(msg: &Message, expected_id: u16, norm_name: &str, qtype: QType) -> Result<()> {
  if msg.header.id != expected_id || !msg.header.is_response() {
    return Err(DnsError::MalformedPkt);
  }
  if msg.question_li.len() != 1 {
    return Err(DnsError::MalformedPkt);
  }
  let question = &msg.question_li[0];
  if !question.name.eq_ignore_ascii_case(norm_name)
    || question.qtype != qtype.code()
    || question.qclass != CLASS_IN
  {
    return Err(DnsError::MalformedPkt);
  }
  let _ = full_rcode(msg)?;
  Ok(())
}

/// Per-core direct DNS client supporting arbitrary [`QType`] queries.
pub struct DnsClient<D: UdpDriver> {
  core: NetCore<D>,
  timeout: Duration,
  cache: RefCell<ClientCache>,
  rng: RefCell<Rng>,
  seq: Cell<u16>,
}

impl<D: UdpDriver> DnsClient<D> {
  /// Creates a direct DNS client bound to `core` with per-attempt `timeout`.
  pub fn new(core: NetCore<D>, timeout: Duration) -> Self {
    let seed = seed_state(clock_now_ns().unwrap_or(0));
    Self {
      core,
      timeout,
      cache: RefCell::new(ClientCache::new(DEFAULT_CLIENT_CACHE_ENTRY)),
      rng: RefCell::new(Rng::with_seed(seed)),
      seq: Cell::new(0),
    }
  }

  /// Replaces the bounded response cache capacity.
  #[inline]
  pub fn with_cache_cap(self, max_entry: usize) -> Self {
    self.cache.borrow_mut().max_entry = max_entry;
    self
  }

  /// Drops all cached responses.
  #[inline]
  pub fn clear_cache(&self) {
    self.cache.borrow_mut().entry_map.clear();
  }

  /// Sends a query described by `req`.
  #[cfg(not(feature = "tcp"))]
  pub async fn query(&self, req: &ClientQuery) -> Result<Message> {
    self
      .query_udp_with(req.server, &req.name, req.qtype, req.mode, req.dnssec)
      .await
  }

  /// Queries `server` for `TLSA` records with `FLAG_AD` and EDNS0 `DO` enabled.
  ///
  /// # Errors
  ///
  /// Propagates the errors of [`Self::query`] and returns [`DnsError::ServerFail`]
  /// or [`DnsError::MalformedPkt`] if the reply status or `TLSA` RDATA is invalid.
  #[cfg(not(feature = "tcp"))]
  pub async fn query_tlsa_at(
    &self,
    server: SocketAddr,
    name: &str,
    mode: QueryMode,
  ) -> Result<TlsaReply> {
    let req = ClientQuery::new(server, name, QType::Tlsa, mode).with_dnssec(true);
    let msg = self.query(&req).await?;
    tlsa_reply_from_msg(&msg)
  }

  /// Queries `server` over UDP only without TCP retry.
  ///
  /// # Errors
  ///
  /// Returns [`DnsError::InvalidName`] for an invalid domain name,
  /// [`DnsError::Truncated`] if the response has `TC=1`,
  /// [`DnsError::MalformedPkt`] for a mismatched question or invalid wire data,
  /// and [`DnsError::Timeout`] if no matching response arrives before deadline.
  pub async fn query_udp_at(
    &self,
    server: SocketAddr,
    name: &str,
    qtype: QType,
    mode: QueryMode,
  ) -> Result<Message> {
    self.query_udp_with(server, name, qtype, mode, false).await
  }

  /// Executes a UDP-only query with an explicit DNSSEC request policy.
  async fn query_udp_with(
    &self,
    server: SocketAddr,
    name: &str,
    qtype: QType,
    mode: QueryMode,
    dnssec: bool,
  ) -> Result<Message> {
    let norm_name = normalize_name(name).map_err(|_| DnsError::InvalidName)?;
    let key = ClientCacheKey {
      server,
      name: norm_name.clone(),
      qtype: qtype.code(),
      dnssec,
    };
    if mode == QueryMode::Cached
      && let Some(now_ns) = clock_now_ns()
      && let Some(cached) = self.cache.borrow_mut().get(&key, now_ns)
    {
      return Ok(cached);
    }
    let msg = self
      .query_udp_once(server, &norm_name, qtype, dnssec)
      .await?;
    if msg.header.is_tc() {
      let rcode = full_rcode(&msg)?;
      if rcode != u16::from(RCode::NoError.code()) && rcode != u16::from(RCode::NxDomain.code()) {
        return Err(DnsError::ServerFail);
      }
      return Err(DnsError::Truncated);
    }
    self.maybe_store(&key, &msg, mode);
    Ok(msg)
  }

  /// Queries `server` for `(name, qtype)` over UDP when TCP support is disabled.
  ///
  /// # Errors
  ///
  /// Returns [`DnsError::InvalidName`], [`DnsError::Truncated`],
  /// [`DnsError::MalformedPkt`], [`DnsError::Timeout`] or [`DnsError::Io`].
  #[cfg(not(feature = "tcp"))]
  pub async fn query_at(
    &self,
    server: SocketAddr,
    name: &str,
    qtype: QType,
    mode: QueryMode,
  ) -> Result<Message> {
    self.query_udp_at(server, name, qtype, mode).await
  }

  /// Stores `msg` in the cache when `mode` permits and the TTL is positive.
  fn maybe_store(&self, key: &ClientCacheKey, msg: &Message, mode: QueryMode) {
    if mode != QueryMode::Cached {
      return;
    }
    let ttl_sec = reply_ttl_sec(msg);
    if ttl_sec > 0
      && let Some(now_ns) = clock_now_ns()
    {
      self
        .cache
        .borrow_mut()
        .insert(key.clone(), msg.clone(), ttl_sec, now_ns);
    }
  }

  /// Executes one EDNS0 UDP exchange against `server`.
  async fn query_udp_once(
    &self,
    server: SocketAddr,
    norm_name: &str,
    qtype: QType,
    dnssec: bool,
  ) -> Result<Message> {
    let id = self.next_id();
    let wire = build_query_wire(id, norm_name, qtype, dnssec)?;
    let wildcard = match server {
      SocketAddr::V4(_) => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
      SocketAddr::V6(_) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
    };
    let sock = UdpSock::bind(self.core.clone(), SocketAddr::new(wildcard, 0))?;
    let mut tx = LocalBufMut::with_cap(wire.len());
    tx.put_slice(&wire);
    let pkt = tx.freeze();
    let mut rx = LocalBufMut::with_cap(EDNS_UDP_MAX as usize);
    let exchange = async {
      let (res, _back) = sock.send_to(pkt, server).await;
      res?;
      loop {
        rx.clear();
        let (res, back) = sock.recv_from(mem::take(&mut rx)).await;
        rx = back;
        let (n, src) = res?;
        // Ignore datagrams from any source other than the queried server or
        // carrying a mismatched transaction ID or query flag.
        if src != server || n < HEADER_LEN {
          continue;
        }
        let raw = &rx.as_slice()[..n];
        let Ok(header) = Header::decode(raw) else {
          continue;
        };
        if header.id != id || !header.is_response() {
          continue;
        }
        let msg = Message::decode(raw).map_err(|_| DnsError::MalformedPkt)?;
        validate_reply(&msg, id, norm_name, qtype)?;
        return Ok(msg);
      }
    };
    match timeout(self.timeout, exchange).await {
      Ok(out) => out,
      Err(_elapsed) => Err(DnsError::Timeout),
    }
  }

  /// Generates a fresh transaction identifier.
  fn next_id(&self) -> u16 {
    let seq = self.seq.get().wrapping_add(1);
    self.seq.set(seq);
    self.rng.borrow_mut().u16(..) ^ seq
  }
}

#[cfg(feature = "tcp")]
impl<D: UdpDriver + TcpDriver> DnsClient<D> {
  /// Sends a query described by `req`, upgrading to TCP on truncation.
  ///
  /// # Errors
  ///
  /// Propagates the errors of [`Self::query_at`].
  pub async fn query(&self, req: &ClientQuery) -> Result<Message> {
    self
      .query_with(req.server, &req.name, req.qtype, req.mode, req.dnssec)
      .await
  }

  /// Queries `server` for `TLSA` records with `FLAG_AD` and EDNS0 `DO` enabled,
  /// upgrading to TCP automatically on truncation.
  ///
  /// # Errors
  ///
  /// Propagates the errors of [`Self::query`] and returns [`DnsError::ServerFail`]
  /// or [`DnsError::MalformedPkt`] if the reply status or `TLSA` RDATA is invalid.
  pub async fn query_tlsa_at(
    &self,
    server: SocketAddr,
    name: &str,
    mode: QueryMode,
  ) -> Result<TlsaReply> {
    let req = ClientQuery::new(server, name, QType::Tlsa, mode).with_dnssec(true);
    let msg = self.query(&req).await?;
    tlsa_reply_from_msg(&msg)
  }

  /// Queries `server` for `(name, qtype)`, preferring UDP EDNS0 1232 bytes and
  /// automatically retrying over TCP when `TC=1` is received.
  ///
  /// # Errors
  ///
  /// Returns [`DnsError::InvalidName`] for an invalid domain name,
  /// [`DnsError::MalformedPkt`] for a mismatched question or invalid wire data,
  /// [`DnsError::Timeout`] if the exchange expires, or [`DnsError::Io`] on
  /// socket failures.
  pub async fn query_at(
    &self,
    server: SocketAddr,
    name: &str,
    qtype: QType,
    mode: QueryMode,
  ) -> Result<Message> {
    self.query_with(server, name, qtype, mode, false).await
  }

  /// Executes a UDP-with-TCP-fallback query with an explicit DNSSEC request policy.
  async fn query_with(
    &self,
    server: SocketAddr,
    name: &str,
    qtype: QType,
    mode: QueryMode,
    dnssec: bool,
  ) -> Result<Message> {
    let norm_name = normalize_name(name).map_err(|_| DnsError::InvalidName)?;
    let key = ClientCacheKey {
      server,
      name: norm_name.clone(),
      qtype: qtype.code(),
      dnssec,
    };
    if mode == QueryMode::Cached
      && let Some(now_ns) = clock_now_ns()
      && let Some(cached) = self.cache.borrow_mut().get(&key, now_ns)
    {
      return Ok(cached);
    }
    let udp_msg = self
      .query_udp_once(server, &norm_name, qtype, dnssec)
      .await?;
    let msg = if udp_msg.header.is_tc() {
      let rcode = full_rcode(&udp_msg)?;
      if rcode != u16::from(RCode::NoError.code()) && rcode != u16::from(RCode::NxDomain.code()) {
        return Err(DnsError::ServerFail);
      }
      self
        .query_tcp_once(server, &norm_name, qtype, dnssec)
        .await?
    } else {
      udp_msg
    };
    self.maybe_store(&key, &msg, mode);
    Ok(msg)
  }

  /// Queries `server` directly over two-byte length-prefixed TCP framing.
  ///
  /// # Errors
  ///
  /// Returns [`DnsError::InvalidName`], [`DnsError::MalformedPkt`],
  /// [`DnsError::Timeout`] or [`DnsError::Io`].
  pub async fn query_tcp_at(
    &self,
    server: SocketAddr,
    name: &str,
    qtype: QType,
    mode: QueryMode,
  ) -> Result<Message> {
    let norm_name = normalize_name(name).map_err(|_| DnsError::InvalidName)?;
    let key = ClientCacheKey {
      server,
      name: norm_name.clone(),
      qtype: qtype.code(),
      dnssec: false,
    };
    if mode == QueryMode::Cached
      && let Some(now_ns) = clock_now_ns()
      && let Some(cached) = self.cache.borrow_mut().get(&key, now_ns)
    {
      return Ok(cached);
    }
    let msg = self
      .query_tcp_once(server, &norm_name, qtype, false)
      .await?;
    self.maybe_store(&key, &msg, mode);
    Ok(msg)
  }

  /// Executes one length-prefixed TCP DNS exchange against `server`.
  async fn query_tcp_once(
    &self,
    server: SocketAddr,
    norm_name: &str,
    qtype: QType,
    dnssec: bool,
  ) -> Result<Message> {
    let id = self.next_id();
    let wire = build_query_wire(id, norm_name, qtype, dnssec)?;
    let framed = encode_tcp_frame(&wire).map_err(|_| DnsError::InvalidName)?;
    let mut tx = LocalBufMut::with_cap(framed.len());
    tx.put_slice(&framed);
    let tx_buf = tx.freeze();
    let exchange = async {
      let mut stream = TcpStream::connect(self.core.clone(), server).await?;
      stream.write_all(tx_buf).await.0?;
      let (res, len_buf) = stream.read_exact(LocalBufMut::with_cap(2)).await;
      res?;
      let msg_len = decode_tcp_frame_len(len_buf.as_slice()).map_err(|_| DnsError::MalformedPkt)?;
      let (res, body_buf) = stream.read_exact(LocalBufMut::with_cap(msg_len)).await;
      res?;
      IoResult::Ok((body_buf, msg_len))
    };
    let (body_buf, msg_len) = match timeout(self.timeout, exchange).await {
      Ok(out) => out?,
      Err(_elapsed) => return Err(DnsError::Timeout),
    };
    let msg =
      Message::decode(&body_buf.as_slice()[..msg_len]).map_err(|_| DnsError::MalformedPkt)?;
    validate_reply(&msg, id, norm_name, qtype)?;
    Ok(msg)
  }
}
