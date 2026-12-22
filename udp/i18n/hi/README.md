[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio की UDP परत। यह [hio_net](https://docs.rs/hio_net) के सॉकेट आधार और [hio_trait](https://docs.rs/hio_trait) के डेटाग्राम-ड्राइवर अनुबंध पर पोर्ट-पूल बाइंडिंग, कनेक्टेड सॉकेट, 64-पैकेट बैच प्रेषण व प्राप्ति, सेगमेंटेशन और कोएलेसिंग ऑफ़लोड ट्यूनिंग, तथा भारी बर्स्ट के दौरान कोरोटीन बदले बिना काम करने वाला नॉन-ब्लॉकिंग फ़ास्ट पाथ प्रदान करती है।

डेटाग्राम स्टैक की दो गतियाँ होती हैं। असिंक्रोनस इंटरफ़ेस कार्य को निलंबित कर देते हैं और कर्नल में प्रगति होने की प्रतीक्षा करके उसे फिर जगाते हैं; `try_` श्रृंखला केवल एक सिस्टम कॉल करती है और सॉकेट खाली होने पर तुरंत `None` लौटाती है। एक ही हैंडल-समूह दोनों सुविधाएँ देता है, इसलिए रीऐक्टर पहले लगातार दर्जनों `try_` कॉल करके कतार खाली कर सकता है और केवल वास्तव में खाली होने पर ही असिंक्रोनस प्रतीक्षा पर लौट सकता है।

## मुख्य विशेषताएँ

- निरंतर पोर्ट पूल: `UdpSock::bind_pool` `cnt` के अनुसार निरंतर पोर्ट बाइंड करता है। पोर्ट `P` निर्दिष्ट करने पर `P, P+1, …` क्रमशः बाइंड किए जाते हैं; पोर्ट 0 होने पर पहले एक अस्थायी पोर्ट बाइंड किया जाता है, फिर कर्नेल द्वारा चुने गए पोर्ट से बचे स्लॉट्स बाइंड किए जाते हैं, इससे पूल के पोर्ट हमेशा निरंतर रहते हैं। पोर्ट समाप्त होने या किसी भी स्लॉट में विफलता होने पर, पहले से बाइंड किए गए सभी सॉकेट सिंक्रनस रूप से रिलीज़ हो जाते हैं, कोई डिस्क्रिप्टर अवशेष नहीं रहता।
- हैंडल अधिग्रहण और होल पंचिंग: `UdpSock::from_std` पहले से बाइंड किए गए मानक सॉकेट को सीधे अपने अधिकार में लेता है और डिस्क्रिप्टर दोबारा नहीं खोलता, जिससे होल पंचिंग चरण में चुना गया पोर्ट और कर्नल स्थिति यथावत रहते हैं; `from_unbound` अभी पंजीकृत नहीं हुए हैंडल का अधिकार लेता है। `connect` डिफ़ॉल्ट पीयर स्थिर करता है, `into_connected` उसी हैंडल को धारण करने वाला `ConnectedUdp` लौटाता है, जो पीयर का पता सहेजता है, जिससे बाद के प्रेषण और प्राप्ति में पता नहीं देना पड़ता।
- एक सिस्टम कॉल में बैच प्रोसेसिंग: `UdpSendBatch` `BATCH_CAP` (64) की सीमा तक पेलोड और गंतव्य पतों को जोड़ों में संग्रहीत करता है, जबकि `UdpRecvBatch` प्रत्येक स्लॉट के लिए एक लिखने योग्य बफर और एक मेटाडेटा प्रविष्टि तैयार करता है। दोनों क्रमशः `UdpBatch` और `UdpBatchMut` के स्वामित्व अनुबंध लागू करते हैं, जिससे कर्नल के पेलोड धारण करने के दौरान बैच कंटेनर सुरक्षित रूप से लौटाया जा सके। लौटी गिनती कर्नल द्वारा स्वीकार किए गए पैकेटों की संख्या होती है और कतार की लंबाई से कम हो सकती है; `drain_front` भेजे जा चुके इस उपसर्ग को हटा देता है, जिसके बाद शेष भाग भेजा जा सकता है। खाली कतार का बैच प्रेषण `EmptyBatch` के साथ अस्वीकार कर दिया जाता है और उसे ड्राइवर को नहीं भेजा जाता।
- पूल किए गए रिसीव स्लॉट: `UdpRecvBatch::from_net_pool` कोर के भीतर के `NetBufPool` से `SizeClass::K2` (2KB, एक ईथरनेट फ्रेम और प्रोटोकॉल हेडर) श्रेणी के ब्लॉक उधार लेता है; सतत बर्स्ट के दौरान केवल पूल ब्लॉक रीसायकिल होते हैं और नया आवंटन नहीं होता। प्रत्येक स्लॉट को लोड करते समय एक बार शून्य कर दिया जाता है, इसलिए `try_recv_batch` उसकी पूरी क्षमता सुरक्षित रूप से कर्नल को सौंप सकता है।
- ऑफ़लोड ट्यूनिंग: `set_gro` प्राप्ति समेकन को चालू या बंद करता है, `gso_max_seg` एक सेगमेंट का अधिकतम पेलोड बताता है (1 का अर्थ है समर्थन नहीं), और `set_tos_ecn` ECN बिट धारण करने वाला ट्रैफ़िक-क्लास बाइट सेट करता है। असमर्थित प्लेटफ़ॉर्म अनुरोध स्वीकार करते हैं, लेकिन अपना मौजूदा व्यवहार बनाए रखते हैं, इसलिए कॉल करने वाले को प्लेटफ़ॉर्म की जाँच नहीं करनी पड़ती।
- नॉन-ब्लॉकिंग ड्रेनिंग: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` केवल `WouldBlock` या `EAGAIN` होने पर ही `None` लौटाते हैं; अन्य सभी परिणाम (गंभीर त्रुटियों सहित) `Some` में समाहित होते हैं, इसलिए रीऐक्टर गंभीर त्रुटि को “अभी डेटा नहीं” समझकर पुनः प्रयास नहीं करता। सेगमेंट की लंबाई 0 होने पर `send_gso` और `try_send_gso` अनुरोध को `InvalidSegSize` के साथ अस्वीकार करके बफर लौटा देते हैं; एक `try_send_gso` अधिकतम `BATCH_CAP` सेगमेंट कवर करता है, और लंबे बफर को लौटाए गए बाइटों की संख्या के अनुसार आगे भेजा जाता है।

## मॉड्यूल संरचना

- `src/lib.rs`: मॉड्यूल घोषणाएँ और क्रेट रूट पर समतल पुनः-निर्यात।
- `src/error.rs`: `UdpError` की विफलता शाखाएँ `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, तथा `std::io::Error` में रूपांतरण।
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` और बैच स्वामित्व के दो कार्यान्वयन।
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, बंद करने का गार्ड तथा प्रेषण और प्राप्ति के सभी पथ।
- `examples/udp_batch.rs`: 64-पैकेट बैच प्रेषण, बैच ड्रेनिंग और सेगमेंटेड प्रेषण का पूर्ण प्रदर्शन।

## उपयोग का उदाहरण

नीचे दिया गया पूर्ण चलाने योग्य उदाहरण `examples/udp_batch.rs` से संबंधित है:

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

## डिज़ाइन की पृष्ठभूमि

मल्टीपाथ एग्रीगेशन का थ्रूपुट दो बातों पर निर्भर करता है: एक बार जागने पर कितने डेटाग्राम निकाले जा सकते हैं, और एक सिस्टम कॉल में कितने सबमिट किए जा सकते हैं। पैकेट-दर-पैकेट असिंक्रोनस प्रेषण और प्राप्ति में भारी बर्स्ट के दौरान प्रत्येक पैकेट के लिए एक स्टेट-मशीन जागरण की कीमत चुकानी पड़ती है; बैच इंटरफ़ेस 64 डेटाग्राम एक ही सिस्टम कॉल में भेज देते हैं। हार्डवेयर सेगमेंटेशन (Linux का GSO, Windows का USO, macOS का `sendmsg_x`) और प्राप्ति समेकन (GRO/URO/`recvmsg_x`) के साथ मिलकर प्रति जागरण ले जाए गए बाइटों की संख्या कई गुना बढ़ जाती है।

इसलिए बैच कंटेनर एक निश्चित अधिकतम सीमा के साथ डिज़ाइन किए गए हैं। `BATCH_CAP` एक कंपाइल-टाइम स्थिरांक है, दोनों कंटेनरों की तालिकाओं की लंबाई इससे अधिक नहीं होती, और बर्स्ट का आकार केवल एक स्थान पर सीमित होता है। प्रेषण बैच पेलोड और गंतव्य पतों को दो समांतर तालिकाओं में रखता है और इंडेक्स से पता प्राप्त करता है, जिससे संरचनाओं के बीच बार-बार जाना नहीं पड़ता; प्राप्ति बैच प्रत्येक स्लॉट के साथ एक मेटाडेटा प्रविष्टि जोड़ता है, जिससे स्रोत पता, पेलोड लंबाई, ऑफ़लोड सेगमेंट लंबाई और ECN बिट एक साथ प्राप्त हो जाते हैं।

रिसीव स्लॉट सीधे कोर के भीतर के पूल की 2KB श्रेणी से आते हैं। 1500-बाइट MTU और प्रोटोकॉल हेडर ठीक एक ब्लॉक में समा जाते हैं; पूल ब्लॉक बर्स्टों के बीच बार-बार रीसायकिल होते हैं, इसलिए स्थिर अवस्था में प्राप्ति के दौरान कोई हीप आवंटन नहीं होता। स्लॉट लोड करते समय शून्य कर दिए जाते हैं, जिससे उनकी पूरी क्षमता प्रारंभिक बाइटों से भरी होती है, और नॉन-ब्लॉकिंग बैच प्राप्ति बिना किसी अप्रारंभिक रीड के कच्चा स्लाइस कर्नल को सौंप सकती है।

नॉन-ब्लॉकिंग और असिंक्रोनस एक ही हैंडल-समूह साझा करते हैं; अंतर केवल उनके अर्थों में है। `try_` श्रृंखला “केवल `WouldBlock`/`EAGAIN` पर ही `None`” नियम का सख्ती से पालन करती है, इसलिए वास्तविक त्रुटि आने पर रीऐक्टर पुनः प्रयास करने के लिए गुमराह नहीं होता; असिंक्रोनस इंटरफ़ेस निलंबन और जागरण की जिम्मेदारी संभालते रहते हैं। कॉल करने वाला पहले कतार खाली कर सकता है और फिर प्रतीक्षा कर सकता है, जिससे जागरणों की संख्या बर्स्टों की संख्या के समान कोटि में सीमित रहती है।

हैंडल रैखिक हैं। `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` एकमात्र मालिक को सौंपते हैं; `close` और `into_connected` मान से ले लेते हैं। डीस्ट्रक्शन `sock_drop` के माध्यम से कॉल कर रहे थ्रेड में शून्य-अलोकेशन सिंक्रनस रिलीज़ करता है; स्पष्ट `close().await` ही ड्राइव के असिंक्रनस क्लोज़ का प्रतीक्षा करके त्रुटि लौटाता है। दोनों पथों में डिस्क्रिप्टर लीक नहीं होता।
