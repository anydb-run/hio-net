# hio_dns

hio's DNS resolution layer. It performs domain name queries in a single-core async runtime, no longer offloading synchronous blocking calls like `getaddrinfo` to a thread pool. Sockets come from [hio_net](https://docs.rs/hio_net), and the send/receive driver contract comes from [hio_trait](https://docs.rs/hio_trait).

Query packets are written into pooled send windows reused with socket reuse, and responses are parsed in place on the receive window. Parsed results are cached in-kernel by TTL, so concurrent queries for the same name emit only one network packet. Dual-stack names are resolved in parallel for `A` and `AAAA` per RFC 8305, then connections are raced using an interleaved address list.

By default, only UDP is used. Enabling the `tcp` feature adds `resolve_auto`, `connect_happy`, and `connect_happy_with`; truncated responses automatically fall back to TCP queries.

## Performance Benchmark

${ ./bench.md }

## Core Features

- Zero-allocation encoding and decoding: `encode_query` writes the question into the slot's pooled send window and attaches an EDNS0 OPT record declaring a 1232-byte UDP payload; during encoding, each label is validated against the 63-byte per-label limit and the 255-byte total name length, returning `InvalidName` on violation. `decode_reply` reads the response in place, skipping the OPT. Compressed pointers may only jump strictly backward; the jump count, target boundaries, and name lengths are all capped, and malicious circular pointers are uniformly rejected as `MalformedPkt`.
- Compact TTL cache: a fixed-capacity doubly linked LRU whose slots are recycled from a free list; the cache stops growing once it hits its limit. Each entry records an absolute expiry timestamp, and a 1 Hz reaper hook clears expired entries.
- In-flight query coalescing: concurrent queries for the same `(name, type)` share a single `Notify`; only the first caller accesses the network, and the rest read the same result once woken. If the leader is cancelled, no result is published — instead the query is marked abandoned and waiters are woken. Waiters rejoin the queue and query on their own; a timeout is returned only after retries exceed `ABANDON_RETRY_MAX`, so no permanent hang occurs.
- Dual-stack racing: query both `AAAA` and `A` simultaneously. If `A` succeeds first, `AAAA` gets a 50 ms catch-up window; if `AAAA` succeeds first, `A` continues querying, because after all IPv6 attempts fail only the IPv4 list can be used as fallback. When one family fails or is empty, the other continues until its own query times out; it does not give up early because of the single-family failure. When establishing connections, addresses are sorted alternately by IPv6 and IPv4, and attempts are started at 250 ms intervals; if the sole in-flight attempt fails, the next address starts immediately; the first successful connection cancels all losing tasks and reclaims their sockets.
- UDP and TCP paths: normal responses go over UDP, with sockets and receive buffers reused per nameserver. On recycling, reuse is only permitted if the receive queue is confirmed empty within a bounded number of attempts; if the read limit is reached or a receive error occurs, the socket is closed. When the `tcp` feature is enabled and the driver implements `TcpDriver`, responses carrying the truncation flag are automatically converted to TCP queries with a two-byte length prefix.
- System configuration: `load_system_cfg` reads `/etc/resolv.conf` and `/etc/hosts` on Unix; on Windows it reads `%SystemRoot%\System32\drivers\etc\hosts` and always adds the loopback address for `localhost`. If the files are missing, it falls back to `127.0.0.1:53` and an empty host table; behavior is consistent in sandbox and Miri environments.

## File layout

- `src/codec.rs`: `AddrQType`, `encode_query`, `encode_txt_query`, `decode_reply`, `decode_txt_li`, `RCODE_NXDOMAIN`, `DnsReply`, and compressed pointer protection.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file`, and `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, the LRU slot table, and in-flight query coalescing.
- `src/resolver/`: `Resolver`, responsible for the host table, cache, UDP queries, and TCP fallback; `mod.rs` shared state and single query entry point; `future.rs` ready-or-pending return type; `udp.rs` and `tcp.rs` are the two transport paths respectively.
- `src/eyeball.rs`: address interleaving, dual-stack resolution racing, and connection racing.
- `examples/dns_resolve.rs`: a full demo of resolution, address interleaving, and racing.

## Usage and interface

The following complete, runnable example corresponds to `examples/dns_resolve.rs`:

