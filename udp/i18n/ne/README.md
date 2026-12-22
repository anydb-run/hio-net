[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio को UDP तह। यो [hio_net](https://docs.rs/hio_net) को सोकेट आधार र [hio_trait](https://docs.rs/hio_trait) को डेटाग्राम ड्राइभर सम्झौता माथि, पोर्ट पूल बाइन्डिङ, कनेक्टेड सोकेट, 64-प्याकेज ब्याच पठाउने-लिन, सेक्सन र मर्ज अनलोड ट्युनिङ, र हट बर्स्टमा कोर्युटिन नसिक्ने ननब्लोकिङ फास्ट-पथ प्रदान गर्छ।

डेटाग्राम स्ट्याकको दुई गति छ। ए-सिंक इन्टरफेसले टास्क रुपुट गर्छ, केरनलले अगाडि बढाएसम्म पर्खाइमा रहन्छ; `try_` शृङ्खलाले एकपटक मात्र सिस्टम कल पठाउँछ, सोकेट खाली भए तुरुन्तै `None` फर्काउँछ। एउटै ह्यान्डल सेटले दुवै प्रदान गर्छ, रिएक्टरले पचास-पचास `try_` पछिपछि पठाएर क्यु खाली गर्न सक्छ, वास्तवमै खाली भए मात्र ए-सिंक पर्खाइमा फर्कन्छ।

## मुख्य विशेषताहरू

- निरन्तर पोर्ट पुल: `UdpSock::bind_pool` ले `cnt` अनुसार निरन्तर पोर्टहरू बाँध्छ। पोर्ट `P` निर्दिष्ट गर्दा क्रमशः `P, P+1, …` बाँधिन्छ; पोर्ट ० भएमा पहिले एउटा तत्कालीन पोर्ट बाँधिन्छ, त्यसपछि कर्नेलले छानेको पोर्ट प्रयोग गरेर पछाडिका स्लटहरू बाँधिन्छ, जसका कारण पुलभित्रका पोर्टहरू सधैं निरन्तर रहन्छन्। पोर्ट सकिए वा जसै पनि स्लट असफल भएमा, पहिले बाँधिएका सबै सॉकेट सिङ्क्रोनस रूपमा रिज गरिन्छन्, कुनै डिस्क्रिप्टर बाँकी रहँदैन।
- ह्यान्डल हस्तान्तरण र होल-पङ्क: `UdpSock::from_std` ले सधैँ बाइन्ड भएका स्ट्यान्डर्ड सोकेट सिधै लिन्छ, डिस्क्रिप्टर फेरि खुल्दैन, होल-पङ्क चरणमा छनोट गरिएको पोर्ट र केरनल अवस्था उस्तै रहन्छ; `from_unbound` ले दर्ता नभएका ह्यान्डल लिन्छ। `connect` ले डिफल्ट प्रतिपक्ष स्थिर गर्छ, `into_connected` ले समान ह्यान्डल राख्ने `ConnectedUdp` दिन्छ, जुनले प्रतिपक्ष ठेगाना राख्छ, पछिका पठाउने-लिनमा ठेगाना पुन: पठाइँदैन।
- एक सिस्टम कलको ब्याच प्रोसेसिङ: `UdpSendBatch` ले `BATCH_CAP` (64) सीमासम्म लोड र गन्तव्य ठेगाना जोडीमा राख्छ, `UdpRecvBatch` ले प्रत्येक स्लटको लागि एक लेखनयोग्य बफर र एक मेटाडाटा तयार पार्छ। दुवैले क्रमशः `UdpBatch` र `UdpBatchMut` को स्वामित्व सम्झौता पूरा गर्छन्, केरनलले लोड थिए ब्याच कन्टेinर सुरक्षित रूपमा फर्काउन सक्छ। फर्केको गणना केरनलले स्वीकारेको प्याकेज संख्या हो, जुन क्यु लम्बाइभन्दा कम हुन सक्छ; `drain_front` ले पठाइसकेको अग्लो भाहट हटेपछि बाँकी भाग पठाउन सकिन्छ, खाली क्युको ब्याच प्रेषण `EmptyBatch` ले अस्वीकार गर्छ र ड्राइभरसम्म पुग्दैन।
- पूलगरिएको ग्रहण स्लट: `UdpRecvBatch::from_net_pool` ले केरनलभित्रको `NetBufPool` बाट `SizeClass::K2` (2KB, एक इथरनेट फ्रेम प्लस प्रोटोकल हेडर) श्रेणीको ब्लक लिन्छ, स्थिर बर्स्टमा पूल ब्लक मात्र पुनर्निर्माण हुन्छ, नयाँ असाइनमेन्ट हुँदैन। प्रत्येक स्लट राख्दा एकपटक मात्र शून्य गरिन्छ, `try_recv_batch` ले यसकारण सम्पूर्ण क्षमता सुरक्षित रूपमा केरनलमा दिउन सक्छ।
- अनलोड ट्युनिङ: `set_gro` ले ग्रहण मर्ज चालु/बन्द गर्छ, `gso_max_seg` ले एक सेक्सनको अधिकतम लोड रिपोर्ट गर्छ (1 भनेको समर्थन छैन), `set_tos_ecn` ले ECN बिट बोकेको ट्रफिक क्लास बाइट सेट गर्छ। समर्थन नभएको प्लेटफर्मले अनुरोध स्वीकार गरी मूल व्यवहारै राख्छ, कलरले प्लेटफर्म अनुसन्धान गर्न जरुरी छैन।
- ननब्लोकिङ खाली गर्ने: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` ले कडा रूपमा `WouldBlock` वा `EAGAIN` मात्र `None` फर्काउँछन्, बाँकी परिणाम (कडा त्रुटि समेत) `Some` मा बन्द गरिन्छ, रिएक्टरले कडा त्रुटिलाई "थोरै बेला डेटा छैन" भनेर फेरि प्रयास गर्दैन। `send_gso` र `try_send_gso` ले सेक्सन लम्बाइ 0 भए `InvalidSegSize` ले अस्वीकार गरी बफर फिर्ता गर्छ; एकपटक `try_send_gso` ले `BATCH_CAP` सेक्सनसम्म मात्र ढाँक्छ, लामो बफर फर्केको बाइट संख्या अनुसार बाँकी पठाउँछ।

## मोड्यूल संरचना

- `src/lib.rs`: मोड्यूल घोषणा र crate मूल सतह पुनः-निर्याण।
- `src/error.rs`: `UdpError` को असफल शाखा `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, र `std::io::Error` मा रूपान्तरण।
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` र दुईवटा ब्याच स्वामित्व कार्यान्वयन।
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, बन्द राक्षस र सबै पठाउने-लिन पथ।
- `examples/udp_batch.rs`: 64 प्याकेज ब्याच प्रेषण, ब्याच खाली गर्ने र सेक्सन प्रेषणको पूरा प्रदर्शन।

## प्रयोग उदाहरण

तलको पूर्ण चलाउनयोग्य उदाहरण `examples/udp_batch.rs` सँग मेल खान्छ:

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

## डिजाइन पृष्ठभूमि

बहु-पथ एग्रिगेसनको थ्रुपुट दुई कुराभन्दा निर्भर गर्छ: एउटा वेकअपले कति डेटाग्राम लिएर जाउन सक्छ, र एउटा सिस्टम कलले कति पेस गर्न सक्छ। प्याकेज-द्वारा-प्याकेज ए-सिंक पठाउने-लिनले हट बर्स्टमा प्रत्येक प्याकेजमा एकपटक स्टेट-मेशिन वेकअप तिर्छ, ब्याच इन्टरफेसले 64 डेटाग्राम एउटा सिस्टम कलमा थुँपाउँछ, हार्डवेयर सेक्सन (Linux को GSO, Windows को USO, macOS को `sendmsg_x`) र ग्रहण मर्ज (GRO/URO/`recvmsg_x`) सँग मिलेर, प्रति-वेकअप बोक्ने बाइट संख्या गुणमा बढ्छ।

ब्याच कन्टेinर ले यद्यपि स्थिर सीमामा डिजाइन गरिएको छ। `BATCH_CAP` कम्पाइल-समय स्थिरांक हो, दुवै कन्टेinर को टेबल लम्बाइ यसभन्दा बढी हुँदैन, बर्स्ट स्केल एउटै ठाउँमा मात्र प्रतिबन्धित छ। प्रेषण ब्याचले लोड र गन्तव्य ठेगाना दुई समानान्तर टेबलमा राख्छ, इन्डेक्सबाट ठेगाना लिन्छ, संरचना बीचमा जाँड गर्न आवश्यक छैन; ग्रहण ब्याचले प्रत्येक स्लटमा एउटा मेटाडाटा राख्छ, स्रोत ठेगाना, लोड लम्बाइ, अनलोड सेक्सन लम्बाइ र ECN बिट एउटै पटक फर्किन्छ।

ग्रहण स्लट सिधै केरनलभित्रको पूलको 2KB श्रेणीबाट आउँछ। 1500 बाइट MTU प्लस प्रोटोकल हेडर एउटा ब्लकमा ठ्याक्कै पर्छ, पूल ब्लक बर्स्ट बीचमा फेरि-फेरि पुनर्निर्माण हुन्छ, स्थिर अवस्थामा ग्रहणले हिल असाइनमेन्ट उभान्दैन। स्लट राख्दा शून्य गरिन्छ, सम्पूर्ण ब्लक क्षमता पहिले-नै इनिशियलाइज बाइट हुन्छ, ननब्लोकिङ ब्याच ग्रहणले ब्यार-स्लाइस केरनलमा दिउन सक्छ, अनइनिशियलाइज्ड पढ्ने हुँदैन।

ननब्लोकिङ र ए-सिंक एउटै ह्यान्डल सेट साझा गर्छन्, फरक मात्र स्यम्यान्टिक्समा हो। `try_` शृङ्खलाले कडा रूपमा "मात्र `WouldBlock`/`EAGAIN` मात्र `None` हुन्छ" पालन गर्छ, रिएक्टरले वास्तविक त्रुटि भेट्यो भने फेरि-प्रयासमा भ्रमित हुँदैन; ए-सिंक इन्टरफेसले रुपट र वेकअपको जवाफदेहि बस्छ। कलरले पहिले खाली गरेर पछि पर्खाइ गर्न सक्छ, वेकअप संख्या बर्स्ट संख्याको तहसम्म घटाउन सक्छ।

हैंडल रेखीय हुन्छ। `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` ले एकल स्वामित्व सार्छन्; `close` र `into_connected` ले मानमा लिन्छन्; डिस्ट्रक्सन `sock_drop` मार्फत कल गर्ने थ्रेडमा शून्य एलोकेशन सिङ्क्रोनस रिज हुन्छ, स्पष्ट `close().await` ले ड्राइभर एसिङ्क्रोनस बन्द प्रतीक्षा गर्छ र त्रुटि फर्काउँछ, दुवै मार्गमा डिस्क्रिप्टर रिनो हुँदैन।
