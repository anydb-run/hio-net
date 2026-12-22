//! Per-core source IP selection contract for outbound TCP dialing.

use core::{
  convert::Infallible,
  fmt::Display,
  future::Future,
  net::{IpAddr, SocketAddr},
  result::Result as CoreResult,
};

/// Dial attempt metadata supplied to a [`SourceIpPickerSpi`] implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialContext<'a> {
  /// Target host name or numeric address text.
  pub target_host: &'a str,
  /// Resolved destination socket address.
  pub target_addr: SocketAddr,
  /// Logical sender domain associated with the outbound dial.
  pub sender_domain: &'a str,
  /// Zero-based or caller-assigned retry attempt index.
  pub attempt: u16,
}

/// Terminal outcome reported after one dial attempt completes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialOutcome {
  /// TCP handshake succeeded and stream options applied.
  Connected,
  /// Peer actively refused the connection.
  ConnectRefused,
  /// Dial timed out before completing.
  Timeout,
  /// Dial failed for any other reason.
  Other,
}

/// Per-core `!Send` SPI for choosing a local source IP and observing dial outcome.
pub trait SourceIpPickerSpi {
  /// Picker failure type formatted into connection error text.
  type Err: Display;

  /// Picks an optional local source IP to bind before connecting.
  fn pick_source(
    &self,
    ctx: &DialContext<'_>,
  ) -> impl Future<Output = CoreResult<Option<IpAddr>, Self::Err>>;

  /// Records the terminal outcome of one dial attempt.
  fn report_outcome(
    &self,
    ctx: &DialContext<'_>,
    src: Option<IpAddr>,
    outcome: DialOutcome,
  ) -> impl Future<Output = ()>;
}

/// Zero-cost picker that always leaves source IP selection to the OS.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NoopSourcePicker;

impl SourceIpPickerSpi for NoopSourcePicker {
  type Err = Infallible;

  #[inline]
  async fn pick_source(&self, _ctx: &DialContext<'_>) -> CoreResult<Option<IpAddr>, Self::Err> {
    Ok(None)
  }

  #[inline]
  async fn report_outcome(
    &self,
    _ctx: &DialContext<'_>,
    _src: Option<IpAddr>,
    _outcome: DialOutcome,
  ) {
  }
}
