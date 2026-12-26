//! Per-core authoritative DNS server built on `dns_wire`.
//!
//! Zones implement the `!Send` RPITIT [`DnsZoneSpi`] trait, keeping all state
//! local to the owning core without locks or atomic reference counting. The UDP
//! path applies a lock-free fixed-slot [`RrlTable`] response rate limiter,
//! answers `QType::Any` with minimal RFC 8482 `HINFO`, and enforces the
//! negotiated UDP payload limit via [`Message::encode_with_limit`] so oversized
//! answers set `TC=1`. When the `tcp` feature is enabled, [`DnsServer::serve_tcp`]
//! accepts length-prefixed pipelined queries on the same core.

use core::{
  fmt::Display, future::Future, hash::Hasher, marker::PhantomData, result::Result as CoreResult,
};
#[cfg(feature = "tcp")]
use core::{
  future::poll_fn,
  pin::{Pin, pin},
  task::{Context, Poll},
};
#[cfg(feature = "tcp")]
use std::net::TcpListener as StdTcpListener;
use std::{
  mem,
  net::{IpAddr, SocketAddr, UdpSocket as StdUdpSocket},
  time::{Duration, Instant},
};

#[cfg(feature = "tcp")]
use dns_wire::decode_tcp_frame_len;
use dns_wire::{
  CLASS_IN, EDNS_UDP_MAX, HEADER_LEN, Header, Message, QType, Question, RCode, RData,
  ResourceRecord, hinfo_rfc8482, normalize_name,
};
#[cfg(feature = "tcp")]
use hio_buf::{IoBufMutExt, ReadRentExt, WriteRentExt};
use hio_buf::{LocalBuf, LocalBufMut};
use hio_exec::{Either, select, timeout, try_now_ns};
use hio_net::NetCore;
#[cfg(feature = "tcp")]
use hio_net::{LocalWakeSet, WakeSlot, retry_accept};
use hio_sync::AbortToken;
#[cfg(feature = "tcp")]
use hio_tcp::{TcpListener, TcpStream};
#[cfg(feature = "tcp")]
use hio_trait::{ErrorKind, TcpDriver};
use hio_trait::{NS_PER_SEC, NetStdDriver, UdpDriver};
use hio_udp::UdpSock;
use ihash::IHasher;

use crate::error::{DnsError, Result};

/// Minimum UDP payload limit enforced by RFC 1035 for non-EDNS0 clients.
const MIN_UDP_PAYLOAD: u16 = 512;
/// Fixed receive buffer capacity for incoming UDP queries.
const UDP_RX_CAP: usize = 4096;
/// Default number of slots in the fixed-size response rate limit table.
const RRL_SLOT_CNT: usize = 1024;
/// Multiplier from per-tuple RRL limit to per-prefix (`/24` or `/56`) burst cap.
const RRL_PREFIX_MULT: u32 = 8;
/// Associative probe width inside each RRL slot table.
const RRL_ASSOC: usize = 4;
/// Default TTL attached to synthesized RFC 8482 `HINFO` answers.
const RFC8482_TTL: u32 = 3600;
/// Default timeout enforced on [`DnsZoneSpi::lookup`] calls.
const DEFAULT_LOOKUP_TIMEOUT: Duration = Duration::from_secs(2);
/// Default idle timeout for TCP connections carrying DNS frames.
const DEFAULT_TCP_IDLE_TIMEOUT: Duration = Duration::from_secs(10);
/// Default maximum concurrent DNS-over-TCP connections served per core.
const DEFAULT_MAX_TCP_CONNS: usize = 256;
/// Maximum inbound DNS-over-TCP query frame size accepted per message.
#[cfg(feature = "tcp")]
const MAX_TCP_QUERY_LEN: usize = 4096;

/// Normalized query handed to [`DnsZoneSpi::lookup`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DnsQuery<'a> {
  /// Lower-cased domain name without trailing dot (`""` for root).
  pub name_norm: &'a str,
  /// Original question name from the wire message.
  pub qname_raw: &'a str,
  /// Parsed DNS query type.
  pub qtype: QType,
  /// Client source address.
  pub client: SocketAddr,
  /// Whether the query arrived over TCP rather than UDP.
  pub is_tcp: bool,
}

