# hio_dns

hio ची DNS रिझोल्यूशन तंगाली. ही एक-कोर असिंक रनटाइममध्ये डोमेन चौकशी पूर्ण करते आणि `getaddrinfo` सारख्या सिंक ब्लॉकिंग कॉल आता थ्रेड पूलमध्ये टाकले जात नाहीत. साकेट्स [hio_net](https://docs.rs/hio_net) मधून येतात; आय/ओ ड्रायव्हर करार [hio_trait](https://docs.rs/hio_trait) मधून येतो.

क्वेरी मेसेज एका स्थिर स्टाक बफरमध्ये लिहिला जातो, रिस्पॉन्स मूळ मेसेजवरच पार्स केला जातो; संकलित निकाल TTL प्रमाणे न्यूक्लिअसमध्ये कॅश केले जातात, समान नावाच्या एकाच वेळी असलेल्या क्वेरी फक्त एकदा नेटवर्क मेसेज पाठवतात. डुअल-स्टॅक डोमेननेम RFC 8305 नुसार `A` व `AAAA` एकाच वेळी संकलित करून, नंतर इंटरलीव्हड पत्ता यादीने कनेक्शन रेस करतात.

मुळात फक्त UDP वापरले जाते. `tcp` फीचर सुरू केल्यावर `resolve_auto`, `connect_happy` आणि `connect_happy_with` जोडले जातात; छिन्न उत्तरे आपोआप TCP क्वेरीत रूपांतर होतात.

## कार्यक्षमता मूल्याङ्कन

${ ./bench.md }

## मुख्य वैशिष्ट्ये

- हीपशिंजी एसेम्बलरी एन्कोडिंग/डिकोडिंग: `encode_query` प्रश्न 1232-बाइट स्टॅक एरेमध्ये लिहितो आणि EDNS0 OPT रेकॉर्डसह 1232-बाइट UDP पेलोड घोषित करतो; `decode_reply` प्रतिसाद त्याच जागी वाचून OPT वगळतो. कॉम्प्रेशन पॉइंटर्स केवळ कठोर मागील उडींना परवानगी देतात—उडींची संख्या, लक्ष्याची सीमा आणि नावाची लांबी या सर्वकडे वरीलमर्यादा लागू होतात; दुर्भावनावाल्या लूप पॉइंटर्सकडे `PointerLoop` किंवा `MalformedPkt` मिळते.
- संघटित TTL कॅश: स्थिर मर्यादेच्या डबल-लिंक LRU, स्लॉट्स रिक्त लिस्टमधून पुन्हा वापरले जातात, कॅश मर्यादेला पोहोचल्यावर आणखी वाढत नाही. प्रत्येक प्रविष्टीत निरपेक्ष इस्पिरेशन वेळ नोंदवली जाते, 1 Hz रिक्लेशन हुक उद्गाळलेल्या प्रविष्टी कडवतो.
- चालू क्वेरी जुळवणी: सारखी `(डोमेननेम, प्रकार)` एकाच वेळी असलेल्या क्वेरीं एकाच `Notify` वापरतात, फक्त पहिला कॉलर नेटवर्ककडे जातो, उरलेले कॉलर्स जागृत झाल्यावर त्याच निकाल वाचतात. नेतृत्व रद्द झाल्यासही टाइमआउट निकाल प्रकाशित केला जातो, नंतर आलेले कायमचे अडत नाहीत.
- ड्युअल-स्टॅक रेसिंग: `AAAA` आणि `A` एकाच वेळी चौकशी. `A` आधी यशस्वी झाला तर `AAAA` ला 50 मिलीसेकंदचा पाठपुरावा वेळ मिळतो; `AAAA` आधी यशस्वी झाला तर `A` चौकशी सुरू ठेवतो, कारण सर्व IPv6 प्रयत्न अपयशी झाल्यानंतर फक्त IPv4 यादीच पर्यायी आहे. एक फॅमिली अपयशी किंवा रिकामी असल्यास दुसरी फॅमिली स्वतःच्या चौकशी टाइमआउटपर्यंत वाटते—एक फॅमिलीच्या अपयशावर लवकर हार मानत नाही. कनेक्शन स्थापनेत IPv6, IPv4 पर्यायी क्रमाने मांडणी करून 250 मिलीसेकंद अंतराने प्रयत्न सुरू करते; एकमेव इन-फ्लाइट प्रयत्न अपयशी झाला तर लगेच पुढील पत्ता सुरू करतो; पहिला यशस्वी कनेक्शन सर्व पराभवित कार्य रद्द करून त्यांचे साकेट्स पुनर्प्राप्ती करतो.
- UDP आणि TCP या दोन मार्गांचा: सामान्य प्रतिसाद UDP वर जातात; नेमसर्व्हर साकेट आणि प्राप्त बफर सर्व्हरनुसार पुनर्वापरले जातात; `tcp` फीचर चालू असताना आणि ड्रायव्हर `TcpDriver` अंशिकृत असताना, ट्रंकेट फ्लॅग असलेले प्रतिसाद आपोआप दोन-बाइट लांबी-प्रीफिक्स असलेल्या TCP चौकशीत बदलले जातात.
- सिस्टम कॉन्फिगरेशन: `load_system_cfg` Unix वर `/etc/resolv.conf` आणि `/etc/hosts` वाचतो; Windows वर `%SystemRoot%\System32\drivers\etc\hosts` वाचतो आणि नेहमी `localhost` चा लूपबॅक पत्ता जोडतो. फाइल नसेल तर `127.0.0.1:53` आणि रिकामी होस्ट टेबलकडे परततो; सँडबॉक्स आणि Miri परिस्थितीत वागणूक सारखीच राहते.

## फाइल लेआउट

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` व कॉम्प्रेस्ड पॉइंटर सुरक्षा.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` व `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU स्लॉट टेबल व चालू क्वेरी जुळवणी.
- `src/resolver/`: `Resolver` होस्ट टेबल, कॅश, UDP चौकशी आणि TCP फॉलबॅक जबाबदार आहे; `mod.rs` सामूहिक स्थिती आणि एकमेव चौकशी प्रवेशबिंदू; `future.rs` रेडी किंवा प्रलंबित परत प्रकार; `udp.rs` आणि `tcp.rs` अनुक्रमे दोन ट्रान्सपॉर्ट मार्ग.
- `src/eyeball.rs`: पत्ते इंटरलीव्हिंग, डुअल-स्टॅक संकलन रेस व कनेक्शन रेस.
- `examples/dns_resolve.rs`: संकलन, पत्ते इंटरलीव्हिंग व रेसचा संपूर्ण डेमो.

## वापर आणि इंटरफेस

खालील संपूर्ण चालू केल्या जाणारे उदाहरण `examples/dns_resolve.rs` शी संबंधित आहे:

```rust
//! एक ड्युअल-स्टॅक डोमेन रिझोल्व्ह करून मिळालेल्या पत्त्यांवर रेसिंग सुरू करते.
//!
//! प्रोग्राम निश्चित मेमोरी बॅकएंडवर चालते: एक टास्क नेमसर्व्हर सादर करतो, रिझॉल्वर सिम्युलेटेड
//! नेटवर्कद्वारे खऱ्या डेटाग्रॅम पाठवते/वाचते, एक्झिक्युटर सिम्युलेटेड क्लॉक पुढे वाढवतो. त्यामुळे छापलेल्या पत्त्यांचा क्रम कोणत्याही
//! प्लॅटफॉर्मवर सारखाच असतो.
//!
//! `--features tcp` चालू केल्यास, उदाहरण [`hio_dns::connect_happy`] द्वारे रिझोल्व्ह
//! आणि कनेक्ट करते: ते आधी TCP मध्ये ट्रंकटेड UDP उत्तरे पुन्हा ट्राय करून, मग त्याच कनेक्शन रेसिंग वापरतो.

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

/// उदाहरणातील कनेक्शनचा पोर्ट.
const PORT: u16 = 8080;
/// उदाहरणातील सर्व्हर-साइड प्रत्येक उत्तराचा TTL.
const TTL: u32 = 60;

/// बांधलेले नसलेले एक स्‍ट्रीमिंग साकेट उघडा आणि त्यावर नियंत्रण घ्या.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// लूपबॅक तात्पुरत्या पोर्टवर एक डेटाग्रॅम साकेट बांधा.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// उत्तर फ्लॅग शब्द तयार करा, ऐच्छिकरित्या ट्रंकेट फ्लॅग सेट करा.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` चा प्रश्न इको करून एक लूपबॅक पत्ता-उत्तर जोडा.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // चौकशीच्या शेवटीचा EDNS0 OPT उत्तरात इको होत नाही.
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

/// `A` ला `127.0.0.1`, `AAAA` ला `::1` उत्तर देत राहा, जोपर्यंत लूप टाकला जात नाही.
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

## संकलन इंटर्फेस

`Resolver::resolve` होस्ट टेबल, TTL कॅश, इन-फ्लाइट कॉलेसिंग, UDP चौकशी या क्रमाने मूल्य घेतो आणि विनंतीत प्रकाराची पत्ता यादी `AddrList` (`SmallVec<[IpAddr; 4]>`, सामान्य 1–4 पत्ते हीपवर जात नाहीत) परतवतो. डोमेन एकसमान लहान अक्षरांत रूपांतरित करून शेवटचा पॉइंट काढला जातो; IP लिटरलस् थेट स्वतः परतवतात.

`Resolver::resolve_one` ही त्याच होस्ट टेबलची सिंक सिंगल-पत्ता प्रोब आहे: नाव आधीच नॉर्मलाइझ्ड असून आणि एंट्री फक्त एक रिक्वेस्टेड-फॅमिली पत्ता मॅप करत असल्यास थेट `IpAddr` परतवतो, फ्यूचर बनवत नाही—फक्त एक पत्ता हवा इतके कॉलर्ससाठी योग्य; बाकीच्या स्थितींमध्ये `None` परतवतो, `resolve` कॅश आणि नेटवर्क तपासणे सुरू ठेवतो.

ते `ResolveFuture` परतवते: सिंगल-पत्ता होस्ट टेबल हिटमध्ये नाव नॉर्मलाइझेशन वगळले जाते, फक्त एक पत्ता साठवून पहिल्या पॉलमध्ये समायोजित करून परतवले जाते; टेबल लूकअप आणि ही समायोजन दोन्ही कॉलरमध्ये इनलाइन होतात. कॅश किंवा इतर होस्ट टेबल हिटही पहिल्या पॉलमध्ये थेट निकाल देते; खरोखर चौकशी सुरू केली तेव्हाच बॉक्सिंग आणि ट्रान्समिशन ओवरहेड पडतो, आणि नेटवर्क स्टेट मशीन त्रैट ऑबजेक्ट म्हणून बॉक्स केली जाते, त्यामुळे फ्यूचर प्रकाराची त्याची कनक्रिट टायप पॅरामीटर आणखी वाहत नाही.

`Resolver::resolve_auto` `tcp` फीचर चालू असताना उपलब्ध आहे. ते आधी त्याच UDP मार्गाने जाते, ट्रंकेट फ्लॅग मिळाल्यावर आपोआप TCP चौकशीत बदलते आणि संपूर्ण निकाल त्याच कॅशमध्ये लिहितो; कर्नलने ओव्हरसाइझ डेटाग्रॅम स्वतःच्या बफरमध्ये ट्रंकेट केले असून ट्रंकेट फ्लॅग नसले तरीही पार्स होऊ न शकणाऱ्या प्रतिसादांनाही TCP मध्ये बदलले जाते.

`connect_happy` सुद्धा `Resolver::resolve_auto` मधून डुअल-स्टॅक पत्ते संकलित करतो, त्यामुळे ट्रंकेट UDP रिस्पॉन्स आधी TCP पाठ नेतो, नंतर कनेक्शन रेसमध्ये प्रवेश करतो.

`connect_happy_with` हे त्याच प्रक्रियेचा सामान्य (generic) रूप आहे: रिझॉल्वर, डोमेन आणि पोर्टांशिवाय `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` देखील स्वीकारते; जोडणी कशी साधायची याचा निर्णय कॉलरकडे असतो, आणि विजेत्यासोबत त्याचा पत्ताही परत दिला जातो. `connect_happy` फक्त `NetCore` वापरून TCP प्रवाह उघडून नियंत्रण घेणारा inbuilt `dial` आहे.

`Resolver<D, C = SystemClock>` मधील घड्याल बदलता येते. `Resolver::new` सिस्टेम क्लॉक आणि डिफॉल्ट कॅश वापरते; `Resolver::with_cache` कस्टम क्लॉकसोबतच्या `Rc<DnsCache<C>>` ला स्वीकारते, ज्यामुळे टेस्टिंग किंवा आधीच्या निकालांचा सामूहिक वापर सोपा होतो; `core`, `cfg` आणि `cache` हे अनुक्रमे नेटवर्क कोअर, कॉन्फिगरेशन आणि कॅशचा उभारी (borrow) घेतात.

## एनकोडिंग-डीकोडिंग इंटर्फेस

`QType` हे `A`, `AAAA` किंवा `TXT` दर्शवते. `encode_query` कॉलरच्या 1232-बाइट एरेमध्ये EDNS0 OPT असलेली एक रिक्व्ह्युसिव्ह चौकशी लिहून लांबी परतवतो; `decode_reply` ट्रान्झक्शन आयडी, रिस्पॉन्स बिट्स आणि कॉम्प्रेशन पॉइंटर्स तपासून ट्रंकेट फ्लॅग, किमान TTL आणि पत्ता रेकॉर्ड्स काढतो. `decode_txt_li` त्याच पाकिटातील TXT रेकॉर्ड्स पार्स करतो.

## कॉन्फिगरेशन इंटर्फेस

`DnsCfg` नाम सर्व्हर यादी, होस्ट टेबल, एकदागी टाईमआउट आणि पुनर्प्रयास फेरा साठवते. डिफॉल्ट टाईमआउट 2 सेकंद, पुनर्प्रयास दोन फेरा. `with_host_map` हे `AddrList` मध्ये रूपांतरित होण्यास सक्षम असलेली कोणतीही किंमत स्वीकारते; `HashMap<String, Vec<IpAddr>>` आणि `parse_host_file` चे निकाल दोन्ही थेट पडवता येतात.

`parse_resolv_conf` व `parse_host_file` शुद्ध टेक्स्ट पार्सिंग फंक्शन्स आहेत, फाइल सिस्टमकडे जात नाहीत. `load_system_cfg` प्लॅटफॉर्म फाइल्स वाचून कॉन्फिगेशन भरतो; फाइल नसल्यास लूपबॅक सर्व्हर व रिकामी होस्ट टेबल राखून ठेवतो.

## कॅश इंटर्फेस

`DnsCache<C = SystemClock>` हे `QueryKey` ला की म्हणून पत्त्यांच्या याद्यांचे साठवणुका करते. `new` सिस्टेम क्लॉक वापरते, `with_clock` कस्टम क्लॉक स्वीकारते; दोन्ही कोअर कॉन्टेक्स्टमध्ये आधीच असताना `enable_reclaim` कॉल करून 1 Hz रिक्लेम हुक नोंदवतात. हुक `hio_exec::WeakReclaim` द्वारे दुर्बल संदर्भ (weak reference) धरतो, कॅशचे आयुष्य वाढवत नाही, `Drop` असताना नोंद रद्द होते. `insert` सेकंद-नियतीच्या TTL नुसार लिहिते, `get` वाचून LRU क्रम تازه करते, `evict_expired` त्वरित अप्रासंगिक प्रविष्ट्या काढून टाकते; `now_ns`, `len` आणि `is_empty` निरीक्षणसाठी वापरतात.

## रेस इंटर्फेस

`interleave_addr_li` IPv6, IPv4 विरोधाभासक्रमाने टार्गेट पत्ता यादी तयार करते.

`race_resolve` समांतरपणे दोन पत्ता प्रकारांचे निश्चयन करते. `A` आधी आल्यास `AAAA` ला 50 मिलीसेकंदचा वाटपणारा वेळ मिळतो; `AAAA` आधी आल्यास `A` चालू ठेवला जातो, IPv4 बॅकफॉल यादी जपली जाते. `tcp` फीचर सुरू केल्यास `race_resolve_auto` देखील उपलब्ध असतो, जो UDP ट्रंकेट झाल्यास स्वयंचलितपणे TCP क्वेरीकडे परततो.

`race_connect` दिलेल्या अंतराने एक-एक करून कनेक्शन प्रयत्न सुरू करतो, पहिला यशस्वी निकाल परत आल्यावर उरलेले टास्क रद्द करतो.

`connect_happy_with` `tcp` फीचर सुरू असताना उपलब्ध असते; रिझोल्व्हिंग, पत्ता-अदलाबदल आणि जोडणी-स्पर्धा ही तिन्ही एका कॉलमध्ये एकीकृत करते, `dial` कॉलरकडून दिला जातो आणि विजयी जोडणी व प्रतिद्वंद्वीचा पत्ता परत दिला जातो. `connect_happy` हे त्याचे inbuilt TCP आवृत्ती असून थेट `D::Sock` परत करते.

## कार्यक्षमता मूल्याङ्कन तपशील

${ ./bench/detail.md }
