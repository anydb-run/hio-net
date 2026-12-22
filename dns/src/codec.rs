//! RFC 1035 query encoder and reply parser built on `dns_wire`.
//!
//! The encoder appends a single question with an EDNS0 `OPT` pseudo-record to a
//! caller-supplied buffer and never allocates on its own. The reply parser
//! validates the header through [`Header::decode`] first so truncated replies
//! return immediately, and delegates full message, name-compression and RDATA
//! decoding to [`Message::decode`].

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use dns_wire::{
  CLASS_IN, EDNS_UDP_MAX, FLAG_RD, HEADER_LEN as WIRE_HEADER_LEN, Header,
  MAX_LABEL_LEN as WIRE_MAX_LABEL_LEN, MAX_NAME_LEN as WIRE_MAX_NAME_LEN,
  MAX_PTR_JUMP as WIRE_MAX_PTR_JUMP, Message, QType, RCode, RData,
};
use hio_buf::LocalBufMut;

use crate::{
  AddrList,
  error::{DnsError, Result},
};

/// Bytes of the fixed DNS header.
pub(crate) const HEADER_LEN: usize = WIRE_HEADER_LEN;
/// Largest UDP payload advertised through EDNS0, per RFC 6891.
pub(crate) const EDNS_UDP_SIZE: u16 = EDNS_UDP_MAX;
/// Bytes an EDNS0 `OPT` pseudo-record adds after the question.
pub const EDNS_OPT_LEN: usize = 11;
/// Largest datagram the UDP path carries, matching the advertised EDNS0 size.
pub const MAX_PKT_LEN: usize = EDNS_UDP_SIZE as usize;
/// Longest single label, in bytes.
pub(crate) const MAX_LABEL_LEN: usize = WIRE_MAX_LABEL_LEN;
/// Longest compressed name, in bytes, including every length octet and the root.
pub(crate) const MAX_NAME_LEN: usize = WIRE_MAX_NAME_LEN;
/// Maximum compression-pointer hops accepted while reading one name.
pub const MAX_PTR_JUMP: u16 = WIRE_MAX_PTR_JUMP as u16;
/// Response code meaning the queried domain does not exist.
pub const RCODE_NXDOMAIN: u8 = RCode::NxDomain.code();
/// Bytes a question adds after its final name octet: root, type and class.
const QTAIL_LEN: usize = 5;

/// Address record type a resolver may ask for.
///
/// The resolver only collects addresses, so the text type stays out of this
/// vocabulary. `decode_txt_li` passes `QType::Txt` to the shared walker
/// directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AddrQType {
  /// IPv4 address record.
  A,
  /// IPv6 address record.
  Aaaa,
}

impl AddrQType {
  /// Numeric record type of the wire format.
  #[inline]
  pub const fn code(self) -> u16 {
    match self {
      Self::A => QType::A.code(),
      Self::Aaaa => QType::Aaaa.code(),
    }
  }

  /// Whether `addr` belongs to the family this record type carries.
  #[inline]
  pub const fn matches(self, addr: IpAddr) -> bool {
    matches!(
      (self, addr),
      (Self::A, IpAddr::V4(_)) | (Self::Aaaa, IpAddr::V6(_))
    )
  }
}

/// Parsed address records of one reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsReply {
  /// Whether the server set the truncation flag.
  pub truncated: bool,
  /// Reply code of the header, `RCODE_NXDOMAIN` naming a missing name.
  pub rcode: u8,
  /// Smallest TTL of the answer records, in seconds.
  pub min_ttl: u32,
  /// RFC 2308 negative TTL from the authority SOA, when present.
  pub neg_ttl: Option<u32>,
  /// Address records of the requested family, in packet order.
  pub addr_li: AddrList,
}

/// Parsed `TXT` records of one reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxtReply {
  /// Whether the server set the truncation flag.
  pub truncated: bool,
  /// Smallest TTL of the answer records, in seconds.
  pub min_ttl: u32,
  /// UTF-8 text records in packet order.
  pub txt_li: Vec<String>,
}

