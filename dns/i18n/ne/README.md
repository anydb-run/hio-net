# hio_dns

hio को DNS रिजोल्वर तह। यसले सिङ्गल-कोर असिङ्क्रोनस रनटाइममा डोमेन नाम खोजी पूरा गर्छ, `getaddrinfo` जस्ता सिङ्क ब्लोकिङ कलहरू थ्रेड पूलमा नछाडिन्छ। सोकेटहरू [hio_net](https://docs.rs/hio_net) बाट, र डेटा सञ्चार ड्राइभर अनुबंध [hio_trait](https://docs.rs/hio_trait) बाट।

प्रश्न पैकेटहरू स्थिर स्ट्याक बफरमा लेखिन्छन्, र प्रतिक्रिया मूल पैकेटमा नै विश्लेषण गरिन्छ; विश्लेषण परिणामहरू TTL अनुसार न्युक्लियसभित्र क्यासिक गरिन्छ, र एउटै नामका समानान्तर प्रश्नहरूले एकैपटक मात्र नेटवर्क पैकेट पठाउँछन्। डुअल-स्ट्याक डोमेनहरू RFC 8305 अनुसार `A` र `AAAA` लाई समानान्तर रूपमा विश्लेषण गरिन्छ, र त्यसपछि छुट्याइएको ठेगाना सूचीद्वारा कनेक्सन रेस गरिन्छ।

पूर्वनिर्धारित रूपमा केवल UDP प्रयोग हुन्छ। `tcp` फिचर सक्षम गरेपछि `resolve_auto`, `connect_happy` र `connect_happy_with` थपिन्छन्, तथा छोट्याइएको प्रतिक्रिया स्वतः TCP क्वेरीमा बदलिन्छ।

## प्रदर्शन मूल्यांकन

${ ./bench.md }

## मुख्य विशेषताहरू

- बिना-हीप संयोजनको कोडिङ-डिकोडिङ: `encode_query` ले प्रश्नहरू 1232 बाइट स्टाक एरेमा लेख्छ र EDNS0 OPT रेकर्डसहित 1232 बाइट UDP पेयलोड घोषणा गर्छ; `decode_reply` ले प्रतिक्रियालाई उसै ठाउँमा पढ्छ र OPT लाई उन्मूलन गर्छ। सङ्कुचित प्योइंटरहरूले कडा रूपमा पछाडि मात्र छलाँग लगाउन पाउँछन्, छलाँग संख्या, लक्ष्य सीमा र नामको लम्बाई सबैमा सीमा रहेको छ; दुर्भावनात्मक चक्रत्मक प्योइंटरले `PointerLoop` वा `MalformedPkt` दिन्छ।
- सघन TTL क्यास: स्थिर ऊर्ध्वसीमाको डुअल-लिंक LRU, स्लटहरू खाली लिंक लिस्टबाट पुन:प्रयोग गरिन्छ, क्यास सीमा पुग्दा थप बढ्दैन। प्रत्येक प्रविष्टिले निरपेक्ष समाप्पे समय चिन्ह गर्छ, र 1 Hz रिकोभरी हुकले समाप्पे प्रविष्टिहरू हटाउँछ।
- विद्यमान प्रश्न मर्ज: एउटै `(डोमेन, प्रकार)` का समानान्तर प्रश्नहरूले एउटा `Notify` साझा गर्छन्, र केवल पहिलो कलर्स नेटवर्कमा पहुँच गर्छ, बाँकी कलर्सहरू जागृत भएपछि एउटै परिणाम पढ्छन्। नेतृत्वकर्ता रद्द हुँदा पनि टाइमआउट परिणाम प्रकाशित हुन्छ, र पछिका आउनेहरूले केही अलगाउन छैन।
- द्वि-स्ट्याक रेस: एउटै समयमा `AAAA` र `A` खोजी। `A` पहिले सफल भएमा `AAAA` लाई 50 मिलिसेकेन्ड पछाडि-छाडी समय; `AAAA` पहिले सफल भएमा `A` खोजी जारी राखिन्छ, किनभने सबै IPv6 प्रयास असफल भएपछि IPv4 सूची नै परतवार हुन्छ। एउटा परिवार असफल वा खाली भएमा अर्को परिवार आफ्नै खोजी टाइमाउटसम्म पर्खिन्छ, एउटा परिवार असफल भएपछि अघि नै छोडिँदैन। जोड बनाउँदा IPv6, IPv4 क्रमवार मिलाइन्छ, 250 मिलिसेकेन्ड अन्तरालमा प्रयास सुरु; एकमात्र विद्युत प्रयास असफल भएमा तत्काल अर्को ठेगाना सुरु गरिन्छ, पहिलो सफल जोडले सबै हारिएका कार्य रद्द गर्छ र तिनीहरूका सोकेटहरू पुन:भर्ती गर्छ।
- UDP र TCP दुई बाटो: सामान्य प्रतिक्रिया UDP मा जान्छ, नेमसर्वर सोकेट र भर्ती बफर सर्वर अनुसार पुन:प्रयोग हुन्छ; `tcp` फिचर सक्रिय र ड्राइभरले `TcpDriver` कार्यान्वयन गर्दा, ट्रङ्क टिपोट भएको प्रतिक्रिया स्वत: दुई-बाइट लम्बाई अगाडिको TCP खोजीमा परिवर्तन हुन्छ।
- प्रणाली सेटिङ: `load_system_cfg` Unix मा `/etc/resolv.conf` र `/etc/hosts` पढ्छ; Windows मा `%SystemRoot%\System32\drivers\etc\hosts` पढ्छ, र सधैं `localhost` को लूप-ब्याक ठेगाना थप्छ। फाइल नभएमा `127.0.0.1:53` र खाली होस्ट सूचीमा परतवार हुन्छ, स्यान्डबक्स र Miri वातावरणमा व्यवहार एउटै रहन्छ।

## फाइल विन्यास

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` र समकुचित संकेतक सुरक्षा।
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` र `load_system_cfg`।
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU स्लट सारणी र विद्यमान प्रश्न मर्ज।
- `src/resolver/`: `Resolver` — होस्ट सूची, क्यास, UDP खोजी र TCP परतवारको जिम्मा; `mod.rs` — सामुदायिक अवस्था र एकल खोजी प्रवेशबिन्दु, `future.rs` — सफल वा प्रतीक्षाधीन फर्काउ प्रकार, `udp.rs` र `tcp.rs` — क्रमश: दुई स्थानान्तरण बाटो।
- `src/eyeball.rs`: ठेगाना कर्नाल, डुअल-स्ट्याक विश्लेषण रेस र कनेक्सन रेस।
- `examples/dns_resolve.rs`: विश्लेषण, ठेगाना कर्नाल र रेसको पूर्ण प्रदर्शन।

## प्रयोग र इन्टरफेस

तलको पूर्ण चलाउन-योग्य उदाहरण `examples/dns_resolve.rs` सँग मेल खान्छ:

```rust
//! एक द्वि-स्ट्याक डोमेन खोजी र प्राप्त ठेगानाहरूमा रेस सुरु गर्छ।
//!
//! कार्यक्रम निर्धारणत्मक मेमोरी पछाडिमा चल्छ: एक कार्य नेमसर्वरको भूमिका निभाउँछ, रिजोल्वरले सिमुलेटेड
//! नेटवर्क मार्फत वास्तविक डेटाग्राम भर्ती-पठाउ गर्छ, एक्जिक्युटेरले सिम्युलेटेड घडी अगाडि बढाउँछ। त्यसैले कुनै पनि
//! प्लेटफर्ममा प्रिन्ट गरिएका ठेगानाको क्रम एउटै हुन्छ।
//!
//! `--features tcp` चालू गर्दा, उदाहरणले [`hio_dns::connect_happy`] मार्फत खोजी
//! र जोड पनि गर्छ: यसले पहिले ट्रङ्क गरिएको UDP प्रतिक्रियालाई TCP मा पुन:प्रयास गर्छ, त्यसपछि उही जोड रेस प्रयोग गर्छ।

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

/// उदाहरण जोडको पोर्ट।
const PORT: u16 = 8080;
/// उदाहरण सर्वरले फर्काउने प्रत्येक प्रतिक्रियाको TTL।
const TTL: u32 = 60;

/// अनबाउन्डेड स्ट्रिमिङ सोकेट खोल्ने र लिने।
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// लूपब्याक टिम्पोरी पोर्टमा डेटाग्राम सोकेट बाइन्ड गर्ने।
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// प्रतिक्रिया फ्ल्याग शब्द बनाउने, विकल्पका रूपमा ट्रङ्क फ्ल्याग सेट गर्ने।
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` को प्रश्न पल्टाउने, र एक लूपब्याक ठेगाना उत्तरसहित।
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // खोजीको अन्त्यमा भएको EDNS0 OPT प्रतिक्रियामा पल्टाइँदैन।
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

/// `A` लाई `127.0.0.1`, `AAAA` लाई `::1`, लूप रद्द नभएसम्म।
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

## विश्लेषण इन्टरफेस

`Resolver::resolve` होस्ट सूची, TTL क्यास, विद्युत मर्ज, UDP खोजीको क्रममा मान लिन्छ, र विनंती प्रकारको ठेगाना सूची `AddrList` (`SmallVec<[IpAddr; 4]>`, सामान्य एक देखि चार ठेगानाहरूमा हीप प्रयोग हुँदैन) फर्काउँछ। डोमेन एकरूपमा लो-केसमा परिवर्तन गरी अन्त्य बिन्दु हटाइन्छ; IP लिटरलले प्रत्यक्ष रूपमा आफू फर्काउँछ।

`Resolver::resolve_one` उही होस्ट सूचीको सिङ्क एकल-ठेगाना प्रोब हो: नाम सामान्यीकृत छ र सूची प्रविष्टिले एकल विनंती परिवार ठेगाना मात्र म्याप गर्छ भने प्रत्यक्ष रूपमा `IpAddr` फर्काउँछ, future बनाउँदैन, एकल ठेगाना मात्र चाहिएको कल्याकर्ताका लागि उपयुक्त; बाकी अवस्थामा `None` फर्काउँछ, र `resolve` ले क्यास र नेटवर्क खोजी जारी राख्छ।

यसले `ResolveFuture` फर्काउँछ: एकल-ठेगाना होस्ट सूची मिल्दा नाम सामान्यीकरण उन्मूलन हुन्छ, एकल ठेगाना मात्र सङ्ग्रह गरी पहिलो पोलमा सङ्कलन र फर्काइन्छ, सूची खोजी र यो सङ्कलन दुवै कल्याकर्तामा इनलाइन गरिन्छ; क्यास वा बाकी होस्ट सूची मिल्दा पनि पहिलो पोलमै प्रत्यक्ष परिणाम दिइन्छ; वास्तवमा खोजी सुरु भए मात्र बोक्सिङ र स्थानान्तरण ओवरह्याड व्यक्त हुन्छ, र नेटवर्क अवस्था-यन्त्र trait object रूपमा बक्सेड हुन्छ, future प्रकारले अब यसको विशिष्ट प्रकार प्यारामिटर बोक्दैन।

`Resolver::resolve_auto` `tcp` फिचर सक्रिय हुँदा उपलब्ध हुन्छ। यसले पहिले उही UDP बाटो चल्छ, ट्रङ्क फ्ल्याग भेटेपछि स्वत: TCP खोजीमा परिवर्तन गर्छ र पूर्ण परिणामलाई उही क्यासमा लेख्छ; कर्नेलले अत्यधिक लम्बाइको डेटाग्रामलाई आफ्नै बफरमा काट्दा ट्रङ्क फ्ल्याग नभए पनि विश्लेषण नभएको प्रतिक्रिया, उही TCP बाटो चल्छ।

`connect_happy` ले पनि `Resolver::resolve_auto` मार्फत डुअल-स्ट्याक ठेगाना विश्लेषण गर्छ, त्यसैले कट्टो UDP प्रतिक्रिया पहिले नै TCP बाट पूरा हुन्छ, र त्यसपछि कनेक्सन रेसमा प्रवेश गर्छ।

`connect_happy_with` उही प्रक्रियाको सामान्य रूप हो: रिजल्भर, डोमेन नाम र पोर्टबाहेक, यसले `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` पनि स्वीकार गर्छ; जडान कसरी स्थापना गर्ने भन्ने कल गर्नेले निर्णय गर्छ र विजेता जडान यसको ठेगानासँगै फर्काइन्छ। `connect_happy` केवल `NetCore` प्रयोग गरेर TCP स्ट्रिम खोल्ने र आफ्नो नियन्त्रणमा लिने बिल्ट-इन `dial` हो।

`Resolver<D, C = SystemClock>` को घडी परिवर्तन गर्न मिल्छ। `Resolver::new` ले प्रणाली घडी र पूर्वनिर्धारित क्यास प्रयोग गर्छ; `Resolver::with_cache` ले अनुकूलित घडी भएको `Rc<DnsCache<C>>` स्वीकार गर्छ, जसले परीक्षण वा अवस्थित नतिजाहरू साझा गर्न सजिलो बनाउँछ; `core`, `cfg` र `cache` ले क्रमशः नेटवर्क कोर, कन्फिगरेसन र क्यास उधारो लिन्छन्।

## कूडेक इन्टरफेस

`QType` ले `A`, `AAAA` वा `TXT` सूचित गर्छ। `encode_query` कल्याकर्ताको 1232 बाइट एरेमा EDNS0 OPT सहित एउटा पुनर्चक्रणीय खोजी लेख्छ र लम्बाई फर्काउँछ; `decode_reply` ले कारोबार नम्बर, प्रतिक्रिया बिट र सङ्कुचित प्योइंटर सत्यापन गर्छ, ट्रङ्क फ्ल्याग, न्यूनतम TTL र ठेगाना रेकर्ड बाहिर राख्छ। `decode_txt_li` ले उही सन्देशको TXT रेकर्ड विश्लेषण गर्छ।

## सेटिंग इन्टरफेस

`DnsCfg` ले नाम सर्भर सूची, होस्ट तालिका, एकल समयसीमा र पुनःप्रयास चक्रहरू सञ्चित गर्छ। डिफ़ोल्ट समयसीमा 2 सेकेन्ड, पुनःप्रयास दुई चक्र। `with_host_map` ले `AddrList` मा रूपान्तरण हुने जुनसुकै मान स्वीकार गर्छ, `HashMap<String, Vec<IpAddr>>` र `parse_host_file` को नतिजा प्रत्यक्ष रूपमा पास गर्न सकिन्छ।

`parse_resolv_conf` र `parse_host_file` शुद्ध टेक्स्ट विश्लेषण फन्क्सन हुन्, फाइल सिस्टममा पहुँच गर्दैनन्। `load_system_cfg` ले प्लेटफर्म फाइलहरू पढेर सेटिंग भर्छ; फाइल नभएको अवस्थामा लूपब्याक सर्भर र खाली होस्ट सारणी कायम रहन्छ।

## क्यास इन्टरफेस

`DnsCache<C = SystemClock>` ले `QueryKey` लाई कुञ्जी बनाई ठेगाना सूचीहरू भण्डारण गर्छ। `new` ले प्रणाली घडी प्रयोग गर्छ, `with_clock` ले अनुकूलित घडी स्वीकार गर्छ; दुवैले कोर कन्टेक्स्टमा प्रवेश गरिसकेको बेला 1 Hz रिक्लेम हुक दर्ता गर्न `enable_reclaim` कल गर्छन्। हुकले `hio_exec::WeakReclaim` मार्फत कमजोर सन्दर्भ राख्छ, त्यसैले क्यासको आयु बढाउँदैन र `Drop` हुँदा दर्ता रद्द गरिन्छ। `insert` ले सेकेन्ड-स्तरको TTL अनुसार लेख्छ, `get` ले पढ्छ र LRU क्रम ताजा गर्छ, `evict_expired` ले म्याद सकिएका प्रविष्टिहरू तुरुन्तै हटाउँछ; `now_ns`, `len` र `is_empty` अवलोकनका लागि प्रयोग हुन्छन्।

## रेस इन्टरफेस

`interleave_addr_li` ले IPv6, IPv4 ले कर्नालमा लक्ष्य ठेगाना सूची बनाउँछ।

`race_resolve` ले दुई ठाउँ-ठागाना परिवार समानातरी रूपमा भङ्ग गर्छ। `A` पहिले पुग्दा `AAAA` ले 50 मिलिसेकेन्डको पछिआउने समय पाउँछ; `AAAA` पहिले पुग्दा `A` चलिरहन्छ, IPv4 रिजाक सूची राख्दै। `tcp` विशेषता सक्रिय गर्दा `race_resolve_auto` पनि उपलब्ध हुन्छ, जसले UDP कटौती हुँदा स्वतः TCP प्रश्नमा रिजाक गर्छ।

`race_connect` ले निर्दिष्ट अन्तरालमा कनेक्सन प्रयासहरू एउटामा एउटा सुरु गर्छ, र पहिलो सफल परिणाम फर्केपछि बाँकी कार्यहरू रद्द गर्छ।

`connect_happy_with` `tcp` फिचर सक्षम गर्दा उपलब्ध हुन्छ र रिजोलुसन, ठेगाना इन्टरलिभिङ तथा जडान दौडलाई एउटै कलमा समेट्छ; कल गर्नेले `dial` उपलब्ध गराउँछ र यसले विजेता जडान तथा पियर ठेगाना फर्काउँछ। `connect_happy` यसकै बिल्ट-इन TCP संस्करण हो, जसले सीधै `D::Sock` फर्काउँछ।

## प्रदर्शन मूल्यांकन विवरण

${ ./bench/detail.md }
