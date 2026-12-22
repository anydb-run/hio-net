//! Stream retry taken after a truncated or trimmed datagram.

use std::net::SocketAddr;

use hio_buf::{LocalBufMut, ReadRentExt, WriteRentExt};
use hio_exec::timeout;
use hio_tcp::TcpStream;
use hio_trait::{Clock, IoResult, TcpDriver, UdpDriver};

use super::{FastLookup, Lookup, Resolver, needs_stream, one_addr, reply_to_lookup};
use crate::{
  AddrList,
  cache::{Leg, QueryKey},
  codec::{AddrQType, MAX_PKT_LEN, decode_reply, encode_query},
  error::{DnsError, Result},
};

impl<D: UdpDriver + TcpDriver, C: Clock + 'static> Resolver<D, C> {
  /// Resolves `host`, retrying over TCP when the UDP reply is truncated.
  ///
  /// This is the variant to use with a dual-protocol driver: RFC 1035 lets a
  /// server truncate a datagram that does not fit the UDP limit, and the full
  /// answer is then only reachable over the stream transport. A kernel that
  /// trims an oversized datagram to its own buffer size (a 1232-byte reply is
  /// common on macOS) leaves no `TC` bit to observe, so a reply that no longer
  /// parses retries over the stream transport for the same reason.
  ///
  /// # Errors
  ///
  /// Propagates the errors of [`Resolver::resolve`] and the TCP exchange.
  ///
  /// # Panics
  ///
  /// Polling the returned future panics when a network attempt is needed and no
  /// core context is entered.
  pub async fn resolve_auto(&self, host: &str, qtype: AddrQType) -> Result<AddrList> {
    if let Some(addr) = self.host_map_one(host, qtype) {
      return Ok(one_addr(addr));
    }
    let key = match self.resolve_fast(host, qtype)? {
      FastLookup::List(addr_li) => return Ok(addr_li),
      FastLookup::Shared(addr_li) => return Ok(addr_li.as_ref().clone()),
      FastLookup::Negative(kind) => return Err(kind.err()),
      FastLookup::Miss(key) => key,
    };
    match self.lookup_udp_key(key.clone()).await {
      Err(err) if needs_stream(&err) => self.lookup_tcp_key(key).await,
      other => other,
    }
  }

  /// Runs the TCP leg of [`Resolver::resolve_auto`] through the same cache.
  async fn lookup_tcp_key(&self, key: QueryKey) -> Result<AddrList> {
    self
      .lookup_with(
        key,
        Leg::Tcp,
        |key| async move { self.query_tcp(&key).await },
      )
      .await
  }

  /// Tries every name server over a length-prefixed TCP stream.
  async fn query_tcp(&self, key: &QueryKey) -> Result<Lookup> {
    self
      .retry_nameserver(|nameserver| self.query_tcp_once(key, nameserver))
      .await
  }

  /// Opens one stream, sends the framed question and reads the framed reply.
  async fn query_tcp_once(&self, key: &QueryKey, nameserver: SocketAddr) -> Result<Lookup> {
    let id = self.next_id();
    // The length prefix and the question are staged straight into the buffer
    // that is handed to the driver, so the frame is written once instead of
    // being built on the stack and copied into a rented buffer.
    let mut frame = LocalBufMut::with_cap(MAX_PKT_LEN + 2);
    frame.put_slice(&[0u8; 2]);
    let len = encode_query(&mut frame, id, key.host(), key.qtype())?;
    // `encode_query` writes at most HEADER_LEN + MAX_NAME_LEN + QTAIL_LEN +
    // EDNS_OPT_LEN (< MAX_PKT_LEN < u16::MAX) bytes for a normalized question.
    let pkt_len = len as u16;
    frame.as_mut_slice()[..2].copy_from_slice(&pkt_len.to_be_bytes());
    let frame = frame.freeze();
    // Connecting is part of the timed exchange: the stream closes itself when
    // the future is dropped on timeout or cancellation.
    let exchange = async {
      let mut stream = TcpStream::connect(self.inner.core.clone(), nameserver).await?;
      stream.write_all(frame).await.0?;
      let (res, size) = stream.read_exact(LocalBufMut::with_cap(2)).await;
      res?;
      // `read_exact` fills the 2-byte buffer or fails, so indexing is safe.
      let size = size.as_slice();
      let msg_len = usize::from(u16::from_be_bytes([size[0], size[1]]));
      let (res, msg) = stream.read_exact(LocalBufMut::with_cap(msg_len)).await;
      res?;
      IoResult::Ok((msg, msg_len))
    };
    let (msg, msg_len) = match timeout(self.inner.cfg.timeout, exchange).await {
      Ok(out) => out?,
      Err(_elapsed) => return Err(DnsError::Timeout),
    };
    reply_to_lookup(decode_reply(
      &msg.as_slice()[..msg_len],
      id,
      key.host(),
      key.qtype(),
    )?)
  }
}