/// Answer returned by [`DnsZoneSpi::lookup`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsZoneReply {
  /// Response code placed in the reply header.
  pub rcode: RCode,
  /// Whether to set the authoritative answer (`AA`) flag.
  pub authoritative: bool,
  /// Answer section resource records.
  pub answer_li: Vec<ResourceRecord>,
  /// Authority section resource records.
  pub authority_li: Vec<ResourceRecord>,
  /// Additional section resource records.
  pub additional_li: Vec<ResourceRecord>,
}

impl DnsZoneReply {
  /// Builds an empty reply with `rcode` and `authoritative`.
  #[inline]
  fn empty(rcode: RCode, authoritative: bool) -> Self {
    Self {
      rcode,
      authoritative,
      answer_li: Vec::new(),
      authority_li: Vec::new(),
      additional_li: Vec::new(),
    }
  }

  /// Builds an authoritative or non-authoritative `NOERROR` reply with answers.
  #[inline]
  pub fn noerror(authoritative: bool, answer_li: Vec<ResourceRecord>) -> Self {
    Self {
      answer_li,
      ..Self::empty(RCode::NoError, authoritative)
    }
  }

  /// Builds an empty `NXDOMAIN` reply.
  #[inline]
  pub fn nxdomain(authoritative: bool) -> Self {
    Self::empty(RCode::NxDomain, authoritative)
  }

  /// Builds a `SERVFAIL` reply.
  #[inline]
  pub fn servfail() -> Self {
    Self::empty(RCode::ServFail, false)
  }
}

impl Default for DnsZoneReply {
  #[inline]
  fn default() -> Self {
    Self::noerror(true, Vec::new())
  }
}

/// Per-core `!Send` zone lookup contract implemented by authoritative servers.
pub trait DnsZoneSpi {
  /// Zone error type rendered only for failure handling.
  type Err: Display;

  /// Resolves one validated DNS query into a zone reply.
  fn lookup(&self, req: &DnsQuery<'_>)
  -> impl Future<Output = CoreResult<DnsZoneReply, Self::Err>>;
}

/// Runtime configuration for [`DnsServer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DnsServerCfg {
  /// Maximum EDNS0 UDP payload size advertised and sent by the server.
  pub max_udp_payload: u16,
  /// Per-bucket UDP response limit per second (`0` disables rate limiting).
  pub rrl_per_sec: u32,
  /// Maximum time waited for a single [`DnsZoneSpi::lookup`] call before returning `SERVFAIL`.
  pub lookup_timeout: Duration,
  /// Idle timeout enforced between framed queries on one TCP connection.
  pub tcp_idle_timeout: Duration,
  /// Maximum concurrent DNS-over-TCP connections served per core.
  pub max_tcp_conns: usize,
}

impl Default for DnsServerCfg {
  #[inline]
  fn default() -> Self {
    Self {
      max_udp_payload: EDNS_UDP_MAX,
      rrl_per_sec: 0,
      lookup_timeout: DEFAULT_LOOKUP_TIMEOUT,
      tcp_idle_timeout: DEFAULT_TCP_IDLE_TIMEOUT,
      max_tcp_conns: DEFAULT_MAX_TCP_CONNS,
    }
  }
}

/// One bucket entry in [`RrlTable`].
#[derive(Clone, Copy, Default)]
struct RrlSlot {
  key: u64,
  window_sec: u64,
  cnt: u32,
}

/// Per-core lock-free fixed-slot response rate limiter keyed by client prefix and query hash.
pub struct RrlTable {
  slot_li: Vec<RrlSlot>,
  prefix_li: Vec<RrlSlot>,
  limit_per_sec: u32,
  prefix_limit_per_sec: u32,
}

impl RrlTable {
  /// Creates a fixed-slot table enforcing `limit_per_sec` (`0` disables limiting).
  pub fn new(limit_per_sec: u32) -> Self {
    Self::with_slot_cnt(limit_per_sec, RRL_SLOT_CNT)
  }

  /// Creates a table with an explicit power-of-two slot count (minimum 1).
  pub fn with_slot_cnt(limit_per_sec: u32, slot_cnt: usize) -> Self {
    Self::with_prefix_limit(
      limit_per_sec,
      limit_per_sec.saturating_mul(RRL_PREFIX_MULT),
      slot_cnt,
    )
  }

