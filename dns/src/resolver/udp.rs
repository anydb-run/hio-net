//! Datagram transport of the resolver.

use std::{
  mem,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
};

use hio_buf::{LocalBuf, LocalBufMut};
use hio_exec::timeout;
use hio_trait::{Clock, UdpDriver};
use hio_udp::UdpSock;

use super::{Lookup, Resolver, reply_to_lookup};
use crate::{
  cache::QueryKey,
  codec::{MAX_PKT_LEN, decode_reply, encode_query},
  error::{DnsError, Result},
};

/// Idle datagram sockets kept per name server before extra ones are dropped.
const UDP_IDLE_MAX: usize = 4;

/// One in this many released sockets is closed so the source port rotates.
const UDP_PORT_ROTATE_SCALE: u8 = 8;

/// Receive attempts allowed when draining a released socket.
///
/// Only an empty queue allows reuse. Exhausting the budget drops the socket
/// so a flood cannot stall the resolver or leave queued replies for the next query.
const UDP_DRAIN_MAX: usize = 8;

/// One pooled datagram socket together with its send and receive windows.
///
/// The buffers travel with the socket: a lease and its release move the same
/// blocks, so a warm resolver allocates nothing per query, and a cancelled
/// attempt drops socket and buffers together.
pub(super) struct UdpSlot<D: UdpDriver> {
  /// Socket bound for one name server.
  pub(super) sock: UdpSock<D>,
  /// Query bytes staged for the next send.
  tx: LocalBufMut,
  /// Receive window of [`MAX_PKT_LEN`] capacity.
  rx: LocalBufMut,
}

impl<D: UdpDriver> UdpSlot<D> {
  /// Creates a slot for `sock` with two fresh windows.
  fn new(sock: UdpSock<D>) -> Self {
    Self {
      sock,
      tx: LocalBufMut::with_cap(MAX_PKT_LEN),
      rx: LocalBufMut::with_cap(MAX_PKT_LEN),
    }
  }
}

impl<D: UdpDriver, C: Clock + 'static> Resolver<D, C> {
  /// Runs one query against every configured name server and retry round.
  pub(super) async fn query_udp(&self, key: &QueryKey) -> Result<Lookup> {
    self
      .retry_nameserver(|nameserver| self.query_udp_once(key, nameserver))
      .await
  }

  /// Leases a datagram socket bound for `nameserver`.
  ///
  /// An idle socket of the same name server is reused, so a steady query rate
  /// pays neither a socket nor a bind syscall per lookup, and the slot hands
  /// back the same send and receive blocks.
  fn lease_udp(&self, nameserver: SocketAddr) -> Result<UdpSlot<D>> {
    if let Some(slot) = self
      .inner
      .udp_idle
      .borrow_mut()
      .get_mut(&nameserver)
      .and_then(Vec::pop)
    {
      return Ok(slot);
    }
    let wildcard = match nameserver {
      SocketAddr::V4(_) => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
      SocketAddr::V6(_) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
    };
    let sock = UdpSock::bind(self.inner.core.clone(), SocketAddr::new(wildcard, 0))?;
    Ok(UdpSlot::new(sock))
  }

  /// Returns a socket for `nameserver` to the idle pool.
  ///
  /// One socket in [`UDP_PORT_ROTATE_SCALE`] is closed instead of parked, so
  /// the ephemeral source port rotates and an off-path attacker cannot assume
  /// one fixed port for the lifetime of the resolver.
  ///
  /// A parked socket is first drained of every datagram still queued: the reply
  /// of this exchange may be duplicated on the wire, and a late datagram whose
  /// transaction identifier collides with the next query's would otherwise be
  /// accepted as its answer. The socket is dropped instead of parked when the
  /// drain reports a hard error.
  fn release_udp(&self, nameserver: SocketAddr, mut slot: UdpSlot<D>) {
    if self
      .inner
      .rng
      .borrow_mut()
      .u8(..)
      .is_multiple_of(UDP_PORT_ROTATE_SCALE)
    {
      return;
    }
    // The reply was decoded already; reuse its receive window to drain stale
    // datagrams, so the hot path neither zeroes a scratch nor allocates. A
    // duplicate of this exchange fits the window exactly; a larger stray is
    // reported as a hard error, which drops the socket instead of parking it.
    let scratch = slot.rx.as_mut_slice();
    for _ in 0..UDP_DRAIN_MAX {
      match slot.sock.try_recv_from(scratch) {
        None => {
          let mut pool = self.inner.udp_idle.borrow_mut();
          let idle = pool.entry(nameserver).or_default();
          if idle.len() < UDP_IDLE_MAX {
            idle.push(slot);
          }
          return;
        }
        Some(Ok(_)) => {}
        Some(Err(_)) => return,
      }
    }
  }

  /// Sends one question to `nameserver` and parses one matching reply.
  ///
  /// The question is encoded straight into the pooled send window and the reply
  /// lands in the pooled receive window, so a warm lookup allocates nothing
  /// until the decoded answer list itself.
  async fn query_udp_once(&self, key: &QueryKey, nameserver: SocketAddr) -> Result<Lookup> {
    let id = self.next_id();
    // The slot closes the socket and releases both windows if an error or a
    // cancelled attempt keeps it out of the pool.
    let mut slot = self.lease_udp(nameserver)?;
    slot.tx.clear();
    encode_query(&mut slot.tx, id, key.host(), key.qtype())?;
    // The driver takes the whole block and hands it back, so the send window
    // keeps its allocation instead of being reallocated per query.
    let pkt = mem::take(&mut slot.tx).freeze();
    // The send shares the attempt deadline with the receive loop, so a hung
    // send is bounded exactly like the TCP exchange.
    let exchange = async {
      let (res, back) = slot.sock.send_to(pkt, nameserver).await;
      slot.tx = LocalBuf::try_into_mut(back).expect("send returns its own buffer");
      res?;
      loop {
        slot.rx.clear();
        let (res, back) = slot.sock.recv_from(mem::take(&mut slot.rx)).await;
        slot.rx = back;
        let (n, src) = res?;
        let pkt = &slot.rx.as_slice()[..n];
        // A wildcard-bound socket receives whatever reaches the ephemeral port,
        // so a stray datagram must be ignored instead of failing the attempt.
        if src != nameserver || pkt.len() < 2 {
          continue;
        }
        if u16::from_be_bytes([pkt[0], pkt[1]]) != id {
          continue;
        }
        return Ok(n);
      }
    };
    let n = match timeout(self.inner.cfg.timeout, exchange).await {
      Ok(Ok(n)) => n,
      Ok(Err(err)) => return Err(err),
      Err(_elapsed) => return Err(DnsError::Timeout),
    };
    let decoded = decode_reply(&slot.rx.as_slice()[..n], id, key.host(), key.qtype());
    self.release_udp(nameserver, slot);
    reply_to_lookup(decoded?)
  }
}

#[cfg(test)]
#[path = "../../tests/unit/udp_drain.rs"]
mod test;
