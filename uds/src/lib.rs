//! Unix domain socket layer for hio.
//!
//! The crate is a thin, dependency-light stack over the path-addressed
//! [`hio_trait::UdsDriver`] contract: [`UnixStream`] connects and exchanges
//! bytes, [`UnixListener`] binds a path and accepts connections, and the split
//! halves let one task read while another writes. No TCP, UDP, DNS, file or
//! synchronization package is pulled in, and no platform conditional
//! compilation appears here, because every backend answers through the same
//! driver trait.
//!
//! Handles are linear. Dropping a stream or listener releases the handle
//! synchronously through the driver on the calling thread, while the explicit
//! `close` methods await the asynchronous completion instead.
//!
//! ```no_run
//! use std::rc::Rc;
//!
//! use hio_net::NetCore;
//! use hio_uds::{UnixListener, UnixStream};
//!
//! # async fn run<D: hio_trait::UdsDriver>(driver: Rc<D>) -> hio_trait::IoResult<()> {
//! let core = NetCore::new(driver);
//! let listener = UnixListener::bind(core.clone(), "/tmp/hio_agent.sock")?;
//! let client = UnixStream::connect(core, "/tmp/hio_agent.sock").await?;
//! let server = listener.accept().await?;
//! drop((client, server));
//! # Ok(())
//! # }
//! ```

mod listener;
mod split;
mod stream;

pub use listener::UnixListener;
pub use split::{OwnedReadHalf, OwnedWriteHalf, ReadHalf, WriteHalf};
pub use stream::UnixStream;
