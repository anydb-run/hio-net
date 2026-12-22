# hio_net

hio नेटवर्क स्टॅकचा सामायिक पाया. ते प्रत्येक ट्रान्सफर बॅकएंडमध्ये सामायिक असलेले भाग एकाच स्तरावर ठेवते: पत्ता लिटरलची स्थळी व्याख्या, कर्नल-प्रमाणे लेझीव्हरीने तयार केलेली बफर पूल, सोकेट ऑप्शन बिल्डर, व अजून कोणत्याही कर्नलने स्वीकारलेले नसलेले रेषीय सोकेट हँडल.

इंटरफेस single-core event loop च्या आसूदीने रचलेले आहे. `NetCore<D>` मध्ये एक driver आणि एक बफर पूल असते, `Unbound<D>` हे configuration केलेले पण register केलेले नसलेले सोकेट दर्शवते, `ToSockAddr` केवळ नंबर पत्ते parse करते, domain name query करत नाही.

## प्रदर्शन मूल्यांकन

${ ./bench.md }

## मुख्य वैशिष्ट्ये

- Zero-allocation पत्ते parse: `ToSockAddr` च्या `to_sock_addr` आणि `first_sock_addr` हे टेक्स्टला on-the-spot `SocketAddr` मध्ये parse करतात, domain name resolve करत नाहीत. `SingleAddrIter` हा निकाल stack वरच्या `Option<SocketAddr>` मध्ये साठवतो, `size_hint`, `count` आणि `ExactSizeIterator::len` हे या एका फील्डमधूनच मिळतात. `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` आणि `&T` यांसाठी implement केले आहे; टेक्स्ट अवैध असल्यास `NetError::InvalidAddr` परतते, source रिकामे असल्यास `NetError::EmptyAddr` परतते.
- Lazy बफर पूल: `NetBufPool<D>` हे दोन `OnceCell` वापरून driver-managed pool आणि local arena pool वेगळे साठवते. `NetBufPool::new` आणि `NetCore::new` केवळ रिकामी slot तयार करतात, बफर allocate करत नाहीत; `driver_pool` पहिल्यांदा call केल्यावर `NetDriver::buf_pool_new` कडे request करते, नक्कल तर cache करत नाही, पुढील call मध्ये पुन्हा प्रयत्न करतो; `local_pool` पहिल्यांदा call केल्यावर `BufPool::with_cfg` वापरून pool तयार करते. `alloc(size)` हा `size` जाऊ शकेल अशा सर्वात लहान `SizeClass` निवडतो, `alloc_class(class)` थेट तितळ्या size class घेतो.
- 1 Hz परती हुक: स्थानिक पूल तयार होताना जर `hio_exec::CoreContext` मध्ये प्रवेश केला असले, तर `hio_exec::try_register_reclaim` द्वारे `ReclaimHook` म्हणून नोंदवले जाते; अग्निपथकाचा दरसेकंद परती टिक नंतर `on_reclaim` कॉल करून सुटी आरिया मुक्त करतो. `is_reclaim_registered` नोंदणी निकाल सांगतो; संदर्भात प्रवेश न केल्यास पूल नोंदविण्यात नसलेला राहतो, उभारा लूप आधी पूल तयार करता येतो. `trim_idle_rss(now_ns)` जर पूल आधीपासून असेल तर त्याच परती प्रक्रिया हाताने चालू करते, तयार न केलेले पूल यामुळे तयार केले जात नाहीत; `NetBufPool` नष्ट होताना हुक काढले जाते.
- रेषीय सोकेट हँडल: `Unbound<D>` हा `NetDriver::UnboundSock` चा वरफेड आहे, मूल्याने थ्रेड-आडून हलवला जातो; `adopt` हँडल खाऊ घालून आणि लक्ष्य कर्नलवर `NetDriver::sock_adopt` कॉल करतो, त्यामुळेच एकच विवरण दोनदा नोंदवले जाऊ शकत नाही. `OwnedSock<D>` हा नोंदवलेल्या हँडलचा मालक आहे, हँडल `ManuallyDrop` मध्ये ठेवतो, नष्ट होताना समकालिक मुक्ती करतो; `close` व `into_parts` मूल्याने हँडल ड्रायव्हरच्या पूर्णता कॉलबॅककडे किंवा दुसऱ्या वरफेडकडे देतात. `SockOpt` हा `SockCfg` चा प्रतिलेखन करता येणारा बिल्डर आहे, `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` व `with_v6_only` प्रदान करतो; त्यातील दोन सगळ्या एकत्र सेट करण्याच्या पद्धती `SockCfg` च्या अमलाचा थेट पुनरावहन करतात. `NetCore<D>` दोन `Rc` ने ड्रायव्हर व पूल सामायिक करतो, `clone` फक्त संदर्भ गणक वाढवतो.
- कमी जोडणी व थ्रेड सिंक्नायझेशनशिवाय: crate `thiserror` च्या व्यतिरिक्त फक्त `hio_trait`, `hio_buf` व `hio_exec` वर अवलंबून आहे, `hio_sync`, `hio_dns` किंवा प्रोटोकॉल crate वर अवलंबून नाही. `NetBufPool` `PhantomData<*mut ()>` वापरून `!Send + !Sync` राखून ठेवतो, `NetCore<D>` त्यातील `Rc<NetBufPool<D>>` द्वारे त्याच मर्यादा अनुसंगतो; थ्रेड-आडून फक्त `Unbound<D>` ची मालकी हलवली जाते. पूलमधील स्थिती `Rc`, `Cell` व `RefCell` ने संघटित केलेली आहे, अणु अर्दा व लॉक्स नाहीत.

