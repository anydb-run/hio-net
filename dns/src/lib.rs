//! Thread-free DNS resolver for hio.
//!
//! The crate implements RFC 1035 over the datagram contract of
//! [`hio_trait::UdpDriver`] and, behind the `tcp` feature, over the stream
//! contract of [`hio_trait::TcpDriver`]. A query is staged in the pooled send
//! window that travels with its socket, a reply is parsed in place with a
//! bounded compression-pointer guard, and an answer is kept in a bounded TTL
//! cache that coalesces concurrent lookups.
//!
//! RFC 8305 Happy Eyeballs v2 resolves both address families in parallel and
//! races the resulting addresses with one stagger timer, cancelling every losing
//! attempt as soon as one connection succeeds.

#![forbid(unsafe_code)]

use std::net::IpAddr;

use smallvec::SmallVec;

/// Address records of one answer.
///
/// An answer almost always holds one to four addresses, so the list keeps them
/// inline and a host-table or cache hit never touches the allocator.
pub type AddrList = SmallVec<[IpAddr; 4]>;

mod cache;
mod client;
mod codec;
mod conf;
mod error;
mod eyeball;
mod resolver;
#[cfg(feature = "server")]
mod server;

pub use cache::{DnsCache, QueryKey};
pub use client::{ClientQuery, DEFAULT_CLIENT_CACHE_ENTRY, DnsClient, QueryMode};
pub use codec::{
  AddrQType, DnsReply, EDNS_FLAG_DO, EDNS_OPT_LEN, MAX_CACHE_TTL_SEC, MAX_PKT_LEN, MAX_PTR_JUMP,
  RCODE_NXDOMAIN, TlsaRecord, TlsaReply, TxtReply, decode_reply, decode_tlsa_li, decode_txt_li,
  encode_dnssec_query, encode_query, encode_txt_query, tlsa_reply_from_msg,
};
pub use conf::{
  AAAA_HEAD_START, CONNECT_DELAY, DEFAULT_ATTEMPT_CNT, DEFAULT_CACHE_ENTRY, DEFAULT_TIMEOUT,
  DnsCfg, FALLBACK_NAMESERVER, HostName, HostSlot, load_system_cfg, parse_host_file,
  parse_resolv_conf,
};
pub use dns_wire::{self, FLAG_AD};
pub use error::{DnsError, Result};
#[cfg(feature = "tcp")]
pub use eyeball::{connect_happy, connect_happy_with, race_resolve_auto};
pub use eyeball::{interleave_addr_li, race_connect, race_resolve};
pub use hio_udp;
pub use resolver::Resolver;
#[cfg(feature = "server")]
pub use server::{DnsQuery, DnsServer, DnsServerCfg, DnsZoneReply, DnsZoneSpi, RrlTable};
