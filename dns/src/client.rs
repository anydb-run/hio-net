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

use core::{
  cell::{Cell, RefCell},
  future::Future,
};
use std::{
  mem,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  rc::Rc,
  time::Duration,
};

#[cfg(feature = "tcp")]
use dns_wire::decode_tcp_frame_len;
use dns_wire::{HEADER_LEN, Header, Message, QType, RCode};
use fastrand::Rng;
use hio_buf::LocalBufMut;
#[cfg(feature = "tcp")]
use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{timeout, try_now_ns};
use hio_net::NetCore;
#[cfg(feature = "tcp")]
use hio_tcp::TcpStream;
use hio_trait::UdpDriver;
#[cfg(feature = "tcp")]
use hio_trait::{IoResult, TcpDriver};
use hio_udp::UdpSock;

use crate::{
  cache::{JoinRole, Singleflight, SingleflightGuard, TtlLruMap, WaitOutcome},
  codec::{
    MAX_PKT_LEN, TlsaReply, encode_query_raw, full_rcode, msg_cache_ttl, tlsa_reply_from_msg,
    txid_rng_seed, validate_msg_question,
  },
  conf::normalize_name_into,
  error::{DnsError, Result},
};

/// Default number of cached responses kept by [`DnsClient`].
pub const DEFAULT_CLIENT_CACHE_ENTRY: usize = 256;
/// Maximum retries when an in-flight leader is cancelled before answering.
const ABANDON_RETRY_MAX: u8 = 2;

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
  name: Rc<str>,
  qtype: u16,
  dnssec: bool,
}

/// Transport mode separating coalesced in-flight lookups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum ClientTransport {
  Udp,
  #[cfg(feature = "tcp")]
  UdpWithTcpFallback,
  #[cfg(feature = "tcp")]
  Tcp,
}

/// Singleflight key combining cache identity and transport leg.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ClientInflightKey {
  key: ClientCacheKey,
  transport: ClientTransport,
}

/// Current monotonic reading in nanoseconds when an executor context is active.
#[inline]
fn clock_now_ns() -> Option<u64> {
  try_now_ns().ok()
}

/// Checks a truncated UDP reply's extended RCODE before treating it as `TC=1`.
fn ensure_valid_truncated(msg: &Message) -> Result<()> {
  let rcode = full_rcode(msg)?;
  if rcode != u16::from(RCode::NoError.code()) && rcode != u16::from(RCode::NxDomain.code()) {
    return Err(DnsError::ServerFail);
  }
  Ok(())
}

/// Per-core direct DNS client supporting arbitrary [`QType`] queries.
pub struct DnsClient<D: UdpDriver> {
  core: NetCore<D>,
  timeout: Duration,
  cache: RefCell<TtlLruMap<ClientCacheKey, Rc<Message>>>,
  inflight: Singleflight<ClientInflightKey, Rc<Message>>,
  rng: RefCell<Rng>,
  seq: Cell<u16>,
}

impl<D: UdpDriver> DnsClient<D> {
  /// Creates a direct DNS client bound to `core` with per-attempt `timeout`.
  pub fn new(core: NetCore<D>, timeout: Duration) -> Self {
    let seed = txid_rng_seed(clock_now_ns().unwrap_or_default());
    Self {
      core,
      timeout,
      cache: RefCell::new(TtlLruMap::new(DEFAULT_CLIENT_CACHE_ENTRY)),
      inflight: Singleflight::new(),
      rng: RefCell::new(Rng::with_seed(seed)),
      seq: Cell::new(0),
    }
  }

  /// Replaces the bounded response cache capacity.
  #[inline]
  pub fn with_cache_cap(self, max_entry: usize) -> Self {
    self.cache.borrow_mut().set_max_entry(max_entry);
    self
  }

  /// Drops all cached responses.
  #[inline]
  pub fn clear_cache(&self) {
    self.cache.borrow_mut().clear();
  }

