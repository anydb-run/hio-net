//! Shared network socket base for hio.
//!
//! The crate compiles under `#![no_std]` with `alloc`: address parsing,
//! buffer pools and the linear socket handle name no standard-library type.
//! The `std` feature, on by default, only adds the conversion from [`NetError`]
//! to the standard IO error; the error variants do not change with it.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

mod addr;
mod error;
mod pool;
mod serve;
mod sock;
mod split;
mod wake;

pub use addr::{SingleAddrIter, ToSockAddr};
pub use error::{NetError, Result};
pub use pool::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetBufPool, NetBufPoolCfg};
pub use serve::{Acceptor, DEFAULT_BACKLOG, retry_accept};
pub use sock::{NetCore, OwnedSock, Unbound};
pub use split::{
  BorrowedHalf, GuardPair, OwnedHalf, ReuniteError, ReuniteResult, Reunited, SockDropGuard,
};
pub use wake::{LocalWakeSet, WakeSlot};
