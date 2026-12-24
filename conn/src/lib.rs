//! Protocol-agnostic per-core framed connection, TLS, idle dehydration pool,
//! and core-server driver for `hio`.

#![forbid(unsafe_code)]

mod buf;
mod dial;
mod error;
mod framed;
mod idle;
mod listener;
mod mesh;
mod overlay;
mod picker;
mod server;
mod shutdown;
mod stream;
mod tls;

pub use self::{
  buf::RecvBuf,
  dial::{Endpoint, connect_tcp, connect_tcp_with_picker, connect_uds, dial},
  error::{Error, Result},
  framed::{
    DEFAULT_FLUSH_THRESHOLD, DEFAULT_MAX_FRAME, DEFAULT_READ_CHUNK, FRAME_HEAD_MAX, Frame,
    FrameCfg, FrameCodec, FrameHead, FramedStream, IdleFramed, LenPacket, decode_be_u32,
  },
  idle::{
    IDLE_SLOT_META_BYTE, IdleConnPool, IdleParkReq, IdleResume, IdleSession, IdleSlot,
    IdleSlotHandle, IdleSlotObserver, IdleSweep, IdleTake, IdleWake, ResumedConn,
  },
  listener::{ListenerCfg, NetListener},
  mesh::CoreInbox,
  overlay::{DehydratedOverlay, OverlayReader, OverlayWriter},
  picker::{DialContext, DialOutcome, NoopSourcePicker, SourceIpPickerSpi},
  server::{
    CancelMsg, CoreCfg, CoreHook, CoreServer, CoreStat, HandshakeOutcome, IdleSweepWaker,
    InlineFlush, InlineOutcome, ProtocolServer, RunOutcome, classify_flush,
  },
  shutdown::Shutdown,
  stream::{IdleTls, IdleTlsMode, IdleTransport, IoStream, ManagedFrameRead, NetConn, RawConn},
  tls::{TlsAcceptorSlot, TlsMode, TlsSource, TlsSourceTable, table_from},
};
