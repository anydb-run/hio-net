//! Tests for `SockCfg` non-local bind flags and `SourceIpPickerSpi`.

use core::{
  cell::RefCell,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
};
use std::rc::Rc;

use hio_conn::{
  DialContext, DialOutcome, Error, ListenerCfg, NetListener, NoopSourcePicker, SourceIpPickerSpi,
  connect_tcp_with_picker,
};
use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{DriverCfg, SockCfg};

type OutcomeRec = (Option<IpAddr>, DialOutcome);
type CtxRec = (String, SocketAddr, String, u16);

#[derive(Default)]
struct RecordingPicker {
  pick: Option<Result<Option<IpAddr>, &'static str>>,
  event_li: RefCell<Vec<String>>,
  outcome_li: RefCell<Vec<OutcomeRec>>,
  ctx_li: RefCell<Vec<CtxRec>>,
}

impl RecordingPicker {
  fn with_pick(pick: Result<Option<IpAddr>, &'static str>) -> Self {
    Self {
      pick: Some(pick),
      event_li: RefCell::new(Vec::new()),
      outcome_li: RefCell::new(Vec::new()),
      ctx_li: RefCell::new(Vec::new()),
    }
  }
}

impl SourceIpPickerSpi for RecordingPicker {
  type Err = &'static str;

  async fn pick_source(&self, ctx: &DialContext<'_>) -> Result<Option<IpAddr>, Self::Err> {
    self.event_li.borrow_mut().push("pick".to_owned());
    self.ctx_li.borrow_mut().push((
      ctx.target_host.to_owned(),
      ctx.target_addr,
      ctx.sender_domain.to_owned(),
      ctx.attempt,
    ));
    self.pick.unwrap_or(Ok(None))
  }

  async fn report_outcome(&self, ctx: &DialContext<'_>, src: Option<IpAddr>, outcome: DialOutcome) {
    self.event_li.borrow_mut().push("report".to_owned());
    self.ctx_li.borrow_mut().push((
      ctx.target_host.to_owned(),
      ctx.target_addr,
      ctx.sender_domain.to_owned(),
      ctx.attempt,
    ));
    self.outcome_li.borrow_mut().push((src, outcome));
  }
}

#[test]
fn sock_cfg_freebind_and_bind_address_no_port_defaults_and_builders() {
  let default_cfg = SockCfg::new();
  assert!(!default_cfg.freebind);
  assert!(!default_cfg.bind_address_no_port);
  assert_eq!(default_cfg, SockCfg::default());

  let custom = SockCfg::new()
    .with_freebind(true)
    .with_bind_address_no_port(true);
  assert!(custom.freebind);
  assert!(custom.bind_address_no_port);

  let cleared = custom.with_freebind(false).with_bind_address_no_port(false);
  assert!(!cleared.freebind);
  assert!(!cleared.bind_address_no_port);
}

#[test]
fn noop_source_picker_returns_none() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(driver);
  exec.block_on(async {
    let picker = NoopSourcePicker;
    let ctx = DialContext {
      target_host: "example.invalid",
      target_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 25),
      sender_domain: "sender.example",
      attempt: 0,
    };
    let picked = picker.pick_source(&ctx).await.expect("noop pick");
    assert_eq!(picked, None);
    picker
      .report_outcome(&ctx, None, DialOutcome::Connected)
      .await;
  });
}

#[test]
fn connect_tcp_with_picker_reports_order_and_loopback_paths() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  exec.block_on(async move {
    let core = NetCore::new(driver);
    let listener =
      NetListener::bind_tcp(core.clone(), "127.0.0.1:0", ListenerCfg::default()).expect("bind");
    let addr = listener.tcp_addr().expect("addr");

    // Path 1: `src = None` falls back to normal connect and reports Connected.
    let noop_record = RecordingPicker::with_pick(Ok(None));
    let stream = connect_tcp_with_picker(
      core.clone(),
      addr,
      "mx.example",
      "mail.example",
      0,
      &noop_record,
    )
    .await
    .expect("connect with None source");
    drop(stream);
    assert_eq!(*noop_record.event_li.borrow(), ["pick", "report"]);
    assert_eq!(
      *noop_record.outcome_li.borrow(),
      [(None, DialOutcome::Connected)]
    );
    assert_eq!(
      *noop_record.ctx_li.borrow(),
      [
        ("mx.example".to_owned(), addr, "mail.example".to_owned(), 0),
        ("mx.example".to_owned(), addr, "mail.example".to_owned(), 0),
      ]
    );

    // Path 2: matching `127.0.0.1` binds with freebind/bind_address_no_port/nodelay.
    let src_v4 = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let bound_record = RecordingPicker::with_pick(Ok(Some(src_v4)));
    let stream = connect_tcp_with_picker(
      core.clone(),
      addr,
      "mx.example",
      "mail.example",
      1,
      &bound_record,
    )
    .await
    .expect("connect with 127.0.0.1 source");
    assert_eq!(stream.local_addr().expect("local_addr").ip(), src_v4);
    drop(stream);
    assert_eq!(*bound_record.event_li.borrow(), ["pick", "report"]);
    assert_eq!(
      *bound_record.outcome_li.borrow(),
      [(Some(src_v4), DialOutcome::Connected)]
    );

    // Path 3: mismatched IPv6 source against IPv4 target falls back to `None`.
    let mismatch_record = RecordingPicker::with_pick(Ok(Some(IpAddr::V6(Ipv6Addr::LOCALHOST))));
    let stream = connect_tcp_with_picker(
      core.clone(),
      addr,
      "mx.example",
      "mail.example",
      2,
      &mismatch_record,
    )
    .await
    .expect("connect with mismatched family");
    drop(stream);
    assert_eq!(*mismatch_record.event_li.borrow(), ["pick", "report"]);
    assert_eq!(
      *mismatch_record.outcome_li.borrow(),
      [(None, DialOutcome::Connected)]
    );

    // Path 4: connect refusal still reports outcome after failure.
    let dead_listener =
      NetListener::bind_tcp(core.clone(), "127.0.0.1:0", ListenerCfg::default()).expect("bind");
    let dead_addr = dead_listener.tcp_addr().expect("addr");
    drop(dead_listener);
    let refused_record = RecordingPicker::with_pick(Ok(Some(src_v4)));
    let err = connect_tcp_with_picker(
      core.clone(),
      dead_addr,
      "dead.example",
      "mail.example",
      3,
      &refused_record,
    )
    .await;
    assert!(err.is_err());
    assert_eq!(*refused_record.event_li.borrow(), ["pick", "report"]);
    assert_eq!(
      *refused_record.outcome_li.borrow(),
      [(Some(src_v4), DialOutcome::ConnectRefused)]
    );

    // Path 5: picker error propagates without calling `report_outcome`.
    let err_picker = RecordingPicker::with_pick(Err("picker unavailable"));
    let err =
      connect_tcp_with_picker(core, addr, "mx.example", "mail.example", 4, &err_picker).await;
    assert!(matches!(err, Err(Error::Protocol(ref msg)) if msg.as_ref() == "picker unavailable"));
    assert_eq!(*err_picker.event_li.borrow(), ["pick"]);
    assert!(err_picker.outcome_li.borrow().is_empty());
  });
}