## फाइल विन्यास

- `src/lib.rs`: module declarations, crate-level documentation, global lint constraints आणि crate root re-exports.
- `src/error.rs`: `NetError` चे failure branches, `Result<T>` alias आणि `std::io::Error` मध्ये conversion.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` आणि सर्व पत्ते source implement.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` आणि `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` व `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, सामान्य `ReuniteError<R, W>`, तसेच `forward_half!`, `split_io!` हे दोन मॅक्रो; TCP व UDS चे उधार/मालकी अर्धभाग व वाचन/लेखन ट्रेट अमल त्यांचा पुनरावहन करतात.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` व `DEFAULT_BACKLOG`, TCP व UDS लेसरर सामायिक करतात. श्रेणीबद्ध लूप फक्त स्वीकारण नयशस्वी झाल्यास संपतो, प्रोसेसर नयशस्वी फक्त स्वतःच्या त्या जोडप्यावर परिणाम करते; `serve_with` प्रत्येक प्रोसेसर नयशस्वी कॉलबॅककडे देते.
- `examples/net_base.rs`: पत्ते parse, lazy बफर पूल आणि unbound सोकेट चा complete demo.

## वापर व इंटरफेस

खालील complete runnable उदाहरण `examples/net_base.rs` ला corresponding करते:

```rust
//! सोकेट पत्ता स्थळी व्याख्या, लेझीव्हरीने तयार केलेले पूल बफर उधार घ्या, व एका कर्नलवर रेषीय अनबाउंड सोकेट स्वीकारा.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// टेक्स्ट व मूल्य स्रोत व्याख्या, हीपला स्पर्श नाही.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // टेक्स्ट लिटरल स्थळी व्याख्या: DNS शोध नाही, नुसते मध्यम स्ट्रिंग निर्माण नाही. IPv4 व IPv6
  // लिटरल समान प्रवेशप्रद्वारा वापरतात.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // पत्ता मूल्य व पोर्ट आधीपासून मेमरीत आहेत, टप्पल स्रोत फक्त ते `SocketAddr` मध्ये वरफेड करतो.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// पहिल्या वापरास दोन पूल तयार करून एक अनबाउंड सोकेट स्वीकारा.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` अनइनिशालाइझ्ड पूल वरफेड: दोन रिझर्व्ड पूल अजून नाहीत, त्यामुळे कर्नल रचना
  // कोणतेही बफर स्टोरेज वाटप करत नाही.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // पहिली स्थानिक उधार घेतल्यावर आरिया पूल तयार होतो. त्या वेळी आधीच प्रवेश केलेला कर्नल संदर्भात असल्याने, पूल त्याचे
  // 1 Hz परतीचा हुक नोंदवतो.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` विनंतीच्या आकाराशी जुळणारा सर्वात लहान आकार वर्ग निवडतो.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // ड्रायव्हर-संभाळलेला ग्रहण पूल बॅकएंड पहिली उधार घेतल्यावर तयार करतो, नंतर कॅशेत ठेवतो; तयार करणे नयशस्वी झाल्याचे परिणाम कॅशेत ठेवला जात नाही.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // ऑप्शन्स प्रतिलेखन करता येणारा बिल्डर, करारमधील `SockCfg` चे वरफेड.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` रेषीय हँडल आहे: स्वीकारण तो खाऊ घालून व सध्याच्या कर्नलवर नोंदवते, त्यामुळेच एकच विवरण
  // दोनदा स्वीकारले जाऊ शकत नाही.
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

