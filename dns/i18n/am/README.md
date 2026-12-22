# hio_dns

የhio DNS ማብራሪ ሥርዓት። በአንድ-ኮር አሲንክሮነስ ራነታይም ውስጥ የዴታ ማግኘትን ያጠናቅቃል፣ `getaddrinfo` የመሳይ ግጭታዊ ጥላ ወደ ሽፍት ግምገማ አያሳል። ሶኬቶች [hio_net](https://docs.rs/hio_net) ከሚዞሩ፣ የመቀበል-መልቀቅ ዳይቨር ልማድ [hio_trait](https://docs.rs/hio_trait) ከሚዞሩ።

የማግኛ መልእክቶች በቋሚ ስታክ ባፍር ይጻፋሉ፣ መልሶች በመጀመሪያው መልእክት ላይ ይገለጹ፤ ግለጫ ውጤቶች በቶታል ጊዜ (TTL) በኮር ውስጥ ይቀመጣሉ፣ ልክ በተፈላጊ ጊዜ ተፈላጎት ጥያቄዎች አንድ ጊዜ ብቻ መረብ መልእክት ይልካሉ። ድብልቅ-ስታክ ሞዶዎች በRFC 8305 መሰረት `A` ከ `AAAA` ጋር በአንድ ጊዜ ይገለጹ፣ ከዚያም በተዘምተው አድራሻ ዝርዝር ተጋጣሚ ማገጣጠሚያ ይገነባል።

በዘክክሮ UDP ብቻ ይጠቀማል። `tcp` ባህሪ ሲከፈት `resolve_auto`፣ `connect_happy` እና `connect_happy_with` ይጨምራሉ፣ ተቋረጩ ግባዎች ወደ TCP ጥያቄዎች በራስ-ራስ ይቀያየራሉ።

## ፍጥነት ግምገማ

${ ./bench.md }

## ዋና ባህሪያት

- ያለሕትም ምርጫ/ግልባጻ፦ `encode_query` ጠያቂውን ወደ 1232 ባይት ስታክ ሱፍ ያስገባል፣ EDNS0 OPT ምዝገባ 1232 ባይት UDP ንጽህና ያገልግላል፤ `decode_reply` መልሱን በራሱ ቦታ ይነበባል እና OPT ይቃረባል። የመጭመቅ አመራሮች ቁልፎች ብቻ በቋሚ ኃይል ወደ ጀርባ መጓዝ ይችላሉ፤ የጓዝ ጊዜ፣ የዓላይ ሽፍት እና የስም ርዝመት ሁሉም ወሰን አላቸው፤ ነጋቢ የዘውግ አመራሮች `PointerLoop` ወይም `MalformedPkt` ያገኛሉ።
- ቀጣይ ቶታል-ጊዜ ካሽ፦ ቋሚ ገደብ ያለው ሁለት-ቅርንጫፍ ሲ.አሪ.ውይ፣ ሴቶች ከተጠግቀዉ ሰንሰለት ይጠቀማሉ፣ ካሽ ወደ ወሰን ገባ በኋላ አይጨምርም። እያንዳንዱ ተከታያ ልክ ጫና ጊዜ ይመዘገባል፣ 1 Hz ቅረት ሕብሪ ያገጉ ተከታዮችን ያደንቃል።
- በጊዜ ላይ ያሉ ጥያቄዎች ማጣመር፦ ልክ `(domain, type)` ያሉ ተፈላጎት ጥያቄዎች አንድ `Notify` ይጋራሉ፣ የመጀመሪያው ጠቋዊ ብቻ መረብ ይነሣል፣ የሚቀጥሉት ጠቋዮች በተቀባሉ በኋላ ተመሳሳዩ ውጤት ያነብባሉ። ጠቅላላው ተቆርጠው ከሆነ የጊዜ ማለፊያ ውጤት ይለጥፋል፣ የተቀመጡት ተከታዮች ለሁልጊዜ አይቆዩም።
- ሁለት-ቅርጽ ፍጥነት ውድ፦ በተመሳሳይ ጊዜ `AAAA` እና `A` ይጠይቃሉ። `A` ቀርቶ ሲተሳክፍ `AAAA` 50 ሚሊሰከንድ የመሳተፊ ጊዜ ይቀበላል፤ `AAAA` ቀርቶ ሲተሳክፍ `A` ጥያቄውን ይቀጥላል፣ ሁሉም IPv6 ፈተኔዎች ሲጥፉ IPv4 ምዝገባ ብቻ እንደ ደረሰኝ እንዲኖር ለሆነው ምክንያት። አንዱ ቡድን ሲጥፋ ወይም ባዶ ሲሆን ሌላኛው ቡድን እስከ ጥያቄ ጊዜ ፈሳሽ ድረስ ይቀጥላል፣ በአንድ ቡድን ጥፋት ምክንያት በቀላሉ አይቀርም። የማገናኛ ጊዜ ላይ IPv6፣ IPv4 በተለያዩ ሁነታ ይተዋወቃሉ፣ በ250 ሚሊሰከንድ ማብ መካከል ፈተኔ ይጀምራሉ፤ አሁን ባለው ፈተኔ ሲጥፍ ቀጣይ አዶሮ ወዲያውኑ ይጀምራል፣ የመጀመሪያው ተሳክቶ ማገናኛ ሁሉንም የጥፋ ግብረ-ጥላ ይሰርጣል እና ሶኬቶቻቸውን ይሰረዛል።
- UDP እና TCP ሁለት መንገዶች፦ የመደበኛ መልስ UDP ይሄዳል፣ የስም ማገናኛ ሶኬት እና የመቀበል ማከማቻ በማገናኛ ይሳለላሉ፤ `tcp` ባህሪ ሲከፈት እና ዳይቨር `TcpDriver` ሲፈጽም፣ ቆጣቂያ ቅርጫት ያላቸው መልሶች ወደ ሁለት-ባይት ርዝመት ቅድመ-አባላት TCP ጥያቄ በራስ-ራስ ይቀያየራሉ።
- የስርዓት ቅጣት፦ `load_system_cfg` በUnix `/etc/resolv.conf` እና `/etc/hosts` ያነብባል፤ በWindows `%SystemRoot%\System32\drivers\etc\hosts` ያነብባል፣ እሁንም `localhost` የሁጃ አዶሮ ያክላል። ፋይል ሲጠፋ `127.0.0.1:53` እና ባዶ ምዝገባ ወደ ደረሰኝ ይቀራል፣ በሳንድብክስ እና Miri አካባቢ ተግባር ይመሳሳላል።

## የፋይል ቅርጫት

- `src/codec.rs`፦ `QType`፣ `encode_query`፣ `decode_reply`፣ `DnsReply` እና የጥቃዕት ግሌጭት ጥበቃ።
- `src/conf.rs`፦ `DnsCfg`፣ `parse_resolv_conf`፣ `parse_host_file` እና `load_system_cfg`።
- `src/cache.rs`፦ `DnsCache`፣ `QueryKey`፣ LRU ሴት ሰንሰለት እና በጊዜ ላይ ያሉ ጥያቄዎች ማጣመር።
- `src/resolver/`፦ `Resolver`፣ ምዝገባ፣ ማከማቻ፣ UDP ጥያቄ እና TCP ደረሰኝ ይቆጣጠራል፤ `mod.rs` የተጋራ ሁኔታ እና የተራ ጥያቄ መግቢያ፣ `future.rs` ዝግጁ ወይም ያልጨረረ መልስ አይነት፣ `udp.rs` እና `tcp.rs` ለሁለት ማስጓጋያ መንገዶች በተለየ።
- `src/eyeball.rs`፦ አድራሻ ማዘመ፣ ድብልቅ-ስታክ ግለጫ ምርጥ እና ማገጣጠሚያ ምርጥ።
- `examples/dns_resolve.rs`፦ ሙሉ ማሳያ ግለጫ፣ አድራሻ ማዘመ እና ምርጥ።

## አገልጋዮታት እና መስኮታት

የሚከተለው ሙሉ የሚሠራ ማሳያ `examples/dns_resolve.rs` ተቀርክቶል፦

```rust
//! የሁለት-ቅርጽ ዴታ ማብራሪ እና ያገኙት አዶሮዎች ላይ ፍጥነት ውድ መጀመሪያ።
//!
//! ፕሮግራሙ በወላጅ ሕትም ላይ ይሰራል፦ አንድ ግብረ-ጥላ የስም ማገናኛ እንደሆነ ይጫወቃል፣ ማብራሪው በሞክ ሀበቅ
//! ሀበቅ እና ትክክል ግብጽ ምልክቶችን ይላካል እና ይቀበላል፣ ኤክሴኩተሩ ሞክ ሰዓትን ያሳድጋል። ስለዚህ የተቀመጡ አዶሮዎች ቅጽፍ በማንኛውም
//! ፕላትፎርም ላይ ይመሳሳሉ።
//!
//! `--features tcp` ሲከፈት፣ ናሙረው በተጨማሪ [`hio_dns::connect_happy`] በኩል ማብራሪ
//! እና ማገናኛ ያደርጋል፦ ቀላል ቆጣቂያ ያላቸው UDP መልሶችን በTCP ያድጋል፣ ከዚያ ሁለቱም ተመሳሳይ የማገናኛ ፍጥነት ውድ ይተግብራል።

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

/// የናሙራ ማገናኛ ፖርት።
const PORT: u16 = 8080;
/// የናሙራ ማገናኛ ሁሉም መልሶች TTL።
const TTL: u32 = 60;

/// ያልተተሳሰረ ስትሪሚንግ ሶኬት መክፈቻ እና መቆጣጠሪያ።
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// በሁጃ ጊዜያዊ ፖርት ላይ የግብጽ ሶኬት መተገብያ።
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// የመልስ ቅርጫት ቃን መገንባት፣ ቆጣቂያ ቅርጫ ተፈላጊ ከሆነ።
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` ጠያቂን ወደ መልስ መመለስ፣ አንድ የሁጃ አዶሮ መልስ ስጋ።
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // በጥያቄ መጨረሻ ላይ ያለው EDNS0 OPT ወደ መልስ አይመልሰም።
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

/// `A` ወደ `127.0.0.1`፣ `AAAA` ወደ `::1` ያሉ መልሶች፣ እስከ ዘውጉ ተስፋሮ ድረስ።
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

## የግለጫ ንድፊ

`Resolver::resolve` በምዝገባ፣ TTL ማከማቻ፣ የተጓዙ ማስተገጋጫ፣ UDP ጥያቄ ቅጽፍ ዋጋ ይሰጣል፣ የተጠየቀውን አይነት የአዶሮ ምዝገባ `AddrList` (`SmallVec<[IpAddr; 4]>`፣ የተለመዱ 1-4 አዶሮዎች ሕትም አይጠቀሙም) ይመልሳል። ዴታዎች ወደ ትንሽ-አዝዥ ይቀየራሉ እና መጨረሻውን ቆይ ይወገዳል፤ IP ቃፋዎች በራሳቸው ይመልሳሉ።

`Resolver::resolve_one` በተመሳሳይ ምዝገባ ጊዜ-ረጅም አንድ-አዶሮ መፈተኛ ነው፦ ስም ተመሳሳይ ከሆነ እና ምዝገባ ንዑስ አንድ ነብረት አዶሮ ብቻ ሲያሳይ `IpAddr` በቀጥታ ይመልሳል፣ ፊዩር አይፈጥርም፣ ለአንድ አዶሮ ብቻ እንደሚፈልግ የሚፈልግ ተጠቃሚዎች ይበልጥ ይስፋ። ሌሎች ሁኔታዎች `None` ይመልሳሉ፣ `resolve` ማከማቻ እና ሀበቅን ይቀጥላል።

`ResolveFuture` ይመልሳል፦ አንድ-አዶሮ ምዝገባ ሲሁኑ ስም ማስተካከያ ይቃረባል፣ አንድ አዶሮ ብቻ ይቆጥራል እና በመጀመሪያ ፖሊንግ ጊዜ ይሰጠዋል፣ ምዝገባ ፍረግ እና ይህ ምድረግ በተጠቃሚው ውስጥ ይሞግላሉ፤ ማከማቻ ወይም ሌሎች ምዝገባዎች ሲሁኑ በመጀመሪያ ፖሊንግ ጊዜ ውጤት በቀጥታ ይሰጣል፤ እውነተኛ ጥያቄ ሲጀምር ብቻ ውሽጥ-ገባ እና ማስጓጋት ወጪ ይከሰታል፣ እና የሀበቅ ሁኔታ ማሽን በቴሬት ኦብጀክት ይገባል፣ ወደፊት አይነቶች አሁን ላቸውን ውስጣዊ ዓይነት ምርጫን አይወስዱ።

`Resolver::resolve_auto` `tcp` ባህሪ ሲከፈት ይገኛል። ቀርቶ በተመሳሳይ UDP መንገድ ይሄዳል፣ ቆጣቂያ ቅርጫ ሲከበት በራስ-ራስ ወደ TCP ጥያቄ ይቀያየራል፣ ሙሉውን ውጤት ወደ ተመሳሳይ ማከማቻ ያስገባል፤ ኬርነል ከሽፍቱ ገደብ በላይ ግብጽ በራሱ ማከማቻ ላይ ሲቆጣጠር፣ ቆጣቂያ ቅርጫ ከሌለውም አልተገለጸም ምጃ ውጤት፣ በተመሳሳይ ሁኔታ ወደ TCP ይቀያየራል።

`connect_happy` ተመሳሳይ በ `Resolver::resolve_auto` ይገጥማል ድብልቅ-ስታክ አድራሻዎችን፣ ስለዚህ ቅራ UDP መልሶች መጀመሪያ በTCP ይሞላሉ፣ ከዚያም ወደ ማገጣጠሚያ ምርጥ ይገባሉ።

`connect_happy_with` የተመሳሳይ ሂደት አጠቃላይ ቅርጸት ነው፤ ከመፍትሻ፣ ስምና ቁጥር በቀር `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`ን ይቀበላል፣ እንዴት ግንኙነት ሊገንባ እንደሆነ ጠሪው ይወስናል፣ ለፈሻው ከአድራሻው ጋር በአንድ ጊዜ ይመልሳል። `connect_happy` ውስጡ የ`NetCore` ትልቅ TCP ፍሰትን ለመከፈትና ለመቆጣጠር የተቀመጠ `dial` ብቻ ነው።

የ`Resolver<D, C = SystemClock>` ሰዓት መቀየር ይችላል። `Resolver::new` የሲስተም ሰዓትና ዘክክራዊ ማከማቻን ይጠቀማል፤ `Resolver::with_cache` ተስፋጫ ሰዓት ያላቸውን `Rc<DnsCache<C>>` ይቀበላል፣ ለሙከራ ወይም የቀድሞ ውጤቶችን ለማኖት ይረዳል፤ `core`፣ `cfg` እና `cache` በቀጥታ የሙያ ውስጥ፣ አቀማመጥ እና ማከማቻን ይቅዳሉ።

## ኮድ/ዲኮድ ንድፊ

`QType` `A`፣ `AAAA` ወይም `TXT` ያመለክታል። `encode_query` በተጠቃሚው 1232 ባይት ሱፍ ውስጥ EDNS0 OPT ያላቸው ተደጋጋሚ ጥያቄ ያጽፋል እና ርዝመቱን ይመልሳል፤ `decode_reply` የግብረ-ጥላ ቁጥር፣ የመልስ ቅርጫ እና የመጭመቅ አመራሮችን ያረጋግጣል፣ ቆጣቂያ ቅርጫ፣ ዝቅተኛ TTL እና አዶሮ ምዝገባዎችን ያውጣል። `decode_txt_li` በተመሳሳይ ግብጽ ውስጥ ያሉ TXT ምዝገባዎችን ያብራራል።

## የውጫ ንድፊ

`DnsCfg` የስም አገልጋይ ዝርዝርን፣ የሆስት ሰንጠረዥን፣ ለእያንዳንዱ ጥያቄ ጊዜ ገደብን እና የድግግምት ዙርቶች ቁጥርን ይቀምጣል። ቅድመ-ሚዛን ጊዜ ገደብ 2 ሰከንድ ሲሆን፣ ድግግምቱ ሁለት ዙር ነው። `with_host_map` ወደ `AddrList` ሊቀየር የሚችል ማንኛውንም ዋጋ ይቀበላል፣ የ `HashMap<String, Vec<IpAddr>>` እና የ `parse_host_file` ውጤቶች በቀጥታ ማስገባት ይቻላል።

`parse_resolv_conf` እና `parse_host_file` የሙሉ ጽሑፍ ግለጫ ጥቋዮች ናቸው፣ ለፋይል ሲስተም አይገቡም። `load_system_cfg` የመስኮት ፋይሎችን ያንብባል እና ወደ ውጫ ይገባል፤ ፋይሎች ሲጠፋ ላብ-ሎክ ማገጣጠሚያ እና ባዶ ማገጣጠሚያ ሰንሰለት ይቀራል።

## የካሽ ንድፊ

`DnsCache<C = SystemClock>` በ`QueryKey` እንደ ቁልፍ አድራሻ ዝርዝሮችን ያቀርባል። `new` የሲስተም ሰዓትን ይጠቀማል፣ `with_clock` ተስፋጫ ሰዓትን ይቀበላል፤ ሁለቱም ወደ ውስጣዊ ሁኔታ ከገቡ ጊዜ `enable_reclaim` በመጠበቅ 1 Hz ተመላሽ ጋዜቶችን ይመዝግባሉ። ጋዜቶቹ በ`hio_exec::WeakReclaim` ጥበቃዊ ማጣመር ይይዛሉ፣ ማከማቻ ዕርህን አይራጉም፣ `Drop` ሲያዝ ይጠፋሉ። `insert` በካሪ ቋሚ-TTL ይጽፋል፣ `get` አነብቦ LRU ቅደም ተከተልን ይስጥራል፣ `evict_expired` የጊዜያቸው የጠራዉን ዙር በዙር ይጣስ፤ `now_ns`፣ `len` እና `is_empty` ለመረዳት ያገለዋሉ።

## ምርጥ ንድፊ

`interleave_addr_li` በIPv6፣ IPv4 ተከታዩ ቅደም ተከተል ዓላማ አድራሻ ዝርዝር ይፈጥራል።

`race_resolve` ሁለቱን የአድረስ ስድስታት በተመሳሳይ ጊዜ ይብራራል። `A` ቅድመ ሲደርስ፣ `AAAA` 50 ሚሊሰከንድ የመጨረሻ ጊዜ ያገኛል፤ `AAAA` ቅድመ ሲደርስ፣ `A` ሥራውን ይቀጥላል፣ የ IPv4 መመለሻ ዝርዝርን ይጠብቃል። `tcp` ባህሪ ከተጠቀመ፣ `race_resolve_auto` እንዲሁ ይቀርባል፣ የ UDP መቋረጥ ሲከሰት ወደ TCP ጥያቄዎች በተራ ይመልሳል።

`race_connect` በተዋሃደ ክፍል ለእያንዳንዱ ማገጣጠሚያ ፈተንታ ይጀምራል፣ የመጀመሪያው ትል ውጤት ከተመለሰ የቀሩትን ጥቋዮች ይፈልጣል።

`connect_happy_with` `tcp` ባህሪ ሲከፈት ተጠቃሚ ይሆናል፣ መፍትሻ፣ አድራሻ መቀልብል እና ግንኙነት ግብተገብተ በአንድ ጥሪ ይዋሃዳሉ፣ ጠሪው `dial` ይሰጣል፣ ለፈሻው የግንኙነትና የገጸኛ አድራሻ ይመልሳል። `connect_happy` ውስጡ የTCP ሙያ ነው፣ ቀጥታ `D::Sock` ይመልሳል።

## ዝርዝር ፍጥነት ግምገማ

${ ./bench/detail.md }
