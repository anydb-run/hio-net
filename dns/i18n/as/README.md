# hio_dns

hio-ৰ DNS resolution স্তৰ। ই single-core async runtime-ত domain query সম্পন্ন কৰে, `getaddrinfo` যেনা synchronous blocking call-ক thread pool-ত নিয়া নোহোৱা। Socket [hio_net](https://docs.rs/hio_net)-ৰ পৰা আহে, আৰু I/O driver contract [hio_trait](https://docs.rs/hio_trait)-ৰ পৰা আহে।

সোধা প্ৰতিলিপি স্থিৰ স্টেক বুফাৰত লিখা হয়, প্ৰতিশ্ৰুতি সেই একেই প্ৰতিলিপিৰ ওপৰত প্ৰতিৰূপণ কৰা হয়; প্ৰতিৰূপণ ফলাফল TTL অনুসৰি কৰ-অন্তৰ্গত কেছত ৰখা হয়, একেই নামৰ সমান্তৰাল সোধাই একেদুৰা নেটৱৰ্ক প্ৰতিলিপি পাঠায়। দ্বৈত-ষ্টেক ডমেইন RFC 8305 অনুসৰি সমান্তৰাৱৈ `A` আৰু `AAAA` প্ৰতিৰূপণ কৰে, তাৰ পিছত পাৰ্থক্যপূৰ্ণ ঠিকানা তালিকাই জিৰীয়া সংযোগ স্থাপন কৰে।

ডিফল্টতে কেৱল UDP ব্যৱহাৰ হয়। `tcp` ফীচটো চালু কৰাৰ পিছত `resolve_auto`, `connect_happy` আৰু `connect_happy_with` যোগ কৰা হয়, কাটা উত্তৰ স্বয়ংক্ৰিয়ভাৱে TCP অনুসৰাৱণলৈ সলনি হয়।

## কামক্ষমতা পৰীক্ষা

${ ./bench.md }

## মূল বৈশিষ্ট্য

- Heap-বিহীন codec: `encode_query`-এ question-ক 1232 byte stack array-ত লিখে, EDNS0 OPT record সৈতে 1232 byte UDP payload ঘোষণা কৰে; `decode_reply`-এ response-ক in-place পঢ়ে আৰু OPT skip কৰে। Compressed pointer-বোৰে strict backward jump-ই পাব পাৰে, jump count, target boundary আৰু name length-ৰ সকলোতে upper bound আছে, malicious loop pointer-বোৰে `PointerLoop` বা `MalformedPkt` পাব।
- সংকোচিত TTL কেছ: স্থিৰ সীমাৰ দ্বৈত-সংযুক্ত LRU, স্লটক নিঃসংকট লিন্কড লিস্টৰ পৰা পুনৰ্ব্যৱহাৰ কৰা হয়, কেছ সীমাৰ পিছত আৰু বৃদ্ধি নহয়। প্ৰতিটো প্ৰবিষ্টিত পৰম নিৰ্মাণ-পৰোপৰ কাল ৰেক'ড কৰা হয়, 1 Hz পুনৰুদ্ধাৰ হুকিয়ে নিৰ্মাণ-পৰোপৰ প্ৰবিষ্টিত মুছ যায়।
- পথত থকা সোধা সংযোজন: একেই `(ডমেইন, প্ৰকাৰ)`-ৰ সমান্তৰাল সোধাই একেটা `Notify` ভাগ কৰে, কেৱল প্ৰথম কলকাৰেই নেটৱৰ্কত প্ৰৱেশ কৰে, বাকী কলকাৰে সজাগ কৰাৰ পিছত একেই ফলাফল পঢ়ে। নেতাক বাতিল কৰিলেও টাইম-আউট ফলাফল প্ৰকাশ কৰা হয়, পিছৰ কলকাৰে স্থায়ীভাৱে ঠেক নাথাকে।
- Dual-stack race: `AAAA` আৰু `A` একেবাৰে query কৰা হয়। `A` আগতে successful হ'লে `AAAA`-ক 50 millisecond catch-up time পাওঁ; `AAAA` আগতে successful হ'লে `A`-এ query কৰি থাকে, কাৰণ সকলো IPv6 attempt ব্যৰ্থ হ'লত IPv4 list-ইহে fallback হ'ব পাৰে। এটা family ব্যৰ্থ বা empty হ'লে আনটো family-এ নিজৰ query timeout লৈ অপেক্ষা কৰে, একক family ব্যৰ্থতাত আগতে abandon নকৰে। Connection স্থাপন কৰিবলৈ IPv6, IPv4 alternate sort কৰা হয়, 250 millisecond interval-ত attempt আৰম্ভ কৰা হয়; একমাত্র in-flight attempt ব্যৰ্থ হ'লে তৎক্ষণাৎ next address-ত attempt আৰম্ভ কৰা হয়, প্ৰথম successful connection-এ সকলো losing task cancel কৰে আৰু সিহঁতৰ socket reclaim কৰে।
- UDP আৰু TCP দুটা path: সাধাৰণ response UDP-ৰ মাজেৰে যায়, name server socket আৰু receive buffer server অনুসৰি reuse কৰা হয়; `tcp` feature on কৰি driver-এ `TcpDriver` implement কৰিলে, truncation flag থকা response-বোৰ automatically two-byte length prefix-সৈতে TCP query-ত সলনি হয়।
- System config: `load_system_cfg` Unix-ত `/etc/resolv.conf` আৰু `/etc/hosts` পঢ়ে; Windows-ত `%SystemRoot%\System32\drivers\etc\hosts` পঢ়ে, আৰু সদায় `localhost`-ৰ loopback address যোগ কৰে। File নথিয়া থাকিলে `127.0.0.1:53` আৰু empty host table-লৈ fallback হয়, sandbox আৰু Miri environment-ত আচৰণ একেই থাকে।

## File layout

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` আৰু সংকোচন পইণ্টাৰ সুৰক্ষা।
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` আৰু `load_system_cfg`।
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU স্লট তালিকা আৰু পথত থকা সোধা সংযোজন।
- `src/resolver/`: `Resolver`, host table, cache, UDP query আৰু TCP fallback-ৰ দায়িত্ব; `mod.rs`-ত shared state আৰু single query entry point, `future.rs`-ত ready বা pending return type, `udp.rs` আৰু `tcp.rs` দুটা transport path।
- `src/eyeball.rs`: ঠিকানা পাৰ্থক্যপূৰ্ণ, দ্বৈত-ষ্টেক প্ৰতিৰূপণ জিৰীয়া আৰু সংযোগ জিৰীয়া।
- `examples/dns_resolve.rs`: প্ৰতিৰূপণ, ঠিকানা পাৰ্থক্যপূৰ্ণ আৰু জিৰীয়াৰ সম্পূৰ্ণ প্ৰদৰ্শন।

## Usage আৰু interface

তলত দিয়া সম্পূৰ্ণ চলনযোগ্য উদাহৰণ `examples/dns_resolve.rs`-ৰ সৈতে মিলে:

```rust
//! দ্বি-স্তৰৰ ডমেইন এটা বিৱৰ্জন কৰি প্ৰাপ্ত ঠিকানাসমূহত ৰেস আৰম্ভ কৰা হয়।
//!
//! Program-টো deterministic memory backend-ত চলে: ekuta task name server-ৰ ভূমিকা ন্যায়, resolver-এ simulated
//! network-ত real datagram-বোৰ পাঠায়, executor-এ simulated clock আগবঢ়ায়। সেয়েহে print কৰা address-ৰ ক্ৰম যিকোনো
//! platform-ত একেই।
//!
//! `--features tcp` on কৰিলে, example-টোত [`hio_dns::connect_happy`] ৰে resolve
//! আৰু connect কৰা হয়: ই আগতে truncated UDP response-বোৰ TCP-ৰে retry কৰে, তাৰ পিছত একে connect race apply কৰে।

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

/// Example connection-ৰ port।
const PORT: u16 = 8080;
/// Example server-এ প্ৰতিটো response-ত দিয়া TTL।
const TTL: u32 = 60;

/// Ekuta unbound stream socket open কৰি take over কৰা।
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Loopback ephemeral port-ত ekuta datagram socket bind কৰা।
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Response flag word তৈয়াৰ কৰা, optionally truncation flag set কৰা।
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query`-ৰ question echo কৰি ekuta loopback address answer সৈতে দিয়া।
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Query-ৰ শেষত থকা EDNS0 OPT response-ত echo নহয়।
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

/// `A`-ৰ বাবে `127.0.0.1` response, `AAAA`-ৰ বাবে `::1` response, loop drop নোহালৈ।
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

## প্ৰতিৰূপণ ইণ্টাৰফেস

`Resolver::resolve`-এ host table, TTL cache, in-flight coalescing, UDP query-ৰ ক্ৰম অনুসৰি মান লয়, requested type-ৰ address list `AddrList` (`SmallVec<[IpAddr; 4]>`, সাধাৰণতে একৰ পৰা চাৰিটাকৈ address heap নকৰে) return কৰে। Domain name-বোৰ uniformly lowercase-ত সলনি কৰি শেষৰ dot দূৰ কৰা হয়; IP literal-বোৰ itself return কৰা হয়।

`Resolver::resolve_one` একে host table-ৰ synchronous single-address probe: name already normalized আৰু entry-এ ekuta requested family address-হে map কৰিলে direct `IpAddr` return কৰে, future তৈয়াৰ নকৰে, ekuta addressই-হে প্ৰয়োজন জনা caller-ৰ বাবে উপযুক্ত; আন কোনো situation-ত `None` return কৰে, আৰু `resolve`-এ cache আৰু network চাৰি থাকে।

ই `ResolveFuture` return কৰে: single-address host table hit-ত name normalization skip কৰি, ekuta address-হে save কৰি first poll-ত assemble কৰি return কৰে, lookup আৰু assemble দুটাই caller-ত inline হয়; cache বা আন host table hit-ও first poll-ত directly result দিয়ে; only যি খণ্ডত query actual আৰম্ভ কৰা হয় তাতহে boxing আৰু transfer overhead আছে, আৰু network state machine-ক trait object হিচাপে box কৰা হয়, future type-ত concrete type parameter নাথাকে।

`Resolver::resolve_auto` `tcp` feature on কৰিলে use কৰিব পাৰি। ই আগতে একে UDP path-ৰ মাজেৰে যায়, truncation flag পাই automatically TCP query-ত সলনি হয়, আৰু full result-ই একে cache-ত লিখে; kernel-এ oversized datagram-সমূহ নিজৰ buffer-লৈ truncate কৰে, ফলত truncation flag নথিয়াকৈও parse নোৱা response-বোৰো একেদৰে TCP-লৈ যায়।

`connect_happy` একেদৰে `Resolver::resolve_auto` ৰ মাজেৰে দ্বৈত-ষ্টেক ঠিকানা প্ৰতিৰূপণ কৰে, সেয়েহে কাটা UDP প্ৰতিশ্ৰুতিয়ে প্ৰথমে TCP-ত পূৰণ কৰে, তাৰ পিছত সংযোগ জিৰীয়াত প্ৰৱেশ কৰে।

`connect_happy_with` হৈছে একেই প্ৰবাহৰ সাধাৰণ ৰূপ: প্ৰসংক, ডমেইন আৰু প'ৰ্টৰ উপৰিও ইয়াত `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` গ্ৰহণ কৰা হয়, কলকাৰে সংযোগ স্থাপনৰ পদ্ধতি নিৰ্ণয় কৰে, জয়ী সংযোগ আৰু ইয়াৰ ঠিকনা একেলগে প্ৰতিগ্ৰহ কৰা হয়। `connect_happy` হৈছে `NetCore` ৰে TCP প্ৰবাহ খোলা আৰু নিয়ন্ত্ৰণ গ্ৰহণ কৰা অন্তৰ্নিহিত `dial`।

`Resolver<D, C = SystemClock>` ৰ ঘড়ী সলনি কৰিব পাৰি। `Resolver::new` ত সিস্টেম ঘড়ী আৰু ডিফল্ট কেশ ব্যৱহাৰ হয়; `Resolver::with_cache` ত সজ্জিত ঘড়ীৰ `Rc<DnsCache<C>>` গ্ৰহণ কৰা হয়, পৰীক্ষা বা পূৰ্বৰ ফলাফল শ্বেৰ কৰিবলৈ সুবিধাজনক; `core`, `cfg` আৰু `cache` ক্ৰমে নেটৱৰ্ক কোৰ, কনফিগুৰেশ্যন আৰু কেশৰ পৰিচয় গ্ৰহণ কৰে।

## এনক'ড-ডিক'ড ইণ্টাৰফেস

`QType`-এ `A`, `AAAA` বা `TXT` সংজ্ঞা কৰে। `encode_query`-এ caller-ৰ 1232 byte array-ত EDNS0 OPT সৈতে recursive query লিখি length return কৰে; `decode_reply`-এ transaction ID, response bit আৰু compressed pointer validate কৰি, truncation flag, minimum TTL আৰু address record extract কৰে। `decode_txt_li`-এ একে packet-ৰ TXT record-বোৰ parse কৰে।

## ছ'ফৰেশ্বিং ইণ্টাৰফেস

`DnsCfg`-ত নাম-চৰ্বাৰ তালিকা, হ'ষ্ট টেবল, এক-বাৰী টাইম-আউট আৰু পুনৰ্প্ৰাছ চক্ৰৰ সংখ্যা সংৰক্ষিত থাকে। ধ্ৰুপদী টাইম-আউট ২ ছেংকেৰ্ডে, পুনৰ্প্ৰাছ দুটা চক্ৰ। `with_host_map`-এ যিকোনো মান গ্ৰহণ কৰে যি `AddrList`-লৈ ৰূপান্তৰ কৰিব পাৰি; `HashMap<String, Vec<IpAddr>>` আৰু `parse_host_file`-ৰ ফলাফল দুটোই প্ৰত্যক্ষভাৱে পাঠিয়াই দিব পাৰি।

`parse_resolv_conf` আৰু `parse_host_file` পুৰো টেক্সট প্ৰতিৰূপণ ফলন, ফাইল ছ'ষ্টেমত প্ৰৱেশ নকৰে। `load_system_cfg`-ই প্ল্যাটফৰ্ম ফাইল পঢ়ি ছ'ফৰেশ্বিং ভৰোৱা কৰে; ফাইল নাথাকিলে লুপব্যাক ছাৰ্ভাৰ আৰু খালী হ'ষ্ট তালিকা ৰখা হয়।

## কেছ ইণ্টাৰফেস

`DnsCache<C = SystemClock>` ৰা `QueryKey` ৰ ওপৰত ভিত্তি কৰি ঠিকনাৰ তালিকা ৰখা হয়। `new` ত সিস্টেম ঘড়ী ব্যৱহাৰ হয়, `with_clock` ত সজ্জিত ঘড়ী গ্ৰহণ কৰা হয়; দুয়োটা কোৰ কনটেক্সটত প্ৰৱেশ কৰাৰ পিছত `enable_reclaim` কল কৰি 1 Hz ৰিকাৱেমী ছ'ক পঞ্জীয়ন কৰে। ছ'কটো `hio_exec::WeakReclaim` ৰ মাজেৰে দুৰ্বল পৰিচয় ৰাখে, কেশৰ আয়ু বৃদ্ধি নকৰে, `Drop` ৰ সময়ত অপসংজীয়ন কৰে। `insert` ত ছেকেণ্ড-স্তৰৰ TTL ৰাৱে লিখা হয়, `get` ৰা পঢ়ি LRU ক্ৰম পুনৰ্নৱীকৰণ কৰে, `evict_expired` ৰা আৱদ্ধ প্ৰৱেষ্টীসমূহ দ্ৰুতভাৱে পৰিসোধন কৰে; `now_ns`, `len` আৰু `is_empty` পৰ্যবেক্ষণৰ বাবে ব্যৱহাৰ হয়।

## জিৰীয়া ইণ্টাৰফেস

`interleave_addr_li`-ই IPv6, IPv4 পাৰ্থক্যপূৰ্ণ কৰি লক্ষ্য ঠিকানা তালিকা উৎপন্ন কৰে।

`race_resolve`-এ দুটা পৰিয়ালৰ ঠিকানা সমান্তৰালভাৱে বিৱৰ্জন কৰে। `A`-য়ে আগতে অহাৰ পিছত `AAAA`-ক ৫০ মিলিছেংকেৰ্ডেৰ পিছত খুজি ধৰিবলৈ সময় দিয়া হয়; `AAAA`-য়ে আগতে অহাৰ পিছত `A`-য়ে চলি থাকে, IPv4 ফলবেক তালিকা ৰক্ষা কৰা থাকে। `tcp` বৈশিষ্ট্য সক্ষম কৰিলে `race_resolve_auto`-ও উপলব্ধ, UDP ট্ৰাংকেটেশ্যনৰ সময়ত স্বয়ংক্ৰিয়ভাৱে TCP প্ৰশ্নলৈ ফলবেক কৰা হয়।

`race_connect`-ই নিৰ্দিষ্ট মাজলৈ এটাই এটা সংযোগ প্ৰত্যাখ্যা আৰম্ভ কৰে, প্ৰথম সফল ফলাফল ঘূৰি আহিলে বাকী কামসমূহ বাতিল কৰা হয়।

`connect_happy_with` `tcp` ফীচটো চালু কৰিলে উপলব্ধ, প্ৰসংক, ঠিকনা ব্যৱস্থাপন আৰু সংযোগ প্ৰতিযোগিতা একেলগে এটা কলত সংযোজিত কৰে, কলকাৰে `dial` প্ৰদান কৰে, জয়ী সংযোগ আৰু প্ৰতিপক্ষৰ ঠিকনা প্ৰতিগ্ৰহ কৰা হয়। `connect_happy` ইয়াৰ অন্তৰ্নিহিত TCP সংস্কৰণ, প্ৰত্যক্ষভাৱে `D::Sock` প্ৰতিগ্ৰহ কৰে।

## কামক্ষমতা পৰীক্ষা বিৱৰণ

${ ./bench/detail.md }