```rust
//! Resolve a dual-stack domain name and race the resulting addresses.
//!
//! The program runs on a deterministic in-memory backend: one task acts as the name server, and the resolver, via a simulated
//! network, sends and receives real datagrams, while the executor advances the simulated clock. Therefore the printed address order is the same on any
//! platform.
//!
//! With `--features tcp` enabled, the example also resolves via [`hio_dns::connect_happy`]
//! and connects: it first retries truncated UDP responses over TCP, then applies the same connection race.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  num::NonZeroU8,
  rc::Rc,
  time::Duration,
};

use hio_buf::{LocalBuf, LocalBufMut};
#[cfg(feature = "tcp")]
use hio_dns::connect_happy;
use hio_dns::{
  DnsCfg, EDNS_OPT_LEN, MAX_PKT_LEN, AddrQType, Resolver, interleave_addr_li, race_connect,
};
use hio_exec::Executor;
use hio_mock::{MockDriver, MockSock};
use hio_net::NetCore;
use hio_trait::{Domain, DriverCfg, IoResult, SockCfg, SockType, TcpDriver, UdpDriver};

/// The port the example connects to.
const PORT: u16 = 8080;
/// The TTL of each response returned by the example server.
const TTL: u32 = 60;

/// Open and take over an unbound stream socket.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockCfg::new())?;
  unbound.adopt(core.driver())
}

/// Bind a datagram socket to an ephemeral loopback port.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockCfg::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Construct a response flags word, optionally setting the truncation flag.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Echo the question in `query` and include a loopback address answer.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // The EDNS0 OPT at the end of the query is not echoed into the response.
  let question = &query[..query.len() - EDNS_OPT_LEN];
  let mut out = question.to_vec();
  out[2..4].copy_from_slice(&reply_flag(false, 0).to_be_bytes());
  out[6..8].copy_from_slice(&1u16.to_be_bytes());
  out[8..12].fill(0);
  let qtype_off = question.len() - 4;
  let qtype = u16::from_be_bytes([question[qtype_off], question[qtype_off + 1]]);
  out.extend_from_slice(&[0xC0, 0x0C]);
  out.extend_from_slice(&qtype.to_be_bytes());
  out.extend_from_slice(&1u16.to_be_bytes());
  out.extend_from_slice(&TTL.to_be_bytes());
  match ip {
    IpAddr::V4(v4) => {
      out.extend_from_slice(&4u16.to_be_bytes());
      out.extend_from_slice(&v4.octets());
    }
    IpAddr::V6(v6) => {
      out.extend_from_slice(&16u16.to_be_bytes());
      out.extend_from_slice(&v6.octets());
    }
  }
  out
}

/// Answer `127.0.0.1` for `A` and `::1` for `AAAA` until the loop is dropped.
async fn serve(driver: Rc<MockDriver>, sock: MockSock) {
  loop {
    let (res, buf) = driver
      .udp_recv_from(&sock, LocalBufMut::with_cap(MAX_PKT_LEN))
      .await;
    let Ok((n, src)) = res else {
      continue;
    };
    let query = &buf.as_slice()[..n];
    let qtype_off = query.len() - 4 - EDNS_OPT_LEN;
    let qtype = u16::from_be_bytes([query[qtype_off], query[qtype_off + 1]]);
    let ip = if qtype == AddrQType::Aaaa.code() {
      IpAddr::V6(Ipv6Addr::LOCALHOST)
    } else {
      IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let pkt = reply_pkt(query, ip);
    let _ = driver
      .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
      .await;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let (server, nameserver) = bind_udp(&core)?;
  let _server_task = exec.spawn(serve(Rc::clone(&driver), server));

  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(NonZeroU8::new(1).unwrap());
  let resolver = Resolver::new(core.clone(), cfg);

  let listener = open_stream(&core)?;
  core
    .driver()
    .tcp_bind(&listener, SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)))?;
  core.driver().tcp_listen(&listener, 16)?;

  exec.block_on(async {
    let v4_li = resolver.resolve("example.com", AddrQType::A).await?;
    let v6_li = resolver.resolve("example.com", AddrQType::Aaaa).await?;
    println!("A    {v4_li:?}");
    println!("AAAA {v6_li:?}");

    let addr_li = interleave_addr_li(&v6_li, &v4_li, PORT);
    println!("race {addr_li:?}");
    let dial_core = core.clone();
    let sock = race_connect(addr_li, Duration::from_millis(250), move |addr| {
      let core = dial_core.clone();
      async move {
        let unbound =
          core.open_unbound(Domain::from_addr(addr), SockType::Stream, &SockCfg::new())?;
        let sock = unbound.adopt(core.driver())?;
        core.driver().tcp_connect(&sock, addr).await?;
        Ok(sock)
      }
    })
    .await?;
    println!("connected {:?}", core.driver().tcp_peer_addr(&sock)?);
    drop(sock);

    #[cfg(feature = "tcp")]
    {
      let (sock, peer) = connect_happy(&resolver, "example.com", PORT).await?;
      println!("happy {peer:?}");
      drop(sock);
    }
    Ok::<(), Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## Resolution API

`Resolver::resolve` resolves in the order: host table, TTL cache, in-flight coalescing, and UDP query, returning an address list `AddrList` of the requested type (`SmallVec<[IpAddr; 4]>`; the usual one to four addresses do not allocate on the heap). Domain names are uniformly lowercased and stripped of the trailing dot; IP literals are returned directly as themselves.

`Resolver::resolve_one` is a synchronous single-address probe of the same host table: when the name has already been normalized and the table entry maps only one address of the requested family, it directly returns `IpAddr` without constructing a future, making it suitable for callers known to need only one address; otherwise it returns `None`, and `resolve` continues checking the cache and network.

It returns `ResolveFuture`: a single-address host-table hit skips name normalization, stores only a single address, and assembles the return value on first poll; both the table lookup and this assembly are inlined into the caller. A cache or other host-table hit likewise yields the result directly on first poll. Only an actual query incurs boxing and transport overhead, and the network state machine is boxed as a trait object, so the future type no longer carries its concrete type parameter.

`Resolver::resolve_auto` is available when the `tcp` feature is enabled. It first goes through the same UDP path; upon receiving the truncation flag, it automatically switches to a TCP query and writes the complete result into the same cache. Responses that cannot be parsed despite lacking the truncation flag, because the kernel trimmed an oversized datagram to its own buffer, likewise switch to TCP.

`connect_happy` also resolves dual-stack addresses via `Resolver::resolve_auto`, so a truncated UDP response is first completed over TCP before entering the connection race.

`connect_happy_with` is the generic form of the same flow: in addition to the resolver, hostname, and port, it accepts `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, letting the caller decide how to establish the connection; the winner is returned along with its address. `connect_happy` is simply the built-in `dial` that opens and takes over a TCP stream via `NetCore`.

