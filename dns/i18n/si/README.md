# hio_dns

hio හි DNS විභේදන මට්ටමය. එය තනි-කර්නල් අසමහර භාවිතාකරණ වේලාවේදී දෘශ්‍ය නාම ප්‍රශ්න අවසානයට ගෙන යයි; `getaddrinfo` වැනි සමකාලීය ආවේනික අභ්‍යන්තර ත්‍රි-කර්ම පුළියට යවන්නේ නැත. සොකට් [hio_net](https://docs.rs/hio_net) සිට ලැබේ; විශාය-ප්‍රයෝජ්‍යක ධාවක ගිවිසුම [hio_trait](https://docs.rs/hio_trait) සිට ලැබේ.

විමසුම් පණිවිඩ නිශ්චිත stack buffer එකකට ලියන අතර, ප්‍රතිචාර මුල් පණිවිඩ මත විග්‍රහණය කරයි; විග්‍රහණ ප්‍රතිඵල TTL අනුව මූලය තුළ තැන්පත් කරන අතර, එකම නාමය සඳහා සමකාලීය විමසුම්වලට ජාල පණිවිඩය එකක් පමණි යවයි. ද්වි-ස්ථර නාම RFC 8305 අනුව `A` සහ `AAAA` සමාන්තරව විග්‍රහණය කරන අතර, අදාළ-පිළිවෙල ලිපින ලැයිස්තුවක් හරහා ඉක්මන්තර ඒකාබද්ධය සිදු කරයි.

default එක UDP පමණි. `tcp` feature එක enable කළ පසු `resolve_auto`, `connect_happy` සහ `connect_happy_with` එකතු වන අතර, truncated responses ස්වයංක්‍රීයව TCP queries ලෙස query වේ.

## කාර්ය සාධනය ඇගයීම

${ ./bench.md }

## මූලික විශේෂතා

- Heap-රහිත සම්බන්ධිත සංචික-විසංචික: `encode_query` ප්‍රශ්නය 1232 බයිට තරපට සංයුක්තයට ලියයි, EDNS0 OPT සටහනක් සමඟ 1232 බයිට UDP පාර්ශ්ව භාරයක් දැක්වීමක් එකතු කරයි; `decode_reply` ප්‍රතිචාරය මුල් ස්ථානයේ කියවයි, OPT ඉවත් කරයි. සංපීඩිත යතුරු ප්‍රතිශේෂ පසුපිට ප්‍රවේශයට පමණක් අවසර දේ; චලන ගණන, ඉලක්ක සීමා සහ නාම උඳුරු සෑම ගැනීමකම සීමා ඇත; අසරණ චක්‍රයේ යතුරු `PointerLoop` හෝ `MalformedPkt` ලෙස ප්‍රතිඵල වේ.
- සංචිත TTL cache: නිශ්චිත ඉහළ සීමාවක් සහිත ද්වි-දාම LRU; ස්ථාන free list එකකින් නැවත භාවිතා කරන අතර, cache සීමාවට ළඟා වූ පසු නොවැඩිවේ. සෑම ප්‍රවේශයකටම නිශ්චිත ඉවත්වීමේ කාලය තිබේ; 1 Hz ඉවත්වීමේ hook එක ඉවත්වූ ප්‍රවේශය ඉවත් කරයි.
- විමසුම්-මාර්ග සංයුක්තිය: එකම `(නාම, ආකාරය)` සඳහා සමකාලීය විමසුම් `Notify` එකක් බෙදාගනී, පළමු අභිමතා පමණි ජාලයට පිවිසෙන අතර, අන් අභිමතා අවදි වූ පසු එකම ප්‍රතිඵලය කියවයි. නායකයා අහෝසි වූ විට කාල-තෘප්තිය ප්‍රතිඵලය ද ප්‍රකාශනයේ; පසුව ආ අභිමතා සදහට සිරවෙයි නැත.
- ද්වි-භේද ඉවසීම: `AAAA` සහ `A` එකටම ප්‍රශ්න කිරීම. `A` පළමුව සාර්ථක වූ විට `AAAA` ට 50 මිලි තත්පරක පසුකරුම කාලයක් ලැබේ; `AAAA` පළමුව සාර්ථක වූ විට `A` ප්‍රශ්න කිරීම දිගටම කරගනී, මන්දකි හැම IPv6 උත්සාහයක් අසාර්ථක වූ පසුව IPv4 ලැයිස්තුවක් පමණක් පසුබෑමට ඇත. එකම භේදයක් අසාර්ථක හෝ ෂුන්‍යය වූ විට අනෙක් භේදය එයම ස්වයං ප්‍රශ්න සීමා කාලය දක්වා දිගටම දැරී, එකම භේදයක් අසාර්ථක වීමෙන් ඉදිරිපිට සිතියමක් නැත. සම්බන්ධ කිරීමේදී IPv6, IPv4 අන්තර්වෙත ලෙස ගොනු කළ යුතුය, 250 මිලි තත්පරක ප්‍රවේශයකින් උත්සාහ ආරම්භ කරයි; එකම දිවෙන උත්සාහය අසාර්ථක වූ විට ඉහළ අඩ්‍රස එක සෑම ආරම්භයක්ම ඉක්මනින් කරයි, පළමුව සාර්ථක සම්බන්ධය සියලු අසාර්ථක කාර්යයන් අවලංගු කරයි සහ ඒවායේ සොකට් ප්‍රතිස්ථාපනය කරයි.
- UDP සහ TCP මාර්ග දෙක: සාමාන්‍ය ප්‍රතිචාර UDP හරහා යයි, නාම සේවාක සොකට් සහ ප්‍රයෝජ්‍යක බෑෆර් සේවාක අනුව නැවත භාවිතා කරයි; `tcp` විශේෂය ක්‍රියාත්මක කළ හා ධාවකය `TcpDriver` සම්පූර්ණ කළ විට, ආකෘතික අංකනය සහිත ප්‍රතිචාර ස්වයංක්‍රීයව දෙ-බයිට දිග අගය ආරම්භය සහිත TCP ප්‍රශ්න වලට වෙනස් කරයි.
- පද්ධති වින්යාසය: `load_system_cfg` Unix-ේදී `/etc/resolv.conf` සහ `/etc/hosts` කියවයි; Windows-ේදී `%SystemRoot%\System32\drivers\etc\hosts` කියවයි, සහ `localhost` හි පසුපිට අඩ්‍රස සෑම විටම එකතු කරයි. ගොනු නොමැති විට `127.0.0.1:53` සහ ෂුන්‍ය උතුරු ලැයිස්තුවක් දක්වා පසුබැඹීම, සැන්ඩ්බොක්ස් සහ Miri වාතයේදී හැසිරීම එකම ලෙස පවතී.

## ගොනු සැලැස්ම

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` සහ සම්පීඩන නිමේශක ආරක්ෂාව.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` සහ `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU ශුන්‍ය-ස්ථාන පටුනාව සහ විමසුම්-මාර්ග සංයුක්තිය.
- `src/resolver/`: `Resolver`, උතුරු ලැයිස්තුව, ස්පන්දු, UDP ප්‍රශ්න සහ TCP පසුබෑම සඳහා වගා කළ යුතුය; `mod.rs` හි බෙදන ලද තත්ත්වය සහ තනි ප්‍රශ්න ප්‍රවේශය, `future.rs` හි සූදානම් හෝ අවලංගු ප්‍රතිපිටපත් ආකාරය, `udp.rs` සහ `tcp.rs` අනුරූපී ලෙස විෂම ප්‍රවේශ දෙක.
- `src/eyeball.rs`: ලිපින අදාළ-පිළිවෙල, ද්වි-ස්ථර විග්‍රහණ ඉක්මන්තරය සහ ඒකාබද්ධ ඉක්මන්තරය.
- `examples/dns_resolve.rs`: විග්‍රහණය, ලිපින අදාළ-පිළිවෙල සහ ඉක්මන්තරය සඳහා සම්පූර්ණ උදාහරණය.

## භාවිතය සහ අතුරු මුහුණ

පහත සම්පූර්ණ චලනය විය හැකි උදාහරණය `examples/dns_resolve.rs` අනුවයි:

```rust
//! ද්වි-භේද ආරම්භයක් විභේදනය කර ලැබෙන අඩ්‍රසයන් ඉවසීමක් ආරම්භ කරයි.
//!
//! ක්‍රියාවලිය නිශ්චිත මතක පසුපසු වේලාවක චලනය වේ: එකම කාර්යයක් නාම සේවාකයක් ලෙස ක්‍රියා කරයි, විභේදකය සමහර
//! ජාලය හරහා ප්‍රතිදාන දත්ත පාකුල් භාර දේ, චලකය සමහර කාලය ඉදිරියට ගෙන යයි. එබැවින් ඕනෑම
//! ක්ෂේත්‍රයක මුද්‍රණ කළ අඩ්‍රස අනුපිළිවෙල සමාන වේ.
//!
//! `--features tcp` ක්‍රියාත්මක කළ විට, උදාහරණය [`hio_dns::connect_happy`] හරහා විභේදනය කිරීමටද
//! සහ සම්බන්ධයක් කිරීමටද: එය TCP-ෙන් ආකෘතික UDP පිළිතුරු නැවත උත්සාහ කරයි, පසුව සමාන සම්බන්ධ ඉවසීමකට යොදයි.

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

/// උදාහරණ සම්බන්ධයේ දුරාවලය.
const PORT: u16 = 8080;
/// උදාහරණ සේවාකය ප්‍රමාණවත් කරන සෑම පිළිතුරකම TTL.
const TTL: u32 = 60;

/// අනභිඥිත ස්ත්‍රිත සොකට් එකක් විවෘත කරයි සහ භාර ගනී.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// පසුපිට අර්ධ-කාලීන දුරාවලයක දත්ත පාකුල් සොකට් එකක් අඩංකු වේ.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// පිළිතුරු අංකනය සංයෝජනය කරයි, විකල්ප ආකෘතික අංකනය සකසයි.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` හි ප්‍රශ්නය නැවත ප්‍රතිදාන කරයි, පසුපිට අඩ්‍රස උත්තරයක් සමඟ.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // ප්‍රශ්න අවසානයේ EDNS0 OPT පිළිතුරට නැවත ප්‍රතිදාන නොවේ.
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

/// `A` ට `127.0.0.1` පිළිතුරු දේ, `AAAA` ට `::1` පිළිතුරු දේ, චක්‍රය හැසිරවෙනතුරු.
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

## විග්‍රහණ අතුරු-පUIViewරුව

`Resolver::resolve` උතුරු ලැයිස්තුව, TTL ස්පන්දු, දිවෙන සංයෝජනය, UDP ප්‍රශ්න අනුපිළිවෙලට අගය ලබා ගනී, ඉල්ලන භේදයේ අඩ්‍රස ලැයිස්තුව `AddrList` (`SmallVec<[IpAddr; 4]>`, සාමාන්‍ය එක-භාගයක් හෝ හතරක් අඩ්‍රස heap නොගනී) ප්‍රමාණවත් කරයි. ආරම්භ සෑම අකුරක්ම ධ්‍යාත විය හැකි ආකාරයෙන් වෙනස් කර අවසාන කරුණු ඉවත් කරයි; IP ලියකිරීම් සෑම තමන්ම ප්‍රමාණවත් කරයි.

`Resolver::resolve_one` සමාන උතුරු ලැයිස්තුවේ සමකාලීය තනි-අඩ්‍රස සිදුවීමයි: නාමය නිෂ්කර්ම සෑම ආකාරයෙන්ම වේනම්, සහ ලැයිස්තු අභ්‍යන්තරය ඉල්ලන භේදයේ තනි අඩ්‍රසයක් පමණක් ඡායා කරයිනම් `IpAddr` සෑම ප්‍රමාණවත්, future නොනිර්මාණය, එක් අඩ්‍රසයක් පමණක් අවශ්‍ය භාගයන් සඳහා සුදුසුයි; අනෙක් ආකාරයන් `None` ප්‍රමාණවත්, `resolve` ස්පන්දු සහ ජාලය ප්‍රශ්න කරයි.

එය `ResolveFuture` ප්‍රමාණවත් කරයි: තනි-අඩ්‍රස උතුරු ලැයිස්තු සංයෝජනය නාම නිෂ්කර්ම ඉවත් කරයි, තනි අඩ්‍රසයක් පමණක් ගබඩා කර ප්‍රථම ද්වාරනයේදී සංයෝජනය කරයි, ලැයිස්තු පිසුම් සහ මෙම සංයෝජනය ඡායකයට ආන්තික වේ; ස්පන්දු හෝ අනෙක් උතුරු ලැයිස්තු සංයෝජනය සමානව ප්‍රථම ද්වාරනයේදී සෑම ප්‍රතිඵලයම ලබා දේ; සැබෑවට ප්‍රශ්නය ආරම්භ කිරීම පමණක් බැගුණු සහ ප්‍රවේශ මිල ගණන දරයි, සහ ජාල ස්ථිතිය ඡන්ත්‍ර භාගයක් ලෙස බැගුණු, අනාගත ආකාරය නැවත එහි නිශ්චිත ආකාර පරාමිතිය හදිසියෙන් ගනී.

`Resolver::resolve_auto` `tcp` විශේෂය ක්‍රියාත්මක විට දියත් වේ. එය සමාන UDP මාර්ගය පළමුව යයි, ආකෘතික අංකනය ලැබූ විට ස්වයංක්‍රීයව TCP ප්‍රශ්නයට වෙනස් කරයි, සහ සම්පූර්ණ ප්‍රතිඵලය එකම ස්පන්දුවට ලියයි; නුකුලය දිගුවූ දත්ත පාකුල් තම බෑෆර් දක්වා ආකෘතික කරයි, එබැවින් ආකෘතික අංකනය නොමැති නමුත් විභේදනය නොහැකි ප්‍රතිචාර, සමානව TCP-ට වෙනස් කරයි.

`connect_happy` ද `Resolver::resolve_auto` හරහා ද්වි-ස්ථර ලිපින විග්‍රහණය කරයි, එබැවින් කපන ලද UDP ප්‍රතිචාරය මුලින් TCP හරහා සම්පූර්ණ කර පසුව ඒකාබද්ධ ඉක්මන්තරයට පිවිසේ.

`connect_happy_with` යනු එකම flow එකේ generic form එකයි: resolver, domain සහ port වලට අමතරව `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` ද පිළිගනී; caller connection establish කරන ආකාරය තීරණය කරන අතර, winner එක එයේ address එකත් සමඟ return වේ. `connect_happy` යනු `NetCore` භාවිතයෙන් TCP stream එක open කර take over කරන built-in `dial` ය.

`Resolver<D, C = SystemClock>` හි clock එක replace කළ හැක. `Resolver::new` system clock සහ default cache භාවිතා කරයි; `Resolver::with_cache` custom clock සහිත `Rc<DnsCache<C>>` පිළිගනී, testing හෝ existing results බෙදාහැරීම සඳහා ප්‍රයෝජනවත්ය; `core`, `cfg` සහ `cache` යනු network core, config සහ cache borrow වේ.

## encode/decode අතුරු-පUIViewරුව

`QType` `A`, `AAAA` හෝ `TXT` දක්වා දේ. `encode_query` කැඳවන්නාගේ 1232 බයිට සංයුක්තයක EDNS0 OPT සහිත ප්‍රතිපිළිපතුවක් ලියයි සහ දිග ප්‍රමාණවත් කරයි; `decode_reply` කාර්ය අංකය, ප්‍රතිචාර අංකනය සහ සංපීඩිත යතුරු පරීක්ෂා කරයි, ආකෘතික අංකනය, අවම TTL සහ අඩ්‍රස අභ්‍යන්තර ඉවත් කරයි. `decode_txt_li` සමාන පාකුලක TXT අභ්‍යන්තර විශ්ලේෂණය කරයි.

## වින්‍යාස අතුරු-පUIViewරුව

`DnsCfg` නාම සර්වර ලැයිස්තුව, හොස්ට් මාපනය, තනි අවසාන කාලය සහ නැවත උත්සාහ වේලා ගණන සුරැකීය. මූලික අවසාන කාලය සනිඳි 2 වන අතර, වේලා 2ක් නැවත උත්සාහ කෙරේ. `with_host_map` `AddrList` කට පරිවර්තනය කළ හැකි ඕනු වටිනාකමක් පිළිගනී; `HashMap<String, Vec<IpAddr>>` සහ `parse_host_file` හි ප්‍රතිඵල සෘජුවම ඇතුළත් කළ හැක.

`parse_resolv_conf` සහ `parse_host_file` ඛණ්ඩ text විශ්ලේෂණ ක්‍රියාකාරකයි, ගොනු පද්ධතියට පිවිසෙයි නැත. `load_system_cfg` platform ගොනු කියවා වින්‍යාසයට යෙදයි; ගොනුව නොමැති විට loopback සේවකය හා හිස් ආරක්ෂණය රැඳී සිටී.

## cache අතුරු-පUIViewරුව

`DnsCache<C = SystemClock>` යනු `QueryKey` key භාවිතයෙන් address lists store කරයි. `new` system clock භාවිතා කරයි, `with_clock` custom clock පිළිගනී; දෙකම core context එකක ඇති විට `enable_reclaim` කියවා 1 Hz reclaim hook එක register කරයි. hook එක `hio_exec::WeakReclaim` හරහා weak reference hold කරන අතර, cache lifetime වැඩි නොකරයි, `Drop` විට unregister වේ. `insert` second-level TTL සමඟ write කරයි, `get` read කර LRU order refresh කරයි, `evict_expired` expired entries වහාම clean කරයි; `now_ns`, `len` සහ `is_empty` observation සඳහා භාවිතා වේ.

## ඉක්මන්තර අතුරු-පUIViewරුව

`interleave_addr_li` IPv6, IPv4 අදාළ-පිළිවෙලින් ඉලක්ක ලිපින ලැයිස්තුවක් උපයෝජනා කරයි.

`race_resolve` ලක්ෂ්‍ය ප්‍රභේද දෙක සමාන්තරව පැහැදිලි කරයි. `A` පළමුව ලැබෙන විට `AAAA` ක්ට් මිලිසැක 50 ක් වාගු කාලය ලැබේ; `AAAA` පළමුව ලැබෙන විට `A` දිගටම ද්‍රව්‍යන් ප්‍රතිසමායෝජනය කරන අතර IPv4 ප්‍රතිපායක ලැයිස්තුව රඳවා ගනී. `tcp` ගුණාංගයක් සක්‍රිය කරන විට, UDP ඛන්දන වන විට TCP විමසුම් වෙත ස්වයංක්‍රීයව ප්‍රතිපායනය වන `race_resolve_auto` ද පිරිනමයි.

`race_connect` දැක්වූ පරතරයෙන් එකක්-එකක් ඒකාබද්ධ උත්සාහයන් අරඹයි, ප්‍රථම සාර්ථක ප්‍රතිඵලය ආපසු පැවැත්වූ පසු අනෙක් කාර්යයන් ඉවත් කරයි.

`connect_happy_with` යනු `tcp` feature on වූ විට available වන අතර, resolution, address interleaving සහ connection racing එක call එකකට combine කරයි; caller `dial` සපයන අතර, winning connection සහ peer address return වේ. `connect_happy` යනු එහි built-in TCP version වන අතර, සෘජුව `D::Sock` return කරයි.

## කාර්ය සාධනය ඇගයීම් විස්තර

${ ./bench/detail.md }
