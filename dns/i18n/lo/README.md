# hio_dns

ແຖບການແຍກຄວາມ DNS ຂອງ hio. ມັນສຳເລັດການຖາມ domain ໃນ async runtime ເຫຼືອໃຈດຽວ, ບໍ່ໄດ້ປຽບການສຳພັນ blocking ແບບ sync ເຊັ່ນ `getaddrinfo` ເຂົ້າ thread pool ແລ້ວ. socket ມາຈາກ [hio_net](https://docs.rs/hio_net), ໂປຣໂຕໂຄວ໌ driver ສຳລັບການສົ່ງ-ຮັບ ມາຈາກ [hio_trait](https://docs.rs/hio_trait).

ພວກເຊັນ query ຖືກຂຽນລົງໃນ stack buffer ເກາະ, response ຖືກ parse ໃນພວກເຊັນເດີມ; ຜົນການແກ້ໄຂຖືກຖ້ວຍໄວ້ໃນ cache ຕາມ TTL ຢູ່ໃນ core, query ແບບ concurrent ທີ່ມີຊື່ດຽວກັນຈະສົ່ງພວກເຊັນເຄືອຂ່າຍພຽງຄັ້ງດຽວ. ໂດເມັນ dual-stack ຖືກ parse ແບບ parallel ຕາມ RFC 8305 ຕັ້ງ `A` ກັບ `AAAA`, ຈາກນັ້ນໃຊ້ລາຍການ address ແບບຂ້າມກັນເພື່ອແຂ່ງເສັມ connection.

ຕາມປະຈຳໃຊ້ສະເພາະ UDP. ເມື່ອເປີດ feature `tcp` ຈະເພີ່ມ `resolve_auto`, `connect_happy` ແລະ `connect_happy_with`, ຄຳຕອບທີ່ຖືກຕັດດອກຈະປ່ຽນເປັນຄຳຖາມ TCP ຢ່າງອັດຕະໂນມັດ.

## ການທົດສອບປະສິດທິພາບ

${ ./bench.md }

## ຂໍ້ເອກະລັກຫຼັກ

- ເອກອັດສະໄໄຄັງບໍ່ໃຊ້ heap: `encode_query` ຂຽນ question ເຂົ້າ stack array 1232 ແບັດ, ນຳ EDNS0 OPT record ຕົວເລກ UDP payload 1232 ແບັດ; `decode_reply` ວິດຈາງ response ໃນບ່ອນຕົວແລະກຸ້ມ OPT. compression pointer ຮັບສະເພາະການກະໂດນຫຼັງ, ຈຳນວນການກະໂດນ, ຈຳກັດ target ແລະ ລະຍະນາມ ມີຂີດເໜືອ, pointer ລູບປັ່ນມະຫານຈະໄດ້ `PointerLoop` ຫຼື `MalformedPkt`.
- TTL cache ສະໜິດ: doubly-linked LRU ທີ່ມີ ceiling ເກາະ, slot ຖືກຖອນໃຊ້ຈາກ free list, ຫຼັງຈາກຮອດ ceiling ຈະບໍ່ຂະຫຍາຍຕໍ່. ລາຍການແຕ່ລະຕົວບອກໄລຍະ expire ເກນ, 1 Hz eviction hook ຈະລ້າລາຍການທີ່ໝົດອາຍຸ.
- ການຮວບຮວມ query ທີ່ກຳລັງດຳເນີນ: query ແບບ concurrent ທີ່ມີ `(ໂດເມັນ, ປະເພດ)` ເດີມກັນຈະແບ່ງຫຼາຍ `Notify` ດຽວ, ຜູ້ເອີ້ນທຳອິດເທົ່ານັ້ນຈະເຂົ້າເຖິງເຄືອຂ່າຍ, ຜູ້ເອີ້ນອື່ນຈະອ່ານຜົນດຽວກັນຫຼັງຈາກຖືກ wake. ເມື່ອ leader ຖືກ cancel, ຜົນ timeout ຈະຖືກ publish ເຊັ່ນດຽວກັນ, ຜູ້ມາຫຼັງຈະບໍ່ hang ຄົງ.
- ການແຂ່ງໂຕ້ dual-stack: ຖາມ `AAAA` ແລະ `A` ກວດດຽວກັນ. ເມື່ອ `A` ສຳເລັດກ່ອນ `AAAA` ຈະໄດ້ເວລາກະໂດນ 50 ມິນລິວິດ; ເມື່ອ `AAAA` ສຳເລັດກ່ອນ `A` ສືບຕໍ່ຖາມ, ເພາະຫຼັງຈາກທັງໝົດ IPv6 ແລ້ງມີພຽງ IPv4 ລາຍການທີ່ສາມາດກູ້ໄດ້. ແລ້ງ 1 ໂຕ້ ຫຼື ບໍ່ມີຕົວ ແລ້ງໂຕ້ອື່ນສືບຕໍ່ລໍຖ້າຈົນຖາມຂ້າງຕົນເອງເກີນເວລາ, ບໍ່ຖອນຕົນເອງເກີນເວລາຕົວມະຫານ. ເວລາສ້າງ connection ຈັດຕັ້ງ IPv6, IPv4 ແລ້ວສະຫຼັບກັນ, ກະໂດນການທົດລອງເລີ່ມ 250 ມິນລິວິດ; ເວລາການທົດລອງດຽວຢູ່ໃນກາງແລ້ງ ລວງການທົດລອງ address ຕໍ່ໄປ, ການສຳເລັດ connection ທຳອິດຈະຫຍຸດທັງໝົດໜ້າທີ່ແລ້ງ ແລະ ກູ້ socket.
- UDP ແລະ TCP ສອງແບັງເກັ່ງ: ຄຳຕອບປົກກະຕິໄປ UDP, ອາຍື່ນະມະດີ server socket ແລະ ແຖກຈັບ server ໃຊ້ຮ່ວມກັນ; ເມື່ອເປີດ `tcp` feature ແລະ driver ຕັ້ງຄ່າວ `TcpDriver`, ຄຳຕອບທີ່ມີ truncation ລະຫັດຈະປ່ຽນລົມ TCP query ທີ່ມີ 2-ແບັດ length ໜ້າກັນ.
- ຕັ້ງຄ່າລະບົບ: `load_system_cfg` ໃນ Unix ງິດຈາງ `/etc/resolv.conf` ແລະ `/etc/hosts`; ໃນ Windows ງິດຈາງ `%SystemRoot%\System32\drivers\etc\hosts`, ແລະ ສະເໝີເພີ່ມ loopback address ຂອງ `localhost`. ເມື່ອໄຟລ໌ບໍ່ມີ ກູ້ໄປ `127.0.0.1:53` ແລະ ລາຍການ host ບໍ່ມີ, ລະດົກການໃນ sandbox ແລະ Miri environment ກໍ່ແມ່ນຄືກັນ.

## ແບບຈຳລອງໄຟລ໌

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` ແລະ ການປ້ອງກັນ compression pointer.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` ແລະ `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU slot table ແລະ ການຮວບຮວມ query ທີ່ກຳລັງດຳເນີນ.
- `src/resolver/`: `Resolver`, ຊຸ່ນໂປຣໂຕໂຄວ໌ ລາຍການ host, ແຖກຈັບ, UDP query ແລະ TCP ກູ້; `mod.rs` ສະພາບໝູ່ໃດ ແລະ ເຂດໄຮ່ query ດຽວ, `future.rs` ຄຳຕອບທີ່ພ້ອມ ຫຼື ຍັງບໍ່ພ້ອມ, `udp.rs` ແລະ `tcp.rs` ເປັນສອງແບັງເກັ່ງສົ່ງ.
- `src/eyeball.rs`: ລາຍການ address ແບບຂ້າມກັນ, ການແຂ່ງ parse dual-stack ແລະ ການແຂ່ງເສັມ connection.
- `examples/dns_resolve.rs`: ຕົວຢ່າງຄົບຖ້ວນສະແດງການແກ້ໄຂ, ລາຍການ address ແບບຂ້າມກັນ ແລະ ການແຂ່ງ.

## ການໃຊ້ ແລະ ເຂດໄຮ່

ຕົວຢ່າງຄົບຖ້ວນທີ່ run ໄດ້ຕໍ່ໄປນີ້ເຊື່ອມກັບ `examples/dns_resolve.rs`:

```rust
//! ແຍກຄວາມ domain dual-stack ແລະ ເລີ່ມການແຂ່ງໂຕ້ຕໍ່ address ທີ່ໄດ້.
//!
//! ໂປຣແກຣມ ປິ່ນໃນ deterministic memory backend: ໜ້າທີ່ 1 ຫຼິ່ນໂຮງ ສະເໜືອ, ການແຍກຄວາມ ງິດຈາງ ມັນ ເໜືອ ລາຍການ real ຜ່ານ simulated
//! network ສົ່ງ-ຮັບ datagram real, executor ໃຫ້ simulated clock ເພີ່ມຂຶ້ນ. ດັ່ງນັ້ນ ຕາລັດ address ທີ່ພ້ອຍອອກມາ ທຸກ
//! platform ກໍ່ຄືກັນ.
//!
//! ເມື່ອເປີດ `--features tcp`, ຕົວຢ່າງຈະຜ່ານ [`hio_dns::connect_happy`] ກໍ່ແຍກຄວາມ
//! ແລະ ສ້າງ connection: ມັນຈະໃຊ້ TCP retry UDP ຄຳຕອບທີ່ຕັດ, ກໍ່ໃຊ້ການແຂ່ງໂຕ້ຄືກັນ.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  rc::Rc,
  time::Duration,
};

