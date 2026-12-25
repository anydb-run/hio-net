//! Regression tests for `RV43_05` monomorphized `DnsServer::serve_tcp` loop.

#![cfg(all(feature = "server", feature = "tcp"))]

use core::{
  cell::Cell,
  net::{IpAddr, Ipv4Addr, SocketAddr},
  time::Duration,
};
use std::rc::Rc;

use dns_wire::{CLASS_IN, Message, QType, RData, ResourceRecord};
use hio_buf::{LocalBufMut, ReadRentExt, WriteRentExt};
use hio_dns::{
  AddrQType, DnsQuery, DnsServer, DnsServerCfg, DnsZoneReply, DnsZoneSpi, decode_reply,
  encode_query,
};
use hio_exec::{Executor, spawn_local, timeout, yield_now};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_sync::AbortSource;
use hio_tcp::{TcpListener, TcpStream};
use hio_trait::DriverCfg;

type MockExec = Executor<MockDriver, Rc<MockDriver>>;

fn setup() -> (MockExec, NetCore<MockDriver>) {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let core = NetCore::new(driver);
  (exec, core)
}

struct MultiHostZone;

impl DnsZoneSpi for MultiHostZone {
  type Err = &'static str;

  async fn lookup(&self, req: &DnsQuery<'_>) -> Result<DnsZoneReply, Self::Err> {
    let ip = match (req.name_norm, req.qtype) {
      ("a.example", QType::A) => [10, 0, 0, 1],
      ("b.example", QType::A) => [10, 0, 0, 2],
      ("c.example", QType::A) => [10, 0, 0, 3],
      _ => return Ok(DnsZoneReply::nxdomain(true)),
    };
    Ok(DnsZoneReply::noerror(
      true,
      vec![ResourceRecord {
        name: req.name_norm.to_owned(),
        rclass: CLASS_IN,
        ttl: 60,
        rdata: RData::A(ip),
      }],
    ))
  }
}

async fn send_tcp_dns_query(stream: &mut TcpStream<MockDriver>, id: u16, name: &str) -> Vec<u8> {
  let mut wire = LocalBufMut::with_cap(128);
  let wire_len = encode_query(&mut wire, id, name, AddrQType::A).expect("encode query");
  let len = u16::try_from(wire_len).expect("frame length fits u16");
  let mut out = LocalBufMut::with_cap(2 + wire_len);
  out.put_slice(&len.to_be_bytes());
  out.put_slice(wire.as_slice());
  let (res, _) = stream.write_all(out.freeze()).await;
  res.expect("write tcp dns query");

  let (len_res, len_buf) = stream.read_exact(LocalBufMut::with_cap(2)).await;
  len_res.expect("read frame length");
  let resp_len = usize::from(u16::from_be_bytes([
    len_buf.as_slice()[0],
    len_buf.as_slice()[1],
  ]));
  let (body_res, body_buf) = stream.read_exact(LocalBufMut::with_cap(resp_len)).await;
  body_res.expect("read frame body");
  body_buf.as_slice()[..resp_len].to_vec()
}

#[test]
fn tcp_server_out_of_order_swap_remove_and_clean_stop_drain() {
  let (exec, core) = setup();
  exec.block_on(async {
    let listener = TcpListener::bind(core.clone(), SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
      .expect("bind listener");
    let addr = listener.local_addr().expect("listener addr");
    let stop = AbortSource::new();
    let srv_stop = stop.token();
    let done = Rc::new(Cell::new(false));
    let done_srv = Rc::clone(&done);
    let srv_task = spawn_local(async move {
      let res = DnsServer::serve_tcp(
        listener,
        &MultiHostZone,
        DnsServerCfg {
          tcp_idle_timeout: Duration::from_secs(30),
          max_tcp_conns: 8,
          ..DnsServerCfg::default()
        },
        &srv_stop,
      )
      .await;
      res.expect("serve_tcp must exit cleanly on abort");
      done_srv.set(true);
    });

    // Connection #1 stays open idle first so connections #2/#3 test out-of-order swap_remove.
    let mut idle_conn = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect idle");
    let mut conn2 = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect conn2");
    let mut conn3 = TcpStream::connect(core.clone(), addr)
      .await
      .expect("connect conn3");

    let resp2 = send_tcp_dns_query(&mut conn2, 0x2001, "b.example").await;
    let parsed2 =
      decode_reply(&resp2, 0x2001, "b.example", AddrQType::A).expect("decode b.example");
    assert_eq!(
      parsed2.addr_li.as_slice(),
      &[IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2))]
    );
    drop(conn2);
    yield_now().await;

    // Pipelined multi-query on conn3 after conn2 was swap-removed.
    let mut wire_a = LocalBufMut::with_cap(128);
    let len_a = encode_query(&mut wire_a, 0x3001, "a.example", AddrQType::A).expect("encode a");
    let mut wire_c = LocalBufMut::with_cap(128);
    let len_c = encode_query(&mut wire_c, 0x3002, "c.example", AddrQType::A).expect("encode c");
    let mut pipeline = LocalBufMut::with_cap(4 + len_a + len_c);
    pipeline.put_slice(&(len_a as u16).to_be_bytes());
    pipeline.put_slice(wire_a.as_slice());
    pipeline.put_slice(&(len_c as u16).to_be_bytes());
    pipeline.put_slice(wire_c.as_slice());
    let (res, _) = conn3.write_all(pipeline.freeze()).await;
    res.expect("write pipelined frames");

    for (expected_id, expected_host, expected_octet) in
      [(0x3001, "a.example", 1), (0x3002, "c.example", 3)]
    {
      let (lr, lb) = conn3.read_exact(LocalBufMut::with_cap(2)).await;
      lr.expect("read pipeline len");
      let n = usize::from(u16::from_be_bytes([lb.as_slice()[0], lb.as_slice()[1]]));
      let (br, bb) = conn3.read_exact(LocalBufMut::with_cap(n)).await;
      br.expect("read pipeline body");
      let msg = Message::decode(&bb.as_slice()[..n]).expect("decode pipeline msg");
      assert_eq!(msg.header.id, expected_id);
      let reply = decode_reply(
        &bb.as_slice()[..n],
        expected_id,
        expected_host,
        AddrQType::A,
      )
      .expect("reply");
      assert_eq!(
        reply.addr_li.as_slice(),
        &[IpAddr::V4(Ipv4Addr::new(10, 0, 0, expected_octet))]
      );
    }

    // Also query through the previously idle connection #1.
    let resp1 = send_tcp_dns_query(&mut idle_conn, 0x1001, "a.example").await;
    let parsed1 =
      decode_reply(&resp1, 0x1001, "a.example", AddrQType::A).expect("decode a.example");
    assert_eq!(
      parsed1.addr_li.as_slice(),
      &[IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1))]
    );

    // Keep both conn3 and idle_conn open while firing AbortSource; serve_tcp must drain
    // immediately rather than waiting for the 30s tcp_idle_timeout.
    stop.abort();
    timeout(Duration::from_secs(1), srv_task)
      .await
      .expect("serve_tcp must cancel active idle connections promptly on abort")
      .expect("serve_tcp task must join without panic");
    assert!(done.get());
    drop((conn3, idle_conn));
  });
}
