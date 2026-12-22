[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio चा UDP स्तर. [hio_net](https://docs.rs/hio_net) च्या सोकेट पाया व [hio_trait](https://docs.rs/hio_trait) च्या डेटाग्राम ड्रायव्हर करारावर आधारित, तो पोर्ट पूल बॉइंडिंग, कनेक्टेड सोकेट, 64-पॅकेट बॅच ट्रान्समिशन-रिसीप्शन, सेगमेंटेशन व मर्ज ऑफलोड ट्युनिंग, तसेच हॉट बरस्टमध्ये कोरूटीन स्विचिंग न करणारी नॉन-ब्लॉकिंग फास्ट पाथ प्रदान करतो.

डेटाग्राम स्टॅकमध्ये दोन वेग आहेत. अ‍सिंक्रोनस इंटरफेस टास्क हँग करते, कर्नेलमध्ये प्रगती झाल्यावर जागंते; `try_` श्रेणी फक्त एकदा सिस्टम कॉल करते, सोकेट रिकामा असल्यावर लगेच `None` परत करते. तीच हँडल जोडी दोन्ही प्रदान करते, रि‍अॅक्टॉरने काही ते `try_` पाठवून क्युई रिकामी केली जाऊ शकते, खरंच रिकामी झाल्यावरच अ‍सिंक्रोनस वाटवर परतले जाते.

## मुख्य वैशिष्ट्ये

- सलग पोर्ट पूल: `UdpSock::bind_pool` हे `cnt` प्रमाणे सलग पोर्ट बांधते. पोर्ट `P` निर्दिष्ट केल्यास `P, P+1, …` हे क्रमाने बांधले जातात; पोर्ट 0 असल्यास आधी एक तात्पुरता पोर्ट बांधला जातो, मग कर्नेलने निवडलेल्या पोर्टद्वारे उरलेल्या स्लॉट्स बांधले जातात, त्यामुळे पूलमधील पोर्ट नेहमी सलग राहतात. पोर्ट संपल्यास किंवा कोणताही स्लॉट अपयशी ठरल्यास, बांधलेले सर्व सोकेट सिंक्रोनसपणे सोडले जातात, आणि डिस्क्रिप्टर शिल्लक राहत नाही.
- हँडल हस्तांतरण व होलपंचिंग: `UdpSock::from_std` ने बॉइंड केलेले स्टँडर्ड सोकेट थेट घेते, डेस्क्रिप्टर पुन्हा उघडत नाही, होलपंचिंग टप्प्यात निवडलेला पोर्ट व कर्नेल स्थिती तशीच राहते; `from_unbound` ने अजून नोंदवलेले नसलेले हँडल घेते. `connect` ने डिफॉल्ट पेअर ऍड्रेस फिक्स करतो, `into_connected` ने त्याच हँडल धारण करणारा `ConnectedUdp` देतो, जो पेअर ऍड्रेस साठवतो, नंतरच्या प्रेषण-ग्राह्यामध्ये ऍड्रेस पास करायला हवा पडत नाही.
- एक सिस्टम कॉलमध्ये बॅच प्रोसेसिंग: `UdpSendBatch` ने `BATCH_CAP` (64) मर्यादेत पेल्ड व डेस्टिनेशन ऍड्रेस जोड्यामध्ये साठवतो, `UdpRecvBatch` ने प्रत्येक स्लॉटसाठी एक लेखनक्षम बफर व एक मेटाडेटा तयार करते. दोन्ही अनुक्रमे `UdpBatch` व `UdpBatchMut` चा मालकी करार राबवतात, कर्नेलकडे पेल्ड असताना बॅच कंटेनर सुरक्षित परत करू शकतो. परतणारी संख्या ही कर्नेलाने स्वीकारलेली पॅकेट्सची असू शकते, जी क्युई लांबीपेक्षा कमी असू शकते; `drain_front` ने पाठवलेला प्रीफिक्स काढल्यानंतर उरलेली भाग पाठवत राहता येते, रिकाम्या क्युईचे बॅच प्रेषण `EmptyBatch` ने नाकारले जाते व ड्रायव्हरकडे पाठवले जात नाही.
- पुलिंग रिसीव्ह स्लॉट: `UdpRecvBatch::from_net_pool` ने कर्नेल-इंटर्नल `NetBufPool` मधून `SizeClass::K2` (2KB, एक इथरनेट फ्रेम प्लस प्रोटोकॉल हॅडर) श्रेणीचे ब्लॉक उभारतो, स्थिर बरस्टमध्ये फक्त पूल ब्लॉक वसुली होते, नवीन अ‍ॅलोकेशन नसते. प्रत्येक स्लॉट लोड होताना एकदा शून्य केला जातो, त्यामुळे `try_recv_batch` ने संपूर्ण ब्लॉक कॅपासिटी कर्नेलकडे सुरक्षित देऊ शकतो.
- ऑफलोड ट्युनिंग: `set_gro` ने रिसीव्ह मर्ज टॉगल करतो, `gso_max_seg` ने एका सेगमेंटचा कमाल पेल्ड रिपोर्ट करतो (1 म्हणजे समर्थित नाही), `set_tos_ecn` ने ECN बिट धारण करणारा ट्रॅफिक क्लास बाइट सेट करतो. समर्थित नसलेल्या प्लॅटफॉर्मवर विनंती स्वीकारली जाते व मूळ वर्तन राहते, कॉलरना प्लॅटफॉमची तपासणी करण्याची गरज नाही.
- नॉन-ब्लॉकिंग ड्रेन: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` खोलच `WouldBlock` किंवा `EAGAIN` असतानाच `None` परत करतात, इतर सर्व निकाल (कठोर त्रुटीसह) `Some` मध्ये वाटप केले जातात, रि‍अॅक्टॉर कठोर त्रुटीला "आत्ता डेटा नाही" असे मानून पुन्हा प्रयत्न करत नाही. `send_gso` व `try_send_gso` सेगमेंट लांबी 0 असताना `InvalidSegSize` ने नाकारून बफर परतवतात; एकदा `try_send_gso` ने जास्तीत जास्त `BATCH_CAP` सेगमेंट्स कव्हर करते, लांब बफर परतलेल्या बाइटनुसार पुढील पाठवण्यासाठी वापरतात.

## मॉड्यूल रचना

- `src/lib.rs`: मॉड्यूल घोषणा व क्रेट रुट फ्लॅट रि-एक्सपोर्ट.
- `src/error.rs`: `UdpError` च्या अपयश शाखा `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, तसेच `std::io::Error` मध्ये रूपांतरण.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` आणि दोन बॅच मालकी अ‍ॅल्लेब्रेशन.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, क्लोज गार्ड व सर्व प्रेषण-ग्राह्य मार्ग.
- `examples/udp_batch.rs`: 64-पॅकेट बॅच ट्रान्समिशन, बॅच ड्रेन व सेगमेंटेड ट्रान्समिशनचा संपूर्ण डेमो.

## वापर उदाहरण

खालील संपूर्ण चालवता येणारे उदाहरण `examples/udp_batch.rs` शी जुळते:

```rust
//! Moves a burst of datagrams through one batched system call and drains the
//! replies through the non-blocking path.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, net::Ipv4Addr, rc::Rc};

use hio_buf::{PooledBuf, SizeClass};
use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{DriverCfg, IoBufMut};
use hio_udp::{BATCH_CAP, UdpRecvBatch, UdpSendBatch, UdpSock};

/// Datagrams one burst moves.
const PKT_CNT: usize = BATCH_CAP;

/// Payload length of one datagram.
const PKT_LEN: usize = 64;

/// Segment payload size of the coalesced send.
const SEG_LEN: u16 = 256;

/// Bytes the coalesced send carries, spread over several segments.
const GSO_LEN: usize = SEG_LEN as usize * 4;

/// Rents one 2 KB pool block holding `len` bytes of `seq`.
fn payload_block(core: &NetCore<MockDriver>, seq: u8, len: usize) -> PooledBuf {
  let mut buf = core.pool().alloc_class(SizeClass::K2);
  for slot in &mut buf.as_uninit()[..len] {
    slot.write(seq);
  }
  // SAFETY: the loop above initialized exactly the first `len` bytes, which never
  // exceeds the block capacity.
  unsafe { buf.set_len(len) };
  buf
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Both sockets bind an ephemeral loopback port.
  let sender = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let receiver = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let peer = receiver.local_addr()?;

  exec.block_on(async move {
    // One batch queues one datagram per block rented from the core pool, and the
    // whole queue goes out in a single system call.
    let mut batch = UdpSendBatch::new();
    for seq in 0..PKT_CNT {
      batch.push(payload_block(&core, seq as u8, PKT_LEN), peer)?;
    }
    let (res, _batch) = sender.send_batch(batch).await;
    assert_eq!(res?, PKT_CNT);

    // The receiver drains the burst with one batched receive, then reads the
    // metadata of every datagram it published.
    let mut burst = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP);
    let cnt = receiver
      .try_recv_batch(&mut burst)
      .expect("a queued burst never waits")
      .expect("batched receive");
    assert_eq!(cnt, PKT_CNT);
    for idx in 0..cnt {
      let (payload, meta) = burst.pkt(idx).expect("published datagram");
      assert_eq!(payload.len(), meta.len);
      assert_eq!(meta.addr, sender.local_addr()?);
    }

    // A coalesced send splits one buffer into fixed segments, and the receiver
    // reports one metadata entry per datagram the kernel delivered.
    let payload = payload_block(&core, 0xA5, GSO_LEN);
    let (res, _buf) = sender.send_gso(payload, peer, SEG_LEN).await;
    assert_eq!(res?, GSO_LEN);
    let mut got = 0;
    while got < GSO_LEN {
      match receiver.try_recv_batch(&mut burst) {
        Some(Ok(seg_cnt)) => {
          for idx in 0..seg_cnt {
            let (part, _meta) = burst.pkt(idx).expect("published datagram");
            got += part.len();
          }
        }
        Some(Err(err)) => return Err(err.into()),
        None => break,
      }
    }
    assert_eq!(got, GSO_LEN);

    sender.close().await?;
    receiver.close().await?;
    println!("moved {PKT_CNT} datagrams in one batch and drained {got} segmented bytes");
    Ok::<_, Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## डिझाइन मागणगिरी

मल्टी-पथ अ‍ॅग्रिगेशनचा टहू-पुट दोन गोष्टींवर अवलंबून आहे: एक जाग येतेव्हा किती डेटाग्राम काढता येतात, व एक सिस्टम कॉलमध्ये किती सबमिट करता येते. पॅकेट-बाय-पॅकेट अ‍सिंक्रोनस प्रेषण-ग्राह्य हॉट बरस्टमध्ये प्रत्येक पॅकेटला एक स्टेट मशीन व्‍यूक पेटवते, बॅच इंटरफेस 64 डेटाग्राम एक सिस्टम कॉलमध्ये प्रेस करते, हार्डव्‍यअर सेगमेंटेशन (लिनक्सचा GSO, विंडोजचा USO, macO साठी `sendmsg_x`) व रिसीव्ह मर्ज (GRO/URO/`recvmsg_x`) शी जोडून, प्रति-व्‍यूक वहन होणाऱ्या बाइट्सची संख्या गुणोत्तराने वाढते.

बॅच कंटेनर म्हणून स्थिर कमालानुसार डिझाइन केलेले आहेत. `BATCH_CAP` ही कॉम्पायल-टाइम स्थिरांक आहे, दोन्ही कंटेनरची टेबल लांबी तपेक्षा जास्त नसते, बरस्ट माप फक्त एका ठिकाणी मोजले जाते. प्रेषण बॅच पेल्ड व डेस्टिनेशन ऍड्रेस दोन समांतर टेबल्समध्ये ठेवतो, इंडेक्सने ऍड्रेस घेतले जातो, रचनांमधे झेप घ्यावी लागत नाही; ग्रहण बॅच प्रत्येक स्लॉटला एक मेटाडेटा देतो, स्रोत ऍड्रेस, पेल्ड लांबी, ऑफलोड सेग लांबी व ECN बिट एकदा परत येतात.

रिसीव्ह स्लॉट थेट कर्नेल-इंटर्नल पूलच्या 2KB श्रेणीतून येतात. 1500 बाइट MTU प्लस प्रोटोकॉल हॅडर एका ब्लॉकमध्ये बरोबर बसतात, पूल ब्लॉक बरस्ट्समध्ये पुनर्वसूली होतात, स्थिर स्थितीत ग्रहण हिप अ‍ॅलोकेशन निर्माण करत नाही. स्लॉट लोड होताना शून्य केले जातात, संपूर्ण ब्लॉक कॅपासिटी त्यामुळे इनिशायलाईझ्ड बाइट्स असते, नॉन-ब्लॉकिंग बॅच रिसीव्हने रॉ स्लाईस कर्नेलकडे देऊ शकते व अनिनिशायलाईझ्ड रीड नसते.

नॉन-ब्लॉकिंग व अ‍सिंक्रोनस एकच बॅच हँडल शेअर करतात, फरक फक्त अर्थशास्त्रात आहे. `try_` श्रेणी कडकपणे "फक्त `WouldBlock`/`EAGAIN` असतानाच `None`" पालन करते, रि‍अॅक्टॉरला खऱ्या त्रुटीत गैरसमज करून पुन्हा प्रयत्न करायला मजवारे नाही; अ‍सिंक्रोनस इंटरफेस हँग व व्‍यूक जबाबदारी धारण करत राहते. कॉलर आधी ड्रेन करून नंतर वाट पाहू शकतो, व्‍यूक संख्या बरस्ट संख्येच्या त्याच स्तरावर कमी करतो.

हंडल रेषीय आहेत. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` हे एकमेव मालकीदार देतात, `close` आणि `into_connected` हे व्हॅलूनु घेऊन जातात; डीस्ट्रक्ट्टर `sock_drop` द्वारे कॉलिंग थ्रेडमध्ये शून्य-अलॉकेशनने सिंक्रोनस रिलीज करतो, स्पष्ट `close().await` चालवल्यावर ड्रायव्हरचा असिंक्रोन बंद होण्याची वाट पाहून त्रुटी परत देतो, आणि दोन्ही मार्गांतून डिस्क्रिप्टरची वाया जात नाही.