## डिझाइन पार्श्वभूमी

स्टँडर्ड लायब्ररीतील `ToSocketAddrs` टेक्स्ट डोमेन नाव पडताळणीकडे देतो, वाटप होऊ शकते, ब्लॉक होऊ शकते, व संख्यात्मक व्याख्या व नाव पडताळणी एकाच मार्गावर बांधून ठेवतो. `hio_net` फक्त संख्यात्मक पत्ते स्वीकारतो: टेक्स्ट स्थळी `SocketAddr::parse` कडे देतो, डोमेन नाव स्ट्रिंग वरच्या `hio_dns` कडे सोडतो. `ToSockAddr` ट्रेट ने टेक्स्ट, `SocketAddr`, पत्ता-पोर्ट टप्पल व ऑरे झे या स्रोत एकसमान करतो, प्रोटोकॉल कोडला कॉलरने कोणता प्रकार दिला हे फरक पाहण्याची गरज नाही; `SingleAddrIter` एकमेव परिणामही आइटरटर स्वरूपात परतवू शकतो, बॉक्सिंग किंवा `Vec` वाटप करणे आवश्यक नसते.

बफर पूल निवड connection ने प्रत्यक्षात managed receive वापरत का यावर अवलंबून असते. केवळ normal सोकेट वापरणारा program ला driver pool ची गरज नसते, फक्त लहान protocol parsing करणारा program ला मोठ्या arena ची गरज नसते. दोन `OnceCell` निर्मिती timing पहिल्या borrow पर्यंत पुसून ठेवतात, `NetBufPool::new` स्वतः heap allocation करत नाही, `NetCore::new` shared handle साठी एक `Rc` allocate करतो; `driver_pool` ची failure result slot मध्ये लिहिले जात नाही, एक transient error ने pool permanent अप्रयोगिक करू नये. driver pool backend ने fixed block count ने allocate करते, local pool size class नुसार arena map करते, दोनदा वेगळ्या उपयोगांसाठी, त्यामुळे एकमेकांना trigger करत नाहीत.

arena traffic burst दरम्यान extend होते, burst संपल्यावर idle blocks map केलेल्या pages घेऊन राहतात. प्रत्येक core ला executor चा reclaim tick आधीच आहे, pool ला केवळ `ReclaimHook` म्हणून register करायचे आहे, स्वतः timer किंवा background thread ठेवायची गरज नाही; एक-सेकंदाचा granularity idle memory reclaim करण्यास पुरेशी आहे, आणि reclaim स्वतः burden होत नाही. reclaim executor वर आहे pool वर नाही: idle निर्णयाला unified clock source असतो, pool ला स्वतः timer ठेवायची गरज नाही, नसलेले pool स्वतः कुठल्याही running loop मध्ये असल्याचा expect करण्याची गरज नाही.

सोकेट descriptor फक्त एकदा register होऊ शकतो, `Unbound` हे consumption-based `adopt` वापरून ही constraint type system मध्ये लिहितो: हँडल by-value move होते, adopt केल्यावर original value पुढचे नसते. pool state single-core साठी आहे, `NetBufPool` चे `!Send + !Sync` cross-thread sharing ला compile error करते; cross-core फक्त `Unbound` move होते, त्यातले raw हँडल `Send` आहे. यात atomic counts किंवा locks लागत नाहीत, correctness ownership ने guarantee होते synchronization primitives ने नाही.

## प्रदर्शन मूल्यांकन तपशील

${ ./bench/detail.md }