/// Writes one recursive query with an EDNS0 `OPT` record into `buf`.
///
/// `host` is a dotted name; one trailing dot is ignored. Each label is checked
/// against `MAX_LABEL_LEN` and the wire form against `MAX_NAME_LEN` during
/// the single encoding pass, so any `&str` produces a legal query or an error.
/// The `OPT` record advertises `EDNS_UDP_SIZE` bytes so a server may answer
/// without truncating to TCP. Nothing is allocated outside `buf`.
///
/// # Errors
///
/// Returns [`DnsError::InvalidName`] for an empty, oversized or malformed name.
pub fn encode_query(buf: &mut LocalBufMut, id: u16, host: &str, qtype: AddrQType) -> Result<usize> {
  encode_query_raw(buf, id, host, qtype.code())
}

/// Encodes one RFC 1035 `TXT` query packet with EDNS0 `OPT` record into `buf`.
///
/// # Errors
///
/// Returns [`DnsError::InvalidName`] for an empty, oversized or malformed name.
pub fn encode_txt_query(buf: &mut LocalBufMut, id: u16, host: &str) -> Result<usize> {
  encode_query_raw(buf, id, host, QType::Txt.code())
}

/// Encodes one DNS query packet for an explicit numeric `QTYPE` into `buf`.
fn encode_query_raw(buf: &mut LocalBufMut, id: u16, host: &str, qtype_code: u16) -> Result<usize> {
  let name = host.strip_suffix('.').unwrap_or(host);
  // The validated wire form fits the advertised datagram.
  const _: () = assert!(
    HEADER_LEN + MAX_NAME_LEN + QTAIL_LEN + EDNS_OPT_LEN <= MAX_PKT_LEN,
    "a validated query always fits the advertised EDNS0 datagram"
  );
  // The question starts at the current length, so a caller may keep a prefix.
  let start = buf.len();
  let header = Header {
    id,
    flags: FLAG_RD,
    qdcount: 1,
    ancount: 0,
    nscount: 0,
    // One additional record: the EDNS0 OPT pseudo-RR.
    arcount: 1,
  };
  let mut head = [0u8; HEADER_LEN];
  header.encode(&mut head);
  buf.put_slice(&head);
  let mut wire_len = 1usize; // Terminating root octet.
  for label in name.split('.') {
    let len = label.len();
    if len == 0 || len > MAX_LABEL_LEN || label.bytes().any(|byte| byte == 0) {
      return Err(DnsError::InvalidName);
    }
    wire_len += 1 + len;
    if wire_len > MAX_NAME_LEN {
      return Err(DnsError::InvalidName);
    }
    buf.put_u8(len as u8);
    buf.put_slice(label.as_bytes());
  }
  buf.put_u8(0);
  buf.put_slice(&qtype_code.to_be_bytes());
  buf.put_slice(&CLASS_IN.to_be_bytes());
  // Root name, type OPT, the advertised UDP payload size, a zero extended RCODE
  // and version word, and an empty option list.
  buf.put_u8(0);
  buf.put_slice(&QType::Opt.code().to_be_bytes());
  buf.put_slice(&EDNS_UDP_SIZE.to_be_bytes());
  buf.put_slice(&[0u8; EDNS_OPT_LEN - 5]);
  Ok(buf.len() - start)
}

/// Header fields and timings shared by the reply decoders.
struct ReplyHead {
  /// Whether the server set the truncation flag.
  truncated: bool,
  /// Reply code of the header.
  rcode: u8,
  /// Smallest TTL of the answer records.
  min_ttl: u32,
  /// RFC 2308 negative TTL from the authority SOA, when present.
  neg_ttl: Option<u32>,
}

