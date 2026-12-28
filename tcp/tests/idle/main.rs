//! Batch idle-connection watch tests across mock, Linux, macOS and Windows.

#![cfg(feature = "idle")]

pub(crate) use std::rc::Rc;

pub(crate) use hio_net::NetCore;
pub(crate) use hio_tcp::{TcpStream, idle::IdleTcpSet};
pub(crate) use hio_trait::{DriverCfg, IdleEvent, IdleKey, TcpDriver};
#[cfg(not(miri))]
pub(crate) use hio_trait::{IdlePollDriver, IoDriver};

/// Sentinel key used to prefill event slices.
pub(crate) const ZERO_EVENT: IdleEvent = IdleEvent {
  key: IdleKey::from_u64(0),
  hup: false,
};

mod mock_suite;

#[cfg(all(
  not(miri),
  any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
mod real_loop;
