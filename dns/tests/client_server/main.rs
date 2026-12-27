//! Integration tests for `DnsClient`, `DnsServer` and `RrlTable`.

#![cfg(feature = "server")]

use core::cell::Cell;
use std::{
  alloc::{GlobalAlloc, Layout, System},
  net::{Ipv6Addr, SocketAddr},
  rc::Rc,
};

use dns_wire::{CLASS_IN, QType, RData, ResourceRecord};
use hio_dns::{DnsQuery, DnsServer, DnsServerCfg, DnsZoneReply, DnsZoneSpi};
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_sync::AbortSource;
use hio_trait::DriverCfg;
use hio_udp::UdpSock;

mod client;
mod fault_isolation;
#[cfg(feature = "tcp")]
mod tcp_server;
mod udp_rrl;

/// Thread-local allocation counter proving hot-path operations allocate zero heap memory.
struct CountingAlloc;

thread_local! {
  static ALLOC_CNT: Cell<usize> = const { Cell::new(0) };
}

// SAFETY: forwards every allocation directly to the system allocator after updating the
// calling thread's counter via `try_with` so thread teardown remains panic-free.
unsafe impl GlobalAlloc for CountingAlloc {
  unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
    let _ = ALLOC_CNT.try_with(|c| c.set(c.get() + 1));
    // SAFETY: caller upholds `GlobalAlloc::alloc` layout invariants.
    unsafe { System.alloc(layout) }
  }

  unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
    // SAFETY: caller upholds `GlobalAlloc::dealloc` pointer and layout invariants.
    unsafe { System.dealloc(ptr, layout) };
  }
}

#[global_allocator]
static GLOBAL_ALLOC: CountingAlloc = CountingAlloc;

/// Deterministic executor type over `MockDriver`.
type MockExec = Executor<MockDriver, Rc<MockDriver>>;

/// Creates an isolated mock driver, executor and network core.
fn setup() -> (Rc<MockDriver>, MockExec, NetCore<MockDriver>) {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let core = NetCore::new(Rc::clone(&driver));
  (driver, exec, core)
}

/// Fixed 400-byte DKIM-style TXT payload spanning two DNS character-strings.
fn dkim_txt_bytes() -> Vec<u8> {
  let mut payload = b"v=DKIM1; k=rsa; p=".to_vec();
  while payload.len() < 400 {
    payload.push(b'A' + ((payload.len() % 26) as u8));
  }
  payload.truncate(400);
  payload
}

/// In-memory test zone implementing the `!Send` RPITIT `DnsZoneSpi` contract.
struct TestZone {
  lookup_cnt: Rc<Cell<usize>>,
  any_called: Rc<Cell<bool>>,
  version: Rc<Cell<u8>>,
}

impl DnsZoneSpi for TestZone {
  type Err = &'static str;

  async fn lookup(&self, req: &DnsQuery<'_>) -> Result<DnsZoneReply, Self::Err> {
    if req.qtype == QType::Any {
      self.any_called.set(true);
    }
    self.lookup_cnt.set(self.lookup_cnt.get() + 1);
    let name = req.name_norm.to_owned();
    let rr = |rdata: RData| ResourceRecord {
      name: name.clone(),
      rclass: CLASS_IN,
      ttl: 120,
      rdata,
    };
    let answer_li = match (req.name_norm, req.qtype) {
      ("all.example", QType::A) => {
        let last = if self.version.get() == 0 { 10 } else { 20 };
        vec![rr(RData::A([192, 0, 2, last]))]
      }
      ("all.example", QType::Aaaa) => {
        vec![rr(RData::Aaaa(
          Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1).octets(),
        ))]
      }
      ("all.example", QType::Cname) => vec![rr(RData::Cname("target.example".to_owned()))],
      ("all.example", QType::Txt) => vec![rr(RData::Txt(dkim_txt_bytes()))],
      ("all.example", QType::Mx) => vec![rr(RData::Mx {
        pref: 10,
        exchange: "mail.example".to_owned(),
      })],
      ("all.example", QType::Ns) => vec![rr(RData::Ns("ns1.example".to_owned()))],
      ("all.example", QType::Soa) => vec![rr(RData::Soa {
        mname: "ns1.example".to_owned(),
        rname: "hostmaster.example".to_owned(),
        serial: 2026122201,
        refresh: 3600,
        retry: 600,
        expire: 86400,
        minimum: 300,
      })],
      ("all.example", QType::Ptr) => vec![rr(RData::Ptr("host.example".to_owned()))],
      ("all.example", QType::Caa) => vec![rr(RData::Caa {
        flags: 0,
        tag: "issue".to_owned(),
        value: b"letsencrypt.org".to_vec(),
      })],
      ("all.example", QType::Tlsa) => vec![rr(RData::Tlsa {
        usage: 3,
        selector: 1,
        matching_type: 1,
        data: vec![0xDE, 0xAD, 0xBE, 0xEF],
      })],
      ("all.example", QType::Srv) => vec![rr(RData::Srv {
        prio: 5,
        weight: 20,
        port: 443,
        target: "svc.example".to_owned(),
      })],
      ("all.example", QType::Hinfo) => vec![rr(RData::Hinfo {
        cpu: b"ARM64".to_vec(),
        os: b"LINUX".to_vec(),
      })],
      ("big.example", QType::Txt) => (0..12)
        .map(|idx| {
          let mut chunk = format!("chunk-{idx:02}-").into_bytes();
          chunk.resize(140, b'x');
          rr(RData::Txt(chunk))
        })
        .collect(),
      _ => return Ok(DnsZoneReply::nxdomain(true)),
    };
    Ok(DnsZoneReply::noerror(true, answer_li))
  }
}

/// Spawns `DnsServer::serve_udp` bound on loopback and returns its address and abort source.
fn spawn_udp_zone(
  core: &NetCore<MockDriver>,
  cfg: DnsServerCfg,
  lookup_cnt: Rc<Cell<usize>>,
  any_called: Rc<Cell<bool>>,
  version: Rc<Cell<u8>>,
) -> (SocketAddr, AbortSource) {
  let sock = UdpSock::bind(core.clone(), SocketAddr::from(([127, 0, 0, 1], 0))).expect("bind udp");
  let addr = sock.local_addr().expect("udp local addr");
  let abort = AbortSource::new();
  let token = abort.token();
  let zone = TestZone {
    lookup_cnt,
    any_called,
    version,
  };
  let _task = spawn_local(async move {
    let _ = DnsServer::<MockDriver, TestZone>::serve_udp(sock, &zone, cfg, &token).await;
  });
  (addr, abort)
}