  /// Sends a query described by `req`.
  #[cfg(not(feature = "tcp"))]
  pub async fn query(&self, req: &ClientQuery) -> Result<Message> {
    let server = req.server;
    let qtype = req.qtype;
    let dnssec = req.dnssec;
    self
      .execute_query(req, ClientTransport::Udp, |name| async move {
        self.query_udp_checked(server, &name, qtype, dnssec).await
      })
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
    let req = ClientQuery::new(server, name, qtype, mode);
    self
      .execute_query(&req, ClientTransport::Udp, |norm_name| async move {
        self
          .query_udp_checked(server, &norm_name, qtype, false)
          .await
      })
      .await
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

  /// Runs a query through cache lookup, singleflight coalescing and cache storage.
  async fn execute_query<F, Fut>(
    &self,
    spec: &ClientQuery,
    transport: ClientTransport,
    run: F,
  ) -> Result<Message>
  where
    F: Fn(Rc<str>) -> Fut,
    Fut: Future<Output = Result<Message>>,
  {
    let norm = normalize_name_into(&spec.name).ok_or(DnsError::InvalidName)?;
    let norm_name: Rc<str> = Rc::from(norm.name.as_ref());
    if spec.mode == QueryMode::DirectNoCache {
      return run(norm_name).await;
    }
    let key = ClientCacheKey {
      server: spec.server,
      name: Rc::clone(&norm_name),
      qtype: spec.qtype.code(),
      dnssec: spec.dnssec,
    };
    let mut abandon_cnt = 0u8;
    loop {
      if let Some(now_ns) = clock_now_ns()
        && let Some(cached) = self.cache.borrow_mut().get(&key, now_ns)
      {
        return Ok(cached.as_ref().clone());
      }
      let inflight_key = ClientInflightKey {
        key: key.clone(),
        transport,
      };
      match self.inflight.join(inflight_key.clone()) {
        JoinRole::Wait(state) => match state.wait_raw().await {
          WaitOutcome::Done(out) => return out.map(|msg| msg.as_ref().clone()),
          WaitOutcome::Abandoned => {
            abandon_cnt += 1;
            if abandon_cnt > ABANDON_RETRY_MAX {
              return Err(DnsError::Timeout);
            }
          }
        },
        JoinRole::Lead(state) => {
          let guard = SingleflightGuard::new(&self.inflight, inflight_key, &state);
          let out = match run(Rc::clone(&norm_name)).await {
            Ok(msg) => {
              let ttl_sec = msg_cache_ttl(&msg);
              let rc_msg = Rc::new(msg);
              if ttl_sec > 0
                && let Some(now_ns) = clock_now_ns()
              {
                self
                  .cache
                  .borrow_mut()
                  .insert(key.clone(), Rc::clone(&rc_msg), ttl_sec, now_ns);
              }
              Ok(rc_msg)
            }
            Err(err) => Err(err),
          };
          guard.publish(out.clone());
          return out.map(|rc_msg| match Rc::try_unwrap(rc_msg) {
            Ok(msg) => msg,
            Err(rc) => rc.as_ref().clone(),
          });
        }
      }
    }
  }

  /// Executes one UDP-only query and rejects truncated responses.
  async fn query_udp_checked(
    &self,
    server: SocketAddr,
    norm_name: &str,
    qtype: QType,
    dnssec: bool,
  ) -> Result<Message> {
    let msg = self
      .query_udp_once(server, norm_name, qtype, dnssec)
      .await?;
    if msg.header.is_tc() {
      ensure_valid_truncated(&msg)?;
      return Err(DnsError::Truncated);
    }
    Ok(msg)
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
    let mut tx = LocalBufMut::with_cap(MAX_PKT_LEN);
    encode_query_raw(&mut tx, id, norm_name, qtype.code(), dnssec)?;
    let pkt = tx.freeze();
    let wildcard = match server {
      SocketAddr::V4(_) => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
      SocketAddr::V6(_) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
    };
    let sock = UdpSock::bind(self.core.clone(), SocketAddr::new(wildcard, 0))?;
    let mut rx = LocalBufMut::with_cap(MAX_PKT_LEN);
    let exchange = async {
      let (res, _back) = sock.send_to(pkt, server).await;
      res?;
      loop {
        rx.clear();
        let (res, back) = sock.recv_from(mem::take(&mut rx)).await;
        rx = back;
        let (n, src) = res?;
        // Drop datagrams from other sources, mismatched TXIDs, malformed wire bytes,
        // or mismatched questions so a single stray/spoofed packet never aborts the wait.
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
        let Ok(msg) = Message::decode(raw) else {
          continue;
        };
        if validate_msg_question(&msg, id, norm_name, qtype.code()).is_err() {
          continue;
        }
        let _ = full_rcode(&msg)?;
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
    let server = req.server;
    let qtype = req.qtype;
    let dnssec = req.dnssec;
    self
      .execute_query(
        req,
        ClientTransport::UdpWithTcpFallback,
        |name| async move {
          let udp_msg = self.query_udp_once(server, &name, qtype, dnssec).await?;
          if udp_msg.header.is_tc() {
            ensure_valid_truncated(&udp_msg)?;
            self.query_tcp_once(server, &name, qtype, dnssec).await
          } else {
            Ok(udp_msg)
          }
        },
      )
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
    let req = ClientQuery::new(server, name, qtype, mode);
    self.query(&req).await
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
    self.query_tcp_with(server, name, qtype, mode, false).await
  }

  /// Queries `server` directly over TCP with an explicit DNSSEC request policy.
  ///
  /// # Errors
  ///
  /// Returns [`DnsError::InvalidName`], [`DnsError::MalformedPkt`],
  /// [`DnsError::Timeout`] or [`DnsError::Io`].
  pub async fn query_tcp_with(
    &self,
    server: SocketAddr,
    name: &str,
    qtype: QType,
    mode: QueryMode,
    dnssec: bool,
  ) -> Result<Message> {
    let req = ClientQuery::new(server, name, qtype, mode).with_dnssec(dnssec);
    self.query_tcp(&req).await
  }

  /// Sends a query described by `req` directly over two-byte length-prefixed TCP framing.
  ///
  /// # Errors
  ///
  /// Returns [`DnsError::InvalidName`], [`DnsError::MalformedPkt`],
  /// [`DnsError::Timeout`] or [`DnsError::Io`].
  pub async fn query_tcp(&self, req: &ClientQuery) -> Result<Message> {
    let server = req.server;
    let qtype = req.qtype;
    let dnssec = req.dnssec;
    self
      .execute_query(req, ClientTransport::Tcp, |name| async move {
        self.query_tcp_once(server, &name, qtype, dnssec).await
      })
      .await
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
    let mut frame = LocalBufMut::with_cap(MAX_PKT_LEN + 2);
    frame.put_slice(&[0u8; 2]);
    let len = encode_query_raw(&mut frame, id, norm_name, qtype.code(), dnssec)?;
    let pkt_len = u16::try_from(len).map_err(|_| DnsError::InvalidName)?;
    frame.as_mut_slice()[..2].copy_from_slice(&pkt_len.to_be_bytes());
    let tx_buf = frame.freeze();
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
    validate_msg_question(&msg, id, norm_name, qtype.code())?;
    let _ = full_rcode(&msg)?;
    Ok(msg)
  }
}