use hio_buf::{LocalBuf, LocalBufMut};
#[cfg(feature = "tcp")]
use hio_dns::connect_happy;
use hio_dns::{
  DnsCfg, EDNS_OPT_LEN, MAX_PKT_LEN, QType, Resolver, interleave_addr_li, race_connect,
};
use hio_exec::Executor;
use hio_mock::{MockDriver, MockSock};
use hio_net::{NetCore, SockOpt};
use hio_trait::{Domain, DriverCfg, IoResult, SockType, TcpDriver, UdpDriver};

/// ເລກ port ຂອງຕົວຢ່າງ connection.
const PORT: u16 = 8080;
/// TTL ຂອງແຕ່ລະຄຳຕອບທີ່ຕົວຢ່າງ server ພ້ອຍ.
const TTL: u32 = 60;

/// ເປີດ ແລະ ຫຼິ່ນ stream socket ທີ່ຍັງບໍ່ bind.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// bind datagram socket ຢູ່ loopback ເລກ port ບໍ່ຄືນ.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// ສ້າງ response flag word, ສາມາດຕັ້ງ truncation ລະຫັດໄດ້.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// echo question ຂອງ `query`, ແລະ ເພີ່ມ loopback address ຄຳຕອບ 1 ຕົວ.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT ທີ່ຢູ່ປາຍ query ບໍ່ຖືກ echo ເຂົ້າ response.
  let question = &query[..query.len() - EDNS_OPT_LEN];
  let mut out = question.to_vec();
  out[2..4].copy_from_slice(&reply_flag(false, 0).to_be_bytes());
  out[6..8].copy_from_slice(&1u16.to_be_bytes());
  out[8..12].fill(0);
  let qtype_off = question.len() - 4;
  let qtype = u16::from_be_bytes([question[qtype_off], question[qtype_off + 1]]);
  out.extend_from_slice(&[0xC0, 0x0C]);
  out.extend_from_slice(&qtype.to_be_bytes());
  out.extend_from_slice(&1u16.to_be_bytes());
  out.extend_from_slice(&TTL.to_be_bytes());
  match ip {
    IpAddr::V4(v4) => {
      out.extend_from_slice(&4u16.to_be_bytes());
      out.extend_from_slice(&v4.octets());
    }
    IpAddr::V6(v6) => {
      out.extend_from_slice(&16u16.to_be_bytes());
      out.extend_from_slice(&v6.octets());
    }
  }
  out
}

