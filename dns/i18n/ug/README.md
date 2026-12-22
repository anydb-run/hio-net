# hio_dns

hio نىڭ DNS چۈشەندۈرۈش قەۋىتى. ئۇ يەككە يادرو ئاسخرون جىريشكە دەۋرىدە دۆمىن نامى سوراقلۇقىنى تاماملايدۇ، `getaddrinfo` دېگەن مۇزىلانما توسۇنۇشچە قىغىدنى خىزمەت سىلكىسىگە قالدۇرمايدۇ. سوئكىت [hio_net](https://docs.rs/hio_net) دىن كېلىدۇ، يولۇش-ئالماشتۇرۇش ھەرىكەتچى مەسلىھىتى [hio_trait](https://docs.rs/hio_trait) دىن كېلىدۇ.

سوراۋ ئۇچۇرى مۇقىم stack بۇففېرىغا يېزىلىدۇ، جاۋاب ئەسلى ئۇچۇرنىڭ ئۈستىدە ھەل قىلىنىدۇ؛ ھەل قىلىش نەتىجىسى TTL بويىچە يادروسىدا باھىيلەنمەن ساقلىنىدۇ، ئوخشاش ئاتى بار قاتارلىق سوراقلار بىر قېتىملا تور ئۇچۇرى يەتكۈزىدۇ. قوش stack ئات يېرى RFC 8305 بويىچە `A` بىلەن `AAAA` نى پاراللېل ھەل قىلىدۇ، ئاندىن ئالماشتۇرۇلغان ئادرېس تىزىملىكى بىلەن يارىشما ھالدا ئۇلىنىش قۇرۇدۇ.

ئاساسەن پەقەت UDP ئىشلىتىلىدۇ. `tcp` ئالاھىدىلىكى ئېچىلغاندىن كېيىن `resolve_auto`، `connect_happy` ۋە `connect_happy_with` قوشۇلىدۇ، كېسىلگەن جاۋابلار ئاپتوماتىك ھالدا TCP سوراقلىرىغا ئۆزگەرتىلىدۇ.

## ئىقتىدار سىنىقى

${ ./bench.md }

## ئاساسىي ئالاھىدىلىكلەر

- ھەسسىز بىرىكتۈرۈشكە ئاساسلانغان كودلاش-چۈشەندۈرۈش: `encode_query` سوراقلارنى 1232 بایتلىق توق قۇتىسىغا يازىدۇ ۋە EDNS0 OPT خاتىرىسى بىلەن 1232 بایتلىق UDP يۈكىنى ئېلان قىلىدۇ؛ `decode_reply` جاۋابلارنى ئورنىدىن ئوقۇپ OPT نى ئۆتىدۇ. بېسىلغان كۆرسىتكۈچى پەقەت قاتتىق ئارتىغا سېكىرىشكە رىخايت قىلىنىدۇ؛ سېكىرىش سانى، مەزكۇر چېگراسى ۋە نام ئۇزۇنلۇقىنىڭ ھەممىسىگە چەكلىمە قويۇلغان؛ ياۋۇلغان ھەلق كۆرسىتكۈچى `PointerLoop` ياكى `MalformedPkt` بېرىدۇ.
- مۇنەققەس TTL باھىيىلىمى: مۇقىم چەكلىك قوش زەنجىرلىك LRU، ئورۇنلار بوشار تىزىملىكتىن قايتا ئىشلىتىلىدۇ، باھىيىلىم چەككە يەتكەندىن كېيىن ئۆسۈۋەرمەيدۇ. ھەر بىر خاتىرە مۇتلەق ۋاقتى ئۆتۈش ۋاقتىنى يازىدۇ، 1 Hz سىلىم ئۇقۇمى ۋاقتى ئۆتكەن خاتىرىلەرنى تازىلايدۇ.
- يولدا سوراۋ بىرلەشتۈرۈش: ئوخشاش `(ئادرېس, تۈر)` نىڭ قاتارلىق سوراقلرى بىر `Notify` نى ئورتاق ئىشلىتىدۇ، پەقەت بىرىنچى چاقۇرغۇچ تورغا ئۇلىنىدۇ، قالغان چاقۇرغۇچلار ئويغىتىلغاندىن كېيىن ئوخشاش نەتىجىنى ئوقۇيدۇ. باشقۇرغۇچ بىكار قىلىنسا ۋاقىت ئۆتۈش نەتىجىسىمۇ يەتكۈزۈلىدۇ، كېيىنكى چاقۇرغۇچلار ھەمىشە ئۈزۈلمەيدۇ.
- قوش ستېك مۇسابىقىسى: بىر ۋاقىتتا `AAAA` ۋە `A` نى سورايدۇ. `A` ئاللىبۇرۇن مۇۋەپپەقىيەتلىك بولسا `AAAA` غا 50 مىللىسېكۇنتلۇق قوغۇلاش ۋاقتى بېرىلىدۇ؛ `AAAA` ئاللىبۇرۇن مۇۋەپپەقىيەتلىك بولسا `A` داۋاملاشتۇرىدۇ، چۈنكى بارلىق IPv6 سىناقلىرى مەغلۇب بولغاندىن كېيىن پەقەت IPv4 رۈزىمىسى قايتۇرۇش ئۈچۈن قالىدۇ. بىر ئائىلە مەغلۇب بولسا ياكى بوش بولسا، يەنە بىر ئائىلە ئۆز سوراقلۇق ۋاقتى تاماملىنىشىغىچە كۈتىدۇ، بىرلا ئائىلىنىڭ مەغلۇبىسى تۈپەيلىدىن ئالدىن تارقاشلىمەيدۇ. ئۇچۇر ئورنۇقۇشتا IPv6، IPv4 بىلەن ئالماشتۇرۇشچە تەرتىپلەش، 250 مىللىسېكۇنتلۇق ئارىلىق بىلەن سىناق باشلايدۇ؛ يەككە ئۈستىدە بولغان سىناق مەغلۇب بولغاندا دەرھال كېيىنكى ئادرېسنى باشلايدۇ، بىرىنچى مۇۋەپپەقىيەتلىك ئۇچۇر بارىدىن بارىدىن بارلىق يېتىمسىز مەھسۇلاتلارنى بىكار قىلىپ ئۇلارنىڭ سوئكىتلىرىنى قايتۇرىدۇ.
- UDP ۋە TCP ئىككى يول: ئادەتتىكى جاۋابلار UDP دىن ھەيدىدۇ، ناملىق مۇلازىمەتچى سوئكىتى ۋە قوبۇل بۇفېرى مۇلازىمەتچى بويىچە قايتا ئىشلىتىلىدۇ؛ `tcp` ئالاھىدىلىكى ئېچىلغان بولۇپ ھەرىكەتچى `TcpDriver` نى ئىجرا قىلسا، كېسىش بەلگىسى بار جاۋابلار ئاپتوماتىك ئىككى بایتلىق ئۇزۇنلۇق ئالدىنى بار TCP سوراقلۇقىغا ئايلاندۇرۇلىدۇ.
- سىستېما تەرتىپلىمىسى: `load_system_cfg` Unix تە `/etc/resolv.conf` ۋە `/etc/hosts` نى ئوقۇيدۇ؛ Windows تە `%SystemRoot%\System32\drivers\etc\hosts` نى ئوقۇيدۇ، ھەمىشە `localhost` نىڭ ئايلاش ئادرېسىنى تولۇقلايدۇ. ھۆججەت يوق بولسا `127.0.0.1:53` ۋە بوش مۇلازىمەتچى رەزىمىسىگە قايتىدۇ، ئېتىز ۋە Miri مۇھىتىدا ھەرىكەت ئەينەن ئوخشاش بولىدۇ.

## ھۆججەت رەزىمىسى

- `src/codec.rs`: `QType`، `encode_query`، `decode_reply`، `DnsReply` ۋە قىسىلغان كۆرسىتكۈچ قوغداش.
- `src/conf.rs`: `DnsCfg`، `parse_resolv_conf`، `parse_host_file` ۋە `load_system_cfg`.
- `src/cache.rs`: `DnsCache`، `QueryKey`، LRU ئورۇن جەدىۋىلى ۋە يولدا سوراۋ بىرلەشتۈرۈش.
- `src/resolver/`: `Resolver`، مۇلازىمەتچى رەزىمىسى، مەخزەن، UDP سوراقلۇق ۋە TCP قايتۇرۇشنىڭ مەسئۇلى؛ `mod.rs` ئورتاق ھال ۋە يەككە سوراقلۇق كىرىش ئۇقىنى، `future.rs` تەييار ياكى ئىجرا قىلىنماقتا بولغان قايتۇرۇش تۈرىنى، `udp.rs` ۋە `tcp.rs` ئىككى يوللۇق يولۇش يوللىرىنى سىيرىدۇ.
- `src/eyeball.rs`: ئادرېس ئالماشتۇرۇش، قوش stack ھەل قىلىش يارىشمىسى ۋە ئۇلىنىش يارىشمىسى.
- `examples/dns_resolve.rs`: ھەل قىلىش، ئادرېس ئالماشتۇرۇش ۋە يارىشمىنىڭ تولۇق كۆرسىتىلىشى.

## ئىشلىتىش ۋە ئارائۇز

تۆۋەندىكى تولۇق ئىجرا قىلىنالايدىغان مىسال `examples/dns_resolve.rs` غا ماس كېلىدۇ:

```rust
//! بىر قوش ستېك دۆمىن نامىنى چۈشەندۈرۈپ، ئېرىشكەن ئادرېسلارغا مۇسابىقە يۈرۈشتۈرىدۇ.
//!
//! پروگرامما دېتېرمنىستىك ھەمىرىكە مەنبەسى ئارقىلىق يۈرىدۇ: بىر مەھسۇلات ناملىق مۇلازىمەتچى رولىنى ئوينايدۇ، چۈشەندۈرگۈچ ئىسسىق
//! توردا ھەقىقىي دەپېرلارنى يولۇپ-ئالىدۇ، ئىجراچى ئىسسىق سائەتنى ئىلگىرى سۈرىدۇ. شۇڭا كۆرسىتىلگەن ئادرېس تەرتىپى ھەر قانداق
//! پلاتفورمىدا بىر خىل بولىدۇ.
//!
//! `--features tcp` ئېچىلغاندىن كېيىن، مىسال تاشقى [`hio_dns::connect_happy`] ئارقىلىمۇ چۈشەندۈرۈپ
//! ۋە ئۇچۇر ئورنۇقۇشىدۇ: ئالدى بىلەن TCP ئارقىلىق كېسىلگەن UDP جاۋابىنى قايتا سىنايدۇ، ئاندىن ئوخشاش ئۇچۇر مۇسابىقىسىنى قوللىنىدۇ.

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

/// مىسال ئۇچۇرنىڭ پورتى.
const PORT: u16 = 8080;
/// مىسال مۇلازىمەتچى تەرىپىدىن قايتا قىلىنغان ھەر بىر جاۋابنىڭ TTL.
const TTL: u32 = 60;

/// باغلانمىغان بىر توكرى سوئكىتنى ئېچىپ ئالىدۇ.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// ئايلاش ۋاقىتلىق پورتتا بىر دەپېر سوئكىتىنى باغلايدۇ.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// جاۋاب بەلگىسى سۆزىنى قۇرۇش، ئىختىيارىي كېسىش بەلگىسىنى قويىدۇ.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` دىن كەلگەن سوراقلارنى قايتۇرۇش، بىر ئايلاش ئادرېس جاۋابى قوشۇش.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // سوراقلۇقنىڭ ئاخىرىدىكى EDNS0 OPT جاۋابقا قايتا كۆرسىتىلمەيدۇ.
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

/// `A` غا `127.0.0.1`، `AAAA` غا `::1` جاۋاب قايتۇرۇش، ھەلق تاشلىنىشتىن بۇرۇنچە داۋاملىشىدۇ.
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

## ھەل قىلىش ئارائۈزىسى

`Resolver::resolve` مۇلازىمەتچى رەزىمىسى، TTL مەخزەن، ئۈستىدە بىرىكتۈرۈش، UDP سوراقلۇق تەرتىپى بويىچە قىممەت ئالىدۇ، سورالغان تۈرنىڭ ئادرېس رۈزىمىسى `AddrList` نى (`SmallVec<[IpAddr; 4]>`، ئادەتتىكى بىر تۆت ئادرېس ھەس ئىگىلەيمەيدۇ) قايتۇرىدۇ. دۆمىن نامى مەلۇم كىچىك ھەرپلەرگە ئايلاندۇرۇلۇپ، ئاخىرقى نۇقتا چىقىرىۋېتىلىدۇ؛ IP ئىپادىسى بىۋاسىتە ئۆزىنى قايتۇرىدۇ.

`Resolver::resolve_one` ئوخشاش مۇلازىمەتچى رەزىمىسىنىڭ مۇزىلانما يەككە ئادرېس سىناقچىسى: نام نورماللاشتۇرۇلۇپ، رەزىمە تۈرى پەقەت بىر سورالغان ئائىلە ئادرېسىغا ماس كەلگەندە بىۋاسىتە `IpAddr` نى قايتۇرىدۇ، future قۇرمايدۇ، ئالدىنلا بىلگەن بىرلا ئادرېس كېرەك بولغان چاقىرىغۇچىلارغا ماس كېلىدۇ؛ قالغان ئەھۋاللاردا `None` قايتۇرىدۇ، `resolve` داۋاملاشتۇرۇپ مەخزەن ۋە تورنى سورايدۇ.

ئۇ `ResolveFuture` قايتۇرىدۇ: يەككە ئادرېسلىق مۇلازىمەتچى رەزىمىسىگە كەنگەندە نام نورماللاشتۇرۇش ئۆتىلىدۇ، پەقەت يەككە ئادرېس ساقلىنىپ بىرىنچى پوللېنگدە تەشكىللىنىپ قايتۇرىلىدۇ، رەزىم تەكشۈرۈش ۋە بۇ تەشكىللەشنىڭ ھەممىسى چاقىرىغۇچىغا سىلىنمىسلىنىدۇ؛ مەخزەن ياكى قالغان مۇلازىمەتچى رەزىمىسىگە كەنگەندەمۇ بىرىنچى پوللېنگدە بىۋاسىتە نەتىجە بېرىلىدۇ؛ پەقەت ھەقىقىي سوراقلۇق قوزغىغاندا قۇتىلاش ۋە يولۇش خۇراجى چىقىدۇ، ھەمدە تور ھال مېخانىكى trait object قۇتىسىدا ساقلىنىدۇ، كەلگۈسىكى تۈر ئۇنىڭ كۆزىتىش تۈر پارامېتىرىنى يەنە ئېلىپ يۈرمەيدۇ.

`Resolver::resolve_auto` `tcp` ئالاھىدىلىكى ئېچىلغاندا ئىشلىتىشكى بولىدۇ. ئۇ ئالدى بىلەن ئوخشاش بىر UDP يوللىقىدىن ھەيدىدۇ، كېسىش بەلگىسىنى ئالغاندىن كېيىن ئاپتوماتىك TCP سوراقلۇقىغا ئالماشتۇرىدۇ، تولۇق نەتىجىنى ئوخشاش مەخزەنگە يازىدۇ؛ كېرنل ھەددىدىن ئاشقان دەپېرلارنى ئۆز بۇفېرىغا كېسىپ، شۇڭا كېسىش بەلگىسىسىز بولسىمۇ چۈشەندۈرۈلمەيدىغان جاۋابلارمۇ ئوخشاش يولدىن TCP گە ئالماشتۇرىلىدۇ.

`connect_happy` مۇشۇنداقلا `Resolver::resolve_auto` ئارقىلىق قوش stack ئادرېس ھەل قىلىدۇ، شۇڭا كەسىككەن UDP جاۋاب ئالدى بىلەن TCP نى تاماملايدۇ، ئاندىن ئۇلىنىش يارىشمىسىغا كىرىدۇ.

`connect_happy_with` بۇ ئوخشاش جەريانىنىڭ ئومۇمىي شەكلى: ھەل قىلغۇچى، دومان ۋە ئۈستىلدىن باشقا، `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` نىمۇ قوبۇل قىلىدۇ، چاقىرغۇچى قانداق ئالاقە ئوچۇشنى خالىغاندا ئۆزى بېكىتىدۇ، يېڭغۇچ ئادىرىسى بىلەن بىرگە قايتۇرۇلىدۇ. `connect_happy` بولسا پەقەت `NetCore` ئارقىلىق TCP ئاقىمىنى ئوچۇپ ۋە ئوچۇرۋىلىۋاتقان ئىچكى `dial` ى.

`Resolver<D, C = SystemClock>` نىڭ ۋاقىت ئۆلچىمى ئالماشتۇرغىلى بولىدۇ. `Resolver::new` سىستېما ۋاقىت ئۆلچىمى ۋە ئاساسىي كېشە ئىشلىتىدۇ؛ `Resolver::with_cache` ئۆزلەشتۈرۈلگەن ۋاقىت ئۆلچىمىنىڭ `Rc<DnsCache<C>>` نى قوبۇل قىلىدۇ، سىناش ياكى بارلىق نەتىجىلەرنى ھەمبەھىرلەش ئۈچۈن قولايلىق بولىدۇ؛ `core`، `cfg` ۋە `cache` ماساۋاتتا تور يادرى، تەۋرىم ۋە كېشەنى ئىجارىغا ئالىدۇ.

## كودېر/دېكودېر ئارائۈزىسى

`QType` `A`، `AAAA` ياكى `TXT` نى ئىپادىلىدۇ. `encode_query` چاقىرىغۇچىنىڭ 1232 بایتلىق قۇتىسىدا EDNS0 OPT بار رېكۇرسىپ سوراقلۇقنى يازىپ ئۇزۇنلۇقىنى قايتۇرىدۇ؛ `decode_reply` مەسلىھەت نومۇرى، جاۋاب ئورنى ۋە بېسىلغان كۆرسىتكۈچىنى تەكشۈرۈپ، كېسىش بەلگىسى، ئەڭ كىچىك TTL ۋە ئادرېس خاتىرىسىنى ئايرىۋالىدۇ. `decode_txt_li` ئوخشاش بىر پاكېتنىڭ TXT خاتىرىسىنى چۈشەندۈرىدۇ.

## قۇرۇلما ئارائۈزىسى

`DnsCfg` نام سېۋرى تىزىملىكى، ئىگىز خەرىتىسى، بىر قېتىملىق ۋاقىت چەكلىمى ۋە قايتا سىنىش نۇسخىسىنى ساقلايدۇ. بۇلۇڭچە ۋاقىت چەكلىمى 2 سېكۇنت، قايتا سىنىش ئىككى نۇسخا. `with_host_map` ھەر قانداق `AddrList` غا ئايلاندۇرغىلى بولىدىغان قىممەتنى قوبۇل قىلىدۇ، `HashMap<String, Vec<IpAddr>>` ۋە `parse_host_file` نىڭ نەتىجىسىنى بىۋاسىتە كىرگۈزگىلى بولىدۇ.

`parse_resolv_conf` بىلەن `parse_host_file` سۈپىي ۋاراق ھەل قىلىش فۇنكسىيىلىرى، ھۆججەت سىستېمىسىغا كىرمەيدۇ. `load_system_cfg` پلاتفورما ھۆججەتلىرىنى ئوقۇپ قۇرۇلمىنى تولدۇرىدۇ؛ ھۆججەت بولمىسا لۈپباك مۇلازىمېتىرى ۋە بوش ئات يېرى تىزىملىكى ساقلىنىدۇ.

## باھىيىلىم ئارائۈزىسى

`DnsCache<C = SystemClock>` ئادرېس تىزىملىكىنى `QueryKey` ئاچقۇچ بىلەن ساقلايدۇ. `new` سىستېما ۋاقىت ئۆلچىمىنى ئىشلىتىدۇ، `with_clock` ئۆزلەشتۈرۈلگەن ۋاقىت ئۆلچىمىنى قوبۇل قىلىدۇ؛ بىكالىسى يادر ئورگانى بولغاندا ھەر ئىككىسى `enable_reclaim` نى چاقىرىپ 1 Hz قايتا ئىشلىتىش ھېڭىسىنى تىزىملىتىدۇ. ھېڭى `hio_exec::WeakReclaim` ئارقىلىق ئاجىز سىلانما ساقلايدۇ، كېشە ۋاقىتىنى ئۇزغىنلىتىپ قويمايدۇ، `Drop` دە پۈتۈنلىكچە چىقىرىۋېتىلىدۇ. `insert` سېكۇند دەرىجىسىدىكى TTL بويىچە يېزىلىدۇ، `get` ئوقۇپ LRU تەرتىپىنى يېڭىلايدۇ، `evict_expired` ۋاقتى ئۆتۈپ كېتكەنلىرىنى دەرھال تازىلايدۇ؛ `now_ns`، `len` ۋە `is_empty` كۆزىتىش ئۈچۈن ئىشلىتىلىدۇ.

## يارىشما ئارائۈزىسى

`interleave_addr_li` IPv6، IPv4 ئالماشتۇرۇپ نىشان ئادرېس تىزىملىكىنى ھاسىل قىلىدۇ.

`race_resolve` ئىككى تۈرلىك ئادرېسنى پاراللېل ھالدا ھەل قىلىدۇ. `A` ئالدى بىلەن تەۋسىلگەندە `AAAA` غا 50 مىللىسېكۇنتلۇق قوغلىشىش ۋاقتى بېرىلىدۇ؛ `AAAA` ئالدى بىلەن تەۋسىلگەندە `A` داۋاملىشىپ، IPv4 ئەلۋەگە ئۆتۈش تىزىملىكىنى ساقلاپ قالىدۇ. `tcp` ئالاھىدىلىكى ئېچىلغاندىن كېيىن `race_resolve_auto` مۇ تەمىنلىنىدۇ، UDP كېسىلىپ قالغاندا ئاپتوماتىك ھالدا TCP سوراۋغا قايتىدۇ.

`race_connect` بېرىلگەن ئارىلىقتا بىر-بىرلىن ئۇلىنىش سىناقلىرىنى باشلايدۇ، بىرىنچى مۇۋەپپەق نەتىجە قايتقاندىن كېيىن قالغان ۋەزىپىلىرىنى بىكار قىلىدۇ.

`connect_happy_with` `tcp` ئالاھىدىلىكى ئېچىلغاندا ئىشلىتىشكە بولىدۇ، ھەل قىلىش، ئادرېس ئارىلاشتۇرۇش ۋە ئالاقە سىناق مۇسابىقىسىنى بىر چاقىرىشقا بىرلەشتۈرىدۇ، چاقىرغۇچى `dial` نى تەمىنلىدۇ، يېڭغۇچ ئالاقە ۋە قارشى تەرەپ ئادىرىسى قايتۇرۇلىدۇ. `connect_happy` ئۇنىڭ ئىچكى TCP نەشرى، بىۋاسىتە `D::Sock` قايتۇرىدۇ.

## ئىقتىدار سىنىق تەپسىلاتى

${ ./bench/detail.md }
