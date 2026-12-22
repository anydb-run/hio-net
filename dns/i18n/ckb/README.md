# hio_dns

هێلی هەڵگرتنی DNS ی hio. لە runtime ی ئەسنکرونی تاک-کرنۆڵدا پرسیاری دامێن تەواو دەکات، و ڕاوەڵی هەڵبەستنی ڕۆیستەیی وەک `getaddrinfo` جارێکی تر دەیخاتە پووشی ڤۆڵ ناکات. سۆکێتەکان لە [hio_net](https://docs.rs/hio_net) و کەسارتی مامڕەڵی ناردن/وەرگرتن لە [hio_trait](https://docs.rs/hio_trait) دەرنەکەون.

پەیامی پرسیار لە بووفەرێکی ستاکی ڕێک دا نووسراو، ڕەسپۆن لەسەر هەمان پەیام ڕوون دەکرێتەوە؛ ئەنجامی ڕوونکردنەوە بەپێی TTL لەناو کۆر دا پاشەکەوت دەکرێت، پرسیارە هاوکاتەکانی ناوی یەکسان تەنیا جارێک پەیامی تۆڕ ڕادەهێنن. ناوی ڕووبەری دوو-ستەک بەپێی RFC 8305 بە ڕاستەوخۆیی `A` و `AAAA` ڕوون دەکرێتەوە، پاشان بە لیستی ناونیشانە بچووککراوەکان ڕەسەنی ڕێکخستنی سوکەت ئەنجام دەدرێت.

بە بنەڕەتەوە تەنها UDP بەکاردێت. دوای چالاککردنی تایبەتمەندی `tcp`، `resolve_auto`، `connect_happy` و `connect_happy_with` زیاد دەکرێن، و وەڵامە کورتکراوەکان خۆکارانە بۆ پرسیاری TCP گۆڕ دەکرێن.

## هەڵسەنگاندنی کارایی

${ ./bench.md }

## تایبەتمەندیە سەرەکیەکان

- ئینکۆد/دیکۆدی بەبێ ڤۆڵ: `encode_query` پرسیارەکان دەنووسێتەوە ناو هێڵی 1232 بایتی ستەک، و تۆماری EDNS0 OPT ڕوونکردنەوەی بارگەی UDP ی 1232 بایتی پێکەنێت؛ `decode_reply` وەڵامەکە لە شوێنیدا دەخوێنێتەوە و تۆماری OPT ڕادەڕێت. پۆینتەری هەڵواسراو تەنها هەڵگشتنی بۆ خول ڕێگە پێدەدرێت، ژمارەی هەڵگشتن، سنووری ئامانج و درێژی ناو هەموو سنووردارن؛ پۆینتەری لووپی هەڵبەستە `PointerLoop` یان `MalformedPkt` دەبێت.
- کاشی TTL ی پڕ: LRU ی دوو-پەیوەندی بە سەماوی ڕێک، شوێنەکان لە لیستی بێخوێ بەکارهاتنەوە دەکڕێن، دوای گەیشتن بە سەما کاش گەورە ناکات. هەر ژێردەستێک کاتی ڕاستەوخۆی ڕووبوونەوە تۆمار دەکات، ڕیکۆنەری 1 Hz ژێردەستە ڕووبووێوەکان هەڵدەگرێت.
- یەکدەستکردنی پرسیارە ڕاستەوخۆکان: پرسیارە ڕاستەوخۆکانی `(ناوی ڕووبەر، جۆر)` هەمان `Notify` ی بەبەشی دەکەن، تەنیا یەکەم داواکەر تۆڕ دەچێت، باوە داواکەران دوای هێلینەوە هەمان ئەنجام دەخوێنەوە. کاتی هەڵوەشاندنەوەی ڕابەر، ئەنجامی ماوەی کەوتنیش بڵاو دەکرێتەوە، داهاتووان ڕووبڕوونەوە ناکەون.
- ڕەسەنی دوو-ستاک: پرسیاری `AAAA` و `A` هەمان کات. کاتێک `A` یەکەم سەرکەوتوو دەبێت، `AAAA` 50 ملیسێکێن کاتی دواکێشان بەدەست دەهێنێت؛ کاتێک `AAAA` یەکەم سەرکەوتوو دەبێت، `A` پرسیاری خۆی بەردەوام دەکات، چونکە دوای هەموو هەوڵی IPv6 کە شکست هێناوە تەنها لیستی IPv4 وەک ڕووخشان مەیدارن. کاتێک یەک کۆتا شکست یان بەتاڵ بێت، کۆتا دیکە بەردەوام دەبێت تاکو پرسیاری تایبەتی خۆی تەواو بکات، و بە هۆی شکستی یەک کۆتا زووتر ڕادەنەخات. لە دروستکردنی هەڵبەستن، بە ڕیزبەندیی پێکیپەکی IPv6 و IPv4 ڕیزکراون، هەوڵەکان بە 250 ملیسێکێن دەستپێدەکرێن؛ کاتێک تەنها هەوڵی هەڵبەست شکست دەبێت، یەکەم ئاست بە دواوە هەنووە دەستپێدەکرێت، یەکەم هەڵبەستنی سەرکەوتوو هەموو ئەرکی شکاوکان لادەخات و سۆکێتەکانیان ڕەند دەکات.
- دوو ڕێڕەوی UDP و TCP: وەڵامی ئاسایی بە UDP دەڕۆن، سۆکێتی نامەسێرڤەر و ڤۆڵی وەرگرتن بۆ هەر سێرڤەرێک ڕێکەخران؛ کاتێک تایبەتمەندی `tcp` کراوە و مامڕەڵ `TcpDriver` جێبەجێ دەکات، وەڵامی بە ئاماژەی ڕەتکردنەوە ئۆتۆماتیکی بە پرسیاری TCP ی بە پێشگای درێژی دوو بایتی دەگۆڕدرێت.
- ڕێکخستنی سیستەم: `load_system_cfg` لە Unix `/etc/resolv.conf` و `/etc/hosts` دەخوێنێتەوە؛ لە Windows `%SystemRoot%\System32\drivers\etc\hosts` دەخوێنێتەوە، و هەمیشە ئاستی لووپی `localhost` زیاد دەکات. کاتێک فایل نەماوە، بۆ `127.0.0.1:53` و خشتەی بەتاڵی خەوێندەر گەڕانەوە دەکرێت، ڕەفتار لە ژینگەی ساندبۆکس و Miri هەمانە.

## ڕێکخستنی فایلەکان

- `src/codec.rs`: `QType`، `encode_query`، `decode_reply`، `DnsReply` و پاراستن لە ئامارە ڕەقەڵەکان.
- `src/conf.rs`: `DnsCfg`، `parse_resolv_conf`، `parse_host_file` و `load_system_cfg`.
- `src/cache.rs`: `DnsCache`، `QueryKey`، خشتەی شوێنی LRU و یەکدەستکردنی پرسیارە ڕاستەوخۆکان.
- `src/resolver/`: `Resolver`، بەرپێردار بۆ خشتەی خەوێندەر، کێش، پرسیاری UDP و ڕووخشانی TCP؛ `mod.rs` کەڵاڤی هاوبەش و دەنگی یەکی پرسیار، `future.rs` جۆری وەڵامی ئامادە یان هەڵبەست، `udp.rs` و `tcp.rs` بۆ ڕێڕەوی وەردانەیی دوو.
- `src/eyeball.rs`: بچووککردنەوەی ناونیشان، ڕەسەنی ڕوونکردنەوەی دوو-ستەک و ڕەسەنی ڕێکخستنی سوکەت.
- `examples/dns_resolve.rs`: نموونەی تەواو بۆ ڕوونکردنەوە، بچووککردنەوەی ناونیشان و ڕەسەن.

## بەکارهێنان و مۆریک

نموونەی تەواوی کارکردنی خوارەوە لە `examples/dns_resolve.rs` وەکی بوو:

```rust
//! دامێنێکی دوو-ستاک ڕاست هەڵبگرین و ڕەسەنی ئاستەکانی وەڵام لێ بکەین.
//!
//! پرۆگرام لە پشتی دەسەروورەی ڤۆڵی دیسانکڕۆن ئەستەمەج: یەک ئەرک ڕۆڵی نامەسێرڤەری ناو دەبینێت،
//! ڕێگرتن داتای ڕاستەقینەی داتاگرام دەنێرێت و وەردەگرێت، ئەکسێکیژەر کاتژمێری ئەستەمەج پێش دەخات. بۆیە ڕیزی ئاستەکانی چاپکراو لە هەر
//! پلاتفۆرمێک هەمانە.
//!
//! کاتێک `--features tcp` کراوە بێت، نموونە هەروەها بە [`hio_dns::connect_happy`] هەڵدەگرێت
//! و هەڵبەست دەکات: سەرەتا وەڵامی UDP ی ڕەتکراوەوە بە TCP دووبارە دەخاتەوە، پاشان ڕەسەنی هەڵبەستنی هەمان جۆر دەخەنە سەر.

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

/// پۆرتی هەڵبەستنی نموونەیی.
const PORT: u16 = 8080;
/// TTL ی هەر وەڵامێکی سێرڤەری نموونەیی.
const TTL: u32 = 60;

/// کردنەوە و بەڕێوەگرتنی سۆکێتێکی ڕەهێندراوی ڕووان.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// بەستنەوەی سۆکێتێکی داتاگرام لە پۆرتی لووپ-ڕەندە.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// دروستکردنی پەڕەی ئاماژەی وەڵام، بە هەڵبژاردن ڕەتکردنەوەی ئاماژە.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// هەڵگشتنی پرسیارەکانی `query` و یەک وەڵامی ئاستی لووپ.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT ی دوا پرسیار لە وەڵامدا هەڵنەگیرێتەوە.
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

/// بۆ `A` وەڵامی `127.0.0.1`، بۆ `AAAA` وەڵامی `::1`، تاکو لووپ لابرێت.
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

## ڕوونی ڕوونکردنەوە

`Resolver::resolve` بە ڕیزی خشتەی خەوێندەر، کێشی TTL، یەکخستنی هەڵبەست، پرسیاری UDP دەگەڕێتەوە، لیستی ئاستی جۆری داواکاریی `AddrList` (بە `SmallVec<[IpAddr; 4]>`، ئاستی ڕەوانەی 1-4 داتان ڤۆڵ نییە) دەگەڕێنێتەوە. ناودارەکان هەموو پەڕی بچووک دەکرێن و خاڵی دواوە لابردنێت؛ ئاستی ڕەنگاوڕەنگ ڕاستەوخۆ خۆی دەگەڕێنێتەوە.

`Resolver::resolve_one` پڕۆبی ڕۆیستەیی یەک-ئاستی هەمان خشتەی خەوێندەرە: کاتێک ناوی نۆرمالیزە کراوە و تۆماری تەنها یەک ئاستی جۆری داواکراوی خۆی بۆ ڕاستکردووەتەوە، `IpAddr` دەگەڕێنێتەوە، future دروست ناکات، گونجاو بۆ ڕاوەڵەکانی دەیەن کە دەیانێت تەنها یەک ئاستیان دەپارێت؛ لە ڕەچاوەکانی تر `None` دەگەڕێنێتەوە و `resolve` بەردەوام دەبێت بۆ پشکنینی کێش و تۆڕ.

`ResolveFuture` دەگەڕێنێتەوە: کاتێک خشتەی یەک-ئاستی خەوێندەر ڕاستی لەناو بێت، ڕاستکردنەوەی ناو لادەخرێت، تەنها یەک ئاست پاشەکەوت دەکات و لە یەکەم پۆڵینگدا پێکدەهێنێت و دەگەڕێنێتەوە، ڕاستکردنەوە و پێکهێنانی ئەمە هەموو ناو ڕاوەڵدا تێدەنێرن؛ کێش یان خشتەی تر هەمان ڕاستی لە یەکەم پۆڵینگدا ڕاستەوخۆ دەداتەوە؛ تەنها کاتێک پرسیاری ڕاستەقینە دەستپێدەکرێت کەڵاڤی بووکسینگ و ڕەفتان دەبێت، و مەشینی ڕەفتاری تۆڕ بە trait object بووکسینگ دەکرێت، جۆری future جارێکی تر پەراوێزی جۆری ڕاستەقینەی پێ ناکات.

`Resolver::resolve_auto` کاتێک تایبەتمەندی `tcp` کراوە مەیدارن. سەرەتا هەمان ڕێڕەوی UDP دەڕۆیت، دوای وەرگرتنی ئاماژەی ڕەتکردنەوە ئۆتۆماتیکی بە پرسیاری TCP دەگۆڕدرێت، و ئەنجامی تەواو دەنووسێتەوە هەمان کێشدا؛ کەلن داتاگرامی زۆر درێژی بۆ ڤۆڵی خۆی ڕەت دەکاتەوە و بۆیە وەڵامی بێ ئاماژەی ڕەتکردنەوە کە هەڵنەگیرێت، هەروەها بە TCP دەڕۆیت.

`connect_happy` هەروەها لە ڕێگای `Resolver::resolve_auto` ناونیشانە دوو-ستەکی ڕوون دەکاتەوە، بۆیە ڕەسپۆنی UDP ی هەڵدراو سەرەتا بە TCP تەواو دەکرێت، پاشان دەچێتە ڕەسەنی ڕێکخستنەوە.

`connect_happy_with` شێوەی گشتیی هەمان پرۆسەیە: جگە لە ڕێکخەری، ناوی دۆمەین و پۆرت، هەر `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` قبوڵ دەکات، کە لایەنی داواکەر بڕیاردەدات چۆن پەیوەندی دروست بکرێت، و بووسەکە لەگەڵ ناونیشانی خۆی دەگەڕێتەوە. `connect_happy` تەنها `dial`ی ناودروستکراوەیە کە بە `NetCore` ڕووناکی TCP دەکاتەوە و بەردەستدەگرێت.

کاتژمێری `Resolver<D, C = SystemClock>` گۆڕیانەوە دادەنێت. `Resolver::new` کاتژمێری سیستەم و کاشی دڵخۆشەوە بەکاردەهێنێت؛ `Resolver::with_cache` کاتژمێرە جیاوازیی `Rc<DnsCache<C>>` قبوڵ دەکات، بۆ ئازموونکردن یان هاوبەشکردنی ئەنجامە هەیەکان؛ `core`، `cfg` و `cache` بە جیا جیا لە ڕەوەشی تۆڕ، ڕێکخستن و کاشی بە بەرگرتنەوە بەکاردەهێنرێن.

## ڕوونی ڕوونکردنەوە و نەخشەکردن

`QType` `A`، `AAAA` یان `TXT` دەنوێنێت. `encode_query` پرسیاری ڕیکۆرسیڤە بە EDNS0 OPT دەنووسێتەوە ناو هێڵی 1232 بایتی ڕاوەڵ و درێژی دەگەڕێنێتەوە؛ `decode_reply` ژمارەی پەیام، ئاماژەی وەڵام و پۆینتەری هەڵواسراو دەپشکنێت، ئاماژەی ڕەتکردنەوە، کەمترین TTL و تۆمارە ئاستەکان دەهێنێتە دەرەوە. `decode_txt_li` تۆمارە TXT ی هەمان پەیام ڕەندەدەکات.

## ڕوونی ڕێکخستن

`DnsCfg` لیستی سێرڤەرەکانی ناو، تابلۆی میزبانان، کاتی چاوەڕوانی تاک و ژمێری خولەکانی دووبارەکردنەوە هەڵدەگرێت. کاتی چاوەڕوانی بۆماڵەیی ٢ چرکەیە و دوو خولی دووبارەکردنەوە هەیە. `with_host_map` هەر بەخێرێک قبوڵ دەکات کە بۆ `AddrList` دەگۆڕدرێت، و `HashMap<String, Vec<IpAddr>>` و ئەنجامی `parse_host_file` بە ڕاستەوخۆ دەکرێت پەخش بکرێن.

`parse_resolv_conf` و `parse_host_file` فەنکشنە ڕوونکردنەوەی ڕەقەڵن، سیستەمی فایل تێدەپەڕێنن. `load_system_cfg` فایلی پلاتفۆرم دەخوێنێتەوە و ڕێکخستن پڕ دەکات؛ کاتی نەبوونی فایل، ڕوونخوازی گەڕانەوە (loopback) و لیستی خاڵی ناوی ڕووبەر بەجێی دەمێنێت.

## ڕوونی کاش

`DnsCache<C = SystemClock>` لیستی ناونیشانەکان بە `QueryKey` وەک کلیلی پاشەکەوت پاشەکەوت دەکات. `new` کاتژمێری سیستەم بەکاردەهێنێت، `with_clock` کاتژمێرە جیاواز قبوڵ دەکات؛ هەردووکیان کاتی هاتنە ناو ناونیشانی ناودروستکراو `enable_reclaim` بەکاردەهێنن بۆ تۆمارکردنی هێکی ڕایگرتنی 1 Hz. هێکەکە بە `hio_exec::WeakReclaim` پشتگری لاواز هەڵگرتووە، ژیانی کاشی درێژ ناکاتەوە، و کاتێک `Drop` ڕوودەدات لابراو دەکرێت. `insert` بە TTLی چرکەیی نووسین دەکات، `get` خوێندنەوە و نوێکردنەوەی ڕیزبەندی LRU دەکات، `evict_expired` هەموو نۆکری ڕابڕیو کاتی سەف دەکات؛ `now_ns`، `len` و `is_empty` بۆ چاودێری بەکاردێن.

## ڕوونی ڕەسەن

`interleave_addr_li` بە تەرتیبی IPv6، IPv4 لیستی ناونیشانە ئامانجەکان بەشێوەی بچووککراو دروست دەکات.

`race_resolve` دوو خێزانی ناونیشان بە شێوەی هاوبەش شیکردنەوەی دەکات. کاتێک `A` پێش وەرگرتن، `AAAA` ٥٠ میلی چرکە کاتی دواکەوتن دەستەبەر دەکات؛ کاتێک `AAAA` پێش وەرگرتن، `A` بەردەوام دەبێت و لیستی گەڕانەوەی IPv4 پارێزراو دەمێنێتەوە. دوای چالاککردنی تایبەتمەندی `tcp`، هەروەها `race_resolve_auto` بەردەستە کە کاتێک UDP پرۆسیاکراو بێت، بە خۆکارانە گەڕانەوەی بۆ پرسیاری TCP دەکات.

`race_connect` بە ماوەی دابینکراو یەک بە یەک هەوڵی پەیوەندی دەست پێدەکات، یەکەم ئەنجامی سەرکەوتوو گەڕاوەوە بەر، مایەی ئەرکەکان هەڵدەوێشێنێت.

`connect_happy_with` کاتێک تایبەتمەندی `tcp` چالاک کرابێت بەردەستە، ڕێکخستن، ڕیزکردنی ناونیشانەکان و ڕابردنی پەیوەندییەکی یەک دەکاتەوە، کە لایەنی داواکەر `dial` پێشکەش دەکات، و پەیوەندییە داواکراوەکە لەگەڵ ناونیشانی بەرامبەردا دەگەڕێتەوە. `connect_happy` شێوەی TCPی ناودروستکراوەی ئەو یەکەیە، و ڕاستەوخۆ `D::Sock` دەگەڕێنێتەوە.

## وردەکاری هەڵسەنگاندنی کارایی

${ ./bench/detail.md }
