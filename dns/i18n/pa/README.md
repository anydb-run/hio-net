# hio_dns

hio ਦਾ DNS ਰਿਜ਼ੋਲਵਸ਼ਨ ਲੇਅਰ। ਇਹ ਸਿੰਗਲ-ਕੋਰ ਅਸਿੰਕ੍ਰੋਨਸ ਰਨਟਾਈਮ ਵਿੱਚ ਡੋਮੇਨ ਨਾਮ ਖੋਜ ਪੂਰੀ ਕਰਦਾ ਹੈ, ਅਤੇ ਹੁਣ `getaddrinfo` ਵਰਗੇ ਸਿੰਕ੍ਰੋਨਸ ਬਲਾਕਿੰਗ ਕਾਲ ਥ੍ਰੈਡ ਪੂਲ ਵਿੱਚ ਸੌਂਪੇ ਨਹੀਂ ਜਾਂਦੇ। ਸਾਕੇਟ [hio_net](https://docs.rs/hio_net) ਤੋਂ ਆਉਂਦੇ ਹਨ, ਅਤੇ ਆਇਨਪੁੱਟ-ਡ੍ਰਾਈਵਰ ਕੰਟਰੈਕਟ [hio_trait](https://docs.rs/hio_trait) ਤੋਂ।

ਪੁੱਛਗਿੱਛ ਮੇਸੇਜ਼ ਨੂੰ ਨਿਰਧਾਰਿਤ ਸਟੈਕ ਬਫ਼ਰ ਵਿੱਚ ਲਿਖਿਆ ਜਾਂਦਾ ਹੈ, ਜਵਾਬ ਉਸੇ ਮੇਸੇਜ਼ ਉੱਤੇ ਡੀਕੋਡ ਕੀਤਾ ਜਾਂਦਾ ਹੈ; ਡੀਕੋਡਿੰਗ ਨਤੀਜੇ TTL ਅਨੁਸਾਰ ਕੋਰ-ਅੰਦਰ ਕੈਸ਼ ਕੀਤੇ ਜਾਂਦੇ ਹਨ, ਇਸੇ ਨਾਮ ਦੀਆਂ ਸਮਾਂਤਰ ਪੁੱਛਗਿੱਛਾਂ ਵਿੱਚ ਸਿਰਫ਼ ਇੱਕ ਨੈੱਟਵਰਕ ਮੇਸੇਜ਼ ਭੇਜਿਆ ਜਾਂਦਾ ਹੈ। ਡੁਆਲ-ਸਟੈਕ ਡੋਮੇਨ RFC 8305 ਅਨੁਸਾਰ `A` ਅਤੇ `AAAA` ਦੀਆਂ ਪੁੱਛਗਿੱਛਾਂ ਸਮਾਂਤਰ ਢੰਗ ਨਾਲ ਕੀਤੀਆਂ ਜਾਂਦੀਆਂ ਹਨ, ਫਿਰ ਬਦਲ-ਬਦਲ ਆਡਰੈਸ ਲਿਸਟ ਨਾਲ ਕਨੈਕਸ਼ਨ ਦੀ ਦੌੜ ਚਲਾਈ ਜਾਂਦੀ ਹੈ।

ਡਿਫ਼ੌਲਟ 'ਚ ਸਿਰਫ਼ UDP ਹੀ ਚੱਲਦਾ ਹੈ। `tcp` ਫ਼ੀਚਰ ਚਾਲੂ ਕਰਨ ਤੋਂ ਬਾਅਦ `resolve_auto`, `connect_happy` ਤੇ `connect_happy_with` ਜੁੜਦੇ ਹਨ, ਕੱਟੇ ਹੋਏ ਜਵਾਬ ਆਪਣੇ-ਆਪ TCP ਕੁਛੇਰੀ 'ਚ ਬਦਲ ਜਾਂਦੇ ਹਨ।

## ਪ੍ਰਦਰਸ਼ਨ ਮੁਲਾਂਕਣ

${ ./bench.md }

## ਮੁੱਖ ਵਿਸ਼ੇਸ਼ਤਾਵਾਂ

- ਹੀਪ-ਮੁਕਤ ਜੋੜ ਦੇ ਕੋਡਿੰਗ-ਡੀਕੋਡਿੰਗ: `encode_query` ਸਵਾਲ ਨੂੰ 1232 ਬਾਈਟ ਸਟੈਕ ਐਰੇ ਵਿੱਚ ਲਿਖਦਾ ਹੈ, ਅਤੇ EDNS0 OPT ਰਿਕਾਰਡ ਨਾਲ 1232 ਬਾਈਟ UDP ਪੇਲੋਡ ਦਾ ਐਲਾਨ ਸ਼ਾਮਲ ਕਰਦਾ ਹੈ; `decode_reply` ਆਪਣੀ ਜਗ੍ਹਾ 'ਤੇ ਜਵਾਬ ਪੜ੍ਹਦਾ ਹੈ ਅਤੇ OPT ਛੱਡ ਦਿੰਦਾ ਹੈ। ਕੰਪਰੈਸ਼ਨ ਪੋਂਟਰਾਂ ਦੀ ਸਿਰਫ਼ ਕੱਠੀ ਪਿੱਛੇ-ਵੱਲ ਕੁਦਣਾ ਇਜਾਜ਼ਤ ਹੈ, ਕੁਦਣਾਂ ਦੀ ਗਿਣਤੀ, ਟੀਚਾ ਹੱਦਾਂ ਅਤੇ ਨਾਮ ਦੀ ਲੰਬਾਈ ਦੀਆਂ ਸੀਮਾਵਾਂ ਹਨ, ਦੁਰਦਾਗ ਪੂਲ ਪੋਂਟਰ `PointerLoop` ਜਾਂ `MalformedPkt` ਮਿਲਦੇ ਹਨ।
- ਕੰਪੈਕਟ TTL ਕੈਸ਼: ਨਿਰਧਾਰਿਤ ਸੀਮਾ ਵਾਲੀ ਡੁਐਲ-ਲਿੰਕ LRU, ਸਲਾਟ ਫ੍ਰੀ ਲਿਸਟ ਤੋਂ ਦੁਬਾਰਾ ਵਰਤੇ ਜਾਂਦੇ ਹਨ, ਕੈਸ਼ ਸੀਮਾ ਤੱਕ ਪਹੁੰਚਣ ਤੋਂ ਬਾਅਦ ਵਾਧਾ ਨਹੀਂ ਹੁੰਦਾ। ਹਰ ਐਂਟਰੀ ਮੁੱਲ-ਵਿਆਜਾ ਅਵਸਾਦ ਸਮਾਂ ਰਿਕਾਰਡ ਕਰਦੀ ਹੈ, 1 Hz ਰੀਕਲੈਮ ਹੁੱਕ ਪੁਰਾਣੇ ਐਂਟਰੀਆਂ ਸਾਫ਼ ਕਰਦਾ ਹੈ।
- ਚੱਲਦੀਆਂ ਪੁੱਛਗਿੱਛਾਂ ਦਾ ਮਿਲਾਨ: ਇੱਕੋ `(ਡੋਮੇਨ, ਕਿਸਮ)` ਦੀਆਂ ਸਮਾਂਤਰ ਪੁੱਛਗਿੱਛਾਂ ਇੱਕ `Notify` ਸਾਂਝਾ ਕਰਦੀਆਂ ਹਨ, ਸਿਰਫ਼ ਪਹਿਲਾ ਕਾਲਰ ਨੈੱਟਵਰਕ ਦੀ ਸੇਵਾ ਕਰਦਾ ਹੈ, ਬਾਕੀ ਕਾਲਰ ਜਾਗਣ ਉੱਤੇ ਉਸੇ ਨਤੀਜੇ ਨੂੰ ਪੜ੍ਹਦੇ ਹਨ। ਲੀਡਰ ਰੱਦ ਕੀਤਾ ਜਾਣ ਉੱਤੇ ਵੀ ਟਾਈਮਆਊਟ ਨਤੀਜਾ ਪ੍ਰਕਾਸ਼ਿਤ ਕੀਤਾ ਜਾਂਦਾ ਹੈ, ਬਾਅਦ ਵਿੱਚ ਆਉਣ ਵਾਲੇ ਹਮੇਸ਼ਾ ਲਈ ਟੰਗੇ ਨਹੀਂ ਰਹਿੰਦੇ।
- ਡੁਏਲ-ਸਟੈਕ ਰੇਸਿੰਗ: ਇਕੋ ਸਮੇਂ `AAAA` ਅਤੇ `A` ਦੋਵੇਂ ਖੋਜੀਆਂ। `A` ਪਹਿਲਾਂ ਸਫਲ ਹੋਵੇ ਤਾਂ `AAAA` ਨੂੰ 50 ਮਿਲੀਸਿਕੰਟ ਭੱਜਣ-ਸਮਾਂ ਮਿਲਦਾ ਹੈ; `AAAA` ਪਹਿਲਾਂ ਸਫਲ ਹੋਵੇ ਤਾਂ `A` ਖੋਜੀ ਜਾਰੀ ਰੱਖਦੀ ਹੈ, ਕਿਉਂਕਿ ਸਾਰੇ IPv6 ਕੋਸ਼ਿਸ਼ਾਂ ਫੇਲ੍ਹ ਹੋਣ ਤੋਂ ਬਾਅਦ ਸਿਰਫ਼ IPv4 ਸੂਚੀ ਫਾਲਬੈਕ ਲਈ ਉਪਲਬਧ ਹੁੰਦੀ ਹੈ। ਇੱਕ ਪਰਿਵਾਰ ਫੇਲ੍ਹ ਜਾਂ ਖਾਲੀ ਹੋਵੇ ਤਾਂ ਦੂਜਾ ਪਰਿਵਾਰ ਆਪਣੀ ਖੋਜੀ ਟਾਈਮਆਊਟ ਤੱਕ ਉਡਾਈ ਰਹਿੰਦੀ ਹੈ, ਇੱਕ ਪਰਿਵਾਰ ਦੇ ਫੇਲ੍ਹ ਹੋਣ ਕਾਰਨ ਜਲਦ ਛੱਡੀ ਨਹੀਂ ਜਾਂਦੀ। ਜੋੜਣ ਵੇਲੇ IPv6, IPv4 ਬਦਲ-ਬਦਲ ਕੇ ਤਰਤੀਬ, 250 ਮਿਲੀਸਿਕੰਟ ਅੰਤਰਾਲ ਨਾਲ ਕੋਸ਼ਿਸ਼ਾਂ ਸ਼ੁਰੂ; ਇਕਾਈ ਚਾਲੂ ਕੋਸ਼ਿਸ਼ ਫੇਲ੍ਹ ਹੋਵੇ ਤਾਂ ਤੁਰੰਤ ਅਗਲਾ ਪਤਾ ਸ਼ੁਰੂ ਕੀਤਾ ਜਾਂਦਾ ਹੈ, ਪਹਿਲੀ ਸਫਲ ਜੋੜਤੀ ਸਾਰੀਆਂ ਹਾਰੀਆਂ ਟਾਸਕਾਂ ਨੂੰ ਰੱਦ ਕਰਦੀ ਹੈ ਅਤੇ ਉਨ੍ਹਾਂ ਦੇ ਸਾਕੇਟ ਵਾਪਸ ਲੈਂਦੀ ਹੈ।
- UDP ਅਤੇ TCP ਦੋ ਰਾਹ: ਮਾਮੂਲੀ ਜਵਾਬ UDP ਰਾਹੀਂ, ਨਾਮ-ਸਰਵਰ ਸਾਕੇਟ ਅਤੇ ਪ੍ਰਾਪਤੀ ਬੱਫਰ ਸਰਵਰ ਅਨੁਸਾਰ ਵੱਖ ਕਰਕੇ ਰਹਿੰਦੇ ਹਨ; `tcp` ਫੀਚਰ ਚਾਲੂ ਹੋਣ ਅਤੇ ਡ੍ਰਾਈਵਰ `TcpDriver` ਕਰਨ 'ਤੇ, ਕਟੇ-ਦਰਸ਼ਾਣਕ ਨਾਲ ਜਵਾਬ ਆਪਣੇ-ਆਪ ਦੋ ਬਾਈਟ ਲੰਬਾਈ-ਪਹਿਲੇ TCP ਖੋਜੀ ਵਿੱਚ ਬਦਲ ਜਾਂਦੇ ਹਨ।
- ਸਿਸਟਮ ਸੈਟਿੰਗ: `load_system_cfg` Unix 'ਤੇ `/etc/resolv.conf` ਅਤੇ `/etc/hosts` ਪੜ੍ਹਦਾ ਹੈ; Windows 'ਤੇ `%SystemRoot%\System32\drivers\etc\hosts` ਪੜ੍ਹਦਾ ਹੈ, ਅਤੇ ਹਮੇਸ਼ਾ `localhost` ਦਾ ਲੂਪਬੈਕ ਪਤਾ ਸ਼ਾਮਲ ਕਰਦਾ ਹੈ। ਫਾਈਲ ਘੱਟ ਹੋਣ 'ਤੇ `127.0.0.1:53` ਅਤੇ ਖਾਲੀ ਹੋਸਟ ਸੂਚੀ 'ਤੇ ਫਾਲਬੈਕ, ਸੈਂਡਬੋਕਸ ਅਤੇ Miri ਮਾਹੌਲ ਵਿੱਚ ਵਿਹਾਰ ਇਕਸਾਰ ਰਹਿੰਦਾ ਹੈ।

## ਫਾਈਲ ਵਿਹਾ

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` ਅਤੇ ਕੰਪ੍ਰੈਸ਼ਡ ਪਾਇੰਟਰ ਸੁਰੱਖਿਆ।
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` ਅਤੇ `load_system_cfg`।
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU ਸਲਾਟ ਟੇਬਲ ਅਤੇ ਚੱਲਦੀਆਂ ਪੁੱਛਗਿੱਛਾਂ ਦਾ ਮਿਲਾਨ।
- `src/resolver/`: `Resolver`, ਹੋਸਟ ਸੂਚੀ, ਕੈਸ਼, UDP ਖੋਜੀ ਅਤੇ TCP ਫਾਲਬੈਕ ਲਈ ਜ਼ਿੰਮੇਵਾਰ; `mod.rs` ਸਾਂਝਾ ਹਾਲਤ ਅਤੇ ਇੱਕ ਖੋਜੀ ਐਂਟਰੀ, `future.rs` ਤਿਆਰ ਜਾਂ ਪੈਂਡਿੰਗ ਰਿਟਰਨ ਤਰ੍ਹਾਂ, `udp.rs` ਅਤੇ `tcp.rs` ਕ੍ਰਮਵਾਰ ਦੋ ਟ੍ਰਾਂਸਪੋਰਟ ਰਾਹ।
- `src/eyeball.rs`: ਆਡਰੈਸ ਇੰਟਰਲੀਵਿੰਗ, ਡੁਆਲ-ਸਟੈਕ ਰਿਜ਼ੋਲਿਊਸ਼ਨ ਰੇਸਿੰਗ ਅਤੇ ਕਨੈਕਸ਼ਨ ਰੇਸਿੰਗ।
- `examples/dns_resolve.rs`: ਪੂਰਾ ਪ੍ਰਦਰਸ਼ਨ - ਰਿਜ਼ੋਲਿਊਸ਼ਨ, ਆਡਰੈਸ ਇੰਟਰਲੀਵਿੰਗ ਅਤੇ ਰੇਸਿੰਗ।

## ਵਰਤੋਂ ਅਤੇ ਇੰਟਰਫੇਸ

ਹੇਠ ਲਿਖਿਆ ਪੂਰਾ ਚੱਲਾਉਣ ਯੋਗ ਉਦਾਹਰਣ `examples/dns_resolve.rs` ਨਾਲ ਮੇਲ ਖਾਂਦਾ ਹੈ:

```rust
//! ਇੱਕ ਡੁਏਲ-ਸਟੈਕ ਡੋਮੇਨ ਨਾਮ ਰਿਜ਼ੋਲਵ ਕਰੋ ਅਤੇ ਮਿਲੇ ਪਤੇ 'ਤੇ ਰੇਸਿੰਗ ਸ਼ੁਰੂ ਕਰੋ।
//!
//! ਪ੍ਰੋਗਰਮ ਨਿਸ਼ਚਿਤ ਯਾਦਾਂ-ਬੈਕਐਂਡ 'ਤੇ ਚਲਦਾ ਹੈ: ਇੱਕ ਟਾਸਕ ਨਾਮ-ਸਰਵਰ ਦੇ ਰੂਪ ਵਿੱਚ ਕੰਮ ਕਰਦਾ ਹੈ, ਰਿਜ਼ੋਲਵਰ ਮਾਨਤਾ
//! ਨੇਟਵਰਕ ਰਾਹੀਂ ਅਸਲ ਡੇਟਾਗ੍ਰਾਮ ਭੇਜ-ਪਾਉਂਦਾ ਹੈ, ਇਜ਼ੈਕਿਊਟਰ ਮਾਨਤਾ ਕਲਾਕ ਨੂੰ ਅੱਗੇ ਵਧਾਉਂਦਾ ਹੈ। ਇਸ ਲਈ ਛਾਪੇ ਪਤੇ ਦੀ ਕ੍ਰਮ ਦਿਕਤਰੀ
//! ਪਲੇਟਫਾਰਮ 'ਤੇ ਇਕਸਾਰ ਰਹਿੰਦੀ ਹੈ।
//!
//! `--features tcp` ਚਾਲੂ ਕਰਨ 'ਤੇ, ਉਦਾਹਰਨ [`hio_dns::connect_happy`] ਰਾਹੀਂ ਰਿਜ਼ੋਲਵ
//! ਅਤੇ ਜੋੜ ਵੀ ਕਰਦਾ ਹੈ: ਇਹ ਪਹਿਲਾਂ TCP ਰਾਹੀਂ ਕਟੇ UDP ਜਵਾਬ ਦੁਬਾਰਾ ਕੋਸ਼ਿਸ਼ ਕਰਦਾ ਹੈ, ਫਿਰ ਉਹੀ ਜੋੜ-ਰੇਸਿੰਗ ਲਾਗੂ ਕਰਦਾ ਹੈ।

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  rc::Rc,
  time::Duration,
};

use hio_buf::{LocalBuf, LocalBufMut};
#[cfg(feature = "tcp")]
use hio_dns::connect_happy;
use hio_dns::{
  DnsCfg, EDNS_OPT_LEN, MAX_PKT_LEN, QType, Resolver, interleave_addr_li, race_connect,
};
use hio_exec::Executor;
use hio_mock::{MockDriver, MockSock};
use hio_net::{NetCore, SockOpt};
use hio_trait::{Domain, DriverCfg, IoResult, SockType, TcpDriver, UdpDriver};

/// ਉਦਾਹਰਨ ਜੋੜਤੀ ਦਾ ਪੋਰਟ।
const PORT: u16 = 8080;
/// ਉਦਾਹਰਨ ਸਰਵਰ ਵੱਲੋਂ ਮਿਲੇ ਹਰ ਜਵਾਬ ਦਾ TTL।
const TTL: u32 = 60;

/// ਇੱਕ ਅਜੋੜ ਸਟ੍ਰੀਮ ਸਾਕੇਟ ਖੋਲ੍ਹੋ ਅਤੇ ਹੱਥ ਵਿੱਚ ਲਓ।
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// ਲੂਪਬੈਕ ਟਿੰਪੋਰਰੀ ਪੋਰਟ 'ਤੇ ਇੱਕ ਡੇਟਾਗ੍ਰਾਮ ਸਾਕੇਟ ਬਾਈਂਡ ਕਰੋ।
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// ਜਵਾਬ ਫਲੈਗ ਵਰਡ ਬਣਾਓ, ਚਾਹੇ ਤਾਂ ਕਟ-ਫਲੈਗ ਸੈੱਟ ਕਰੋ।
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` ਦਾ ਸਵਾਲ ਪਹਿਲਾਂ ਦੇ ਆਪਣੇ ਲੂਪਬੈਕ ਪਤੇ ਜਵਾਬ ਨਾਲ ਪੇਸ਼ ਕਰੋ।
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // ਖੋਜੀ ਦੇ ਅੰਤ ਵਿੱਚ EDNS0 OPT ਜਵਾਬ ਵਿੱਚ ਪਹਿਲਾਂ ਨਹੀਂ ਦਿੱਤਾ ਜਾਂਦਾ।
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

/// `A` ਦਾ ਜਵਾਬ `127.0.0.1`, `AAAA` ਦਾ ਜਵਾਬ `::1`, ਜਦ ਤੱਕ ਲੂਪ ਛੱਡਾ ਨਾ ਜਾਵੇ।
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
    let ip = if qtype == QType::Aaaa.code() {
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
    .with_attempt_cnt(1);
  let resolver = Resolver::new(core.clone(), cfg);

  let listener = open_stream(&core)?;
  core
    .driver()
    .tcp_bind(&listener, SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)))?;
  core.driver().tcp_listen(&listener, 16)?;

  exec.block_on(async {
    let v4_li = resolver.resolve("example.com", QType::A).await?;
    let v6_li = resolver.resolve("example.com", QType::Aaaa).await?;
    println!("A    {v4_li:?}");
    println!("AAAA {v6_li:?}");

    let addr_li = interleave_addr_li(&v6_li, &v4_li, PORT);
    println!("race {addr_li:?}");
    let dial_core = core.clone();
    let sock = race_connect(addr_li, Duration::from_millis(250), move |addr| {
      let core = dial_core.clone();
      async move {
        let unbound =
          core.open_unbound(Domain::from_addr(addr), SockType::Stream, &SockOpt::new())?;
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

## ਰਿਜ਼ੋਲਿਊਸ਼ਨ ਇੰਟਰਫੇਸ

`Resolver::resolve` ਹੋਸਟ ਸੂਚੀ, TTL ਕੈਸ਼, ਚਾਲੂ-ਐਨਕ ਕੱਢਣ, UDP ਖੋਜੀ ਦੇ ਕ੍ਰਮ ਵਿੱਚ ਮੁੱਲ ਲੈਂਦਾ ਹੈ, ਆਵੇਗ ਤਰ੍ਹਾਂ ਦਾ ਪਤੇ ਸੂਚੀ `AddrList` (`SmallVec<[IpAddr; 4]>`, ਮਾਮੂਲੀ ਇੱਕ ਤੋਂ ਚਾਰ ਪਤੇ ਹੀਪ 'ਤੇ ਨਹੀਂ ਜਾਂਦੇ) ਮੋੜਦਾ ਹੈ। ਡੋਮੇਨ ਨਾਮ ਇਕਸਾਰ ਛੋਟੇ ਅਕਸਰਾਂ ਵਿੱਚ ਬਦਲੇ ਜਾਂਦੇ ਹਨ ਅਤੇ ਅੰਤ ਦਾ ਬਿੰਦੂ ਹਟਾਇਆ ਜਾਂਦਾ ਹੈ; IP ਲਿਟਰਲ ਸਿੱਧਾ ਆਪਣੇ ਨੂੰ ਮੋੜਦੇ ਹਨ।

`Resolver::resolve_one` ਉਹੀ ਹੋਸਟ ਸੂਚੀ ਦਾ ਸਿੰਕ੍ਰੋਨਸ ਇਕ-ਪਤੇ ਪ੍ਰੋਬ ਹੈ: ਨਾਮ ਪਹਿਲਾਂ ਨੋਰਮਲਾਇਜ਼ਡ ਹੋਇਆ ਹੋਵੇ, ਅਤੇ ਐਂਟਰੀ ਆਵੇਗ ਪਰਿਵਾਰ ਦਾ ਸਿਰਫ਼ ਇੱਕ ਪਤਾ ਮੈਪ ਕਰਦੀ ਹੋਵੇ ਤਾਂ ਸਿੱਧਾ `IpAddr` ਮੋੜਦੀ ਹੈ, ਫਿਊਚਰ ਨਹੀਂ ਬਣਾਉਂਦੀ, ਅਜਿਹੇ ਕਾਲਰ ਲਈ ਢੁਕਵਾਂ ਜਿਨ੍ਹਾਂ ਨੂੰ ਪਹਿਲਾਂ ਹੀ ਪਤਾ ਹੈ ਕਿ ਉਨ੍ਹਾਂ ਨੂੰ ਸਿਰਫ਼ ਇੱਕ ਪਤਾ ਚਾਹੀਦਾ ਹੈ; ਬਾਕੀ ਹਾਲਾਤਾਂ ਵਿੱਚ `None` ਮੋੜਦੀ ਹੈ, `resolve` ਕੈਸ਼ ਅਤੇ ਨੇਟਵਰਕ ਖੋਜ ਜਾਰੀ ਰੱਖਦਾ ਹੈ।

ਇਹ `ResolveFuture` ਮੋੜਦੀ ਹੈ: ਇਕ-ਪਤੇ ਹੋਸਟ ਸੂਚੀ ਮਿਲਣ 'ਤੇ ਨਾਮ-ਨੋਰਮਲਾਈਜ਼ੇਸ਼ਨ ਛੱਡ ਦਿੱਤੀ ਜਾਂਦੀ ਹੈ, ਸਿਰਫ਼ ਇੱਕ ਪਤਾ ਸੰਭਾਲਿਆ ਜਾਂਦਾ ਹੈ ਅਤੇ ਪਹਿਲੀ ਪੋਲਿੰਗ 'ਤੇ ਜੋੜ ਕੇ ਮੋੜਿਆ ਜਾਂਦਾ ਹੈ, ਖੋਜ ਅਤੇ ਇਹ ਜੋੜ ਦੋਵੇਂ ਕਾਲਰ ਵਿੱਚ ਇਨਲਾਈਨ ਹਨ; ਕੈਸ਼ ਜਾਂ ਹੋਰ ਹੋਸਟ ਸੂਚੀ ਮਿਲਣ 'ਤੇ ਵੀ ਪਹਿਲੀ ਪੋਲਿੰਗ 'ਤੇ ਸਿੱਧਾ ਨਤੀਜਾ ਮਿਲਦਾ ਹੈ; ਸਿਰਫ਼ ਅਸਲ ਖੋਜੀ ਸ਼ੁਰੂ ਹੋਣ 'ਤੇ ਬੌਕਸਿੰਗ ਅਤੇ ਟ੍ਰਾਂਸਮਿਸ਼ਨ ਖਰਚਾ ਪੈਂਦਾ ਹੈ, ਅਤੇ ਨੇਟਵਰਕ ਸਟੇਟ ਮਸ਼ੀਨ trait object ਵਜੋਂ ਬੌਕਸ ਕੀਤੀ ਜਾਂਦੀ ਹੈ, ਫਿਊਚਰ ਤਰ੍ਹਾਂ ਹੁਣ ਉਸ ਦਾ ਖ਼ਾਸ ਤਰ੍ਹਾਂ-ਪੈਰਾਮੀਟਰ ਨਹੀਂ ਰੱਖਦੀ।

`Resolver::resolve_auto` `tcp` ਫੀਚਰ ਚਾਲੂ ਹੋਣ 'ਤੇ ਉਪਲਬਧ ਹੈ। ਇਹ ਪਹਿਲਾਂ ਉਹੀ UDP ਰਾਹ ਲੈਂਦੀ ਹੈ, ਕਟ-ਦਰਸ਼ਾਣਕ ਮਿਲਣ 'ਤੇ ਆਪਣੇ-ਆਪ TCP ਖੋਜੀ 'ਤੇ ਬਦਲ ਜਾਂਦੀ ਹੈ, ਅਤੇ ਪੂਰਾ ਨਤੀਜਾ ਉਸੇ ਕੈਸ਼ ਵਿੱਚ ਲਿਖਦੀ ਹੈ; ਕਰਨਲ ਵੱਡੇ ਡੇਟਾਗ੍ਰਾਮ ਨੂੰ ਆਪਣੇ ਬੱਫਰ ਤੱਕ ਕਟਣ ਕਾਰਨ ਕਟ-ਦਰਸ਼ਾਣਕ ਬਿਨਾਂ ਵੀ ਜੋੜ ਨਹੀਂ ਹੋਣ ਵਾਲੇ ਜਵਾਬ, ਉਹ ਵੀ TCP 'ਤੇ ਬਦਲੇ ਜਾਂਦੇ ਹਨ।

`connect_happy` ਵੀ `Resolver::resolve_auto` ਰਾਹੀਂ ਡੁਆਲ-ਸਟੈਕ ਆਡਰੈਸ ਰਿਜ਼ੋਲਵ ਕਰਦਾ ਹੈ, ਇਸ ਲਈ ਟ੍ਰੰਕੇਟੇਡ UDP ਜਵਾਬ ਪਹਿਲਾਂ TCP ਰਾਹੀਂ ਪੂਰੇ ਹੁੰਦੇ ਹਨ, ਫਿਰ ਕਨੈਕਸ਼ਨ ਰੇਸਿੰਗ ਵਿੱਚ ਪ੍ਰਵੇਸ਼ ਕਰਦੇ ਹਨ।

`connect_happy_with` ਉਸੇ ਪ੍ਰਕਿਰਿਆ ਦਾ ਸਮੱਗਰੀ ਰੂਪ ਹੈ: ਰਿਜ਼ੋਲਵਰ, ਡੋਮੇਨ ਨਾਂ ਤੇ ਪੋਰਟ ਦੇ ਇਲਾਵਾ, ਇਹ `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` ਵੀ ਲੈਂਦੀ ਹੈ, ਕਾਲਰ ਆਪ ਫੈਸਲਾ ਕਰਦਾ ਹੈ ਕਿ ਕਨੈਕਸ਼ਨ ਕਿਵੇਂ ਬਣਾਇਆ ਜਾਵੇ, ਜਿੱਤਿਆਰ ਨੂੰ ਉਸਦੇ ਪਤੇ ਦੇ ਸਾਥ ਮੋਟਾਇਆ ਜਾਂਦਾ ਹੈ। `connect_happy` ਸਿਰਫ਼ `NetCore` ਨਾਲ TCP ਸਟ੍ਰੀਮ ਖੋਲ੍ਹਣ ਤੇ ਹੱਥ ਜੋੜਨ ਦਾ ਬੁਇਲਟ-ਇਨ `dial` ਹੈ।

`Resolver<D, C = SystemClock>` ਦਾ ਕਲਾਕ ਬਦਲਿਆ ਜਾ ਸਕਦਾ ਹੈ। `Resolver::new` ਸਿਸਟਮ ਕਲਾਕ ਤੇ ਡਿਫ਼ੌਲਟ ਕੈਸ਼ ਵਰਤਦਾ ਹੈ; `Resolver::with_cache` ਕਸਤਮ ਕਲਾਕ ਵਾਲਾ `Rc<DnsCache<C>>` ਲੈਂਦਾ ਹੈ, ਟੈਸਟਿੰਗ ਜਾਂ ਮੌਜੂਦਾ ਨਤੀਜਿਆਂ ਦੀ ਸਾਂਝ ਲਈ ਆਸਾਨ; `core`, `cfg` ਤੇ `cache` ਕ੍ਰਮਵਾਰ ਨੈੱਟਵਰਕ ਕੋਅ, ਕਨਫ਼ਿਗ ਤੇ ਕੈਸ਼ ਦੀ ਉਧਾਰ ਲੈਂਦੇ ਹਨ।

## ਐਨਕੋਡਿੰਗ-ਡੀਕੋਡਿੰਗ ਇੰਟਰਫੇਸ

`QType` `A`, `AAAA` ਜਾਂ `TXT` ਦਰਸਾਉਂਦੀ ਹੈ। `encode_query` ਕਾਲਰ ਦੇ 1232 ਬਾਈਟ ਐਰੇ ਵਿੱਚ EDNS0 OPT ਨਾਲ ਇੱਕ ਰਿਕੁਰਸਿਵ ਖੋਜੀ ਲਿਖਦੀ ਹੈ ਅਤੇ ਲੰਬਾਈ ਮੋੜਦੀ ਹੈ; `decode_reply` ਟ੍ਰੈਕਸ਼ਨ ਨੰਬਰ, ਜਵਾਬ ਬਿੱਟ ਅਤੇ ਕੰਪਰੈਸ਼ਨ ਪੋਂਟਰ ਚੈੱਕ ਕਰਦੀ ਹੈ, ਕਟ-ਫਲੈਗ, ਘੱਟੋ-ਘੱਟ TTL ਅਤੇ ਪਤੇ ਰਿਕਾਰਡ ਕੱਢਦੀ ਹੈ। `decode_txt_li` ਉਸੇ ਪੈਕਟ ਵਿੱਚ TXT ਰਿਕਾਰਡ ਪਰਕਸ ਕਰਦੀ ਹੈ।

## ਕੰਫਿਗ ਇੰਟਰਫੇਸ

`DnsCfg` ਨੇਮ ਸਰਵਰਾਂ ਦੀ ਸੂਚੀ, ਹੋਸਟ ਟੇਬਲ, ਇੱਕ-ਵਾਰੀ ਟਾਈਮਆਉਟ ਅਤੇ ਰੀਟਰਾਈ ਰਾਊਂਡਾਂ ਦੀ ਗਿਣਤੀ ਸੰਭਾਲਦਾ ਹੈ। ਡੀਫੌਲਟ ਟਾਈਮਆਉਟ 2 ਸਕਿੰਟ ਹੈ, ਦੋ ਰਾਊਂਡ ਰੀਟਰਾਈ। `with_host_map` ਕਿਸੇ ਵੀ ਮੁੱਲ ਨੂੰ `AddrList` ਵਿੱਚ ਬਦਲ ਸਕਦਾ ਹੈ, `HashMap<String, Vec<IpAddr>>` ਅਤੇ `parse_host_file` ਦਾ ਨਤੀਜਾ ਸਿੱਧਾ ਪਾਸ ਕੀਤਾ ਜਾ ਸਕਦਾ ਹੈ।

`parse_resolv_conf` ਅਤੇ `parse_host_file` ਸ਼ੁੱਧ ਟੈਕਸਟ ਪਾਰਸਿੰਗ ਫੰਕਸ਼ਨ ਹਨ, ਫ਼ਾਈਲ ਸਿਸਟਮ ਨੂੰ ਸਪਰਸ਼ ਨਹੀਂ ਕਰਦੇ। `load_system_cfg` ਪਲੈਟਫਾਰਮ ਫ਼ਾਈਲਾਂ ਪੜ੍ਹਕੇ ਕੰਫਿਗ ਭਰਦਾ ਹੈ; ਫ਼ਾਈਲ ਦੀ ਘਾਟ ਸਮੇਂ ਲੂਪਬੈਕ ਸਰਵਰ ਅਤੇ ਖਾਲੀ ਹੋਸਟ ਟੇਬਲ ਰਹਿੰਦਾ ਹੈ।

## ਕੈਸ਼ ਇੰਟਰਫੇਸ

`DnsCache<C = SystemClock>` `QueryKey` ਨੂੰ ਕੋਰ ਵਜੋਂ ਰੱਖ ਕੇ ਪਤੇਆਂ ਦੀ ਲਿਸਟ ਸੰਭਾਲਦਾ ਹੈ। `new` ਸਿਸਟਮ ਕਲਾਕ ਵਰਤਦਾ ਹੈ, `with_clock` ਕਸਤਮ ਕਲਾਕ ਲੈਂਦਾ ਹੈ; ਦੋਵੇਂ ਜਦੋਂ ਕੋਅ ਕੰਟੈਕਸਟ ਵਿੱਚ ਹੁੰਦੇ ਹਨ, `enable_reclaim` ਕਾਹਲ ਕਰਕੇ 1 Hz ਰੀਕਲਮ ਹੁੱਕ ਦਾਜ਼ਟਰ ਕਰਦੇ ਹਨ। ਹੁੱਕ `hio_exec::WeakReclaim` ਰਾਹੀਂ ਡੁੱਬੀ ਰਿਫ਼ਰੈਂਸ ਰੱਖਦਾ ਹੈ, ਕੈਸ਼ ਦੀ ਉਮਰ ਨਹੀਂ ਵਧਾਉਂਦਾ, `Drop` 'ਤੇ ਅਭ-ਦਾਜ਼ਟਰ ਹੁੰਦਾ ਹੈ। `insert` ਸੈਕੰਡ-ਸਤਹ TTL ਨਾਲ ਲਿਖਦਾ ਹੈ, `get` ਪੜ੍ਹਦਾ ਤੇ LRU ਕ੍ਰਮ ਤਾਜ਼ਾ ਕਰਦਾ ਹੈ, `evict_expired` ਤੁਰੰਤ ਗੁਜ਼ਰੇ ਐਂਟਰੀ ਸਾਫ਼ ਕਰਦਾ ਹੈ; `now_ns`, `len` ਤੇ `is_empty` ਨਿਰੀਖਣ ਲਈ ਹਨ।

## ਰੇਸਿੰਗ ਇੰਟਰਫੇਸ

`interleave_addr_li` IPv6, IPv4 ਬਦਲ-ਬਦਲ ਕ੍ਰਮ ਵਿੱਚ ਟਾਰਗਟ ਆਡਰੈਸ ਲਿਸਟ ਬਣਾਉਂਦਾ ਹੈ।

`race_resolve` ਦੋ ਪਰਿਵਾਰਾਂ ਦੇ ਪਤਿਆਂ ਨੂੰ ਸਮਾਨਾਤਮਕ ਤੌਰ 'ਤੇ ਪੜ੍ਹਦਾ ਹੈ। ਜਦੋਂ `A` ਪਹਿਲਾਂ ਪਹੁੰਚਦਾ ਹੈ, ਤਾਂ `AAAA` ਨੂੰ 50 ਮਿਲੀਸਕਿੰਟ ਦਾ ਪਿੱਛਾ-ਫੜਨ ਦਾ ਸਮਾਂ ਮਿਲਦਾ ਹੈ; ਜਦੋਂ `AAAA` ਪਹਿਲਾਂ ਪਹੁੰਚਦਾ ਹੈ, ਤਾਂ `A` ਜਾਰੀ ਰਹਿੰਦਾ ਹੈ, IPv4 ਫਾਲਬੈਕ ਸੂਚੀ ਰੱਖੀ ਜਾਂਦੀ ਹੈ। `tcp` ਫੀਚਰ ਚਾਲੂ ਕਰਨ ਤੋਂ ਬਾਅਦ `race_resolve_auto` ਵੀ ਉਪਲਬਧ ਹੁੰਦਾ ਹੈ, ਜੋ UDP ਟਰੰਕੇਸ਼ਨ 'ਤੇ ਆਪਣੇ-ਆਪ TCP ਕੁਆਰੀ ਵਿੱਚ ਵਾਪਸ ਜਾਂਦਾ ਹੈ।

`race_connect` ਦਿੱਤੇ ਅੰਤਰਾਲ ਉੱਤੇ ਇੱਕ-ਇੱਕ ਕਰਕੇ ਕਨੈਕਸ਼ਨ ਪ੍ਰਯੋਗ ਚਲਾਉਂਦਾ ਹੈ, ਪਹਿਲੀ ਕਾਮਯਾਬੀ ਮੋੜੀ ਜਾਣ ਉੱਤੇ ਬਾਕੀ ਟਾਸਕ ਰੱਦ ਕੀਤੇ ਜਾਂਦੇ ਹਨ।

`connect_happy_with` `tcp` ਫ਼ੀਚਰ ਚਾਲੂ ਹੋਣ 'ਤੇ ਉਪਲਬਧ ਹੈ, ਰਿਜ਼ੋਲਵਿੰਗ, ਪਤੇ-ਇੰਟਰਲੀਵਿੰਗ ਤੇ ਕਨੈਕਸ਼ਨ-ਰੇਸ ਨੂੰ ਇੱਕ ਕਾਲ ਵਿੱਚ ਮੇਲਦੀ ਹੈ, ਕਾਲਰ `dial` ਪ੍ਰਦਾਨ ਕਰਦਾ ਹੈ, ਜਿੱਤਿਆਰ ਕਨੈਕਸ਼ਨ ਤੇ ਵਿਰੋਧੀ ਪਾਸੇ ਦਾ ਪਤਾ ਮੋਟਾਇਆ ਜਾਂਦਾ ਹੈ। `connect_happy` ਇਸਦਾ ਬੁਇਲਟ-ਇਨ TCP ਵਰਜ਼ਨ ਹੈ, ਜੋ ਸਿੱਧਾ `D::Sock` ਮੋਟਾਉਂਦੀ ਹੈ।

## ਪ੍ਰਦਰਸ਼ਨ ਮੁਲਾਂਕਣ ਵੇਰਵਾ

${ ./bench/detail.md }
