//! RFC 1035 query encoder and reply parser built on `dns_wire`.
//!
//! The encoder appends a single question with an EDNS0 `OPT` pseudo-record to a
//! caller-supplied buffer and never allocates on its own. The reply parser
//! validates the header through [`Header::decode`] first so truncated replies
//! return immediately, and delegates full message, name-compression and RDATA
//! decoding to [`Message::decode`].

use core::hash::BuildHasher;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use dns_wire::{
  CLASS_IN, EDNS_UDP_MAX, FLAG_AD, FLAG_RD, HEADER_LEN as WIRE_HEADER_LEN, Header,
  MAX_LABEL_LEN as WIRE_MAX_LABEL_LEN, MAX_NAME_LEN as WIRE_MAX_NAME_LEN,
  MAX_PTR_JUMP as WIRE_MAX_PTR_JUMP, Message, QType, RCode, RData,
};
use hio_buf::LocalBufMut;
use ihash::IBuildHasher;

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
/// EDNS0 `DO` (DNSSEC OK) bit inside the 32-bit `OPT` flags word (RFC 3225).
pub const EDNS_FLAG_DO: u32 = 0x0000_8000;
/// Minimum length of a valid TLSA RDATA payload: 3 header octets + >= 1 data byte.
const TLSA_MIN_LEN: usize = 4;
/// Longest single label, in bytes.
pub(crate) const MAX_LABEL_LEN: usize = WIRE_MAX_LABEL_LEN;
/// Longest compressed name, in bytes, including every length octet and the root.
pub(crate) const MAX_NAME_LEN: usize = WIRE_MAX_NAME_LEN;
/// Maximum compression-pointer hops accepted while reading one name.
pub const MAX_PTR_JUMP: u16 = WIRE_MAX_PTR_JUMP as u16;
/// Upper bound enforced on cached positive and negative DNS record TTLs (24 hours).
pub const MAX_CACHE_TTL_SEC: u32 = 86_400;
/// Response code meaning the queried domain does not exist.
pub const RCODE_NXDOMAIN: u8 = RCode::NxDomain.code();
/// Bytes a question adds after its final name octet: root, type and class.
const QTAIL_LEN: usize = 5;
/// Fixed mixing constant of the transaction identifier seed.
const SEED_FALLBACK: u64 = 0x9E37_79B9_7F4A_7C15;
/// First multiplier of the SplitMix64 finalizer.
const MIX_A: u64 = 0xBF58_476D_1CE4_E5B9;
/// Second multiplier of the SplitMix64 finalizer.
const MIX_B: u64 = 0x94D0_49BB_1331_11EB;

/// Builds a high-entropy PRNG seed for DNS transaction identifiers.
///
/// Mixes process/thread random entropy from [`IBuildHasher`] with the supplied
/// monotonic clock reading and a SplitMix64 finalizer so callers outside an
/// executor context never collapse to a fixed constant seed.
#[inline]
pub(crate) fn txid_rng_seed(clock_ns: u64) -> u64 {
  let entropy = IBuildHasher::new().hash_one(clock_ns);
  let mut z = entropy.wrapping_add(SEED_FALLBACK);
  z = (z ^ (z >> 30)).wrapping_mul(MIX_A);
  z = (z ^ (z >> 27)).wrapping_mul(MIX_B);
  z ^ (z >> 31)
}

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

/// Parsed RFC 6698 `TLSA` resource record payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlsaRecord {
  /// Certificate usage (`0..=3`: PKIX-TA, PKIX-EE, DANE-TA, DANE-EE).
  pub usage: u8,
  /// Selector (`0` = full certificate DER, `1` = SubjectPublicKeyInfo DER).
  pub selector: u8,
  /// Matching type (`0` = exact DER, `1` = SHA-256, `2` = SHA-512).
  pub matching_type: u8,
  /// Raw certificate association data bytes.
  pub cert_data: Vec<u8>,
}

impl TlsaRecord {
  /// Parses one raw wire-encoded `TLSA` RDATA slice (`[usage, selector, matching_type, data...]`).
  ///
  /// # Errors
  ///
  /// Returns [`DnsError::MalformedPkt`] when the payload is shorter than 4 bytes.
  pub fn parse_wire(rdata: &[u8]) -> Result<Self> {
    if rdata.len() < TLSA_MIN_LEN {
      return Err(DnsError::MalformedPkt);
    }
    Ok(Self {
      usage: rdata[0],
      selector: rdata[1],
      matching_type: rdata[2],
      cert_data: rdata[3..].to_vec(),
    })
  }