/// Shared header, question, answer and authority walker backed by `dns_wire`.
fn parse_header_answer(
  pkt: &[u8],
  expected_id: u16,
  expected_name: &str,
  qtype_code: u16,
  mut on_record: impl FnMut(&RData) -> Result<()>,
) -> Result<ReplyHead> {
  let header = Header::decode(pkt).map_err(|_| DnsError::MalformedPkt)?;
  if header.id != expected_id || !header.is_response() {
    return Err(DnsError::MalformedPkt);
  }
  let rcode = header.rcode_raw();
  if rcode != RCode::NoError.code() && rcode != RCode::NxDomain.code() {
    return Err(DnsError::ServerFail);
  }
  if header.is_tc() {
    return Ok(ReplyHead {
      truncated: true,
      rcode,
      min_ttl: 0,
      neg_ttl: None,
    });
  }
  let msg = Message::decode(pkt).map_err(|_| DnsError::MalformedPkt)?;
  // A reply carries exactly the question that was asked. Any other count can
  // only come from a stale or forged datagram, whose answers must never reach
  // the cache.
  if msg.question_li.len() != 1 {
    return Err(DnsError::MalformedPkt);
  }
  let question = &msg.question_li[0];
  let expected_norm = expected_name.strip_suffix('.').unwrap_or(expected_name);
  if !question.name.eq_ignore_ascii_case(expected_norm)
    || question.qtype != qtype_code
    || question.qclass != CLASS_IN
  {
    return Err(DnsError::MalformedPkt);
  }
  let mut min_ttl = u32::MAX;
  let mut answer_seen = false;
  for rr in &msg.answer_li {
    let rtype = rr.rtype();
    if rtype != QType::Opt.code() {
      answer_seen = true;
      min_ttl = min_ttl.min(rr.ttl);
    }
    if rr.rclass == CLASS_IN && rtype == qtype_code {
      on_record(&rr.rdata)?;
    }
  }
  // RFC 2308 section 5: the authority SOA bounds how long a negative answer is
  // cached, at the smaller of the record TTL and the SOA MINIMUM field.
  let mut neg_ttl = None;
  for rr in &msg.authority_li {
    if rr.rclass == CLASS_IN
      && let RData::Soa { minimum, .. } = rr.rdata
    {
      let ttl = rr.ttl.min(minimum);
      neg_ttl = Some(neg_ttl.map_or(ttl, |cur: u32| cur.min(ttl)));
    }
  }
  Ok(ReplyHead {
    truncated: false,
    rcode,
    min_ttl: if answer_seen { min_ttl } else { 0 },
    neg_ttl,
  })
}

/// Parses one reply datagram into its address records.
///
/// `expected_id` is the transaction identifier of the query that produced the
/// packet, `expected_name` is its normalized question name and
/// `expected_qtype` selects the address family that is collected.
///
/// # Errors
///
/// Returns [`DnsError::MalformedPkt`] for a short, inconsistent or illegally
/// compressed packet and [`DnsError::ServerFail`] for a reply code other than
/// `NOERROR`/`NXDOMAIN`.
/// A negative answer is returned with `rcode` set and an empty address list;
/// the caller decides whether it is a cacheable failure.
pub fn decode_reply(
  pkt: &[u8],
  expected_id: u16,
  expected_name: &str,
  expected_qtype: AddrQType,
) -> Result<DnsReply> {
  let mut addr_li = AddrList::new();
  let head = parse_header_answer(
    pkt,
    expected_id,
    expected_name,
    expected_qtype.code(),
    |rdata| {
      let addr = match rdata {
        RData::A(octet) => IpAddr::V4(Ipv4Addr::from(*octet)),
        RData::Aaaa(octet) => IpAddr::V6(Ipv6Addr::from(*octet)),
        // Only an address record of the requested family reaches this closure.
        _ => return Err(DnsError::MalformedPkt),
      };
      if !addr_li.contains(&addr) {
        addr_li.push(addr);
      }
      Ok(())
    },
  )?;
  Ok(DnsReply {
    truncated: head.truncated,
    rcode: head.rcode,
    min_ttl: head.min_ttl,
    neg_ttl: head.neg_ttl,
    addr_li,
  })
}

/// Decodes UTF-8 `TXT` records from one RFC 1035 DNS reply packet.
///
/// # Errors
///
/// Returns [`DnsError::MalformedPkt`] for a short, inconsistent or illegally
/// compressed packet, [`DnsError::NxDomain`] for `NXDOMAIN` and
/// [`DnsError::ServerFail`] for every other non-zero reply code.
pub fn decode_txt_li(pkt: &[u8], expected_id: u16, expected_name: &str) -> Result<TxtReply> {
  let mut txt_li = Vec::new();
  let head = parse_header_answer(
    pkt,
    expected_id,
    expected_name,
    QType::Txt.code(),
    |rdata| {
      if let RData::Txt(byte_li) = rdata
        && !byte_li.is_empty()
        && let Ok(text) = str::from_utf8(byte_li)
      {
        txt_li.push(text.to_owned());
      }
      Ok(())
    },
  )?;
  if head.rcode == RCODE_NXDOMAIN {
    return Err(DnsError::NxDomain);
  }
  Ok(TxtReply {
    truncated: head.truncated,
    min_ttl: head.min_ttl,
    txt_li,
  })
}