/// ຕອບ `A` ດ້ວຍ `127.0.0.1`, ຕອບ `AAAA` ດ້ວຍ `::1`, ຈົນກວ່າ loop ຖືກ drop.
async fn serve(driver: Rc<MockDriver>, sock: MockSock) {
  loop {
    let (res, buf) = driver
      .udp_recv_from(&sock, LocalBufMut::with_cap(MAX_PKT_LEN))
      .await;
    let Ok((n, src)) = res else {
      continue;
    };
    let query = &buf.as_slice()[..n];
    let qtype_off = query.len() - 4 - EDNS_OPT_LEN;
    let qtype = u16::from_be_bytes([query[qtype_off], query[qtype_off + 1]]);
    let ip = if qtype == QType::Aaaa.code() {
      IpAddr::V6(Ipv6Addr::LOCALHOST)
    } else {
      IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let pkt = reply_pkt(query, ip);
    let _ = driver
      .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
      .await;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let (server, nameserver) = bind_udp(&core)?;
  let _server_task = exec.spawn(serve(Rc::clone(&driver), server));

  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(1);
  let resolver = Resolver::new(core.clone(), cfg);

  let listener = open_stream(&core)?;
  core
    .driver()
    .tcp_bind(&listener, SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)))?;
  core.driver().tcp_listen(&listener, 16)?;

  exec.block_on(async {
    let v4_li = resolver.resolve("example.com", QType::A).await?;
    let v6_li = resolver.resolve("example.com", QType::Aaaa).await?;
    println!("A    {v4_li:?}");
    println!("AAAA {v6_li:?}");

    let addr_li = interleave_addr_li(&v6_li, &v4_li, PORT);
    println!("race {addr_li:?}");
    let dial_core = core.clone();
    let sock = race_connect(addr_li, Duration::from_millis(250), move |addr| {
      let core = dial_core.clone();
      async move {
        let unbound =
          core.open_unbound(Domain::from_addr(addr), SockType::Stream, &SockOpt::new())?;
        let sock = unbound.adopt(core.driver())?;
        core.driver().tcp_connect(&sock, addr).await?;
        Ok(sock)
      }
    })
    .await?;
    println!("connected {:?}", core.driver().tcp_peer_addr(&sock)?);
    drop(sock);

    #[cfg(feature = "tcp")]
    {
      let (sock, peer) = connect_happy(&resolver, "example.com", PORT).await?;
      println!("happy {peer:?}");
      drop(sock);
    }
    Ok::<(), Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## API ການແກ້ໄຂ

`Resolver::resolve` ງິດຈາງຕາມ ລາຍການ host, TTL cache, ການປະສົມທີ່ຍັງໃນກາງ, UDP query, ຕອບ address list ຂອງຊະນິດທີ່ຖາມ `AddrList` (`SmallVec<[IpAddr; 4]>`, ຕາມປົກກະຕິ 1-4 address ບໍ່ໃຊ້ heap). Domain ຈະປ່ຽນເປັນ lowercase ແລະ ຍ້ອງປາຍ dot ອອກ; IP literal ຈະຕອບຕົນເອງກົດ.

`Resolver::resolve_one` ເປັນ sync single-address probe ຂອງລາຍການ host ດຽວກັນ: ເມື່ອນາມໄດ້ normalize ແລ້ວ ແລະ ແຕ່ງການມີພຽງ address 1 ຕົວຂອງຊະນິດທີ່ຖາມ ຈະຕອບ `IpAddr` ກົດ, ບໍ່ຕັ້ງ future, ເໝາະສຳລັບ caller ທີ່ຮູ້ວ່າຕ້ອງການພຽງ address ໜຶ່ງ; ກໍ່ຕົນ ຕອບ `None`, ໃຫ້ `resolve` ສືບຕໍ່ຖາມ cache ແລະ network.

ມັນຕອບ `ResolveFuture`: ລາຍການ host single-address hit ຍ້ອງ skip ການ normalize ນາມ, ເພີ່ມພຽງ address 1 ຕົວ ແລະ ຕັ້ງຕົວຕອບໃນ initial poll, ການຖາມ ແລະ ການຕັ້ງຕົວ ຖືກ inline ເຂົ້າ caller; cache ຫຼື ລາຍການ host ອື່ນ hit ກໍ່ຕອບກົດໃນ initial poll; ສະເພາະເມື່ອຕ້ອງຖາມຈິງຈຶ່ງມີ boxing ແລະ ສຳພັນ overhead, ແລະ network state machine ເປັນ trait object box, ລາຍລຸດ future ບໍ່ carry ແຜ່ນ concrete type parameter ຕໍ່ໄປ.

`Resolver::resolve_auto` ໃຊ້ໄດ້ເມື່ອເປີດ `tcp` feature. ມັນເລີ່ມໄປ UDP path ດຽວກັນ, ເມື່ອຮັບ truncation ລະຫັດ ຈະປ່ຽນລົມ TCP query ກົດ, ແລະ ຂຽນຜົນຜະລິດສ່ວນບໍ່ຕັດໃສ່ cache ດຽວກັນ; ພາຍໃນ kernel ທີ່ຕັດ datagram ຈຳນວນສູງ ໄປຕາມ buffer ຕົນເອງ ແລະ ດັ່ງນັ້ນບໍ່ມີ truncation ລະຫັດ ແຕ່ບໍ່ສາມາດ decode, ກໍ່ປ່ຽນລົມ TCP.

`connect_happy` ກໍ່ຜ່ານ `Resolver::resolve_auto` ເພື່ອແກ້ໄຂ address dual-stack, ດັ່ງນັ້ນ truncated UDP response ຈະໄປ TCP ກ່ອນ, ຈາກນັ້ນຈຶ່ງເຂົ້າການແຂ່ງເສັມ connection.

`connect_happy_with` ເປັນຮູບແບບທົ່ວໄປຂອງ flow ແດ່ເດີມ: ນອກຈາກ resolver, ຊື່ເຊີວັດ ແລະ ຊອງ, ຍັງຮັບ `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, ໃຫ້ຜູ້ເອີ້ນຕັດສິນວ່າຈະສ້າງການເຊື່ອມຕໍ່ແນວໃດ, ຜູ້ເຮັດໄດ້ຈະຖືກຄາບຮັບລວມທັງທີ່ຢູ່ຂອງມັນ. `connect_happy` ແມ່ນພຽງແຕ່ໃຊ້ `NetCore` ເປີດ ແລະ ນຳໃຊ້ TCP stream ດ້ວຍ `dial` ທີ່ແກ້ວມາໃນ.

ເສັງໂລກຂອງ `Resolver<D, C = SystemClock>` ຈະແລກປ່ຽນໄດ້. `Resolver::new` ໃຊ້ເສັງໂລກລະບົບ ແລະ cache ຕາມປະຈຳ; `Resolver::with_cache` ຮັບ `Rc<DnsCache<C>>` ທີ່ໃຊ້ເສັງໂລກແຕ່ງໂຕ, ເພື່ອໃຫ້ເສື່ອມທົດສອບ ຫຼື ສືບໃຊ້ຜົລທີ່ມີຢູ່ແລ້ວ; `core`, `cfg` ແລະ `cache` ແຍກກັນເອົາ network core, ການຕັ້ງຄ່າ ແລະ cache ມາໃຊ້.

## ເຄືອບຕັກຕົວ-ແຕກຕົວ

`QType` ເປັນ `A`, `AAAA` ຫຼື `TXT`. `encode_query` ຂຽນ recursive query ທີ່ມີ EDNS0 OPT ໃສ່ caller ຂອງ 1232-ແບັດ array ແລະ ຕອບ length; `decode_reply` ປ້ອນ transaction number, response ລະຫັດ ແລະ compression pointer, ປັດ truncation ລະຫັດ, ເຫຼັກ TTL ແລະ address record ອອກ. `decode_txt_li` decode TXT record ຂອງ datagram ດຽວກັນ.

## API ການຕັ້ງຄວາມ

`DnsCfg` ບັນຈຸລາຍການຊື່ເຊີເວີ, ຕາຕະລາງຫຼັກ, ໄລຍະເວລາຂາດປະຈຸກະພັດ ແລະ ຈຳນວນຄັ້ງແຕ້ມ. ໄລຍະເວລາຂາດມຸ່ນມາດຕະຖານ 2 ວິນາທີ, ແຕ້ມສອງຄັ້ງ. `with_host_map` ຮັບຄ່າໃດກໍໄດ້ທີ່ປ່ຽນເປັນ `AddrList` ໄດ້, `HashMap<String, Vec<IpAddr>>` ແລະ ຜົນຈາກ `parse_host_file` ສາມາດຂຶ້ນໂຫຼດໄດ້ໂດຍກົງ.

`parse_resolv_conf` ແລະ `parse_host_file` ເປັນ text parsing ຟັງຊັນເທົ່ານັ້ນ, ບໍ່ເຂົ້າເຖິງ filesystem. `load_system_cfg` ຕັດສອບໄຟລ໌ platform ແລະ ໃສ່ຄວາມຕັ້ງ; ເມື່ອໄຟລ໌ບໍ່ມີ, ຈະຮັກສາ loopback server ແລະ ຕາຕະລາງ host ໜ້າ.

## API cache

`DnsCache<C = SystemClock>` ໃຊ້ `QueryKey` ເປັນປະໂຫຍກ ຫຼັກຮັກສາລາຍການທີ່ຢູ່. `new` ໃຊ້ເສັງໂລກລະບົບ, `with_clock` ຮັບເສັງໂລກແຕ່ງໂຕ; ທັງສອງເມື່ອຢູ່ໃນ core context ຈະເອີ້ນ `enable_reclaim` ນຳລົງ registration ເກີດ reclaim hook 1 Hz. Hook ຖື weak reference ຜ່ານ `hio_exec::WeakReclaim`, ບໍ່ໄດ້ຍືດອາຍຸຂອງ cache, ເມື່ອ `Drop` ຈະຍົກເລີກ. `insert` ຂຽນຕາມ TTL ຕາມວິນາທີ, `get` ລາຍໃສ່ ແລະ ເພີ່ມລຳດັບ LRU, `evict_expired` ລ້າງຂໍ້ມູນທີ່ຜ່າດົນຕາມວິນາທີຢ່າງທັນທີ; `now_ns`, `len` ແລະ `is_empty` ໃຊ້ສຳລັບການສັງເກດ.

## API ແຂ່ງເກນ

`interleave_addr_li` ສ້າງ target address list ແບບຂ້າມກັນລະຫວ່າງ IPv6 ກັບ IPv4.

`race_resolve` ວິເຄາະຂໍ້ມູນ 2 ທ້ອງຖິ່ນພ້ອມກັນ. ເມື່ອ `A` ສຸດກ່ອນ, `AAAA` ໄດ້ຮັບເວລາຕິດຕາມ 50 ມິນລິວິນາທີ; ເມື່ອ `AAAA` ສຸດກ່ອນ, `A` ຕໍ່ເນື່ອງ, ຮັກສາລາຍການກັບຄືນ IPv4. ຫຼັງຈາກກະຕຸ້ນຄຸນສົມບັດ `tcp` ແລ້ວ, ຍັງໃຫ້ `race_resolve_auto` ອີກ, ທີ່ກັບຄືນໄປການຖາມ TCP ເປັນອັດຕະໂນມັດເມື່ອ UDP ຖືກຕັດ.

`race_connect` ເລີ່ມ connection attempt ແຕ່ລະຕົວຕາມ interval ທີ່ກຳນົດ, ເມື່ອຜົນສຳເລັດທຳອິດກັບຄືນ, ຈະ cancel ທຸກໆຕົວທີ່ເຫຼືອ.

`connect_happy_with` ໃຊ້ໄດ້ເມື່ອເປີດ feature `tcp`, ນຳ resolution, ການປະມູນທີ່ຢູ່ ແລະ ການແກ້ງການເຊື່ອມຕໍ່ລວມເປັນການເອີ້ນດຽວ, ໃຫ້ຜູ້ເອີ້ນໃຫ້ `dial`, ຄາບຮັບການເຊື່ອມຕໍ່ທີ່ເຮັດໄດ້ ແລະ ທີ່ຢູ່ຂອງເນື້ອ. `connect_happy` ແມ່ນຟີ້ງສູນຂອງມັນ, ຄາບຮັບ `D::Sock` ຈົບໆ.

## ລາຍລະອຽດການທົດສອບປະສິດທິພາບ

${ ./bench/detail.md }