The clock in `Resolver<D, C = SystemClock>` is replaceable. `Resolver::new` uses the system clock and a default cache; `Resolver::with_cache` accepts an `Rc<DnsCache<C>>` with a custom clock, useful for testing or sharing existing results; `core`, `cfg`, and `cache` borrow the network core, configuration, and cache, respectively.

## Codec API

`AddrQType` represents `A`, `AAAA`, or `TXT`. `encode_query` writes a recursive query with EDNS0 OPT into the caller's 1232-byte buffer and returns the length; the hostname is encoded as dotted labels, ignoring a single trailing dot—an empty label, a label exceeding 63 bytes, or a wire-format name exceeding 255 bytes returns `InvalidName`. `decode_reply` validates the transaction ID, response bits, that the sole question name matches the queried host, and compressed pointers, then extracts the truncation flag, response code, answer TTL, RFC 2308 negative-cache TTL, and address records. `decode_txt_li` parses TXT records from the same message.

## Configuration API

`DnsCfg` holds the name server list, host table, per-lookup timeout, and retry rounds. The default timeout is 2 seconds with two retry rounds. The host table is keyed by `HostName`: entries are normalized uniformly at construction time and IP literals are discarded, so query-to-key spelling can no longer mismatch; `HostSlot` stores the entry and its single-address probe. `with_host_map` accepts any key that derefs to `str` and any value convertible to `AddrList`; both `HashMap<String, Vec<IpAddr>>` and the result of `parse_host_file` can be passed in directly.

`parse_resolv_conf` and `parse_host_file` are pure text-parsing functions that do not touch the file system. `load_system_cfg` reads platform files and populates the configuration; missing files fall back to the loopback server and an empty host table.

## Cache API

`DnsCache<C = SystemClock>` stores answers keyed by `QueryKey`. Positive and negative answers share the same LRU and TTL caps: `NXDOMAIN` or empty `NOERROR` responses are cached using the RFC 2308 SOA TTL; messages without an SOA are not cached. `new` uses the system clock, while `with_clock` accepts a custom clock; both call `enable_reclaim` to register a 1 Hz reclaim hook when already inside a core context. The hook holds a weak reference via `hio_exec::WeakReclaim` and does not extend the cache's lifetime; it is deregistered on `Drop`. `insert` writes positive answers with a per-second TTL, `get` reads and refreshes LRU order, and `evict_expired` immediately removes expired entries; `now_ns`, `len`, and `is_empty` are for observability.

## Racing API

`interleave_addr_li` generates a target address list by alternating IPv6 and IPv4.

`race_resolve` resolves both address families in parallel. If `A` arrives first, `AAAA` gets a 50 ms grace period; if `AAAA` arrives first, `A` continues running to preserve the IPv4 fallback list. When the `tcp` feature is enabled, `race_resolve_auto` is also available, automatically falling back to TCP queries on UDP truncation.

`race_connect` initiates connection attempts one at a time at the given interval; the first successful result cancels the remaining tasks.

`connect_happy_with` is available when the `tcp` feature is enabled, composing resolution, address interleaving, and connection racing into a single call where the caller supplies `dial` and the winning connection with its peer address is returned. `connect_happy` is its built-in TCP variant, returning `D::Sock` directly.

## Performance Evaluation Details

${ ./bench/detail.md }
