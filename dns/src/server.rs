//! Per-core authoritative DNS server built on `dns_wire`.
//!
//! Zones implement the `!Send` RPITIT [`DnsZoneSpi`] trait, keeping all state
//! local to the owning core without locks or atomic reference counting. The UDP
//! path applies a lock-free fixed-slot [`RrlTable`] response rate limiter,
//! answers `QType::Any` with minimal RFC 8482 `HINFO`, and enforces the
//! negotiated UDP payload limit via [`Message::encode_with_limit`] so oversized
//! answers set `TC=1`. When the `tcp` feature is enabled, [`DnsServer::serve_tcp`]
//! accepts length-prefixed pipelined queries on the same core.

use core::{fmt::Display, future::Future, marker::PhantomData, result::Result as CoreResult};
#[cfg(feature = "tcp")]
use std::net::TcpListener as StdTcpListener;
use std::{
  mem,
  net::{IpAddr, SocketAddr, UdpSocket as StdUdpSocket},
  time::Duration,
};

use dns_wire::{
  CLASS_IN, EDNS_UDP_MAX, HEADER_LEN, Header, Message, QType, Question, RCode, RData,
  ResourceRecord, hinfo_rfc8482, normalize_name,
};
#[cfg(feature = "tcp")]
use dns_wire::{decode_tcp_frame_len, encode_tcp_frame};
use hio_buf::{LocalBuf, LocalBufMut};
#[cfg(feature = "tcp")]
use hio_buf::{ReadRentExt, WriteRentExt};
#[cfg(feature = "tcp")]
use hio_exec::timeout;
use hio_exec::{Either, select, try_now_ns};
use hio_net::NetCore;
use hio_sync::AbortToken;
#[cfg(feature = "tcp")]
use hio_tcp::{TcpListener, TcpStream};
#[cfg(feature = "tcp")]
use hio_trait::{ErrorKind, TcpDriver};
use hio_trait::{NS_PER_SEC, NetStdDriver, UdpDriver};
use hio_udp::UdpSock;
use ihash::hash64;

use crate::error::{DnsError, Result};

/// Minimum UDP payload limit enforced by RFC 1035 for non-EDNS0 clients.
const MIN_UDP_PAYLOAD: u16 = 512;
/// Fixed receive buffer capacity for incoming UDP queries.
const UDP_RX_CAP: usize = 4096;
/// Default number of slots in the fixed-size response rate limit table.
const RRL_SLOT_CNT: usize = 1024;
/// Default TTL attached to synthesized RFC 8482 `HINFO` answers.
const RFC8482_TTL: u32 = 3600;
/// Default idle timeout for TCP connections carrying DNS frames.
const DEFAULT_TCP_IDLE_TIMEOUT: Duration = Duration::from_secs(10);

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
  /// Builds an authoritative or non-authoritative `NOERROR` reply with answers.
  #[inline]
  pub fn noerror(authoritative: bool, answer_li: Vec<ResourceRecord>) -> Self {
    Self {
      rcode: RCode::NoError,
      authoritative,
      answer_li,
      authority_li: Vec::new(),
      additional_li: Vec::new(),
    }
  }

  /// Builds an empty `NXDOMAIN` reply.
  #[inline]
  pub fn nxdomain(authoritative: bool) -> Self {
    Self {
      rcode: RCode::NxDomain,
      authoritative,
      answer_li: Vec::new(),
      authority_li: Vec::new(),
      additional_li: Vec::new(),
    }
  }

  /// Builds a `SERVFAIL` reply.
  #[inline]
  pub fn servfail() -> Self {
    Self {
      rcode: RCode::ServFail,
      authoritative: false,
      answer_li: Vec::new(),
      authority_li: Vec::new(),
      additional_li: Vec::new(),
    }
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
  /// Idle timeout enforced between framed queries on one TCP connection.
  pub tcp_idle_timeout: Duration,
}

