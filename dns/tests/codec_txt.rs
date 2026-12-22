//! `TXT` reply decoding against the public codec API.
//!
//! The packet builder replicates the RFC 1035 flag and type constants the
//! crate keeps private, because only the public `decode_txt_li` surface is
//! exercised here.

use hio_buf::LocalBufMut;
use hio_dns::{DnsError, MAX_PKT_LEN, RCODE_NXDOMAIN, decode_txt_li, encode_txt_query};

/// Query flag: recursion desired.
const FLAG_RD: u16 = 0x0100;
/// Reply flag: message is a response.
const FLAG_QR: u16 = 0x8000;
/// Reply flag: response was truncated.
const FLAG_TC: u16 = 0x0200;
/// Reply flag: recursion available.
const FLAG_RA: u16 = 0x0080;
/// Bits of the flag word that carry the reply code.
const RCODE_MASK: u16 = 0x000F;
/// Reply code: no error.
const RCODE_OK: u8 = 0;
/// Record type: text strings.
const TYPE_TXT: u16 = 16;
/// Answer class: internet.
const CLASS_IN: u16 = 1;

/// Builds a reply flag word with no error and an optional truncation flag.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = FLAG_QR | FLAG_RD | FLAG_RA | (rcode as u16 & RCODE_MASK);
  if truncated { base | FLAG_TC } else { base }
}

/// Builds one TXT question, which the public encoder no longer expresses.
fn build_txt_question(id: u16) -> Vec<u8> {
  let mut pkt = Vec::with_capacity(MAX_PKT_LEN);
  pkt.extend_from_slice(&id.to_be_bytes());
  pkt.extend_from_slice(&FLAG_RD.to_be_bytes());
  pkt.extend_from_slice(&1u16.to_be_bytes());
  pkt.extend_from_slice(&[0u8; 6]);
  for label in ["txt", "example"] {
    pkt.push(label.len() as u8);
    pkt.extend_from_slice(label.as_bytes());
  }
  pkt.push(0);
  pkt.extend_from_slice(&TYPE_TXT.to_be_bytes());
  pkt.extend_from_slice(&CLASS_IN.to_be_bytes());
  pkt
}

/// Builds one TXT reply that echoes the question and answers `rdata_li`.
fn build_txt_reply(id: u16, rdata_li: &[&[u8]]) -> Vec<u8> {
  let mut pkt = build_txt_question(id);
  pkt[2..4].copy_from_slice(&reply_flag(false, RCODE_OK).to_be_bytes());
  pkt[6..8].copy_from_slice(&(rdata_li.len() as u16).to_be_bytes());
  pkt[10..12].fill(0);
  for rdata in rdata_li {
    // Name pointer to offset 12.
    pkt.extend_from_slice(&[0xC0, 0x0C]);
    pkt.extend_from_slice(&TYPE_TXT.to_be_bytes());
    pkt.extend_from_slice(&CLASS_IN.to_be_bytes());
    pkt.extend_from_slice(&60u32.to_be_bytes());
    pkt.extend_from_slice(&(rdata.len() as u16).to_be_bytes());
    pkt.extend_from_slice(rdata);
  }
  pkt
}

#[test]
fn decode_txt_single_multi_and_malformed() {
  let single = b"\x05hello";
  let multi = b"\x03abc\x03def";
  let pkt = build_txt_reply(0, &[single, multi]);
  let reply = decode_txt_li(&pkt, 0, "txt.example").expect("decode txt");
  assert!(!reply.truncated);
  assert_eq!(reply.min_ttl, 60);
  assert_eq!(reply.txt_li, vec!["hello".to_owned(), "abcdef".to_owned()]);

  // Declared chunk length exceeds RDATA bounds.
  let bad = build_txt_reply(7, &[b"\x10short"]);
  assert!(matches!(
    decode_txt_li(&bad, 7, "txt.example"),
    Err(DnsError::MalformedPkt)
  ));

  // A reply for another name must not reach this question's cache entry.
  let stale = build_txt_reply(9, &[single]);
  assert!(matches!(
    decode_txt_li(&stale, 9, "other.example"),
    Err(DnsError::MalformedPkt)
  ));

  let mut query = LocalBufMut::with_cap(MAX_PKT_LEN);
  let len = encode_txt_query(&mut query, 42, "txt.example").expect("encode txt query");
  assert!(len > 12);
  let mut nx = query.as_slice().to_vec();
  nx[2..4].copy_from_slice(&reply_flag(false, RCODE_NXDOMAIN).to_be_bytes());
  assert!(matches!(
    decode_txt_li(&nx, 42, "txt.example"),
    Err(DnsError::NxDomain)
  ));
}