  /// Converts a decoded [`RData`] into [`Self`] when it carries a `TLSA` record.
  ///
  /// # Errors
  ///
  /// Returns [`DnsError::MalformedPkt`] when `rdata` is not `TLSA` or carries empty association data.
  pub fn from_rdata(rdata: &RData) -> Result<Self> {
    match rdata {
      RData::Tlsa {
        usage,
        selector,
        matching_type,
        data,
      } => {
        if data.is_empty() {
          return Err(DnsError::MalformedPkt);
        }
        Ok(Self {
          usage: *usage,
          selector: *selector,
          matching_type: *matching_type,
          cert_data: data.clone(),
        })
      }
      RData::Raw { rtype, data } if *rtype == QType::Tlsa.code() => Self::parse_wire(data),
      _ => Err(DnsError::MalformedPkt),
    }
  }

  /// Reports whether `cert_data` matches the expected octet length of `matching_type`.
  ///
  /// SHA-256 (`1`) requires 32 octets, SHA-512 (`2`) requires 64 octets, and exact (`0`) or
  /// extension matching types require non-empty data.
  #[inline]
  #[must_use]
  pub fn is_valid_digest_len(&self) -> bool {
    match self.matching_type {
      1 => self.cert_data.len() == 32,
      2 => self.cert_data.len() == 64,
      _ => !self.cert_data.is_empty(),
    }
  }
}

/// Parsed `TLSA` records and DNSSEC `AD` status of one reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlsaReply {
  /// Whether the server set the truncation flag (`TC`).
  pub truncated: bool,
  /// Whether the validating resolver set the Authenticated Data (`AD`) bit.
  pub ad: bool,
  /// Reply code of the header.
  pub rcode: u8,
  /// Smallest TTL of the answer records, in seconds.
  pub min_ttl: u32,
  /// RFC 2308 negative TTL from the authority SOA, when present.
  pub neg_ttl: Option<u32>,
  /// Decoded `TLSA` records in answer order.
  pub tlsa_li: Vec<TlsaRecord>,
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
  encode_query_raw(buf, id, host, qtype.code(), false)
}

/// Encodes one RFC 1035 `TXT` query packet with EDNS0 `OPT` record into `buf`.
///
/// # Errors
///
/// Returns [`DnsError::InvalidName`] for an empty, oversized or malformed name.
pub fn encode_txt_query(buf: &mut LocalBufMut, id: u16, host: &str) -> Result<usize> {
  encode_query_raw(buf, id, host, QType::Txt.code(), false)
}

/// Encodes one recursive DNSSEC-enabled query (`FLAG_AD` + EDNS0 `DO=0x8000`) into `buf`.
///
/// # Errors
///
/// Returns [`DnsError::InvalidName`] for an empty, oversized or malformed name.
pub fn encode_dnssec_query(
  buf: &mut LocalBufMut,
  id: u16,
  host: &str,
  qtype: QType,
) -> Result<usize> {
  encode_query_raw(buf, id, host, qtype.code(), true)
}

