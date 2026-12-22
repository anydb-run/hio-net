# hio_net

hio नेटवर्क स्ट्याकको साझा आधार। यसले विभिन्न ट्रान्सफर बेकएन्डहरूले साझा गर्ने भागहरू एउटै तहमा राख्छ: पते लिटरलहरूको इन-प्लेस पार्सिङ, कोर-अनुसार लैजिली रूपमा सिर्जना हुने बफर पूल, सकेट विकल्प बिल्डर, र अहिलेसम्म कुनै कोरले लिइएको नभएको लिनेर सकेट ह्यान्डलहरू।

इन्टरफेस एउटै न्युक्लियर इभेन्ट लुपको परिक्रमा डिजाइन गरिएको छ। `NetCore<D>` ले एउटा ड्राइभर र एउटा बफर पूल राख्छ, `Unbound<D>` ले कन्फिग्युर्ड भए पनि रेजिस्टर्ड नभएको सकेटलाई जनाउँछ, `ToSockAddr` ले सङ्ख्यात्मक ठेगाना मात्र पार्स गर्छ, डमेन नेम खोज गर्दैन।

## प्रदर्शन मूल्यांकन

${ ./bench.md }

## मुख्य विशेषताहरू

- शून्य असाइनमेन्ट ठेगाना पार्सिङ: `ToSockAddr` को `to_sock_addr` र `first_sock_addr` ले टेक्स्टलाई ठाउमा `SocketAddr` मा पार्स गर्छन्, डमेन रिजालुसन गर्दैनन्। `SingleAddrIter` ले नतिजा स्ट्याकमा `Option<SocketAddr>` मा सङ्चय गर्छ, `size_hint`, `count` र `ExactSizeIterator::len` सबै यही एउटा फील्डबाट निकालिन्छन्। कार्यान्वयन गरिएका: `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` र `&T`; गलत टेक्स्टले `NetError::InvalidAddr` फर्काउँछ, खाली स्रोतले `NetError::EmptyAddr` फर्काउँछ।
- लेजलरी बफर पूल: `NetBufPool<D>` ले दुई `OnceCell` प्रयोग गरेर ड्राइभर-हेस्टेड पूल र सेल्युलर आरेना पूललाई छुट्टाछुट्टै सङ्चय गर्छ। `NetBufPool::new` र `NetCore::new` ले खाली स्लटहरू मात्र बनाउँछन्, बफर असाइन गर्दैनन्; `driver_pool` पहिलो पटक कल गर्दा मात्र `NetDriver::buf_pool_new` मा अनुरोध गर्छ, असफलता क्यास हुँदैन, अर्को कलमा पुनः प्रयास गर्छ; `local_pool` पहिलो पटक कल गर्दा मात्र `BufPool::with_cfg` ले पूल बनाउँछ। `alloc(size)` ले `size` समावेश गर्न सक्ने न्युनतम `SizeClass` छान्छ, `alloc_class(class)` ले निर्दिष्ट साइज क्लास सिधै लिन्छ।
- 1 Hz रिक्लेम हुक: स्थानीय पूल सिर्जना हुँदा यदि पहिल्यै `hio_exec::CoreContext` मा प्रवेश गरिसकेको छ भने, `hio_exec::try_register_reclaim` मार्फत `ReclaimHook` को रूपमा दर्ता हुन्छ, एग्जिक्युटेरको प्रतिसेकेन्ड रिक्लेम टिक पछि `on_reclaim` को आह्वान गरी खाली एरिया रिहा गर्छ। `is_reclaim_registered` ले दर्ता नतिजा रिपोर्ट गर्छ; संदर्भमा प्रवेश नगर्दा पूल दर्ता नभएको रहन्छ, स्टार्टअप लुप भन्दा पहिले पूल सिर्जना गर्न सकिन्छ। `trim_idle_rss(now_ns)` ले पूल पहिल्यै अवस्थित छ भने सोही रिक्लेम प्रक्रियालाई हातेरुपमा ट्रिगर गर्छ, सिर्जना नभएको पूल यसबाट सिर्जना हुँदैन; `NetBufPool` विनाश हुँदा हुक दर्ता हटाउँछ।
- लिनेर सकेट हैndl: `Unbound<D>` ले `NetDriver::UnboundSock` लाई लपेट्छ, मान-अनुसार क्रोस-थ्रेड सर्छ; `adopt` ले हैndl खपत गर्छ र टार्गेट कोरमा `NetDriver::sock_adopt` को आह्वान गर्छ, त्यसैले एउटै डिस्क्रिप्टर दुईपटक दर्ता गर्न सकिँदैन। `OwnedSock<D>` दर्ता भएको हैndlको स्वामी हो, हैndl लाई `ManuallyDrop` मा राख्छ, विनाश गर्दा सिङक रूपमा रिहा गर्छ, `close` र `into_parts` ले हैndl लाई मान-अनुसार ड्राइभको सम्पत्ति कॉलब्याक वा अर्को लेपमा हस्तान्तरण गर्छन्। `SockOpt` `SockCfg` को कॉपियाबल बिल्डर हो, `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` र `with_v6_only` प्रदान गर्छ; यीमध्ये दुई ब्याच सेटिङ विधिहरूले सिधै `SockCfg` को रूपमा उपयोग गर्छन्। `NetCore<D>` ले दुई `Rc` बाट ड्राइभ र पूल साझा गर्छ, `clone` ले मात्र रेफरन्स गणना बढाउँछ।
- कम कप्लिङ र थ्रेड सिङकरनेसनको अभाव: crate ले `thiserror` बाहेक `hio_trait`, `hio_buf` र `hio_exec` मा मात्र निर्भरता राख्छ, `hio_sync`, `hio_dns` वा प्रोटोकोल crate मा निर्भरता राख्दैन। `NetBufPool` ले `PhantomData<*mut ()>` द्वारा `!Send + !Sync` कायम राख्छ, `NetCore<D>` ले यसमा रहेको `Rc<NetBufPool<D>>` मार्फत सोही बन्धन उत्तराधिकारी गर्छ; क्रोस-थ्रेडमा मात्र `Unbound<D>` को स्वामित्व सर्छ। पूल भित्रको अवस्था `Rc`, `Cell` र `RefCell` ले व्यवस्थित गर्छ, एटमिक निर्देशन र लक छैन।