  /// Creates a table with explicit per-tuple and per-prefix (`/24`, `/56`) limits.
  pub fn with_prefix_limit(limit_per_sec: u32, prefix_limit_per_sec: u32, slot_cnt: usize) -> Self {
    let cap = slot_cnt.max(1).next_power_of_two();
    Self {
      slot_li: vec![RrlSlot::default(); cap],
      prefix_li: vec![RrlSlot::default(); cap],
      limit_per_sec,
      prefix_limit_per_sec,
    }
  }

  /// Checks whether one UDP response may be emitted in the current one-second window.
  pub fn allow(
    &mut self,
    client: IpAddr,
    name_norm: &str,
    qtype: u16,
    rcode: u8,
    now_ns: u64,
  ) -> bool {
    if self.limit_per_sec == 0 {
      return true;
    }
    let window_sec = now_ns / NS_PER_SEC;
    let (prefix_key, tuple_key) = rrl_keys(client, name_norm, qtype, rcode);
    let (p_idx, p_hit) = probe_rrl_slot(&self.prefix_li, prefix_key, window_sec);
    if self.prefix_limit_per_sec > 0
      && p_hit
      && self.prefix_li[p_idx].cnt >= self.prefix_limit_per_sec
    {
      return false;
    }
    let (t_idx, t_hit) = probe_rrl_slot(&self.slot_li, tuple_key, window_sec);
    if t_hit && self.slot_li[t_idx].cnt >= self.limit_per_sec {
      return false;
    }
    commit_rrl_slot(&mut self.slot_li, t_idx, t_hit, tuple_key, window_sec);
    if self.prefix_limit_per_sec > 0 {
      commit_rrl_slot(&mut self.prefix_li, p_idx, p_hit, prefix_key, window_sec);
    }
    true
  }
}

/// Records an admitted response in `table[idx]`.
#[inline]
fn commit_rrl_slot(table: &mut [RrlSlot], idx: usize, hit: bool, key: u64, window_sec: u64) {
  if hit {
    table[idx].cnt += 1;
  } else {
    table[idx] = RrlSlot {
      key,
      window_sec,
      cnt: 1,
    };
  }
}

/// Probes up to [`RRL_ASSOC`] slots in `table` for `(key, window_sec)`, returning `(idx, hit)`.
fn probe_rrl_slot(table: &[RrlSlot], key: u64, window_sec: u64) -> (usize, bool) {
  let mask = table.len() - 1;
  let probe_cnt = table.len().min(RRL_ASSOC);
  let base = (key as usize) & mask;
  let mut free_idx = None;
  let mut evict_idx = base;
  let mut min_cnt = u32::MAX;
  for step in 0..probe_cnt {
    let idx = (base + step) & mask;
    let slot = table[idx];
    if slot.cnt > 0 && slot.window_sec == window_sec && slot.key == key {
      return (idx, true);
    }
    if slot.cnt == 0 || slot.window_sec != window_sec {
      if free_idx.is_none() {
        free_idx = Some(idx);
      }
    } else if slot.cnt < min_cnt {
      min_cnt = slot.cnt;
      evict_idx = idx;
    }
  }
  match free_idx {
    Some(idx) => (idx, false),
    None => (evict_idx, false),
  }
}

/// Computes `(prefix_key, tuple_key)` for RRL without heap allocation or double-hashing the IP prefix.
fn rrl_keys(client: IpAddr, name_norm: &str, qtype: u16, rcode: u8) -> (u64, u64) {
  let mut hasher = IHasher::new();
  match client {
    IpAddr::V4(v4) => {
      hasher.write_u8(4);
      hasher.write(&v4.octets()[..3]);
    }
    IpAddr::V6(v6) => {
      hasher.write_u8(6);
      hasher.write(&v6.octets()[..7]);
    }
  }
  let prefix_key = hasher.finish();
  hasher.write_u16(qtype);
  hasher.write_u8(rcode);
  hasher.write(name_norm.as_bytes());
  (prefix_key, hasher.finish())
}

