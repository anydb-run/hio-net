# hio_dns

hio యొక్క DNS పరిష్కరణ అంతస్తు. ఇది సింగిల్-కొర్ అసింక్ రన్‌టైమ్‌లో డొమైన్ నామ ప్రశ్నలను పూర్తి చేస్తుంది, `getaddrinfo` వంటి సింక్ బ్లాకింగ్ కాల్‌ను థ్రెడ్‌పూల్‌కు అప్పగించదు. సాకెట్‌లు [hio_net](https://docs.rs/hio_net) నుండి, I/O డ్రైవర్ ఒప్పందం [hio_trait](https://docs.rs/hio_trait) నుండి వస్తాయి.

క్వరీ ప్యాకెట్‌లను స్థిరమైన స్టాక్ బఫర్‌లో రాస్తారు; రిస్‌పాన్స్‌ను అదే ప్యాకెట్‌పై పార్స్ చేస్తారు. పార్స్ ఫలితాలను TTL ఆధారంగా కోర్-లో కేషింగ్ చేస్తారు, అదే పేరుతో పరిమాణపరమైన క్వరీలు ఒకే నెట్‌వర్క్ ప్యాకెట్‌ను పంపుతాయి. డ్యూయల్-స్టాక్ డొమైన్‌లు RFC 8305 ప్రకారం `A` మరియు `AAAA` లను పారల్లంగా రీజోల్వ్ చేయించి, ఇంటర్‌లివ్డ్ అడ్రెస్ లిస్ట్‌తో రేస్-కనెక్షన్ ఏర్పరుస్తాయి.

డిఫాల్ట్‌గా UDP మాత్రమే ఉపయోగించబడుతుంది. `tcp` ఫీచర్‌ను ప్రారంభించిన తర్వాత `resolve_auto`, `connect_happy`, `connect_happy_with` జోడించబడతాయి; ట్రంకేటెడ్ రిస్పాన్స్లు స్వయంచాలకంగా TCP క్వెరీలకు మార్చబడతాయి.

## పనితనం సమీక్షణ

${ ./bench.md }

## ప్రధాన లక్షణాలు

- హీప్ లేని ఎన్‌కోడింగ్/డికోడింగ్: `encode_query` ప్రశ్నలను 1232 బైట్‌ల స్టాక్ యారేలో వ్రాసి, EDNS0 OPT రికార్డుతో 1232 బైట్ UDP పేలోడ్‌ను ప్రకటిస్తుంది; `decode_reply` స్థానంలో ప్రతిస్ధుతిని చదివి OPT‌ను వదిలేస్తుంది. కాంప్రెషన్ పాయింటర్‌లు కేవలం కఠిన వ్యతిరేక్ దిశలో జంప్ చేయగలవు; జంప్‌ల సంఖ్య, లక్ష్య సీమలు, పేరు పొడవుకు పరిమితులు ఉన్నాయి, దుర్మార్గిని లూప్ పాయింటర్‌లకు `PointerLoop` లేదా `MalformedPkt` వస్తుంది.
- సాంద్రతాపరమైన TTL కేష్: స్థిరమైన పరిమితితో కూడిన డబుల్-లింక్డ్ LRU, స్లాట్‌లను ఫ్రీ లిస్ట్ నుండి రీయూస్ చేస్తారు, కేష్ పరిమితి చేరితే పెరగదు. ప్రతి ఎంట్రీ అబ్సోల్యూట్ ఎక్స్‌పైరీ సమయాన్ని నమోదు చేస్తుంది, 1 Hz రికలమేషన్ హూక్ ఎక్స్‌పైర్డ్ ఎంట్రీలను తీసెల్తుంది.
- ఇన్-ఫ్లైట్ క్వరీ మేజ్జింగ్: అదే `(డొమైన్, టైప్)` కు పరిమాణపరమైన క్వరీలు ఒకే `Notify` ను షేర్ చేస్తాయి, మొదటి కాల్‌యర్ మాత్రమే నెట్‌వర్క్‌ను యాక్సెస్ చేస్తుంది, మిగతా కాల్‌యర్లు రేల్ అయిన తర్వాత అదే ఫలితాన్ని చదువుతాయి. లీడర్ క్యాన్సిల్ అయినా టైమ్‌అవుట్ ఫలితాన్ని ప్రచురిస్తుంది, తర్వాతీ వాళ్లు స్తబ్ధంగా ఉండరు.
- డుయల్-స్టాక్ రేస్: `AAAA` మరియు `A` ఒకేసారి ప్రశ్నించబడతాయి. `A` ముందు సఫలం అయితే `AAAA` కు 50 మి.సె. ప్యాచ్-అప్ సమయం ఇవ్వబడుతుంది; `AAAA` ముందు సఫలం అయితే `A` కొనసాగిస్తుంది, అన్ని IPv6 ప్రయత్నాలు విఫలం తర్వాత IPv4 జాబితా మాత్రమే ఫాల్‌బ్యాక్‌గా మిగిలుతుందని తెలుసు. ఒక కుటుంబం విఫలం లేదా ఖాళీ అయితే, మరొక కుటుంబం తన స్వంత టైమ్‌అవుట్ వరకు వేచి ఉంటుంది; ఒక కుటుంబం విఫలం వల్ల ముందుగా మానుకోదు. కనెక్షన్ ఏర్పాటులో IPv6, IPv4 ప్రత్యక్షంగా అమరిక, 250 మి.సె. అంతరంతో ప్రయత్నాలు ప్రారంభం; ఏకైక అనుభవంలో ఉన్న ప్రయత్నం విఫలం అయితే తదుపరి చిరునామాను వెంటనే ప్రారంభిస్తుంది, మొదటి సఫల కనెక్షన్ అన్ని విజయరహిత టాస్క్‌లను రద్దు చేసి వాటి సాకెట్‌లను రీక్లేమ్ చేస్తుంది.
- UDP మరియు TCP రెండు మార్గాలు: సాధారణ ప్రతిస్ధుతులు UDP ద్వారా వెళ్తాయి, నేమ్‌సర్వర్ సాకెట్లు మరియు రసీవ్ బఫర్లు సర్వర్ వారీగా రీయూజ్ అవుతాయి; `tcp` ఫీచర్ ఆన్ చేసి డ్రైవర్ `TcpDriver` అమలు చేస్తే, ట్రంకేషన్ ఫ్లాగ్ ఉన్న ప్రతిస్ధుతులు ఆటోమేటిక్‌గా రెండు-బైట్ లెంగ్త్ ప్రీఫిక్స్‌తో TCP ప్రశ్నగా మారుతాయి.
- సిస్టమ్ కాన్ఫిగరేషన్: `load_system_cfg` Unix లో `/etc/resolv.conf` మరియు `/etc/hosts` చదువుతుంది; Windows లో `%SystemRoot%\System32\drivers\etc\hosts` చదువుతుంది, ఎప్పుడూ `localhost` లూప్‌బ్యాక్ చిరునామాను జోడిస్తుంది. ఫైల్లు లేకపోతే `127.0.0.1:53` మరియు ఖాళీ హోస్ట్ టేబుల్‌కు పతనం అవుతాయి, సాండ్‌బాక్స్ మరియు Miri వాతావరణాలలో ప్రవర్తన ఒకటే.

## ఫైల్ అమర్పు

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` మరియు కంప్రెస్డ్ పాయింటర్ రక్షణ.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` మరియు `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU స్లాట్ టేబుల్ మరియు ఇన్-ఫ్లైట్ క్వరీ మేజ్జింగ్.
- `src/resolver/`: `Resolver` హోస్ట్ టేబుల్, క్యాష్, UDP ప్రశ్నలు మరియు TCP ఫాల్‌బ్యాక్‌ను నిర్వహిస్తుంది; `mod.rs` షేర్డ్ స్టేట్ మరియు ఏక ప్రశ్న ప్రవేశ ద్వారం, `future.rs` రెడీ లేదా పెండింగ్ రిటర్న్ టైప్, `udp.rs` మరియు `tcp.rs` వరుసగా రెండు ట్రాన్స్‌పోర్ట్ మార్గాలు.
- `src/eyeball.rs`: అడ్రెస్ ఇంటర్‌లివింగ్, డ్యూయల్-స్టాక్ రీజోల్యూషన్ రేసింగ్ మరియు కనెక్షన్ రేసింగ్.
- `examples/dns_resolve.rs`: రీజోల్యూషన్, అడ్రెస్ ఇంటర్‌లివింగ్ మరియు రేసింగ్ యొక్క పూర్తి డెమో.

## వాడకం మరియు ఇంటర్ఫేస్

క్రింది పూర్తిగా ఎగ్జిక్యూట్ చేయగల ఉదాహరణ `examples/dns_resolve.rs` కి సంబంధించినది:

```rust
//! డుయల్-స్టాక్ డొమైన్‌ను పరిష్కరించి పొందిన చిరునామాలుపై రేస్ ప్రారంభిస్తుంది.
//!
//! పరగ్రాం డిటర్మినిస్టిక్ మెమరీ బ్యాక్‌ఎండ్‌పై పనిచేస్తుంది: ఒక టాస్క్ నేమ్‌సర్వర్గా పనిచేస్తుంది, రిజాల్వర్ సింయులేటెడ్
//! నెట్‌వర్క్ ద్వారా వాస్తవ డేటాగ్రాములు పంపించి పొందుతుంది, ఎగ్జిక్యూటర్ సింయులేటెడ్ క్లాక్‌ను ముందుకు తీసుకెళ్తుంది. కాబట్టి ప్రింట్ చేయబడిన చిరునామా క్రమం ఏ
//! ప్లాట్‌ఫార్మ్‌లోనూ ఒకటే.
//!
//! `--features tcp` ఆన్ చేస్తే, అండా అదే [`hio_dns::connect_happy`] ద్వారా పరిష్కరించి
//! కనెక్షన్ ఏర్పరుస్తుంది: ముందు ట్రంక్ చేయబడిన UDP ప్రతిస్ధుతిని TCP ద్వారా రీట్రైల్ చేసి, తర్వాత అదే కనెక్షన్ రేస్‌ను వర్తిస్తుంది.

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

/// అండా కనెక్షన్ యొక్క పోర్ట్.
const PORT: u16 = 8080;
/// అండా సర్వర్ వారుతిస్తున్న ప్రతి ప్రతిస్ధుతి యొక్క TTL.
const TTL: u32 = 60;

/// బైండ్ కాలేని స్ట్రీమింగ్ సాకెట్‌ను తెరిచి అధ్యక్షత వహిస్తుంది.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// లూప్‌బ్యాక్ టెంపరరీ పోర్ట్‌పై డేటాగ్రామ్ సాకెట్‌ను బైండ్ చేస్తుంది.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// రెస్పాన్స్ ఫ్లాగ్ వర్డ్ నిర్మిస్తుంది, ఎపిషన్‌గా ట్రంకేషన్ ఫ్లాగ్‌ను సెట్ చేయవచ్చు.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` ప్రశ్నను రీ-ఇస్సూ చేసి, లూప్‌బ్యాక్ చిరునామా ఆన్సర్‌తో సహా ఇస్తుంది.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // ప్రశ్న చివర ఉన్న EDNS0 OPT రికార్డు ప్రతిస్ధుతిలో రీ-ఇస్సూ అవ్వదు.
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

/// `A` కు `127.0.0.1`, `AAAA` కు `::1` అని ప్రతిస్ధుతి, లూప్ డ్రాప్ అవడం వరకు.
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

## రీజోల్యూషన్ ఇంటర్‌ఫేస్

`Resolver::resolve` హోస్ట్ టేబుల్, TTL క్యాష్, అనుభవంలో ఉన్న మర్జర్, UDP ప్రశ్న క్రమంలో విలువలు తీసుకొని, ప్రశ్నించిన టైప్‌కు అడ్డ్రెస్ జాబితా `AddrList` (కొత్తది `SmallVec<[IpAddr; 4]>`, సాధారణ 1-4 చిరునామాలు హీప్‌ను వాడవు) పరగిస్తుంది. డొమైన్ నామాలు ఒకటే చిన్న అక్షరాలకు మార్చబడి చివరి బిందువు తొలగించబడుతుంది; IP లిటరల్స్ స్వయంగా తిరిగి వస్తాయి.

`Resolver::resolve_one` అదే హోస్ట్ టేబుల్‌కు సింక్ సెయిన్‌అడ్డ్రెస్ ప్రోబ్: నామం సమన్వితం మరియు ఎంట్రీ ఒకే అడ్డ్రెస్ ఫ్యామిలీని మ్యాప్ చేస్తే `IpAddr` నేరుగా పరగిస్తుంది, ఫ్యూజర్ క్రియేట్ చేయదు, ఒకే అడ్డ్రెస్ కావలసిన కాల్‌లర్‌లకు అనుకూలం; మరెలాంటి స్థితులలో `None` పరగిస్తుంది, `resolve` కొనసాగించి క్యాష్ మరియు నెట్‌వర్క్‌ను అడిగి చూస్తుంది.

ఇది `ResolveFuture` పరగిస్తుంది: సెయిన్‌అడ్డ్రెస్ హోస్ట్ టేబుల్ హిట్‌లో నామ సమన్వయం అవసరం లేదు, అయిదే అడ్డ్రెస్ నిల్వ చేసి మొదటి పాలింగ్‌లో సమర్పణ చేస్తుంది; టేబుల్ లుక్‌అప్ మరియు ఈ సమర్పణ రెండూ కాల్‌లర్‌లో ఇన్‌లైన్ అవుతాయి; క్యాష్ లేదా మరొక హోస్ట్ టేబుల్ హిట్‌లు అయిదే మొదటి పాలింగ్‌లో ఫలితం ఇస్తాయి; నిజంగా ప్రశ్న ప్రారంభించినప్పుడు మాత్రం బాక్సింగ్ మరియు ట్రాన్స్‌పోర్ట్ వ్యయం వస్తుంది, నెట్‌వర్క్ స్టేట్ మెషీన్ ట్రెయిట్ ఆబ్జెక్ట్‌గా బాక్స్ అవుతుంది, ఫ్యూజర్ టైప్‌లు అదాని స్పెసిఫిక్ టైప్ పారామితిని తొలగించింది.

`Resolver::resolve_auto` `tcp` ఫీచర్ ఆన్ చేసినప్పుడు అందుబాటులో ఉంటుంది. ముందు అదే UDP మార్గం వెళ్లి, ట్రంకేషన్ ఫ్లాగ్ మొదలుకుంటే ఆటోమేటిక్‌గా TCP ప్రశ్నగా మారుతుంది, పూర్తి ఫలితాన్ని అదే క్యాష్‌లో రాయుతుంది; కర్నల్ పొడగిలి ఉన్న డేటాగ్రాములను తన బఫర్‌కు ట్రంక్ చేసి ట్రంకేషన్ ఫ్లాగ్ లేకుండా ఉన్న పైన అనబరించే ప్రతిస్ధుతులు, అదే TCP‌కు మారుతాయి.

`connect_happy` కూడా `Resolver::resolve_auto` ద్వారా డ్యూయల్-స్టాక్ అడ్రెస్‌లను రీజోల్వ్ చేస్తుంది, కాబట్టి ట్రంకేటెడ్ UDP రిస్‌పాన్స్‌లు ముందుగా TCP ద్వారా పూర్తి చేయించుకుని, ఆపై కనెక్షన్ రేసింగ్‌లోకి ప్రవేశిస్తాయి.

`connect_happy_with` అదే ప్రక్రియకు సాధారణ రూపం: రిజాల్వర్, డోమెయిన్, పోర్ట్‌తో పాటు `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` ను కూడా స్వీకరిస్తుంది; కనెక్షన్‌ను ఎలా స్థాపించాలనేది కాలింగ్ పార్టీ నిర్ణయిస్తుంది, విజేత దాని చిరునామాతో సహా పంపివేయబడుతుంది. `connect_happy` అనేది `NetCore` ద్వారా TCP స్ట్రీమ్‌ను తెరిచి స్వాధీనం చేసుకునే ప్రీబిల్ట్ `dial` మాత్రమే.

`Resolver<D, C = SystemClock>` లోని క్లాక్‌ను మార్చవచ్చు. `Resolver::new` సిస్టమ్ క్లాక్ మరియు డిఫాల్ట్ కేష్‌ను ఉపయోగిస్తుంది; `Resolver::with_cache` కస్టమ్ క్లాక్‌తో కూడిన `Rc<DnsCache<C>>` ను స్వీకరిస్తుంది, పరీక్షలకు లేదా ఇప్పటికే ఉన్న ఫలితాలను పంచుకోవడానికి సౌకర్యవంతం; `core`, `cfg`, `cache` వరుసగా నెట్‌వర్క్ కోర్, కాన్ఫిగరేషన్, కేష్‌ను రెఫరెన్స్‌గా తీసుకుంటాయి.

## ఎన్‌కోడింగ్/డికోడింగ్ ఇంటర్‌ఫేస్

`QType` `A`, `AAAA` లేదా `TXT`‌ను సూచిస్తుంది. `encode_query` కాల్‌లర్‌లో 1232 బైట్‌ల యారేలో EDNS0 OPT తో రికర్సివ్ ప్రశ్నను వ్రాసి లెంగ్త్‌ను పరగిస్తుంది; `decode_reply` ట్రాన్జాక్షన్ నంబర్, రెస్పాన్స్ బిట్ మరియు కాంప్రెషన్ పాయింటర్‌లను ధృవీకరించి, ట్రంకేషన్ ఫ్లాగ్, ఓపర్ TTL మరియు అడ్డ్రెస్ రికార్డులను తీసుకుంటుంది. `decode_txt_li` అదే ప్యాకెట్‌లో TXT రికార్డులను పార్స్ చేస్తుంది.

## కాన్ఫిగరేషన్ ఇంటర్‌ఫేస్

`DnsCfg` నేమ్ సర్వర్ జాబితా, హోస్ట్ టేబుల్, ప్రతి ప్రయత్నం టైమ్అవుట్ మరియు రీట్రై రౌండ్ల సంఖ్యను నిల్వ చేస్తుంది. డిఫాల్ట్ టైమ్అవుట్ 2 సెకన్లు, రీట్రై రౌండ్లు రెండు. `with_host_map` `AddrList`గా మార్చగల ఏ విలువనైనా అంగీకరిస్తుంది; `HashMap<String, Vec<IpAddr>>` మరియు `parse_host_file` ఫలితాన్ని నేరుగా పంపవచ్చు.

`parse_resolv_conf` మరియు `parse_host_file` ప్యూర్ టెక్స్ట్ పార్సింగ్ ఫంక్షన్లు, ఫైల్‌సిస్టమ్‌ను యాక్సెస్ చేయవు. `load_system_cfg` ప్లాట్‌ఫారం ఫైల్స్‌ను చదివి కాన్ఫిగరేషన్‌ను నింపుతుంది; ఫైల్స్ లేనప్పుడు లూప్‌బ్యాక్ సర్వర్ మరియు ఖాళీ హోస్ట్ టేబుల్‌ను నిలుపుతుంది.

## కేష్ ఇంటర్‌ఫేస్

`DnsCache<C = SystemClock>` `QueryKey` ను కీగా ఉపయోగించి చిరునామా జాబితాలను నిల్వ చేస్తుంది. `new` సిస్టమ్ క్లాక్‌ను ఉపయోగిస్తుంది, `with_clock` కస్టమ్ క్లాక్‌ను స్వీకరిస్తుంది; రెండూ ఇప్పటికే కోర్ కాంటెక్స్టులో ఉన్నప్పుడు 1 Hz రీక్లెయిమ్ హుక్‌ను నమోదు చేయడానికి `enable_reclaim` ను పిలుస్తాయి. హుక్ `hio_exec::WeakReclaim` ద్వారా వీక్్ రెఫరెన్స్‌ను ధరిస్తుంది, కేష్ జీవితకాలాన్ని విస్తరించదు, `Drop` వద్ద దిగునమోదైతుంది. `insert` సెకను-తరగతి TTLతో రాయబడుతుంది, `get` చదివి LRU క్రమాన్ని పునరుద్ధరిస్తుంది, `evict_expired` చెల్లుబాటు కోల్పోిన ఎంట్రీలను వెంటనే తొలగిస్తుంది; `now_ns`, `len`, `is_empty` పరిశీలనకు ఉపయోగపడతాయి.

## రేసింగ్ ఇంటర్‌ఫేస్

`interleave_addr_li` IPv6, IPv4 అనే క్రమంలో లక్ష్య అడ్రెస్ లిస్ట్‌ను జనరేట్ చేస్తుంది.

`race_resolve` రెండు అడ్రస్ ఫ్యామిలీల చిరునామాలను సమాంతరంగా పరిష్కరిస్తుంది. `A` ముందుగా వస్తే `AAAA`కు 50 మిల్లీసెకన్ల క్యాచ్-అప్ సమయం లభిస్తుంది; `AAAA` ముందుగా వస్తే `A` నడుస్తూనే ఉంటుంది, IPv4 ఫాల్బ్యాక్ జాబితాను నిలుపుతుంది. `tcp` ఫీచర్ ప్రారంభించినప్పుడు `race_resolve_auto` కూడా అందుబాటులో ఉంటుంది, ఇది UDP ట్రంకేట్ అయినప్పుడు స్వయంచాలకంగా TCP క్వెరీకి ఫాల్బ్యాక్ అవుతుంది.

`race_connect` ఇచ్చిన అంతరంలో ఒక్కొక్కటిగా కనెక్షన్ ప్రయత్నాలను ప్రారంభిస్తుంది, మొదటి విజయవంతమైన ఫలితం రిటర్న్ అయిన తర్వాత మిగతా టాస్కులను రద్దు చేస్తుంది.

`connect_happy_with` `tcp` ఫీచర్‌ను ప్రారంభించినప్పుడు అందుబాటులో ఉంటుంది; రిజాల్యూషన్, చిరునామా ఇంటర్లీవ్‌యింగ్, కనెక్షన్ రేసింగ్‌ను ఒకే కాల్‌లో కలపబడతాయి, కాలింగ్ పార్టీ `dial` ను అందిస్తుంది, విజేత కనెక్షన్‌ను మరియు పీర్ చిరునామాను పంపివేస్తుంది. `connect_happy` దాని ప్రీబిల్ట్ TCP వర్షన్, ప్రత్యక్షంగా `D::Sock` ను పంపివేస్తుంది.

## పనితనం సమీక్షణ వివరాలు

${ ./bench/detail.md }
