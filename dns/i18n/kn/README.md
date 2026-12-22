# hio_dns

hio ನ DNS ಪರ್ವ್ಹಿಂಗ್ ಪದರ. ಏಕ-ಕೋರ್ ಅಸಿಂಕ್ರೊನಸ್ ರನ್‌ಟೈಮ್‌ನಲ್ಲಿ ಡೊಮೇನ್ ಹುಡುಕಾಟಗಳನ್ನು ಪೂರ್ಣಗೊಳಿಸುತ್ತದೆ; `getaddrinfo` ಮುಂತಾದ ಸಿಂಕ್ರೊನಸ್ ಬ್ಲಾಕಿಂಗ್ ಕಾಲ್‌ಗಳನ್ನು ಥ್ರೆಡ್ ಪೂಲ್‌ಗೆ ಕಳುಹಿಸುವುದನ್ನು ನಿಲ್ಲಿಸಿದೆ. ಸಾಕೆಟ್‌ಗಳು [hio_net](https://docs.rs/hio_net) ನಿಂದ; ಸಾಗಣೆ-ಸ್ವೀಕರಣೆ ಡ್ರೈವರ್ ಒಪ್ಪಂದ [hio_trait](https://docs.rs/hio_trait) ನಿಂದ.

ನಮೂದ ಪ್ಯಾಕೆಟ್‌ಗಳನ್ನು ಏಕ ನಿರ್ದಿಷ್ಟ ಸ್ಟ್ಯಾಕ್ ಬಫರ್‌ಗೆ ಬರೆಯಲಾಗುತ್ತದೆ, ಪ್ರತಿಕ್ರಿಯೆಯನ್ನು ಮೂಲ ಪ್ಯಾಕೆಟ್ ಮೇಲೆ ವಿಭಜಿಸಲಾಗುತ್ತದೆ; ವಿಭಜಿಸಿದ ಫಲಿತಾಂಶಗಳನ್ನು TTL ಪ್ರಕಾರ ಕೋರ್‌ನಲ್ಲಿ ಕ್ಯಾಶ್ ಮಾಡಲಾಗುತ್ತದೆ, ಒಂದೇ ಹೆಸರಿನ ಸಮಾನಾಂತರ ನಮೂದಗಳು ನೆಟ್‌ವರ್ಕ್ ಪ್ಯಾಕೆಟ್‌ಗಳನ್ನು ಒಮ್ಮೆ ಮಾತ್ರ ಕಳುಹಿಸುತ್ತವೆ. ದ್ವಿ-ಸ್ಟ್ಯಾಕ್ ಡೊಮೇನ್‌ಗಳನ್ನು RFC 8305 ಪ್ರಕಾರ `A` ಮತ್ತು `AAAA` ಅನ್ನು ಸಮಾನಾಂತರವಾಗಿ ವಿಭಜಿಸಲಾಗುತ್ತದೆ, ನಂತರ ಸಮನ್ವಯಿಸಿದ ವಿಳಾಸ ಪಟ್ಟಿ ಮೂಲಕ ಸಂಪರ್ಕ ಸ್ಥಾಪನೆಗೆ ಪಂದ್ಯ ನಡೆಸಲಾಗುತ್ತದೆ.

ನಿರೋಷವಾಗಿ UDP ಮೂಲಕ ಮಾತ್ರ ಕಾರ್ಯನಿರ್ವಹಿಸುತ್ತದೆ. `tcp` ಫೀಚರ್‍ನ್ನು ಸಕ್ರಿಯಗೊಳಿಸಿದ ನಂತರ `resolve_auto`, `connect_happy` ಮತ್ತು `connect_happy_with` ಸೇರಿಕೆಯಾಗುತ್ತವೆ; ಕಡಿತಗೊಳಿಸಿದ ಪ್ರತಿಕ್ರಿಯೆಗಳು ಸ್ವಯಂಚಾಲಿತವಾಗಿ TCP ಪ್ರಶ್ನೆಗಳಾಗಿ ಬದಲಾಗುತ್ತವೆ.

## ಸಾಮರ್ಥ್ಯ ಮೌಲ್ಯಮಾಪನ

${ ./bench.md }

## ಮುಖ್ಯ ಲಕ್ಷಣಗಳು

- ಹೀಪ್‌-ವಿಹೀನ ಒಡೆಕೋಡಿಂಗ್: `encode_query` ಪ್ರಶ್ನೆಯನ್ನು 1232 ಬೈಟ್ ಸ್ಟ್ಯಾಕ್ ಅರೇಗೆ ಬರೆಯುತ್ತದೆ ಮತ್ತು EDNS0 OPT ರೆಕಾರ್ಡ್‌ರೊಂದಿಗೆ 1232 ಬೈಟ್ UDP ಲೋಡ್‌ಪೇಲಿ ಪ್ರಕಟಿಸುತ್ತದೆ; `decode_reply` ಸ್ಥಳದಲ್ಲಿ ಉತ್ತರವನ್ನು ಓದುತ್ತದೆ ಮತ್ತು OPT ಅನ್ನು ನಿರಾಕರಿಸುತ್ತದೆ. ಸಂಪೀಕರಣ ಇಂಧಿಗಳು ಕಠಿಣವಾಗಿ ಹಿಂದಕ್ಕೆ ಜಿಂಪ್‌ಗಳನ್ನು ಮಾತ್ರ ಅನುಮತಿಸುತ್ತವೆ; ಜಿಂಪ್ ಸಂಖ್ಯೆ, ಲಕ್ಷ್ಯ ಮಿತಿಗಳು ಮತ್ತು ಹೆಸರು ಉದ್ದಕ್ಕೆ ಮಿತಿಗಳಿವೆ; ದುಷ್ಕರ್ಮಿ ಲೂಪ್ ಇಂಧಿಗೆ `PointerLoop` ಅಥವಾ `MalformedPkt` ದೊರೆಯುತ್ತದೆ.
- ಸಂಕುಚಿತ TTL ಕ್ಯಾಶ್: ನಿರ್ದಿಷ್ಟ ಮಿತಿಯೊಂದಿಗೆ ದ್ವಿ-ಜಡೆ LRU, ಸ್ಲಾಟ್‌ಗಳನ್ನು ಖಾಲಿ ಲಿಂಕಡ್ ಲಿಸ್ಟ್‌ನಿಂದ ಮರುಬಳಕೆ ಮಾಡಲಾಗುತ್ತದೆ, ಕ್ಯಾಶ್ ಮಿತಿ ತಲುಪಿದ ನಂತರ ಏರಿಕೆಯಾಗುವುದಿಲ್ಲ. ಪ್ರತಿ ಎಂಟ್ರಿ ಸಾಮಾನ್ಯ ಮೇಲ್ಮುಚ್ಚು ಕ್ಷಣವನ್ನು ದಾಖಲಿಸುತ್ತದೆ, 1 Hz ಮುಟ್ಟುಗೋಪುರ ಹುಕ್ ಎಂಟ್ರಿಗಳನ್ನು ತೆಗೆದುಹಾಕುತ್ತದೆ.
- ಚಲಿಸುತ್ತಿರುವ ನಮೂದ ಸಂಯೋಜನೆ: ಒಂದೇ `(ಡೊಮೇನ್, ಪ್ರಕಾರ)` ನ ಸಮಾನಾಂತರ ನಮೂದಗಳು ಒಂದೇ `Notify` ಅನ್ನು ಹಂಚಿಕೊಳ್ಳುತ್ತವೆ, ಮೊದಲ ಕರಾರು ಮಾತ್ರ ನೆಟ್‌ವರ್ಕ್‌ಗೆ ಪ್ರವೇಶಿಸುತ್ತದೆ, ಅನುರೂಪ ಕರಾರುಗಳು ಎಚ್ಚರಗೊಂಡ ನಂತರ ಒಂದೇ ಫಲಿತಾಂಶವನ್ನು ಓದುತ್ತವೆ. ಲೀಡರ್ ರದ್ದುಗೊಂಡಾಗ ಟೈಮ್‌ಔಟ್ ಫಲಿತಾಂಶವನ್ನುಲೂ ಪ್ರಕಟಿಸಲಾಗುತ್ತದೆ, ನಂತರದ ಕರಾರುಗಳು ಶಾಶ್ವತವಾಗಿ ನಿಬ್ಬರಗೊಳ್ಳುವುದಿಲ್ಲ.
- ದ್ವಿ-ಸ್ಟ್ಯಾಕ್ ರೇಸ್: `AAAA` ಮತ್ತು `A` ಎರಡನ್ನೂ ಏಕಸಮಯದಲ್ಲಿ ಕೇಳುತ್ತದೆ. `A` ಮೊದಲು ಯಶಸ್ವಿಯಾದಾಗ `AAAA` ಗೆ 50 ಮಿಲಿಸೆಕೆಂಡ್ ಕುರಿತು-ಹೋಗುವ ಸಮಯ; `AAAA` ಮೊದಲು ಯಶಸ್ವಿಯಾದಾಗ `A` ಹುಡುಕಾಟ ಮುಂದುವರಿಸುತ್ತದೆ, ಏಕೆಂದರೆ ಎಲ್ಲಾ IPv6 ಪ್ರಯತ್ನಗಳು ನಿರಾಶೆಯಾದ ನಂತರ IPv4 ಪಟ್ಟಿ ಮಾತ್ರ ಬ್ಯಾಕ್‌ಫಾಲ್ ಆಗಿ ಉಳಿಯುತ್ತದೆ. ಒಂದು ಕುಟುಂಬ ವಿಫಲ ಅಥವಾ ಖಾಲಿಯಾದಾಗ ಇನ್ನೊಂದು ಕುಟುಂಬ ತನ್ನ ಕ್ವೆರಿ ಟೈಮ್‌ಔಟ್ ವರಹುಡುಕುತ್ತದೆ; ಏಕ-ಕುಟುಂಬ ವಿಫಲತೆಗೆ ಮೊದಲೇ ತೊರೆದುಬಿಡುವುದಿಲ್ಲ. ಸಂಪರ್ಕ ಸ್ಥಾಪನೆಯಲ್ಲಿ IPv6, IPv4 ಕ್ರಮೇಣ ಬದಲಿಸಿ ಜೋಡಿಸಲಾಗುತ್ತದೆ, 250 ಮಿಲಿಸೆಕೆಂಡ್ ಅಂತರದಲ್ಲಿ ಪ್ರಯತ್ನ ಆರಂಭ; ಏಕೈಕ ನಡೆಯುತ್ತಿರುವ ಪ್ರಯತ್ನ ವಿಫಲವಾದಾಗ ತಕ್ಷಣದ ಇನ್ನೊಂದು ವಿಳಾಸ ಆರಂಭಿಸಲಾಗುತ್ತದೆ, ಮೊದಲ ಯಶಸ್ವಿ ಸಂಪರ್ಕ ಎಲ್ಲಾ ಸೋತಿರುವ ಕಾರ್ಯಗಳನ್ನು ರದ್ದುಗೊಳಿಸಿ ಅವುಗಳ ಸಾಕೆಟ್‌ಗಳನ್ನು ಪುನಃಪ್ರಾಪ್ತಿಸುತ್ತದೆ.
- UDP ಮತ್ತು TCP ಎರಡು ಪಥಗಳು: ಸಾಮಾನ್ಯ ಉತ್ತರ UDP ಮೂಲಕ; ಡಿಎನ್ಎಸ್ ಸರ್ವರ್ ಸಾಕೆಟ್ ಮತ್ತು ಸ್ವೀಕರಣೆ ಬಫರ್ ಸರ್ವರ್‌‌ನಂತೆ ಪುನಃಬಳಕೆಯಾಗುತ್ತದೆ; `tcp` ಫೀಚರ್ ಸಕ್ರಿಯಗೊಳಿಸಿ ಮತ್ತು ಡ್ರೈವರ್ `TcpDriver` ಅನುಷ್ಠಾನಿಸಿದಾಗ, ಛಿನ್ನ ಛಾಪ್ ಇರುವ ಉತ್ತರ ಸ್ವಯಂಚಾಲಿತವಾಗಿ ಎರಡು-ಬೈಟ್ ಉದ್ದ-ಪೂರ್ವಾಚಾರದ TCP ಕ್ವೆರಿಗೆ ಬದಲಾಗುತ್ತದೆ.
- ಸಿಸ್ಟಮ್ ಕಾನ್ಫಿಗರೇಶನ್: `load_system_cfg` Unix ನಲ್ಲಿ `/etc/resolv.conf` ಮತ್ತು `/etc/hosts` ಓದುತ್ತದೆ; Windows ನಲ್ಲಿ `%SystemRoot%\System32\drivers\etc\hosts` ಓದುತ್ತದೆ ಮತ್ತು ಯಾವಾಗಲೂ `localhost` ನ ಲೂಪ್‌ಬ್ಯಾಕ್ ವಿಳಾಸವನ್ನು ಸೇರಿಸುತ್ತದೆ. ಫೈಲ್ ಇಲ್ಲದಿದ್ದಾಗ `127.0.0.1:53` ಮತ್ತು ಖಾಲಿ ಹೋಸ್ಟ್ ಪಟ್ಟಿಗೆ ಉಳಿಗಟ್ಟುತ್ತದೆ; ಸ್ಯಾಂಡ್‌ಬಾಕ್ಸ್ ಮತ್ತು Miri ಪರಿಸರಗಳಲ್ಲಿ ನಡವಳಿಕೆ ಒಂದೇ ಇರುತ್ತದೆ.

## ಫೈಲ್ ಜೋಡಣೆ

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` ಮತ್ತು ಕ್ಕಂಪ್ರೆಷನ್ ಪಾಯಿಂಟರ್ ರಕ್ಷಣೆ.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` ಮತ್ತು `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU ಸ್ಲಾಟ್ ಟೇಬಲ್ ಮತ್ತು ಚಲಿಸುತ್ತಿರುವ ನಮೂದ ಸಂಯೋಜನೆ.
- `src/resolver/`: `Resolver` — ಹೋಸ್ಟ್ ಪಟ್ಟಿ, ಕ್ಯಾಶ್, UDP ಕ್ವೆರಿ ಮತ್ತು TCP ಬ್ಯಾಕ್‌ಫಾಲ್‌ಗೆ ಜವಾಬ್ದಾರ; `mod.rs` ಸಾಮಾನ್ಯ ಸ್ಥಿತಿ ಮತ್ತು ಏಕ-ಕ್ವೆರಿ ಪ್ರವೇಶದ್ವಾರವನ್ನು ಹಂಚಿಕೊಳ್ಳುತ್ತದೆ, `future.rs` ಪ್ರಸಿದ್ಧ ಅಥವಾ ಅನಿಶ್ಚಿತ ಫಲಿತಾಂಶ ಪ್ರಕಾರ, `udp.rs` ಮತ್ತು `tcp.rs` ಎರಡು ಸಾಗಣೆ ಪಥಗಳು.
- `src/eyeball.rs`: ವಿಳಾಸ ಸಮನ್ವಯ, ದ್ವಿ-ಸ್ಟ್ಯಾಕ್ ರಿಸಲ್ಯೂಶನ್ ರೇಸಿಂಗ್ ಮತ್ತು ಸಂಪರ್ಕ ರೇಸಿಂಗ್.
- `examples/dns_resolve.rs`: ಪೂರ್ಣ ರಿಸಲ್ಯೂಶನ್, ವಿಳಾಸ ಸಮನ್ವಯ ಮತ್ತು ರೇಸಿಂಗ್ ಪ್ರದರ್ಶನ.

## ಬಳಕೆ ಮತ್ತು ಇಂಟರ್‌ಫೇಸ್

ನೀಚ್ಚಿನ ಪೂರ್ಣ ರನ್-ಹಿಸಬಹುದಾದ ಉದಾಹರಣೆ `examples/dns_resolve.rs` ಗೆ ಸಹಾಯಕ:

```rust
//! ಒಂದು ದ್ವಿ-ಸ್ಟ್ಯಾಕ್ ಡೊಮೇನ್‌ನನ್ನು ಪರ್ವ್ಹ್ ಮಾಡಿ ಪಡೆದ ವಿಳಾಸಗಳಿಗೆ ರೇಸ್ ಆರಂಭಿಸುತ್ತದೆ.
//!
//! ಕಾರ್ಯಸೂಚಿ ನಿರ್ಣಯಕ ಸ್ಮೃತಿ ಬ್ಯಾಕೆಂಡ್‌ನಲ್ಲಿ ಚಲಿಸುತ್ತದೆ: ಒಂದು ಟಾಸ್ಕ್ ಡಿಎನ್ಎಸ್ ಸರ್ವರ್‌‌ನಾಗಿ ಸೇವೆ ಸಲ್ಲಿಸುತ್ತದೆ, ಪರ್ವ್ಹರ್ ಸಿಮುಲೇಟೆಡ್
//! ನೆಟ್‌ವರ್ಕ್ ಮೂಲಕ ನೈಜ ಡೇಟಾಗ್ರಾಮ್‌ಗಳನ್ನು ಕಳುಹಿಸಿ ಸ್ವೀಕರಿಸುತ್ತದೆ, ಎಕ್ಸಿಕ್ಯೂಟರ್ ಸಿಮುಲೇಟೆಡ್ ಕ್ಲಾಕ್ ಅನ್ನು ಮುಂದೆ ಸಾಗಿಸುತ್ತದೆ. ಆದ್ದರಿಂದ ಪ್ರತಿ ಪ್ಲಾಟ್‌ಫಾರ್ಮ್‌ನಲ್ಲೂ
//! ಮುದ್ರಿಸುವ ವಿಳಾಸ ಕ್ರಮ ಒಂದೇ ಇರುತ್ತದೆ.
//!
//! `--features tcp` ಸಕ್ರಿಯಗೊಳಿಸಿದ ನಂತರ, ಉದಾಹರಣೆ [`hio_dns::connect_happy`] ಮೂಲಕ ಪರ್ವ್ಹ್
//! ಮತ್ತು ಸಂಪರ್ಕ ಮಾಡುತ್ತದೆ: ಮೊದಲು TCP ಮೂಲಕ ಛಿನ್ನ UDP ಉತ್ತರಗಳನ್ನು ಮರುಪ್ರಯತ್ನಿಸಿ, ಅದೇ ಸಂಪರ್ಕ-ರೇಸ್ ಅನ್ವಯಿಸುತ್ತದೆ.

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

/// ಉದಾಹರಣೆ ಸಂಪರ್ಕದ ಪೋರ್ಟ್.
const PORT: u16 = 8080;
/// ಉದಾಹರಣೆ ಸರ್ವರ್ ಪ್ರತಿ ಉತ್ತರಕ್ಕೆ ಸಿದ್ಧಪಡಿಸುವ TTL.
const TTL: u32 = 60;

/// ಒಂದು ಅಬೌಂಡೆಡ್ ಸ್ಟ್ರೀಮಿಂಗ್ ಸಾಕೆಟ್‌‌ನನ್ನು ತೆರೆದು ತಾಳೆಗೊಳ್ಳಿಸುತ್ತದೆ.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// ಲೂಪ್‌ಬ್ಯಾಕ್ ಪ್ರತ್ಯೇಕ ಪೋರ್ಟ್‌‌ನಲ್ಲಿ ಡೇಟಾಗ್ರಾಮ್ ಸಾಕೆಟ್ ಬೌಂಡ್ ಮಾಡುತ್ತದೆ.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// ಉತ್ತರ ಛಾಪ್ ಪದವನ್ನು ರಚಿಸುತ್ತದೆ, ಆಯ್ಕೆಯಾಗಿ ಛಿನ್ನ ಛಾಪ್ ಹಾಕುತ್ತದೆ.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` ನ ಪ್ರಶ್ನೆಯನ್ನು ಮರುಹೊಳೆ, ಒಂದು ಲೂಪ್‌ಬ್ಯಾಕ್ ವಿಳಾಸ ಉತ್ತರದೊಂದಿಗೆ.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // ಕ್ವೆರಿ ಕೊನೆಯ EDNS0 OPT ಉತ್ತರದಲ್ಲಿ ಮರುಹೊಳೆಯುವುದಿಲ್ಲ.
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

/// `A` ಗೆ `127.0.0.1`, `AAAA` ಗೆ `::1` ಉತ್ತರಿಸುತ್ತದೆ, ಲೂಪ್ ಎಸೆದಾಗವರೆಗೆ.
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

## ರಿಸಲ್ಯೂಶನ್ ಇಂಟರ್‌ಫೇಸ್

`Resolver::resolve` ಹೋಸ್ಟ್ ಪಟ್ಟಿ, TTL ಕ್ಯಾಶ್, ನಡೆಯುತ್ತಿರುವ ಮರ್ಜ್, UDP ಕ್ವೆರಿ ಎಂಬ ಕ್ರಮದಲ್ಲಿ ಮೌಲ್ಯ ಪಡೆಯುತ್ತದೆ; ಕೇಳಿದ ಪ್ರಕಾರದ ವಿಳಾಸ ಪಟ್ಟಿ `AddrList` (`SmallVec<[IpAddr; 4]>`, ಸಾಮಾನ್ಯ ಒಂದು-ನಾಲ್ಕು ವಿಳಾಸಗಳು ಹೀಪ್‌‌ನಲ್ಲಿ ಅಲೆಯುವುದಿಲ್ಲ) ಮರುಪಡೆಯುತ್ತದೆ. ಡೊಮೇನ್‌ಗಳನ್ನು ಕೆಳಬ್ಯಾಟ್‌ಗೆ ಪರಿವರ್ತಿಸಿ ಕೊನೆಯ ಬಿಂದುವನ್ನು ತೆರದುಬಿಡಲಾಗುತ್ತದೆ; IP ಲಿಟೆರಲ್‌ಗಳು ತಮ್ಮನ್ನೇ ಮರುಪಡೆಯುತ್ತವೆ.

`Resolver::resolve_one` ಅದೇ ಹೋಸ್ಟ್ ಪಟ್ಟಿಯ ಸಿಂಕ್ರೊನಸ್ ಏಕ-ವಿಳಾಸ ಪ್ರೋಬ್: ಹೆಸರು ವರ್ಮಾಲೀಕರಣಗೊಳಿಸಿದಾಗ ಮತ್ತು ಪಟ್ಟಿಯ ಐಟಂ ಒಂದೇ ಕೇಳಿದ ಕುಟುಂಬದ ವಿಳಾಸಕ್ಕೆ ಮಾತ್ರ ಮ್ಯಾಪ್ ಆದಾಗ ನೇರ `IpAddr` ಮರುಪಡೆಯುತ್ತದೆ, ಫ್ಯೂಚರ್ ರಚಿಸುವುದಿಲ್ಲ; ಒಂದು ವಿಳಾಸ ಸಾಕು ಎಂದು ತಿಳಿದಿರುವ ಕಾಲ್ಯರ್‌ಗಳಿಗೆ ಸೂಕ್ತ; ಇತರ ಸಂದರ್ಭಗಳಲ್ಲಿ `None` ಮರುಪಡೆಯುತ್ತದೆ, `resolve` ಕ್ಯಾಶ್ ಮತ್ತು ನೆಟ್‌ವರ್ಕ್‌ನಲ್ಲಿ ಮುಂದುವರಿಸುತ್ತದೆ.

ಇದು `ResolveFuture` ಮರುಪಡೆಯುತ್ತದೆ: ಏಕ-ವಿಳಾಸ ಹೋಸ್ಟ್ ಪಟ್ಟಿ ಹಿಟ್ ಆದಾಗ ಹೆಸರು ವರ್ಮಾಲೀಕರಣ ಬಿಟ್ಟುಬಿಟ್ಟು, ಏಕಾಂಗಿ ವಿಳಾಸವನ್ನು ಸಂಗ್ರಹಿಸಿ ಮೊದಲ ಪೋಲ್‌ನಲ್ಲಿ ರಚಿಸಿ ಮರುಪಡೆಯುತ್ತದೆ, ಲೂಕ್‌ಪ್ ಮತ್ತು ಈ ರಚನೆ ಕಾಲ್ಯರ್‌ಗೆ ಇನ್‌ಲೈನ್ ಆಗುತ್ತದೆ; ಕ್ಯಾಶ್ ಅಥವಾ ಇತರ ಹೋಸ್ಟ್ ಪಟ್ಟಿ ಹಿಟ್ ಮುಂದೆಯೂ ಮೊದಲ ಪೋಲ್‌ನಲ್ಲಿ ನೇರ ಫಲಿತಾಂಶ ನೀಡುತ್ತದೆ; ನಿಜವಾದ ಕ್ವೆರಿ ಆರಂಭಿಸಿದಾಗ ಮಾತ್ರ ಬಾಕ್ಸ್‌ಅಪ್ ಮತ್ತು ಸಾಗಣೆ ವೆಚ್ಚ, ಮತ್ತು ನೆಟ್‌ವರ್ಕ್ ಸ್ಟೇಟ್‌ಮಶೀನ್ ಟ್ರೇಟ್ ಆಬ್ಜೆಕ್ಟ್‌‌ನಲ್ಲಿ ಬಾಕ್ಸ್ ಆಗುತ್ತದೆ, ಭವಿಷ್ಯದ ಪ್ರಕಾರಗಳು ಅದರ ನಿರ್ದಿಷ್ಟ ಟೈಟ್ ಪ್ಯಾರಾಮೀಟರ್‌ಗಳನ್ನು ಅನ್ವಯಿಸುವುದಿಲ್ಲ.

`Resolver::resolve_auto` `tcp` ಫೀಚರ್ ಸಕ್ರಿಯವಾದಾಗ ಲಭ್ಯ. ಮೊದಲು ಅದೇ UDP ಪಥವನ್ನು ತೆರದು, ಛಿನ್ನ ಛಾಪ್ ಸ್ವೀಕರಿಸಿದ ನಂತರ ಸ್ವಯಂಚಾಲಿತವಾಗಿ TCP ಕ್ವೆರಿಗೆ ಬದಲಾಯಿಸಿ, ಪೂರ್ಣ ಫಲಿತಾಂಶವನ್ನು ಅದೇ ಕ್ಯಾಶ್‌ಗೆ ಬರೆಯುತ್ತದೆ; ಕರ್ನಲ್ ಅತಿ-ಉದ್ದ ಡೇಟಾಗ್ರಾಮ್‌ಗಳನ್ನು ತನ್ನ ಬಫರ್‌ಗೆ ಕಡಿತಗೊಳಿಸಿ, ಛಿನ್ನ ಛಾಪ್ ಇಲ್ಲದಿದ್ದರೂ ಪರ್ವ್ಹ್ ಮಾಡಲಾಗದ ಉತ್ತರಗಳು, ಅದೇ ರೀತಿ TCP ಗೆ ಹೋಗುತ್ತವೆ.

`connect_happy` ತಾನೂ `Resolver::resolve_auto` ಮೂಲಕ ದ್ವಿ-ಸ್ಟ್ಯಾಕ್ ವಿಳಾಸಗಳನ್ನು ವಿಭಜಿಸುವುದರಿಂದ, ಕಟ್-ಆಫ್ UDP ಪ್ರತಿಕ್ರಿಯೆಗಳ ಮೊದಲು TCP ಮೂಲಕ ಪೂರ್ಣಗೊಳಿಸಲಾಗುತ್ತದೆ, ನಂತರ ಸಂಪರ್ಕ ರೇಸಿಂಗ್‌ಗೆ ಪ್ರವೇಶಿಸುತ್ತದೆ.

`connect_happy_with` ಒಂದೇ ಪ್ರಕ್ರಿಯೆಯ ಸಾಮಾನ್ಯ ರೂಪ: ರಿಸೋಲ್ವರ್, ಡೊಮೇನ್ ಮತ್ತು ಪೋರ್ಟ್‌ಗೆ ಜೊತೆಗೆ, `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` ಅನ್ನು ಸ್ವೀಕರಿಸುತ್ತದೆ; ಸಂಬಂಧವನ್ನು ಹೇಗೆ ಸ್ಥಾಪಿಸಬೇಕು ಎಂಬುದನ್ನು ಕರೆಯುವ ಪಕ್ಷದವು ನಿರ್ಧರಿಸುತ್ತದೆ, ಗೆಲುವಿನವು ಅದರ ವಿಳಾಸದೊಂದಿಗೆ ಹಿಂತರುಗಿಸಲಾಗುತ್ತದೆ. `connect_happy` `NetCore` ಮೂಲಕ TCP ಸ್ಟ್ರೀಮ್‌ನ್ನು ತೆರೆದು ನಿಯಂತ್ರಿಸುವ ಅಂತರ್ಮಾಜಿ `dial` ಮಾತ್ರ.

`Resolver<D, C = SystemClock>` ಮುಟ್ಟಿಗೆ ಗಡಿಯಾರವನ್ನು ಬದಲಾಯಿಸಬಹುದು. `Resolver::new` ವ್ಯವಸ್ಥೆ ಗಡಿಯಾರ ಮತ್ತು ನಿರೋಷ ಕ್ಯಾಶ್ ಬಳಸುತ್ತದೆ; `Resolver::with_cache` ಕಸ್ಟಮ್ ಗಡಿಯಾರವುಳ್ಳ `Rc<DnsCache<C>>` ಅನ್ನು ಸ್ವೀಕರಿಸುತ್ತದೆ, ಪರೀಕ್ಷೆಗೆ ಅಥವಾ ಇತ್ತಿಹೆಗಲು ಫಲಿತಾಂಶಗಳ ಹಂಚಿಕೆಗೆ ಬಳಕೆ; `core`, `cfg` ಮತ್ತು `cache` ಅನುಕ್ರಮವಾಗಿ ನೆಟ್ವರ್ಕ್ ಕೋರ್, ವಿನ್ಯಾಸ ಮತ್ತು ಕ್ಯಾಶ್ ಅನ್ನು ಬಳಕೆಗೆ ಪಡೆಯುತ್ತವೆ.

## ಎಂಕೋಡ್/ಡೀಕೋಡ್ ಇಂಟರ್‌ಫೇಸ್

`QType` `A`, `AAAA` ಅಥವಾ `TXT` ಅನ್ನು ಪ್ರತಿನಿಧಿಸುತ್ತದೆ. `encode_query` ಕಾಲ್ಯರ್‌ನ 1232 ಬೈಟ್ ಅರೇ‌ನಲ್ಲಿ EDNS0 OPT ಇರುವ ರೆಕರ್ಸಿವ್ ಕ್ವೆರಿಯನ್ನು ಬರೆದು ಉದ್ದವನ್ನು ಮರುಪಡೆಯುತ್ತದೆ; `decode_reply` ಟ್ರಾನ್ಸಾಕ್ಷನ್ ಸಂಖ್ಯೆ, ಉತ್ತರ ಬಿಟ್ ಮತ್ತು ಸಂಪೀಕರಣ ಇಂಧೆಗಳನ್ನು ಪರಿಶೀಲಿಸಿ, ಛಿನ್ನ ಛಾಪ್, ಕನಿಷ್ಠ TTL ಮತ್ತು ವಿಳಾಸ ರೆಕಾರ್ಡ್‌ಗಳನ್ನು ಹೊರತೆಗೆಯುತ್ತದೆ. `decode_txt_li` ಅದೇ ಪ್ಯಾಕೆಟ್‌‌ನ TXT ರೆಕಾರ್ಡ್‌ಗಳನ್ನು ಪರ್ವ್ಹ್ ಮಾಡುತ್ತದೆ.

## ಸೆಟಪ್ ಇಂಟರ್‌ಫೇಸ್

`DnsCfg` ನಾಮ್ ಸರ್ವರ್ ಪಟ್ಟಿ, ಹೋಸ್ಟ್ ಟೇಬಲ್, ಏಕಪ್ರಯತ್ನ ಟೈಮ್‌ೌಟ್ ಮತ್ತು ಪುನರ್ಪ್ರಯತ್ನ ಪುರಳಿಗಳನ್ನು ಹಿಡಿದಿಡುತ್ತದೆ. ಡೀಫಾಲ್ಟ್ ಟೈಮ್‌ೌಟ್ 2 ಸೆಕೆಂಡ್, ಪುನರ್ಪ್ರಯತ್ನ ಎರಡು ಪುರಳಿ. `with_host_map` ಗೆ `AddrList` ಆಗಿ ಪರಿವರ್ತಿಸಬಹುದಾದ ಯಾವುದೇ ಮೌಲ್ಯವನ್ನು ಅನುಮೋದಿಸುತ್ತದೆ; `HashMap<String, Vec<IpAddr>>` ಮತ್ತು `parse_host_file` ಫಲಿತಾಂಶವನ್ನು ನೇರವಾಗಿ ಪರಿಚುಕಿಸಬಹುದು.

`parse_resolv_conf` ಮತ್ತು `parse_host_file` ಶುದ್ಧ ಟೆಕ್ಸ್ಟ್ ಪಾರ್ಸಿಂಗ್ ಫಂಕ್ಷನ್‌ಗಳು, ಫೈಲ್ ಸಿಸ್ಟಮ್‌ಗೆ ಪ್ರವೇಶಿಸುವುದಿಲ್ಲ. `load_system_cfg` ಪ್ಲಾಟ್‌ಫಾರ್ಮ್ ಫೈಲ್‌ಗಳನ್ನು ಓದುಕೆರಡು ಸೆಟಪ್‌ಗೆ ತುಂಬುತ್ತದೆ; ಫೈಲ್ ಇಲ್ಲದಾಗ ಲೂಪ್‌ಬ್ಯಾಕ್ ಸರ್ವರ್ ಮತ್ತು ಖಾಲಿ ಹೋಸ್ಟ್ ಟೇಬಲ್ ಉಳಿಯುತ್ತದೆ.

## ಕ್ಯಾಶ್ ಇಂಟರ್‌ಫೇಸ್

`DnsCache<C = SystemClock>` `QueryKey` ಅನ್ನು ಕೀವಾಗಿ ವಿಳಾಸ ಪಟ್ಟಿಗಳನ್ನು ಸಂಗ್ರಹಿಸುತ್ತದೆ. `new` ವ್ಯವಸ್ಥೆ ಗಡಿಯಾರ ಬಳಸುತ್ತದೆ, `with_clock` ಕಸ್ಟಮ್ ಗಡಿಯಾರವನ್ನು ಸ್ವೀಕರಿಸುತ್ತದೆ; ಎರಡೂ ಕೋರ್ ಸಂದರ್ಭಕ್ಕೆ ಪ್ರವೇಶಿಸಿದ ನಂತರ `enable_reclaim` ಅನ್ನು ಕರೆದು 1 Hz ಪುನರ್ಪ್ರಾಪ್ತಿ ಹುಕ್‌ನನ್ನು ನೋಂದಾಯಿಸುತ್ತವೆ. ಹುಕ್ `hio_exec::WeakReclaim` ಮೂಲಕ ದುರ್ಬಲ ಉಲ್ಲೇಖವನ್ನು ಹೊಂದಿರುತ್ತದೆ, ಕ್ಯಾಶ್ ಬಾಳಿಕೆಯನ್ನು ವಿಸ್ತರಿಸುವುದಿಲ್ಲ, `Drop` ನೋಂದಣಿ ರದ್ದುಗೊಳಿಸುತ್ತದೆ. `insert` ಸೆಕೆಂಡ್-ದರ್ಜೆ TTL ಅಂದಾಜು ಬರೆಯುತ್ತದೆ, `get` ಓದು ಮಾಡಿ LRU ಕ್ರಮವನ್ನು ನವೀಕರಿಸುತ್ತದೆ, `evict_expired` ದುಶ್ಕಾಲ ಆಯಿತು ಒತ್ತುಗಳನ್ನು ತಕ್ಷಣ ತೆರವುಗೊಳಿಸುತ್ತದೆ; `now_ns`, `len` ಮತ್ತು `is_empty` ಗಮನಕ್ಕೆ ಬಳಸಲಾಗುತ್ತದೆ.

## ರೇಸಿಂಗ್ ಇಂಟರ್‌ಫೇಸ್

`interleave_addr_li` IPv6, IPv4 ಪರ್ಯಾಯವಾಗಿ ಲಕ್ಷ್ಯ ವಿಳಾಸ ಪಟ್ಟಿಯನ್ನು ಉತ್ಪಾದಿಸುತ್ತದೆ.

`race_resolve` ಎರಡು ಉಳುಮೆ ಕುಲಗಳನ್ನು ಸಮಾಂತರವಾಗಿ ಪರಿಹರಿಸುತ್ತದೆ. `A` ಮೊದಲು ಬಂದಾಗ `AAAA` ಗೆ 50 ಮಿಲ್ಲಿಸೆಕೆಂಡ್ ಪಿಚ್-ಅಪ್ ಸಮಯ ಸಿಗುತ್ತದೆ; `AAAA` ಮೊದಲು ಬಂದಾಗ `A` ಓಡಿಕೊಂಡಿರುತ್ತದೆ, IPv4 ಬ್ಯಾಕ್‌ಫಾಲ್ ಪಟ್ಟಿಯನ್ನು ಕಾಯ್ದಿರುತ್ತದೆ. `tcp` ಫೀಚರ್ ಸಕ್ರಿಯಗೊಳಿಸಿದ ನಂತರ `race_resolve_auto` ಕೂಡ ಲಭ್ಯವಿದೆ, UDP ಟ್ರಂಕೇಶನ್ ಸಂದರ್ಭದಲ್ಲಿ ಆಟೋಮ್ಯಾಟಿಕ್ ಆಗಿ TCP ಕ್ವೆರಿಗೆ ಬ್ಯಾಕ್ ಆಗುತ್ತದೆ.

`race_connect` ನಿರ್ದಿಷ್ಟ ಅಂತರದಲ್ಲಿ ಪ್ರತಿ ಸಂಪರ್ಕ ಪ್ರಯತ್ನವನ್ನು ಕ್ರಮದಿಂದ ಪ್ರಾರಂಭಿಸುತ್ತದೆ, ಮೊದಲ ಯಶಸ್ವಿ ಫಲಿತಾಂಶದ ನಂತರ ಉಳಿದ ಟಾಸ್ಕ್‌ಗಳನ್ನು ರದ್ದುಗೊಳಿಸುತ್ತದೆ.

`connect_happy_with` `tcp` ಫೀಚರ್‍ನ್ನು ಸಕ್ರಿಯಗೊಳಿಸಿದಾಗ ಲಭ್ಯವಿದೆ; ವಿಶ್ಲೇಷಣೆ, ವಿಳಾಸ ಪರ್ಯಾಯ ಮತ್ತು ಸಂಬಂಧ ವೇಗ ಪಂದ್ಯವನ್ನು ಒಂದೇ ಕರೆಯಾಗಿ ಸಂಯೋಜಿಸುತ್ತದೆ, ಕರೆಯುವ ಪಕ್ಷದವು `dial` ಒದಗಿಸುತ್ತಾನೆ, ಗೆಲುವಿನ ಸಂಬಂಧ ಮತ್ತು ದೂರದ ವಿಳಾಸವನ್ನು ಹಿಂತರುಗಿಸುತ್ತದೆ. `connect_happy` ಅದರ ಅಂತರ್ಮಾಜಿ TCP ರೂಪವಾಗಿದೆ, ನೇರವಾಗಿ `D::Sock` ಅನ್ನು ಹಿಂತರುಗಿಸುತ್ತದೆ.

## ಸಾಮರ್ಥ್ಯ ಮೌಲ್ಯಮಾಪನ ವಿವರ

${ ./bench/detail.md }