/// Extracts the client-advertised EDNS0 UDP payload size, if an `OPT` record is present.
fn client_edns_udp_size(msg: &Message) -> Option<u16> {
  msg.additional_li.iter().find_map(|rr| match rr.rdata {
    RData::Opt { udp_payload, .. } => Some(udp_payload),
    _ => None,
  })
}

/// Builds a minimal error response echoing the request header ID and `RD` bit.
fn error_reply(id: u16, rd: bool, rcode: RCode, question_li: Vec<Question>) -> Message {
  let mut header = Header {
    id,
    qdcount: question_li.len() as u16,
    ..Header::default()
  };
  header.set_response(true);
  header.set_rd(rd);
  header.set_rcode(rcode);
  Message {
    header,
    question_li,
    ..Message::default()
  }
}

/// Handles one raw DNS request and returns `(response, norm_name, qtype, udp_limit)` when a reply is due.
async fn build_response<Z: DnsZoneSpi>(
  raw: &[u8],
  client: SocketAddr,
  is_tcp: bool,
  zone: &Z,
  cfg: DnsServerCfg,
  stop: &AbortToken,
) -> Option<(Message, String, u16, usize)> {
  let req = match Message::decode(raw) {
    Ok(msg) => msg,
    Err(_) => {
      let hdr = Header::decode(raw).ok()?;
      if hdr.is_response() {
        return None;
      }
      let resp = error_reply(hdr.id, hdr.is_rd(), RCode::FormErr, Vec::new());
      let limit = usize::from(MIN_UDP_PAYLOAD.min(cfg.max_udp_payload.max(HEADER_LEN as u16)));
      return Some((resp, String::new(), 0, limit));
    }
  };
  if req.header.is_response() {
    return None;
  }
  let id = req.header.id;
  let rd = req.header.is_rd();
  let client_edns = client_edns_udp_size(&req);
  let max_cfg = cfg.max_udp_payload.max(HEADER_LEN as u16);
  let udp_limit = match client_edns {
    Some(advertised) => usize::from(advertised.max(MIN_UDP_PAYLOAD).min(max_cfg)),
    None => usize::from(MIN_UDP_PAYLOAD.min(max_cfg)),
  };
  let err_resp = |rcode, q_li| {
    Some((
      error_reply(id, rd, rcode, q_li),
      String::new(),
      0,
      udp_limit,
    ))
  };
  if req.header.opcode() != 0 {
    return err_resp(RCode::NotImp, Vec::new());
  }
  if req.question_li.len() != 1 {
    return err_resp(RCode::FormErr, Vec::new());
  }
  let question = req.question_li[0].clone();
  if question.qclass != CLASS_IN {
    return err_resp(RCode::Refused, vec![question]);
  }
  let Ok(name_norm) = normalize_name(&question.name) else {
    return err_resp(RCode::FormErr, vec![question]);
  };
  let qtype_raw = question.qtype;
  let zone_reply = if qtype_raw == QType::Any.code() {
    // RFC 8482: answer ANY queries with a minimal synthesized HINFO record.
    DnsZoneReply::noerror(
      true,
      vec![ResourceRecord {
        name: question.name.clone(),
        rclass: CLASS_IN,
        ttl: RFC8482_TTL,
        rdata: hinfo_rfc8482(),
      }],
    )
  } else if let Some(qtype) = QType::from_code(qtype_raw) {
    if stop.is_aborted() {
      return None;
    }
    let query = DnsQuery {
      name_norm: &name_norm,
      qname_raw: &question.name,
      qtype,
      client,
      is_tcp,
    };
    match select(
      stop.aborted(),
      timeout(cfg.lookup_timeout, zone.lookup(&query)),
    )
    .await
    {
      Either::Left(()) => return None,
      Either::Right(Ok(Ok(reply))) => reply,
      Either::Right(Ok(Err(_)) | Err(_)) => DnsZoneReply::servfail(),
    }
  } else {
    return Some((
      error_reply(id, rd, RCode::NotImp, vec![question]),
      name_norm,
      qtype_raw,
      udp_limit,
    ));
  };
  let mut additional_li = zone_reply.additional_li;
  if client_edns.is_some() {
    additional_li.push(ResourceRecord::opt(max_cfg, 0, Vec::new()));
  }
  let mut resp = error_reply(id, rd, zone_reply.rcode, vec![question]);
  resp.header.set_aa(zone_reply.authoritative);
  resp.answer_li = zone_reply.answer_li;
  resp.authority_li = zone_reply.authority_li;
  resp.additional_li = additional_li;
  Some((resp, name_norm, qtype_raw, udp_limit))
}