## फाइल चरा

- `src/lib.rs`: मोड्युल घोषणा, crate-स्तरका फुटनोट, समग्र lint कन्स्ट्रेन्ट र crate मूल रि-एक्सपोर्ट।
- `src/error.rs`: `NetError` को असफल शाखा, `Result<T>` एलिय्यास र `std::io::Error` मा रूपान्तरण।
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` र सम्पूर्ण ठेगाना स्रोत कार्यान्वयन।
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` र `DEFAULT_DRIVER_BUF_LEN`।
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` र `NetCore<D>`।
- `src/split.rs`: `SockDropGuard<D>`, सामान्य `ReuniteError<R, W>`, र `forward_half!`, `split_io!` दुईवटा माक्रो; TCP र UDS को लगानी/स्वामित्व आधा भाग र पढ्न-लिख्न trait कार्यान्वयन तिनीहरूबाट पुन:प्रयोग हुन्छ।
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` र `DEFAULT_BACKLOG`, TCP र UDS सूचक साझा। क्रमबद्ध लुप ले मात्र स्वीकृति असफल हुँदा अन्त्य गर्छ, प्रसेसर असफलताले आफ्नै कनेक्सनलाई मात्र प्रभाव पार्छ; `serve_with` ले प्रत्येक प्रसेसर असफलतालाई कॉलब्याकमा हस्तान्तरण गर्छ।
- `examples/net_base.rs`: ठेगाना पार्सिङ, लेजलरी बफर पूल र अबाउन्डेड सकेटको सम्पूर्ण प्रदर्शन।

## प्रयोग र इन्टरफेस

तलको सम्पूर्ण चलाउन-योग्य उदाहरण `examples/net_base.rs` सँग मेल खान्छ:

