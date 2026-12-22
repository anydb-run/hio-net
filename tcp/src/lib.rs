//! TCP socket and stream layer for hio.
//!
//! One flat API is exported at the crate root: the stream and listener entry
//! points, the linear socket builder, and the borrowed and owned split halves.
//! The only public module is the feature-gated `idle` batch watch: it parks and
//! unparks idle connections and serves short bursts inline through `try_recv`,
//! `try_send`, and `rearm`; enabling the `idle` feature turns on
//! `hio_trait/idle`. Every other module stays private so the internal split
//! between listener, socket, stream and halves can change without breaking a
//! caller.

mod error;
#[cfg(feature = "idle")]
pub mod idle;
mod listener;
mod sock;
mod split;
mod stream;

pub use error::TcpError;
pub use listener::TcpListener;
pub use sock::{BoundTcpSock, TcpSock};
pub use split::{OwnedReadHalf, OwnedWriteHalf, ReadHalf, WriteHalf};
pub use stream::{RawSockParts, TcpStream};
