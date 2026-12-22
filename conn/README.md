# hio_conn

Protocol-agnostic per-core connection stack for `hio`:

- `FramedStream` and `RecvBuf`: pooled framing with managed zero-copy receive windows and vectored flush.
- `NetListener`, `IoStream`, `NetConn`, and `dial`: TCP / Unix domain socket / TLS connection setup and SNI/ALPN tracking.
- `TlsAcceptorSlot`, `TlsSource`, and `TlsSourceTable`: single-core certificate hot-reload and dynamic SNI routing.
- `IdleConnPool`, `IdleSession`, `OverlayWriter`, and `OverlayReader`: three-tier connection dehydration (`Tier 0` active -> `Tier 1` slot -> `Tier 2A` `PageArena` compact overlays) with hashed timing wheel and inline fast path.
- `CoreServer`, `ProtocolServer`, and `CoreHook`: static-dispatch per-core server loop with handshake admission bounds, inline idle serving, and graceful shutdown drain.