```rust
//! सकेट पते इन-प्लेस पार्स गर्छ, लैजिली रूपमा सिर्जना भएको पूल बफरहरू लगानी गर्छ, र एउटा कोरमा लिनेर अनबाउन्डेड सकेट लिन्छ।

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// टेक्सट र मान स्रोत पार्स गर्छ, हिप छुट्दैन।
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // टेक्सट लिटरल इन-प्लेस पार्सिङ: DNS क्वेरी गर्दैन, मध्यम स्ट्रिङ सिर्जना गर्दैन। IPv4 र IPv6
  // लिटरलहरूले एउटै प्रवेश बिन्दु साझा गर्छन्।
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // पते मान र पोर्ट पहिलेदेखि मेमोरीमा छ, टुपल स्रोतले यसलाई `SocketAddr` मा मात्र लपेट्छ।
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// पहिलो प्रयोगमा दुई पूल सिर्जना गर्छ र एउटा अनबाउन्डेड सकेट लिन्छ।
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` ले एउटा अविन्यस्त पूल लपेट्छ: दुई बेकअप पूलहरू अझै छैनन्, त्यसैले कोर निर्माण
  // कुनै पनि बफर भण्डारण अलोकेशन गर्दैन।
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // पहिलो पटक स्थानीय लगानी गर्दा मात्र arena पूल सिर्जना हुन्छ। यो समयमा पहिले नै प्रवेश गरिसकेको कोर संदर्भमा भएकोले, पूल आफ्नो
  // 1 Hz रिक्लेम हुक दर्ता गर्छ।
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` ले अनुरोधित आकार धेरै हुने न्यूनतम साइज क्लास छनौट गर्छ।
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // ड्राइभले प्रबन्ध गर्ने रिसेभ पूल बेकएन्डले पहिलो लगानी गर्दा सिर्जना गर्छ, त्यसपछि क्यास गर्छ; सिर्जना असफल नतिजा क्यास हुँदैन।
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // विकल्पहरू कॉपियाबल बिल्डर हुन्, सम्झौताको `SockCfg` लपेट्छन्।
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` ले लिनेर ह्यान्डल हो: लिइँदा यसलाई खपत गरिन्छ र हालको कोरमा दर्ता हुन्छ, त्यसैले एउटै डिस्क्रिप्टर
  // दुई पटक दर्ता हुन सक्दैन।
  let sock = unbound.adopt(core.driver())?;
  println!("adopted socket: {sock:?}");
  Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
  parse_demo()?;
  core_demo()?;
  Ok(())
}
```

## डिजाइन पृष्ठभूमि

स्टान्डर्ड लाइब्रेरीको `ToSocketAddrs` ले टेक्सटलाई डोमेन नाम रिजोलुसनमा हस्तान्तरण गर्छ, अलोकेशन हुन सक्छ, ब्लक हुन सक्छ, र संख्यात्मक पार्सिङ र नाम पार्सिङ एउटै बाटोमा बाँधेको छ। `hio_net` ले मात्र संख्यात्मक पतेको काम गर्छ: टेक्सट इन-प्लेस `SocketAddr::parse` मा जान्छ, डोमेन नाम स्ट्रिङ माथिल्लो तहको `hio_dns` मा छोडिन्छ। `ToSockAddr` ले trait बाट टेक्सट, `SocketAddr`, पते र पोर्ट टुपल, र एरेजस्ता स्रोतहरू एकीकृत गर्छ, प्रोटोकोल कोडले कलकर्ताले कुन दियो भन्ने छुट्याउन पर्दैन; `SingleAddrIter` ले एकल नतिजा समेत आइटेरेटर रूपमा फिर्ता गर्न सक्छ, बक्सिङ वा `Vec` अलोकेशन विना।

बफर पूलको चयन कनेक्सनले वास्तवमै हेस्टेड रिसेप्शन प्रयोग गर्छ कि गर्दैन भन्नेमा निर्भर छ। मात्र साधारण सकेटमै पठाउने-लिनने प्रोग्रामको ड्राइभर पूल आवश्यक पर्दैन, मात्र थोरै प्रोटोकल पार्सिङ गर्ने प्रोग्रामको ठूलो आरेना पनि आवश्यक पर्दैन। दुई `OnceCell` ले सिर्जना समय पहिलो बार-उपयोगसम्म सार्छ, `NetBufPool::new` ले आफैँ हेप असाइनमेन्ट गर्दैन, `NetCore::new` ले साझा ह्यान्डलको लागि एउटा `Rc` मात्र असाइन गर्छ; `driver_pool` को असफल नतिजा स्लटमा लेखिँदैन, एकपटकको अस्थायी त्रुटिले पूल स्थायी रूपमा अनुपलब्ध नबन्ने गरी। ड्राइभर पूल ब्याकएण्डले स्थिर ब्लक गणनामा असाइन गर्छ, सेल्युलर पूल साइज क्लास अनुसार आरेना मैप गर्छ, दुवैको प्रयोजन फरक भएकाले एकअर्कालाई टिङ्गर गर्दैनन्।

आरेना ट्रयाफिक बर्स्टम बढ्छ, बर्स्ट结束后 खाली ब्लकहरू अझै मैप गरिएका पेजहरू राख्छ। हरेक न्युक्लियरमा एक्जिक्युटरको रिकलेम टिक पहिले नै छ, पूलले मात्र `ReclaimHook` को रूपमा रेजिस्टर्ड हुन पर्छ, आफैँ टाइमर वा ब्याकग्राउण्ड थ्रेड राख्नु पर्दैन; एक सेकेण्डको ग्रानुलरी खाली मेमोरी रिक्लेम गर्न पर्याप्त छ, र रिक्लेम आफैँ बोझ नबनोस्। रिक्लेम एक्जिक्युटरमा राखिएको छ पूलमा होइन: खाली-निर्णयमा एकीकृत क्लोक स्रोत छ, पूलले आफैँ टाइमर राख्नु पर्दैन, न त आफैँ कुनै चल्दै गरेको लुपभित्र छ भन्ने मान्नु पर्दैन।

सकेट डिस्क्रिप्टर एउटापटक मात्र रेजिस्टर्ड हुन सक्छ, `Unbound` ले खपत-आधारित `adopt` प्रयोग गरेर यो कन्स्ट्रेन्टलाई टाइप सिस्टममा लेख्छ: ह्यान्डल भ्यालु अनुसार पठाइन्छ, ग्रहण पछि मूल भ्यालु अर्को अवस्थित रहँदैन। पूल अवस्था एउटा न्युक्लियरको हो, `NetBufPool` को `!Send + !Sync` ले थ्रेड-क्रोस साझा गर्नु कम्पाइल त्रुटि बनाउँछ; न्युक्लियर-क्रोस मात्र `Unbound` हर्साएर, जसको मूल ह्यान्डल `Send` हो। यसरी एटमिक काउन्टर वा लक आवश्यक पर्दैन, सहीपन स्वामित्वद्वारा हुन्छ सिन्क्रोनेसन प्रिमिटीवद्वारा होइन।

## प्रदर्शन मूल्यांकन विवरण

${ ./bench/detail.md }