/// Authoritative DNS server loops running on a single core.
pub struct DnsServer<D, Z>(PhantomData<(*const D, *const Z)>);

impl<D: UdpDriver, Z: DnsZoneSpi> DnsServer<D, Z> {
  /// Adopts a pre-bound standard UDP socket (such as a systemd port-53 descriptor).
  ///
  /// # Errors
  ///
  /// Propagates the backend adoption failure as [`DnsError::Io`].
  #[inline]
  pub fn from_std_udp(core: NetCore<D>, sock: StdUdpSocket) -> Result<UdpSock<D>>
  where
    D: NetStdDriver,
  {
    UdpSock::from_std(core, sock).map_err(DnsError::from)
  }

  /// Serves DNS queries over `sock` until `stop` is triggered.
  ///
  /// Queries for [`QType::Any`] receive minimal RFC 8482 `HINFO` answers.
  /// Replies exceeding the negotiated UDP payload limit are truncated cleanly
  /// with `TC=1` via [`Message::encode_with_limit`], and RRL drops excess UDP
  /// responses when `cfg.rrl_per_sec > 0`.
  ///
  /// # Errors
  ///
  /// Propagates fatal socket receive errors as [`DnsError::Io`].
  pub async fn serve_udp(
    sock: UdpSock<D>,
    zone: &Z,
    cfg: DnsServerCfg,
    stop: &AbortToken,
  ) -> Result<()> {
    let rx_cap = UDP_RX_CAP.max(usize::from(cfg.max_udp_payload));
    let mut rx = LocalBufMut::with_cap(rx_cap);
    let mut tx = LocalBufMut::with_cap(rx_cap);
    let mut rrl = RrlTable::new(cfg.rrl_per_sec);
    let mut fallback_origin: Option<Instant> = None;
    loop {
      if stop.is_aborted() {
        return Ok(());
      }
      rx.clear();
      let (n, client) = match select(stop.aborted(), sock.recv_from(mem::take(&mut rx))).await {
        Either::Left(_) => return Ok(()),
        Either::Right((res, back)) => {
          rx = back;
          res?
        }
      };
      let raw = &rx.as_slice()[..n];
      let Some((resp, name_norm, qtype_raw, udp_limit)) =
        build_response(raw, client, false, zone, cfg, stop).await
      else {
        continue;
      };
      if cfg.rrl_per_sec > 0 {
        let now_ns = match try_now_ns() {
          Ok(ns) => ns,
          Err(_) => {
            let origin = *fallback_origin.get_or_insert_with(Instant::now);
            origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64
          }
        };
        if !rrl.allow(
          client.ip(),
          &name_norm,
          qtype_raw,
          resp.header.rcode_raw(),
          now_ns,
        ) {
          continue;
        }
      }
      let Ok(wire) = resp.encode_with_limit(udp_limit) else {
        continue;
      };
      tx.clear();
      tx.put_slice(&wire);
      let pkt = mem::take(&mut tx).freeze();
      let (send_res, back) = sock.send_to(pkt, client).await;
      tx = match LocalBuf::try_into_mut(back) {
        Ok(buf) => buf,
        Err(_) => LocalBufMut::with_cap(rx_cap),
      };
      // Single-packet UDP send failures (e.g. peer unreachable, EACCES, ENOBUFS)
      // drop only this reply; listener termination is driven exclusively by recv_from.
      let _ = send_res;
    }
  }
}

/// Returns a `None` slot typed to match the future returned by `retry_accept`.
#[cfg(feature = "tcp")]
const fn typed_none<A, F>(_: fn(A) -> F) -> Option<F> {
  None
}