/// Encodes one DNS query packet for an explicit numeric `QTYPE` into `buf`.
pub(crate) fn encode_query_raw(
  buf: &mut LocalBufMut,
  id: u16,
  host: &str,
  qtype_code: u16,
  dnssec: bool,
) -> Result<usize> {
  let name = match host.strip_suffix('.') {
    Some(stripped) => stripped,
    None => host,
  };
  // The validated wire form fits the advertised datagram.
  const _: () = assert!(
    HEADER_LEN + MAX_NAME_LEN + QTAIL_LEN + EDNS_OPT_LEN <= MAX_PKT_LEN,
    "a validated query always fits the advertised EDNS0 datagram"
  );
  // The question starts at the current length, so a caller may keep a prefix.
  let start = buf.len();
  let header = Header {
    id,
    flags: if dnssec { FLAG_RD | FLAG_AD } else { FLAG_RD },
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
  // Root name, type OPT, advertised UDP payload size, extended RCODE + DO flags, zero option len.
  let edns_ttl = if dnssec { EDNS_FLAG_DO } else { 0 };
  buf.put_u8(0);
  buf.put_slice(&QType::Opt.code().to_be_bytes());
  buf.put_slice(&EDNS_UDP_SIZE.to_be_bytes());
  buf.put_slice(&edns_ttl.to_be_bytes());
  buf.put_slice(&0u16.to_be_bytes());
  Ok(buf.len() - start)
}

/// Header fields and timings shared by the reply decoders.
struct ReplyHead {
  /// Whether the server set the truncation flag.
  truncated: bool,
  /// Whether the server set the Authenticated Data (`AD`) flag.
  ad: bool,
  /// Reply code of the header.
  rcode: u8,
  /// Whether the answer section carried at least one non-OPT record.
  answer_seen: bool,
  /// Smallest TTL of the answer records, capped at [`MAX_CACHE_TTL_SEC`].
  min_ttl: u32,
  /// RFC 2308 negative TTL from the authority SOA, capped at [`MAX_CACHE_TTL_SEC`].
  neg_ttl: Option<u32>,
}

/// Combines the 4-bit header RCODE with the upper 8-bit extended RCODE from the
/// EDNS0 `OPT` record in the additional section (RFC 6891 section 6.1.3).
///
/// # Errors
///
/// Returns [`DnsError::MalformedPkt`] if the additional section carries more than
/// one `OPT` record.
pub(crate) fn full_rcode(msg: &Message) -> Result<u16> {
  let mut ext_rcode = 0u16;
  let mut opt_seen = false;
  for rr in &msg.additional_li {
    if let RData::Opt {
      ext_rcode_flags, ..
    } = rr.rdata
    {
      if opt_seen {
        return Err(DnsError::MalformedPkt);
      }
      opt_seen = true;
      ext_rcode = (ext_rcode_flags >> 24) as u16;
    }
  }
  Ok((ext_rcode << 4) | u16::from(msg.header.rcode_raw()))
}

/// Validates that a decoded message matches the issued transaction and question.
pub(crate) fn validate_msg_question(
  msg: &Message,
  expected_id: u16,
  expected_name: &str,
  qtype_code: u16,
) -> Result<()> {
  if msg.header.id != expected_id || !msg.header.is_response() {
    return Err(DnsError::MalformedPkt);
  }
  // A reply carries exactly the question that was asked. Any other count can
  // only come from a stale or forged datagram, whose answers must never reach
  // the cache.
  if msg.question_li.len() != 1 {
    return Err(DnsError::MalformedPkt);
  }
  let question = &msg.question_li[0];
  let expected_norm = match expected_name.strip_suffix('.') {
    Some(stripped) => stripped,
    None => expected_name,
  };
  if !question.name.eq_ignore_ascii_case(expected_norm)
    || question.qtype != qtype_code
    || question.qclass != CLASS_IN
  {
    return Err(DnsError::MalformedPkt);
  }
  Ok(())
}

/// Extracts the cacheable TTL from a validated reply message, capped at [`MAX_CACHE_TTL_SEC`].
pub(crate) fn msg_cache_ttl(msg: &Message) -> u32 {
  let Ok(head) = extract_msg_answers(msg, 0, |_| Ok(())) else {
    return 0;
  };
  if head.truncated {
    return 0;
  }
  if head.answer_seen {
    head.min_ttl
  } else {
    head.neg_ttl.unwrap_or_default()
  }
}

/// Shared answer/authority record extractor over an already-decoded [`Message`].
fn extract_msg_answers(
  msg: &Message,
  qtype_code: u16,
  mut on_record: impl FnMut(&RData) -> Result<()>,
) -> Result<ReplyHead> {
  let rcode = full_rcode(msg)?;
  if rcode != u16::from(RCode::NoError.code()) && rcode != u16::from(RCode::NxDomain.code()) {
    return Err(DnsError::ServerFail);
  }
  let rcode = rcode as u8;
  if msg.header.is_tc() {
    return Ok(ReplyHead {
      truncated: true,
      ad: msg.header.is_ad(),
      rcode,
      answer_seen: false,
      min_ttl: 0,
      neg_ttl: None,
    });
  }
  let mut min_ttl = MAX_CACHE_TTL_SEC;
  let mut answer_seen = false;
  for rr in &msg.answer_li {
    let rtype = rr.rtype();
    if rtype != QType::Opt.code() {
      answer_seen = true;
      min_ttl = min_ttl.min(rr.ttl.min(MAX_CACHE_TTL_SEC));
    }
    if rr.rclass == CLASS_IN && rtype == qtype_code {
      on_record(&rr.rdata)?;
    }
  }
  // RFC 2308 section 5: the authority SOA bounds how long a negative answer is
  // cached, at the smaller of the record TTL, SOA MINIMUM, and MAX_CACHE_TTL_SEC.
  let mut neg_ttl = None;
  for rr in &msg.authority_li {
    if rr.rclass == CLASS_IN
      && let RData::Soa { minimum, .. } = rr.rdata
    {
      let ttl = rr.ttl.min(minimum).min(MAX_CACHE_TTL_SEC);
      neg_ttl = Some(neg_ttl.map_or(ttl, |cur: u32| cur.min(ttl)));
    }
  }
  Ok(ReplyHead {
    truncated: false,
    ad: msg.header.is_ad(),
    rcode,
    answer_seen,
    min_ttl: if answer_seen { min_ttl } else { 0 },
    neg_ttl,
  })
}

/// Shared header, question, answer and authority walker backed by `dns_wire`.
fn parse_header_answer(
  pkt: &[u8],
  expected_id: u16,
  expected_name: &str,
  qtype_code: u16,
  on_record: impl FnMut(&RData) -> Result<()>,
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
    // Reject syntactically complete truncated replies that carry an extended
    // error RCODE or duplicate OPT record instead of misclassifying them as TC.
    if let Ok(msg) = Message::decode(pkt) {
      let full = full_rcode(&msg)?;
      if full != u16::from(RCode::NoError.code()) && full != u16::from(RCode::NxDomain.code()) {
        return Err(DnsError::ServerFail);
      }
    }
    return Ok(ReplyHead {
      truncated: true,
      ad: header.is_ad(),
      rcode,
      answer_seen: false,
      min_ttl: 0,
      neg_ttl: None,
    });
  }
  let msg = Message::decode(pkt).map_err(|_| DnsError::MalformedPkt)?;
  validate_msg_question(&msg, expected_id, expected_name, qtype_code)?;
  extract_msg_answers(&msg, qtype_code, on_record)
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

/// Decodes RFC 6698 `TLSA` records and DNSSEC `AD` status from a wire reply packet.
///
/// # Errors
///
/// Returns [`DnsError::MalformedPkt`] for a short, inconsistent, compressed-loop
/// or invalid-TLSA packet, and [`DnsError::ServerFail`] for reply codes other than
/// `NOERROR`/`NXDOMAIN`.
pub fn decode_tlsa_li(pkt: &[u8], expected_id: u16, expected_name: &str) -> Result<TlsaReply> {
  let mut tlsa_li = Vec::new();
  let head = parse_header_answer(
    pkt,
    expected_id,
    expected_name,
    QType::Tlsa.code(),
    |rdata| {
      tlsa_li.push(TlsaRecord::from_rdata(rdata)?);
      Ok(())
    },
  )?;
  Ok(TlsaReply {
    truncated: head.truncated,
    ad: head.ad,
    rcode: head.rcode,
    min_ttl: head.min_ttl,
    neg_ttl: head.neg_ttl,
    tlsa_li,
  })
}

/// Extracts `TLSA` records and DNSSEC `AD` status from an already-decoded [`Message`].
///
/// # Errors
///
/// Returns [`DnsError::ServerFail`] for reply codes other than `NOERROR`/`NXDOMAIN`
/// and [`DnsError::MalformedPkt`] if any matching `TLSA` record has malformed RDATA.
pub fn tlsa_reply_from_msg(msg: &Message) -> Result<TlsaReply> {
  let mut tlsa_li = Vec::new();
  let head = extract_msg_answers(msg, QType::Tlsa.code(), |rdata| {
    tlsa_li.push(TlsaRecord::from_rdata(rdata)?);
    Ok(())
  })?;
  Ok(TlsaReply {
    truncated: head.truncated,
    ad: head.ad,
    rcode: head.rcode,
    min_ttl: head.min_ttl,
    neg_ttl: head.neg_ttl,
    tlsa_li,
  })
}