impl Default for DnsServerCfg {
  #[inline]
  fn default() -> Self {
    Self {
      max_udp_payload: EDNS_UDP_MAX,
      rrl_per_sec: 0,
      tcp_idle_timeout: DEFAULT_TCP_IDLE_TIMEOUT,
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
  limit_per_sec: u32,
}

impl RrlTable {
  /// Creates a fixed-slot table enforcing `limit_per_sec` (`0` disables limiting).
  pub fn new(limit_per_sec: u32) -> Self {
    Self {
      slot_li: vec![RrlSlot::default(); RRL_SLOT_CNT],
      limit_per_sec,
    }
  }

  /// Creates a table with an explicit power-of-two slot count (minimum 1).
  pub fn with_slot_cnt(limit_per_sec: u32, slot_cnt: usize) -> Self {
    let cap = slot_cnt.max(1).next_power_of_two();
    Self {
      slot_li: vec![RrlSlot::default(); cap],
      limit_per_sec,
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
    let key = rrl_bucket_key(client, name_norm, qtype, rcode);
    let window_sec = now_ns / NS_PER_SEC;
    let mask = self.slot_li.len() - 1;
    let slot = &mut self.slot_li[(key as usize) & mask];
    if slot.key == key && slot.window_sec == window_sec {
      if slot.cnt >= self.limit_per_sec {
        return false;
      }
      slot.cnt += 1;
      return true;
    }
    *slot = RrlSlot {
      key,
      window_sec,
      cnt: 1,
    };
    true
  }
}

/// Computes the 64-bit RRL bucket key over the client IP prefix (`/24` or `/56`) and query tuple.
fn rrl_bucket_key(client: IpAddr, name_norm: &str, qtype: u16, rcode: u8) -> u64 {
  let mut buf = Vec::with_capacity(12 + name_norm.len());
  match client {
    IpAddr::V4(v4) => {
      let oct = v4.octets();
      buf.push(4);
      buf.extend_from_slice(&oct[..3]);
    }
    IpAddr::V6(v6) => {
      let oct = v6.octets();
      buf.push(6);
      buf.extend_from_slice(&oct[..7]);
    }
  }
  buf.extend_from_slice(&qtype.to_be_bytes());
  buf.push(rcode);
  buf.extend_from_slice(name_norm.as_bytes());
  hash64(&buf)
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
    flags: 0,
    qdcount: question_li.len() as u16,
    ancount: 0,
    nscount: 0,
    arcount: 0,
  };
  header.set_response(true);
  header.set_rd(rd);
  header.set_rcode(rcode);
  Message {
    header,
    question_li,
    answer_li: Vec::new(),
    authority_li: Vec::new(),
    additional_li: Vec::new(),
  }
}

/// Handles one raw DNS request and returns `(response, norm_name, qtype)` when a reply is due.
async fn build_response<Z: DnsZoneSpi>(
  raw: &[u8],
  client: SocketAddr,
  is_tcp: bool,
  zone: &Z,
  cfg: DnsServerCfg,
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
  if req.header.opcode() != 0 {
    return Some((
      error_reply(id, rd, RCode::NotImp, req.question_li),
      String::new(),
      0,
      udp_limit,
    ));
  }
  if req.question_li.len() != 1 {
    return Some((
      error_reply(id, rd, RCode::FormErr, req.question_li),
      String::new(),
      0,
      udp_limit,
    ));
  }
  let question = req.question_li[0].clone();
  if question.qclass != CLASS_IN {
    return Some((
      error_reply(id, rd, RCode::Refused, vec![question]),
      String::new(),
      0,
      udp_limit,
    ));
  }
  let Ok(name_norm) = normalize_name(&question.name) else {
    return Some((
      error_reply(id, rd, RCode::FormErr, vec![question]),
      String::new(),
      0,
      udp_limit,
    ));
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
    let query = DnsQuery {
      name_norm: &name_norm,
      qname_raw: &question.name,
      qtype,
      client,
      is_tcp,
    };
    match zone.lookup(&query).await {
      Ok(reply) => reply,
      Err(_) => DnsZoneReply::servfail(),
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
  let mut header = Header {
    id,
    flags: 0,
    qdcount: 1,
    ancount: 0,
    nscount: 0,
    arcount: 0,
  };
  header.set_response(true);
  header.set_rd(rd);
  header.set_aa(zone_reply.authoritative);
  header.set_rcode(zone_reply.rcode);
  let resp = Message {
    header,
    question_li: vec![question],
    answer_li: zone_reply.answer_li,
    authority_li: zone_reply.authority_li,
    additional_li,
  };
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
        build_response(raw, client, false, zone, cfg).await
      else {
        continue;
      };
      if cfg.rrl_per_sec > 0 {
        let now_ns = try_now_ns().unwrap_or(0);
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
      let (_send_res, back) = sock.send_to(pkt, client).await;
      tx = LocalBuf::try_into_mut(back).expect("send returns its own buffer");
    }
  }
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
  /// until EOF, `stop`, or `cfg.tcp_idle_timeout`.
  ///
  /// # Errors
  ///
  /// Propagates fatal accept errors as [`DnsError::Io`].
  pub async fn serve_tcp(
    listener: TcpListener<D>,
    zone: &Z,
    cfg: DnsServerCfg,
    stop: &AbortToken,
  ) -> Result<()> {
    loop {
      if stop.is_aborted() {
        return Ok(());
      }
      let (stream, client) = match select(stop.aborted(), listener.accept()).await {
        Either::Left(_) => return Ok(()),
        Either::Right(res) => res?,
      };
      let _ = serve_tcp_conn(stream, client, zone, cfg, stop).await;
    }
  }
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
  let mut tx = LocalBufMut::with_cap(usize::from(EDNS_UDP_MAX));
  loop {
    if stop.is_aborted() {
      return Ok(());
    }
    let read_len = timeout(
      cfg.tcp_idle_timeout,
      select(stop.aborted(), stream.read_exact(LocalBufMut::with_cap(2))),
    )
    .await;
    let len_buf = match read_len {
      Err(_) | Ok(Either::Left(_)) => return Ok(()),
      Ok(Either::Right((Err(err), _))) if err.kind() == ErrorKind::UnexpectedEof => {
        return Ok(());
      }
      Ok(Either::Right((res, buf))) => {
        res?;
        buf
      }
    };
    let msg_len = match decode_tcp_frame_len(len_buf.as_slice()) {
      Ok(len) => len,
      Err(_) => return Err(DnsError::MalformedPkt),
    };
    let read_body = timeout(
      cfg.tcp_idle_timeout,
      select(
        stop.aborted(),
        stream.read_exact(LocalBufMut::with_cap(msg_len)),
      ),
    )
    .await;
    let body_buf = match read_body {
      Err(_) | Ok(Either::Left(_)) => return Ok(()),
      Ok(Either::Right((res, buf))) => {
        res?;
        buf
      }
    };
    let raw = &body_buf.as_slice()[..msg_len];
    let Some((resp, ..)) = build_response(raw, client, true, zone, cfg).await else {
      continue;
    };
    let Ok(wire) = resp.encode() else {
      continue;
    };
    let Ok(framed) = encode_tcp_frame(&wire) else {
      continue;
    };
    tx.clear();
    tx.put_slice(&framed);
    let pkt = mem::take(&mut tx).freeze();
    let (res, back) = stream.write_all(pkt).await;
    tx = LocalBuf::try_into_mut(back).expect("write returns its own buffer");
    res?;
  }
}