#[cfg(feature = "tcp")]
impl<D: TcpDriver, Z: DnsZoneSpi> DnsServer<D, Z> {
  /// Adopts a pre-bound standard TCP listener (such as a systemd port-53 descriptor).
  ///
  /// # Errors
  ///
  /// Propagates the backend adoption failure as [`DnsError::Io`].
  #[inline]
  pub fn from_std_tcp_listener(core: NetCore<D>, listener: StdTcpListener) -> Result<TcpListener<D>>
  where
    D: NetStdDriver,
  {
    TcpListener::from_std(core, listener).map_err(DnsError::from)
  }

  /// Serves length-prefixed DNS-over-TCP queries on `listener` until `stop` fires.
  ///
  /// Each accepted connection may pipeline multiple length-prefixed requests
  /// until EOF, `stop`, or `cfg.tcp_idle_timeout`. Transient accept errors
  /// delegate to [`hio_net::retry_accept`] so client RSTs or fd exhaustion do not
  /// terminate the listener.
  ///
  /// # Errors
  ///
  /// Propagates fatal accept or local socket errors as [`DnsError::Io`].
  pub async fn serve_tcp(
    listener: TcpListener<D>,
    zone: &Z,
    cfg: DnsServerCfg,
    stop: &AbortToken,
  ) -> Result<()> {
    drive_tcp_accept(
      listener,
      cfg.max_tcp_conns.max(1),
      stop,
      |stream, client| serve_tcp_conn(stream, client, zone, cfg, stop),
    )
    .await
  }
}

/// Per-connection slot pairing its wakeup guard before the pinned future so
/// dropping an entry disables wakers before releasing connection resources.
#[cfg(feature = "tcp")]
struct ConnSlot<F> {
  slot: WakeSlot,
  fut: Pin<Box<F>>,
}

/// Drives concrete monomorphized per-connection futures without `dyn Future`
/// dispatch while honouring `max_conns`, [`hio_net::retry_accept`], and `stop`.
#[cfg(feature = "tcp")]
async fn drive_tcp_accept<D, F, C>(
  listener: TcpListener<D>,
  max_conns: usize,
  stop: &AbortToken,
  mut make_conn: C,
) -> Result<()>
where
  D: TcpDriver,
  F: Future<Output = Result<()>>,
  C: FnMut(TcpStream<D>, SocketAddr) -> F,
{
  let wake_set = LocalWakeSet::new();
  let mut slot_li: Vec<Option<ConnSlot<F>>> = Vec::new();
  let mut free_li: Vec<usize> = Vec::new();
  let mut ready_li: Vec<usize> = Vec::new();
  let mut active_cnt: usize = 0;
  let mut stop_fut = pin!(stop.aborted());
  let mut accept_slot = pin!(None);
  let mut retry_slot = pin!(typed_none(retry_accept));
  let mut stopped = stop.is_aborted();
  if stopped {
    return Ok(());
  }

  poll_fn(|cx| {
    if !stopped && (stop.is_aborted() || stop_fut.as_mut().poll(cx).is_ready()) {
      stopped = true;
      accept_slot.set(None);
      retry_slot.set(None);
    }

    wake_set.arm_parent(cx.waker());
    wake_set.drain_ready(&mut ready_li);
    for &idx in &ready_li {
      let Some(entry) = slot_li.get_mut(idx).and_then(Option::as_mut) else {
        continue;
      };
      LocalWakeSet::prepare_poll(&entry.slot);
      let mut slot_cx = Context::from_waker(entry.slot.waker());
      if entry.fut.as_mut().poll(&mut slot_cx).is_ready() {
        slot_li[idx] = None;
        free_li.push(idx);
        active_cnt -= 1;
      }
    }
    if active_cnt == 0 && !slot_li.is_empty() {
      slot_li.clear();
      free_li.clear();
    }

    if !stopped {
      while active_cnt < max_conns {
        if let Some(retry_fut) = retry_slot.as_mut().as_pin_mut() {
          match retry_fut.poll(cx) {
            Poll::Ready(Ok(())) => retry_slot.set(None),
            Poll::Ready(Err(fatal)) => {
              retry_slot.set(None);
              return Poll::Ready(Err(DnsError::from(fatal)));
            }
            Poll::Pending => break,
          }
        }
        if accept_slot.as_ref().get_ref().is_none() {
          accept_slot.set(Some(listener.accept()));
        }
        let Some(accept_fut) = accept_slot.as_mut().as_pin_mut() else {
          break;
        };
        match accept_fut.poll(cx) {
          Poll::Ready(Ok((stream, client))) => {
            accept_slot.set(None);
            let slot_idx = match free_li.pop() {
              Some(idx) => idx,
              None => {
                let idx = slot_li.len();
                slot_li.push(None);
                idx
              }
            };
            let slot = wake_set.alloc_slot(slot_idx);
            let mut fut = Box::pin(make_conn(stream, client));
            let mut slot_cx = Context::from_waker(slot.waker());
            if fut.as_mut().poll(&mut slot_cx).is_pending() {
              slot_li[slot_idx] = Some(ConnSlot { slot, fut });
              active_cnt += 1;
            } else {
              drop(slot);
              free_li.push(slot_idx);
            }
          }
          Poll::Ready(Err(err)) => {
            accept_slot.set(None);
            retry_slot.set(Some(retry_accept(err)));
          }
          Poll::Pending => break,
        }
      }
    }

    if stopped && active_cnt == 0 {
      return Poll::Ready(Ok(()));
    }
    Poll::Pending
  })
  .await
}

