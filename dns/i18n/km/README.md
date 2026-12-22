# hio_dns

ស្រទាប់ដោះស្រាយ DNS របស់ hio។ វាបំពេញការស្វែងរកឈ្មោះដែនក្នុង runtime អសំប៉័ង single-core ដោយមិនយកការហៅ synchronous blocking ដូច `getaddrinfo` ទៅដាក់ thread pool ទៀតទេ។ socket មកពី [hio_net](https://docs.rs/hio_net) ហើយ contract សម្រាប់ driver ផ្ទេរមកពី [hio_trait](https://docs.rs/hio_trait)។

កំណត់សារស្វែងរកត្រូវបានសរសេរទៅក្នុង buffer stack ថេរ ហើយការឆ្លើយតបត្រូវបានវិភាគលើសារដើម។ លទ្ធផលវិភាគត្រូវបានរក្សាទុកក្នុង cache តាម TTL នៅក្នុង core ហើយស្វែងរកបន្តជាមួយគ្នាដែលមានឈ្មោះដូចគ្នានឹងផ្ញើសារបណ្តាញតែម្តងប៉ុណ្ណោះ។ ឈ្មោះ domain dual-stack ត្រូវបានវិភាគ `A` និង `AAAA` បន្តជាមួយគ្នាតាម RFC 8305 បន្ទាប់មកប្រើបញ្ជី address ដែលវិលវាគ្នាដើម្បីប្រកួតការភ្ជាប់។

ដោយលំនាំដើម ប្រើតែ UDP ប៉ុណ្ណោះ។ នៅពេលបើក ហ្វ៊ីច្ចរ `tcp` នឹងបន្ថែម `resolve_auto`, `connect_happy` និង `connect_happy_with` ហើយឆ្លើយតបដែលត្រូវបានកាត់នឹងប្តូរទៅសំណួរ TCP ដោយស្វ័យប្រវត្តិ។

## ការវាស់វែងប្រសិទ្ធភាព

${ ./bench.md }

## លក្ខណៈសំខាន់

- encode/decode ដោយមិនប្រើ heap: `encode_query` សរសេរ question ទៅក្នុង stack array 1232 បៃ ហើយបន្ថែម EDNS0 OPT record ដែលប្រកាស UDP payload 1232 បៃ; `decode_reply` អាន response ក្នុងជានោះហើយ skip OPT។ Compression pointer អនុញ្ញាត skip តែទៅខាងក្រោយតាមលំហាត់ ចំនួន skip ប្រសព្វ target និងពន្លាបឈ្មោះទាំងអស់មានដែនកំណត់ ឯ compression pointer loop ដែលបង្កឡើងដោយចេតនាអាក្រក់នឹងទទួលបាន `PointerLoop` ឬ `MalformedPkt`។
- Cache TTL រឹងមាំ៖ LRU ចង្អុកទ្វេដែលមានដែនកំណត់ថេរ ដោយ slot ត្រូវបានប្រើវិញពី chain ទទេ ហើយ cache មិនកើនឡើងបន្ទាប់ពីឈានដល់ដែន។ ចំណុចមួយៗកត់ត្រង់ពេលវេលាផុតកម្លាំងដាច់ដោយឡែក ហើយ hook ស្តុបត្រឡប់ 1 Hz នឹងបំបែកចំណុចផុតកម្លាំង។
- ការផ្សំស្វែងរកក្នុងការដំណើរការ៖ ស្វែងរកបន្តជាមួយគ្នាដូចគ្នានៅ `(domain, type)` ចែករំលែក `Notify` មួយ មានតែអ្នកហៅដំបូងបង្អស់ទើបប្រើបណ្តាញ អ្នកហៅផ្ទុកនៅបន្ទាប់ពីដឹង អានលទ្ធផលដូចគ្នា។ ពេលដែល leader ត្រូវបានលុបចោល លទ្ធផល timeout ក៏ត្រូវបានប្រកាសផងដែរ អ្នកមកក្រោយមិនត្រូវបាន stop ជាពេលវែងទេ។
- Race រវាង dual-stack: ស្វែងរក `AAAA` និង `A` ព្រមទាំងគ្នា។ ពេល `A` ដោះស្រាយបានជាមុន `AAAA` មានរយៈពេល catch-up 50 ម៉ិលិវិនាទី; ពេល `AAAA` ដោះស្រាយបានជាមុន `A` បន្តស្វែងរក ព្រោះបន្ទាប់ពីការព្យាយាម IPv6 ទាំងអស់បាត់បង់ មានតែបញ្ជី IPv4 ដែលអាច fallback។ ពេលមួយ family បាត់បង់ ឬក្លាយទៅជាទទេ family មួយទៀតនឹងរង់ចាំរហូតដល់ timeout ជាកម្មវិធីរបស់វា មិនដឹងបង់កម្លាំងមុនពេលដ៏រវាងមួយ family ទេ។ ពេល build connection តម្រៀប IPv6, IPv4 ជួរគ្នា ដំឡើងការព្យាយាមរាល់ 250 ម៉ិលិវិនាទី; ពេល in-flight attempt តែមួយបាត់បង់ កម្រុងដំឡើង address បន្ទាប់ភ្លាម ការ connect ជោគជ័យទីមួយនឹង cancel គ្រប់ task បាត់បង់ និងយក socket របស់វាកลับមកវិញ។
- កាត់ផ្លូវ UDP និង TCP ច្បាប់: response ធម្មតាដើរតាម UDP nameserver socket និង receive buffer ត្រូវ reuse តាមម៉ាស៊ីនមួយៗ; ពេលបើក `tcp` feature ហើយ driver បាន implement `TcpDriver` response ដែលមាន truncation flag នឹងប្តូរទៅជា TCP query ជាមួយ length prefix ពីរ byte ភ្លាម។
- ការកំណត់ប្រព័ន្ធ: `load_system_cfg` អាន `/etc/resolv.conf` និង `/etc/hosts` នៅក្នុង Unix; អាន `%SystemRoot%\System32\drivers\etc\hosts` នៅក្នុង Windows និងជានិច្ចបន្ថែម loopback address របស់ `localhost`។ ពេលឯកសារគ្មាន វា fallback ទៅ `127.0.0.1:53` និង host table ទទេ ដំណើរការនៅក្នុង sandbox និង Miri រក្សាឱ្យដូចគ្នា។

## ការរៀបចំឯកសារ

- `src/codec.rs`៖ `QType`, `encode_query`, `decode_reply`, `DnsReply` និងការការពារ compression pointer។
- `src/conf.rs`៖ `DnsCfg`, `parse_resolv_conf`, `parse_host_file` និង `load_system_cfg`។
- `src/cache.rs`៖ `DnsCache`, `QueryKey`, បញ្ជី slot LRU និងការផ្សំស្វែងរកក្នុងការដំណើរការ។
- `src/resolver/`: `Resolver` គ្រប់គ្រង host table, cache, ការស្វែងរក UDP និង TCP fallback; `mod.rs` ស្តង់ដារ shared state និងច្បាប់ entry point ឯក; `future.rs` ជា return type ដែល ready ឬ pending; `udp.rs` និង `tcp.rs` ជាពីរកាត់ផ្លូវ transmission ឯក។
- `src/eyeball.rs`៖ ការវិលវាគ្នា address, ប្រកួតវិភាគ dual-stack និងប្រកួតការភ្ជាប់។
- `examples/dns_resolve.rs`៖ បង្ហាញពេញលេញអំពីវិភាគ, ការវិលវាគ្នា address និងការប្រកួត។

## ការប្រើប្រាស់ និង interface

ឧទាហរណ៍ពេញលេញអាចដំណើរការខាងក្រោមត្រូវគ្នានឹង `examples/dns_resolve.rs`៖

```rust
//! ដោះស្រាយឈ្មោះដែន dual-stack មួយហើយបាត់បង់ race លើ address ដែលទទួលបាន។
//!
//! កម្មវិធីដំណើរការលើ deterministic memory backend: task មួយដើរតួជា nameserver ឯក resolver តាមរយៈ simulated
//! បណ្ដាញ បញ្ជេញ និងទទួល datagram ពិត ឯ executor រំកិល simulated clock។ ដូច្នេះលំដាប់ address ដែលបោះពុម្ពនៅក្នុងគ្រប់
//! ប្លាតហ្វក្លែកមួយគ្នា។
//!
//! ក្រោយពីបើក `--features tcp` ហើយ ឧទាហរណ៍នេះក៏នឹងដោះស្រាយចម្មតិកម្មតាមរយៈ [`hio_dns::connect_happy`] ផងដែរ
//! ហើយបង្កើតការតភ្ជាប់៖ វាសាកល្បងឡើងវិញចម្លើយ UDP ដែលត្រូវបានកាត់បង់ដោយ TCP មុន រួចអនុវត្តការប្រកួតប្រជែងតភ្ជាប់ដូចគ្នា។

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

/// ព្រួញសម្រាប់ connection ក្នុងពិធី។
const PORT: u16 = 8080;
/// TTL នៃ response មួយៗដែល server ក្នុងពិធីផ្តល់។
const TTL: u32 = 60;

/// បើក និងប្តូរ ownership របស់ streaming socket មួយដែលមិន bind។
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// បិទ datagram socket មួយនៅលើ loopback ព្រួញ temporary។
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// បង្កើត response flag word អាចប្រកាស truncation flag បាន។
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// រើសបញ្ចេញ question របស់ `query` និងបន្ថែម answer loopback address មួយ។
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT នៅចុង query នឹងមិនត្រូវបានរើសបញ្ចេញទៅក្នុង response ទេ។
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

/// ឆ្លើយ `127.0.0.1` សម្រាប់ `A` និង `::1` សម្រាប់ `AAAA` រហូតដល់ loop ត្រូវបាន drop។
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

## ច្បាសវិភាគ

`Resolver::resolve` តាមលំដាប់ host table, TTL cache, in-flight coalescing, ការស្វែងរក UDP ដើម្បីទទួលតម្លៃ ប្រគល់ address list `AddrList` សម្រាប់ request type (`SmallVec<[IpAddr; 4]>` address ពី ១ ដល់ ៤ មួយ មិនប្រើ heap)។ ឈ្មោះដែននឹងប្តូរទៅ lowercase រួចកាត់ចុចចុង; IP literal ត្រូវបានប្រគល់ត្រឡប់ខ្លួនវា។

`Resolver::resolve_one` ជា synchronous single-address probe លើ host table ដូចគ្នា: ពេលឈ្មោះត្រូវបាន normalize ហើយ entry ត្រូវបាន map ទៅ address family តែមួយ វាប្រគល់ `IpAddr` ភ្លាម មិនបង្កើត future ទេ សមស្របសម្រាប់ caller ដែលដឹងថាត្រូវការ address តែមួយ; ករណីផ្សេងទៀតប្រគល់ `None` ឱ្យ `resolve` បន្តស្វែងរក cache និងបណ្ដាញ។

វាប្រគល់ `ResolveFuture`: ពេល host table ត្រូវបាន hit សម្រាប់ single address វា skip ការ normalize ឈ្មោះ រក្សាតែ address តែមួយ ហើយដំណើរការពេលលើ first poll រក្សា inline ទៅ caller; ពេល cache hit ឬ host table hit ផ្សេងទៀត គឺផ្តល់លទ្ធផលពេល first poll ដូចគ្នា; តែត្រូវការស្វែងរកពិតប្រាកដទើបទាមទាប្រើ boxing និង transmission cost ហើយ network state machine ត្រូវបាន boxing ជា trait object ពេលខាងមុខមិនសាកល់ concrete type parameter របស់វាទៀតទេ។

`Resolver::resolve_auto` អាចប្រើបានពេលបើក `tcp` feature។ វាដើរតាម UDP path ដូចគ្នាជាមុនសិន ពេលទទួល truncation flag វាប្តូរទៅ TCP query ភ្លាម ហើយសរសេរលទ្ធផលពេញលេញទៅក្នុង cache ដូចគ្នា; response ដែល OS កាត់ datagram ឱ្យខ្លីព្រមព្រាតាម buffer របស់វា ដូច្នេះមិនមាន truncation flag ក៏តែមិនអាច parse បាន ក៏ប្តូរទៅ TCP ដូចគ្នា។

`connect_happy` ដូចគ្នាប្រើ `Resolver::resolve_auto` ដើម្បីវិភាគ address dual-stack ដូច្នេះការឆ្លើយតប UDP ដែលត្រូវបាន truncation នឹងដំណើរការ TCP មុន ទើបបន្តទៅប្រកួតការភ្ជាប់។

`connect_happy_with` ជាទម្រង់ទូទៅនៃដំណើរការដដែល៖ លើសពី resolver, ឈ្មោះ domain និង port វានៅទទួល `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` ផងដែរ ដោយអ្នកហៅជាអ្នកសម្រេចពីរបៀបបង្កើតការតភ្ជាប់ ហើយអ្នកឈ្នះត្រូវបានត្រឡប់មកមកពញ៉ាក់រក្សាទុកក្នុងអាសយដ្ឋានរបស់វា។ `connect_happy` គ្រាន់តែជា `dial` ក្នុងសិទ្ធិដែលប្រើ `NetCore` ដើម្បីបើក និងគ្រប់គ្រង stream TCP។

ពេលវេលានៃ `Resolver<D, C = SystemClock>` អាចប្តូរបាន។ `Resolver::new` ប្រើពេលវេលា sys និង cache លំនាំដើម ចំណែកឯ `Resolver::with_cache` ទទួល `Rc<DnsCache<C>>` ដែលមានពេលវេលាផ្ទាល់ខ្លួន ដែលងាយស្រួលសាកល្បង ឬចែករំវាយលទ្ធផលដែលមានរួចហើយ ចំណែកឯ `core`, `cfg` និង `cache` គឺជាអ្នកប្រើប្រាស់ (borrow) កណ្តាលបណ្ដាញ, ការកំណត់ និង cache រៀងៗខ្លួន។

## ច្បាស encode/decode

`QType` តំណាង `A`, `AAAA` ឬ `TXT`។ `encode_query` សរសេរ recursive query មួយជាមួយ EDNS0 OPT ទៅក្នុង array 1232 បៃរបស់ caller ហើយប្រគល់ប្រវែង; `decode_reply` ត្រួតពិនិត្យ transaction ID, response bit និង compression pointer ដក truncation flag, ចត្តាបុរិសា TTL និង address record។ `decode_txt_li` parse TXT record នៃ datagram ដូចគ្នា។

## ច្បាសកំណត់

`DnsCfg` រក្សាទុកបញ្ជីម៉ាស៊ីនបម្រើឈ្មោះ តារាងម៉ាស៊ីន ពេលវេលាងឿងតែម្តង និងចំនួនវាន់សាកល្បង។ ពេលវេលាងឿងតាមលក្ខណៈស្តង់ដារគឺ 2 វិនាទី សាកល្បងពីរវាន់។ `with_host_map` ទទួលយកតម្លៃណាមួយដែលអាចបំលែងទៅ `AddrList` បាន លទ្ធផលនៃ `HashMap<String, Vec<IpAddr>>` ម្ល៉េ `parse_host_file` អាចបញ្ជាក់ផ្ទាល់បាន។

`parse_resolv_conf` និង `parse_host_file` ជាអនុគមន៍វិភាគអត្ថបទសាមញ្ញ មិនមានការប្រើប្រាស់ file system ទេ។ `load_system_cfg` អានឯកសាររបស់ platform ហើយបំពេញកំណត់។ ពេលដែលឯកសារមិនមាន រក្សា server loopback និងបញ្ជី host ទទេ។

## ច្បាស cache

`DnsCache<C = SystemClock>` រក្សាទុកបញ្ជីអាសយដ្ឋានដោយប្រើ `QueryKey` ជា key។ `new` ប្រើពេលវេលា sys ចំណែកឯ `with_clock` ទទួលពេលវេលាផ្ទាល់ខ្លួន ទាំងពីរនឹងប្រើ `enable_reclaim` ដើម្បីកត្តា hook សម្រាប់ 1 Hz ពេលបានចូលក្នុង core context រួចហើយ។ Hook ត្រូវបានរក្សាទុកតាម `hio_exec::WeakReclaim` ជា weak reference ដែលមិនពន្លាយអាយុ cache នោះទេ និងនឹងដោះចេញពេល `Drop`។ `insert` រក្សាទុកដោយប្រើ TTL កម្រិតវិល៉ិក `get` អាន និងធ្វើម្តីឡើងវិញលំដាប់ LRU ចំណែកឯ `evict_expired` អនុវត្តភ្លាមៗ សម្អាត entries ដែលផុតកំណត់ ចំណែកឯ `now_ns`, `len` និង `is_empty` ប្រើសម្រាប់សង្កេត។

## ច្បាសប្រកួត

`interleave_addr_li` បង្កើតបញ្ជីអាស៊ីច្បាប់គោលដៅតាមរបៀបវិលវាគ្នារវាង IPv6 និង IPv4។

`race_resolve` ដោះស្រាយចម្មតិកម្មគ្រួសារអាសារ៉េសពីរជាប្រកបដោយភាពសមមូល។ នៅពេល `A` មកដល់មុន `AAAA` មានពេលវេលាចាប់ក្នុងការប្រកួត 50 មីលីវិនាទី។ នៅពេល `AAAA` មកដល់មុន `A` បន្តដំណើរការ រក្សាបញ្ជីផ្លាស់វិញ IPv4។ ក្រោយពីបើកលក្ខណៈ `tcp` ហើយ `race_resolve_auto` ត្រូវបានផ្តល់ផងដែរ ដែលបញ្ជាទៅកាន់កិច្ចស្វែងរក TCP ដោយស្វ័យប្រវត្តិ នៅពេល UDP ត្រូវបានកាត់បង់។

`race_connect` ដំណើរការព្យាយាមការភ្ជាប់ម្តងមួយៗតាមចន្លោះពេលដែលបានកំណត់ បន្ទាប់ពីលទ្ធផលជោគជ័យដំបូងត្រឡប់មកវិញ លុបចោលការងារផ្សេងទាំងអស់។

`connect_happy_with` អាចប្រើបានពេលបើក ហ្វ៊ីច្ចរ `tcp` ដោយក្លាយជាកម្មវិធីបំបែក ច្របល់អាសយដ្ឋាន និងការប្រកបចំណោញការតភ្ជាប់ទៅជាប្រើតែម្ដង ដោយអ្នកហៅផ្ដល់ `dial` ហើយត្រឡប់មកការតភ្ជាប់ដែលឈ្នះ និងអាសយដ្ឋានផ្នែកម្ខាងទៀត។ `connect_happy` ជាអេរសាន TCP ក្នុងសិទ្ធិរបស់វា ដែលត្រឡប់មក `D::Sock` ផ្ទាល់។

## លម្អិតការវាស់វែងប្រសិទ្ធភាព

${ ./bench/detail.md }
