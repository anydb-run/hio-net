# hio_dns

hio का DNS प्रतिशोधन स्तर। यह एकल-कोर असिंक रनटाइम में डोमेन खोज पूरा करता है, और `getaddrinfo` जैसे सिंक ब्लॉकिंग कॉल को थ्रेड पूल में नहीं डालता। सॉकेट [hio_net](https://docs.rs/hio_net) से आते हैं, और प्रेषण-प्राप्ति ड्राइवर अनुबंध [hio_trait](https://docs.rs/hio_trait) से आते हैं।

क्वेरी पैकेट फिक्स्ड स्टैक बफ़र में लिखा जाता है, रिस्पॉन्स उसी पैकेट पर पार्स होता है; पार्स रिज़ल्ट TTL के अनुसार कोर-इंटरनल में कैश किए जाते हैं, समान नाम की कनक़्यूरेंट क्वेरी सिर्फ़ एक बार नेटवर्क पैकेट भेजती है। डुअल-स्टैक डोमेन RFC 8305 के अनुसार `A` और `AAAA` का समानांतर रिज़ॉल्व होता है, फिर इंटरलीव्ड एड्रेस लिस्ट से रेसिंग कनेक्शन स्थापित किया जाता है।

डिफ़ॉल्ट में केवल UDP चलता है। `tcp` फ़ीचर सक्षम करने पर `resolve_auto`、`connect_happy` और `connect_happy_with` जुड़ते हैं; ट्रंकटेड रिस्पॉन्स स्वतः TCP क्वेरी में परिवर्तित हो जाते हैं।

## प्रदर्शन मूल्यांकन

${ ./bench.md }

## कोर विशेषताएँ

- हेप-रहित संयोजन वाला एनकोडिंग-डेकोडिंग: `encode_query` प्रश्न को 1232-बाइट स्टैक ऐरे में लिखता है, और EDNS0 OPT रिकॉर्ड के साथ 1232-बाइट UDP लोड-मोहिका का प्रकाशन करता है; `decode_reply` स्थान पर प्रतिक्रिया पढ़ता है और OPT को छोड़ता है। संपीणन संकेतक केवल कठोर रूप से पीछे की ओर कूदने की अनुमति देता है, कूदों की संख्या, लक्ष्य सीमा और नाम की लंबाई — सभी सीमित हैं; दुर्भावनापूर्ण चक्रीय संकेतक `PointerLoop` या `MalformedPkt` लौटाएगा।
- कॉम्पैक्ट TTL कैश: फिक्स्ड कैप वाली डुअल-लिंक्ड LRU, स्लॉट फ्री लिस्ट से रियूज़ होते हैं, कैश सीमा के पार बढ़ता नहीं है। हर एंट्री में एब्सोल्यूट एक्सपायरी टाइमस्टैम्प रिकॉर्ड होता है, 1 Hz रिक्लेम हुक एक्सपायर्ड एंट्रीज़ साफ़ कर देता है।
- इन-फ्लाइट क्वेरी मर्जिंग: समान `(डोमेन, टाइप)` की कनक़्यूरेंट क्वेरी एक `Notify` शेयर करती हैं, केवल पहला कॉलर नेटवर्क एक्सेस करता है, बाकी कॉलर वेकअप के बाद उसी रिज़ल्ट को पढ़ते हैं। लीडर की कैंसलेशन पर भी टाइमआउट रिज़ल्ट पब्लिश होता है, बाद वाले कॉलर परमानेंटली हैंग नहीं होते।
- डुअल-स्टैक रेसिंग: साथ-साथ `AAAA` और `A` की खोज। `A` पहले सफल होने पर `AAAA` को 50-मिलीसेकंड का पीछे-पड़ने का समय मिलता है; `AAAA` पहले सफल होने पर `A` खोज जारी रखता है, क्योंकि सभी IPv6 प्रयास विफल होने के बाद केवल IPv4 सूची ही फ़ॉलबैक के रूप में उपलब्ध होती है। एक परिवार की विफलता या खाली होने पर दूसरा परिवार अपने स्वयं की खोज टाइमआउट तक इंतज़ार करता है, एकल-परिवार विफलता से पहले से न छूटेगा। कनेक्शन स्थापना में IPv6, IPv4 के वैकल्पिक क्रम में अनुक्रमण, 250-मिलीसेकंड अंतराल पर प्रयास आरंभ; एकमात्र प्रगति-में प्रयास विफल होने पर तुरंत अगले पते का प्रयास आरंभ, प्रथम सफल कनेक्शन सभी पराजित कार्यों को रद्द करेगा और उनके सॉकेट को पुनर्प्राप्त करेगा।
- UDP और TCP — दो पथ: सामान्य प्रतिक्रिया UDP से जाती है, नैम-सर्वर सॉकेट और प्राप्ति बफ़र सर्वर के अनुसार पुनः-उपयोगी होते हैं; `tcp` फ़ीचर सक्षम और ड्राइवर `TcpDriver` क्रियारूपित करने पर, ट्रंकेट चिह्न वाली प्रतिक्रिया स्वतः दो-बाइट लंबाई-पूर्वावली वाला TCP खोज में बदल जाती है।
- प्रणाली संकलन: `load_system_cfg` Unix पर `/etc/resolv.conf` और `/etc/hosts` पढ़ता है; Windows पर `%SystemRoot%\System32\drivers\etc\hosts` पढ़ता है, और सदैव `localhost` का लूपबैक पता जोड़ता है। फ़ाइल अनुपस्थित होने पर `127.0.0.1:53` और खाली होस्ट-सूची पर फ़ॉलबैक, सैंडबॉक्स और Miri पर्यावरण में व्यवहार एकरूप रहता है।

## फ़ाइल व्यवस्था

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` और कॉम्प्रेस्ड पॉइंटर प्रोटेक्शन।
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` और `load_system_cfg`।
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU स्लॉट टेबल और इन-फ्लाइट क्वेरी मर्जिंग।
- `src/resolver/`: `Resolver`, होस्ट-सूची, कैश, UDP खोज और TCP फ़ॉलबैक का प्रबंधन; `mod.rs` साझा स्थिति और एकल खोज प्रवेश-द्वार, `future.rs` तत्पर या लंबित प्रतिफल प्रकार, `udp.rs` और `tcp.rs` क्रमशः दोनों संचार पथ।
- `src/eyeball.rs`: एड्रेस इंटरलीविंग, डुअल-स्टैक रिज़ॉल्व रेसिंग और कनेक्ट रेसिंग।
- `examples/dns_resolve.rs`: रिज़ॉलविंग, एड्रेस इंटरलीविंग और रेसिंग का पूर्ण डेमो।

## प्रयोग और इंटरफ़ेस

नीचे दिया गया पूर्ण रननेबल उदाहरण `examples/dns_resolve.rs` के संगत है:

```rust
//! एक डुअल-स्टैक डोमेन का प्रतिशोधन करके प्राप्त पते पर रेसिंग प्रारंभ करें।
//!
//! प्रोग्राम निश्चितिकृत मेमोरी बैकएंड पर चलता है: एक टास्क नैम-सर्वर का चरित्र निभाता है, प्रतिशोधक संचालित
//! नेटवर्क के माध्यम से वास्तविक डेटाग्राम का संचार करता है, निष्पादक संचालित घड़ी को अग्रसर करता है। अतः छापे गए पतों का क्रम किसी भी
//! मंच पर समान रहता है।
//!
//! `--features tcp` सक्षम करने पर, उदाहरण [`hio_dns::connect_happy`] से प्रतिशोधन
//! और कनेक्शन भी करेगा: यह पहले TCP से ट्रंक्ड UDP उत्तर का पुनःप्रयास करेगा, फिर समान कनेक्शन-रेसिंग लागू करेगा।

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

/// उदाहरण कनेक्शन का पोर्ट।
const PORT: u16 = 8080;
/// उदाहरण सर्वर द्वारा प्रत्येक उत्तर का TTL।
const TTL: u32 = 60;

/// एक अनबाइंड स्ट्रीमिंग सॉकेट खोलना और उसकी शक्ति संभालना।
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// लूपबैक अस्थायी पोर्ट पर एक डेटाग्राम सॉकेट बाइंड करना।
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// उत्तर चिह्न-अक्षर का निर्माण, वैकल्पिक रूप से ट्रंकेट चिह्न सेट करना।
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` के प्रश्न का प्रतिध्वनि, एक लूपबैक पता उत्तर के साथ।
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // खोज के अंत में EDNS0 OPT उत्तर में प्रतिध्वनित नहीं होगा।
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

/// `A` का उत्तर `127.0.0.1`, `AAAA` का उत्तर `::1`, चक्र त्याजित होने तक।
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

## रिज़ॉलविंग इंटरफ़ेस

`Resolver::resolve` होस्ट-सूची, TTL कैश, प्रगति-में मर्ज, UDP खोज के क्रम से मूल्य प्राप्त करता है, अनुरोध-प्रकार के पता सूची `AddrList` (`SmallVec<[IpAddr; 4]>`, सामान्य एक से चार पते हेप नहीं लेते) लौटाता है। डोमेन-नाम स्वतः छोटे अक्षरों में परिवर्तित और अंत में बिंदु हटाया जाता है; IP लिटरल स्वयं को लौटाता है।

`Resolver::resolve_one` समान होस्ट-सूची का सिंक एकल-पता प्रोब है: नाम प्रमाणीकृत हो चुका है और सूची-अंतःस्थापन केवल एक अनुरोध-परिवार पते को मानचित्रित करता है तो सीधे `IpAddr` लौटाता है, भविष्य-संभावना नहीं बनाता, एकमात्र पता आवश्यकता वाले प्रवाहक के लिए उपयुक्त; अन्य स्थितियों में `None` लौटाता है, `resolve` कैश और नेटवर्क खोज जारी रखेगा।

यह `ResolveFuture` लौटाता है: एकल-पता होस्ट-सूची मेल होने पर नाम-प्रमाणीकरण छोड़ा जाता है, केवल एकल पता संचित किया जाता है और प्रथम पोलिंग पर प्रतिफल रचता है, सूची-दर्शन और यह संचयीकरण प्रवाहक में इनलाइन होता है; कैश या अन्य होस्ट-सूची मेल भी प्रथम पोलिंग पर सीधे परिणाम देते हैं; केवल वास्तविक खोज प्रारंभ होने पर बॉक्सिंग और संचार व्यय होता है, और नेटवर्क स्थिति-यंत्र त्रेजक वस्तु के रूप में बॉक्स्ड होता है, भविष्य प्रकार अब इसके विशिष्ट प्रकार-पैरामीटर नहीं वहन करता।

`Resolver::resolve_auto` `tcp` फ़ीचर सक्षम होने पर उपलब्ध है। यह पहले उसी UDP पथ से जाता है, ट्रंकेट चिह्न प्राप्त होने पर स्वतः TCP खोज में बदलता है, और पूर्ण परिणाम उसी कैश में लिखता है; कर्नेल द्वारा अत्यधिक आकार वाले डेटाग्राम को स्वयं के बफ़र तक कटाई गई, जिससे ट्रंकेट चिह्न न हो पर विश्लेषण असंभव उत्तर, भी TCP में बदल जाता है।

`connect_happy` भी `Resolver::resolve_auto` के माध्यम से डुअल-स्टैक एड्रेस रिज़ॉल्व करता है, इसलिए ट्रंकड UDP रिस्पॉन्स पहले TCP से पूरा होता है, फिर कनेक्ट रेसिंग में प्रवेश करता है।

`connect_happy_with` उसी प्रक्रिया का जनरल रूप है: रिज़ॉल्वर, डोमेन नाम और पोर्ट के अतिरिक्त, यह `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` भी स्वीकार करता है—कनेक्शन कैसे बनाना है, यह कॉलर निर्धारित करता है; विजेता अपना पता सहित लौटाया जाता है। `connect_happy` बस `NetCore` का उपयोग कर TCP स्ट्रीम खोलने और उसे हँडल करने वाला बिल्ट-इन `dial` है।

`Resolver<D, C = SystemClock>` का क्लॉक बदला जा सकता है। `Resolver::new` सिस्टम क्लॉक और डिफ़ॉल्ट कैश उपयोग करता है; `Resolver::with_cache` कस्टम क्लॉक वाला `Rc<DnsCache<C>>` स्वीकार करता है, जो टेस्टिंग या मौजूदा परिणाम साझा करने में सुविधाजनक है; `core`、`cfg` और `cache` क्रमशः नेटवर्क कोर, कॉन्फ़िगरेशन और कैश को लोन करते हैं।

## एनकोडिंग/डिकोडिंग इंटरफ़ेस

`QType` `A`, `AAAA` या `TXT` को निरूपित करता है। `encode_query` प्रवाहक के 1232-बाइट ऐरे में EDNS0 OPT वाली पुनरावृत्ति खोज लिखता है और लंबाई लौटाता है; `decode_reply` लेन-देन-संख्या, उत्तर-चिह्न और संपीणन संकेतक की सत्यापना करता है, ट्रंकेट चिह्न, न्यूनतम TTL और पता रिकॉर्ड निकालता है। `decode_txt_li` उसी संदेश के TXT रिकॉर्ड का विश्लेषण करता है।

## कॉन्फ़िग इंटरफ़ेस

`DnsCfg` नाम सर्वर सूची, होस्ट टेबल, एकल टाइमआउट और पुनःप्रयास चक्रों को संग्रहित करता है। डिफ़ॉल्ट टाइमआउट 2 सेकंड है, पुनःप्रयास दो चक्रों में। `with_host_map` किसी भी मान को स्वीकार करता है जिसे `AddrList` में परिवर्तित किया जा सके; `HashMap<String, Vec<IpAddr>>` और `parse_host_file` के परिणाम सीधे पास किए जा सकते हैं।

`parse_resolv_conf` और `parse_host_file` शुद्ध टेक्स्ट पार्सिंग फ़ंक्शन हैं, फाइल-सिस्टम एक्सेस नहीं करते। `load_system_cfg` प्लेटफ़ॉर्म फाइलें पढ़कर कॉन्फ़िग भरता है; फाइल न होने पर लूपबैक सर्वर और खाली होस्ट टेबल बनाए रखता है।

## कैश इंटरफ़ेस

`DnsCache<C = SystemClock>` `QueryKey` को की बनाकर पते की सूचियाँ संग्रहीत करता है। `new` सिस्टम क्लॉक उपयोग करता है, `with_clock` कस्टम क्लॉक स्वीकार करता है; दोनों कोर कॉन्टेक्स्ट में पहले से प्रवेश कर चुके होने पर `enable_reclaim` कॉल कर 1 Hz रीक्लेम हुक पंजीकृत करते हैं। हुक `hio_exec::WeakReclaim` के माध्यम से वीक रेफ़रेंस धारण करता है, जो कैश की आयु नहीं बढ़ाता, `Drop` पर निष्क्रिय कर दिया जाता है। `insert` सेकंड-स्तरीय TTL के अनुसार लिखता है, `get` पढ़ता है और LRU क्रम फ़्रेश करता है, `evict_expired` अनुप्राप्त एंट्री तुरंत हटा देता है; `now_ns`、`len` और `is_empty` अवलोकन हेतु हैं।

## रेसिंग इंटरफ़ेस

`interleave_addr_li` IPv6, IPv4 के बारी-बारी क्रम में टारगेट एड्रेस लिस्ट बनाता है।

`race_resolve` दोनों पता-परिवारों का समांतर रूप से विश्लेषण करता है। यदि `A` पहले उपलब्ध होता है तो `AAAA` को 50 मिलीसेकंड का अनुसरण समय प्राप्त होता है; यदि `AAAA` पहले उपलब्ध होता है तो `A` चलता रहता है, IPv4 फ़ॉलबैक सूची संचित रहती है। `tcp` फ़ीचर सक्षम करने पर `race_resolve_auto` भी उपलब्ध होता है, जो UDP ट्रंकेशन पर स्वतः TCP क्वेरी में फ़ॉलबैक करता है।

`race_connect` दिए गए अंतराल में एक-एक करके कनेक्शन ट्राय शुरू करता है, पहला सफल रिज़ल्ट वापस होने पर बाकी टास्क कैंसिल कर देता है।

`connect_happy_with` तब उपलब्ध है जब `tcp` फ़ीचर सक्षम हो; यह रिज़ॉल्यूशन, पते की इंटरलिविंग और कनेक्शन रेसिंग को एक ही कॉल में संयोजित करता है, `dial` कॉलर प्रदान करता है, विजेता कनेक्शन पीयर पते सहित लौटाया जाता है। `connect_happy` इसका बिल्ट-इन TCP संस्करण है, जो सीधे `D::Sock` लौटाता है।

## प्रदर्शन मूल्यांकन विवरण

${ ./bench/detail.md }