/// Processes pipelined DNS-over-TCP frames on one accepted connection.
#[cfg(feature = "tcp")]
async fn serve_tcp_conn<D: TcpDriver, Z: DnsZoneSpi>(
  mut stream: TcpStream<D>,
  client: SocketAddr,
  zone: &Z,
  cfg: DnsServerCfg,
  stop: &AbortToken,
) -> Result<()> {
  let mut rx_len = LocalBufMut::with_cap(2);
  let mut rx_body = LocalBufMut::with_cap(usize::from(EDNS_UDP_MAX));
  let mut tx = LocalBufMut::with_cap(usize::from(EDNS_UDP_MAX));
  loop {
    if stop.is_aborted() {
      return Ok(());
    }
    rx_len.clear();
    let read_len = timeout(
      cfg.tcp_idle_timeout,
      select(stop.aborted(), stream.read_exact(mem::take(&mut rx_len))),
    )
    .await;
    rx_len = match read_len {
      Err(_) | Ok(Either::Left(_)) => return Ok(()),
      Ok(Either::Right((Err(err), _))) if err.kind() == ErrorKind::UnexpectedEof => {
        return Ok(());
      }
      Ok(Either::Right((res, buf))) => {
        res?;
        buf
      }
    };
    let msg_len = match decode_tcp_frame_len(rx_len.as_slice()) {
      Ok(len) if len <= MAX_TCP_QUERY_LEN => len,
      _ => return Err(DnsError::MalformedPkt),
    };
    rx_body.clear();
    if rx_body.cap() < msg_len {
      rx_body.reserve(msg_len);
    }
    let Ok(body_view) = mem::take(&mut rx_body).try_slice_mut(0..msg_len) else {
      return Err(DnsError::MalformedPkt);
    };
    let read_body = timeout(
      cfg.tcp_idle_timeout,
      select(stop.aborted(), stream.read_exact(body_view)),
    )
    .await;
    rx_body = match read_body {
      Err(_) | Ok(Either::Left(_)) => return Ok(()),
      Ok(Either::Right((res, slice))) => {
        res?;
        slice.into_inner()
      }
    };
    let raw = &rx_body.as_slice()[..msg_len];
    let Some((resp, ..)) = build_response(raw, client, true, zone, cfg, stop).await else {
      continue;
    };
    let Ok(wire) = resp.encode() else {
      continue;
    };
    let Ok(frame_len) = u16::try_from(wire.len()) else {
      continue;
    };
    if frame_len == 0 {
      continue;
    }
    tx.clear();
    tx.reserve(2 + wire.len());
    tx.put_slice(&frame_len.to_be_bytes());
    tx.put_slice(&wire);
    let pkt = mem::take(&mut tx).freeze();
    let (res, back) = stream.write_all(pkt).await;
    tx = match LocalBuf::try_into_mut(back) {
      Ok(buf) => buf,
      Err(_) => LocalBufMut::with_cap(usize::from(EDNS_UDP_MAX)),
    };
    res?;
  }
}
