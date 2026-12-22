[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio को Unix डोमेन सकेट तह। यसले [hio_trait](https://docs.rs/hio_trait) को `UdsDriver` पाथ इन्टरफेसमाथि जोडिएको स्ट्रिम, लिस्नर र पढ्न-लेख्न आधा भागहरू प्रदान गर्छ, स्थानीय IPC, SSH Agent जस्ता एउटै मेसिनभित्रका सञ्चारलाई एकल-कोर इभेन्ट लुपमा समावेश गर्छ।

इन्टरफेसले `Path` मात्र मान्छ, डिस्क्रिप्टर प्रकार, ठेगाना संरचना वा प्लेटफर्म स्थिरांक प्रकट गर्दैन; तल्लो क्षमता सबै ड्राइभरमा सौपार्च गरिन्छ, crate भित्र प्लेटफर्म-सशर्त कम्पाइल एउटा पंक्तिको पनि छैन, र TCP, UDP, DNS, फाइल वा सिङक प्याकेजमा निर्भरता पनि छैन।

ह्यान्डलहरू स्वामित्वका आधारमा व्यवस्थित गरिन्छन्: `connect`, `accept` र `accept_unbound` ले दर्ता गरिएका वा अझै दर्ता नगरिएका ह्यान्डलहरू हस्तान्तरण गर्छन्, `close().await` ले ड्राइभरले बन्द गर्ने काम पूरा गर्ने प्रतीक्षा गर्छ र त्रुटि फर्काउँछ, जबकि विनाशका बेला `sock_drop` मार्फत कल गर्ने थ्रेडमै शून्य आवंटनसहित समकालिक रूपमा रिलिज गरिन्छ। विभाजनबाट बनेका दुवै आधा भागहरूले उही एउटा गार्ड साझा गर्छन्; अन्तिम आधा भाग नष्ट हुँदा मात्र जडान बन्द हुन्छ, त्यसैले एटोमिक गणना वा लक आवश्यक पर्दैन।

## मूल विशेषताहरू

- पाथ बाइन्डिङ र पुराना पाथ: `UnixListener::bind` र `bind_with_backlog` ले पाथलाई केवल `UdsDriver::uds_bind` मा हान्छन्। पुराना एन्ट्रीहरू फिर्ता लिन मिल्ने कि नमिल्ने ड्राइभरले निर्धारण गर्छ, यो प्याकेजले कहिल्यै बेतयारी फाइल मेट्दैन, त्यसैले सुन्नेमा रहेको सकेट वा अकारण फाइलमाथि ढाक्न सक्दैन।
- दुई खालका स्वीकार लुप: `accept_unbound` ले दर्ता नगरिएको ह्यान्डल फर्काउँछ, कलकर्ताले यही कोरमा संभाल्न सक्छ वा पहिले प्लेसमेन्ट नीतिलाई दिन्छ; `accept` यही कोरमा संभाल्छ; `serve` ले जोडहरूलाई स्थानमै अनुक्रमबद्ध रूपमा प्रक्रिया गर्छ; `serve_concurrent` ले प्रत्येक जोडका लागि एउटा यही-कोर कार्य सिर्जना गर्छ, ढिला प्रशोधकले स्वीकार लुपलाई ढिक्का गर्दैन।
- उधारी र स्वामित्व विभाजन: `split` ले `ReadHalf` र `WriteHalf` उधारी दिन्छ, विभाजन गर्दैन, रेफरन्स गणक बढाउँदैन; `into_split` ले दुई स्वतन्त्र स्वामित्व आधा भागहरू दिन्छ, प्रत्येकले साझा गार्ड राख्छ, पढाइ र लेखाइ दुई कार्यमा एकसाथ हुन सक्छ, ह्यान्डल अन्तिम आधा भाग डेस्ट्रक्ट हुँदा बन्द हुन्छ। `OwnedReadHalf::reunite` ले एउटै स्ट्रिमका दुई आधा भागहरूलाई फेरि `UnixStream` मा जोड्छ, क्रस-स्ट्रिम जोडी `ReuniteError` मा दुई आधा भागहरूसहित फर्किन्छ।
- वैकल्पिक ह्यान्डल हस्तान्तरण: ड्राइभरले `UdsHandlePassDriver` कार्यान्वयन गर्दा, `send_with_handle` र `recv_with_handle` ले एउटै सन्देशमा मूल डिस्क्रिप्टरहरूलाई परमाणु रूपमा पठाएर लिन्छन्, एउटै मेसिनका प्रक्रियाहरूमा खुलेका फाइल वा सकेटहरू हस्तान्तरण गर्न।

## मोडुल संरचना

- `src/lib.rs`: मोडुल घोषणा र crate मूल पुन:निर्याण।
- `src/error.rs`: `UdsError` को असफल शाखा `Net`, `Io`, `Closed`, र `std::io::Error` मा रूपान्तरण।
- `src/stream.rs`: `UnixStream`, जडान र नियन्त्रण लिने काम, बन्द गर्ने, ह्यान्डल हस्तान्तरण, तथा विनाशका बेला ह्यान्डलहरू समकालिक रूपमा रिलिज गर्ने।
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` र दुई खालका स्वीकार लुप।
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, आन्तरिक साझा गार्ड र `ReuniteError`।
- `examples/uds_agent.rs`: लम्बाइ-पूर्वलेख फ्रेम भएको सिमुलेटेड SSH Agent अनुरोध-प्रतिक्रिया प्रदर्शन।

## प्रयोग उदाहरण

तलको पूर्ण चल्ने उदाहरण `examples/uds_agent.rs` सँग सम्बन्धित छ, निश्चिततात्मक स्मृति पछाडिमा चल्छ, सबै प्लेटफर्ममा उही व्यवहार देखाउँछ:

```rust
//! Simulated SSH agent request and response over a Unix domain socket.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform. Every message is a `u32` big-endian length followed by
//! that many payload bytes, the framing a real agent uses.

use std::{error::Error, io, path::Path, rc::Rc};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{AsyncReadRent, AsyncWriteRent, DriverCfg};
use hio_uds::{UnixListener, UnixStream};

/// Length of the big-endian frame prefix.
const HEAD_LEN: usize = 4;

/// Payload of one simulated `SSH_AGENTC_SIGN_REQUEST`.
const REQUEST: &[u8] = b"sign this payload";

/// Local path of the simulated agent socket.
const AGENT_PATH: &str = "/tmp/hio_uds_agent_demo.sock";

/// Writes one length-prefixed frame.
async fn write_frame<S: AsyncWriteRent>(sink: &mut S, payload: &[u8]) -> io::Result<()> {
  let len = u32::try_from(payload.len()).expect("frame length fits u32");
  let mut framed = Vec::with_capacity(HEAD_LEN + payload.len());
  framed.extend_from_slice(&len.to_be_bytes());
  framed.extend_from_slice(payload);
  let (res, _buf) = sink.write_all(framed).await;
  res
}

/// Reads one length-prefixed frame.
async fn read_frame<S: AsyncReadRent>(src: &mut S) -> io::Result<Vec<u8>> {
  let (res, head) = src.read_exact(vec![0u8; HEAD_LEN]).await;
  res?;
  let len = usize::try_from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]))
    .expect("frame length fits usize");
  let (res, body) = src.read_exact(vec![0u8; len]).await;
  res?;
  Ok(body)
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // The path is bound once; the driver decides whether a stale entry may be
  // reclaimed, so a live agent is never replaced.
  let listener = UnixListener::bind(core.clone(), Path::new(AGENT_PATH))?;

  exec.block_on(async move {
    // The agent accepts one connection, answers the request and closes.
    let agent_task = spawn_local(async move {
      let mut agent = listener.accept().await?;
      let request = read_frame(&mut agent).await?;
      let mut response = vec![0x0e];
      response.extend_from_slice(&[0x42; 256]);
      write_frame(&mut agent, &response).await?;
      Ok::<_, io::Error>(request)
    });

    // The client connects and splits, so one direction writes while the other
    // reads the reply through the shared half.
    let client = UnixStream::connect(core, Path::new(AGENT_PATH)).await?;
    let (rd, wr) = client.into_split();
    let mut out = &wr;
    write_frame(&mut out, REQUEST).await?;
    let mut src = &rd;
    let response = read_frame(&mut src).await?;

    let request = agent_task.await??;
    assert_eq!(request, REQUEST);
    assert_eq!(response.len(), 257);
    println!("agent answered {} bytes", response.len());
    Ok::<(), io::Error>(())
  })?;
  Ok(())
}
```

## डिजाइन पृष्ठभूमि

स्थानीय स्ट्रिममा नेटवर्क ठेगाना हुँदैन, केवल एउटा पाथ हुन्छ। ठेगानालाई एकीकृत रूपमा `Path` बनाएपछि, कलकर्ताले डिस्क्रिप्टर प्रकार, `sockaddr_un` को कोडिङ विधि वा प्लेटफर्म स्थिरांकहरूको सङ्केत गर्न आवश्यक पर्दैन; बाइन्डिङ, सुन्ने, स्वीकार र जोड सबै `UdsDriver` मा पर्छन्, crate भित्र त्यसैले प्लेटफर्म-सशर्त कम्पाइल छैन।

पुराना पाथको अर्थ ड्राइभरमा सौपार्चेर छ, किनभने यही ड्राइभरलाई मात्र यस प्लेटफर्मको बाइन्डिङ असफलताका कारणहरू थाहा हुन्छ। macOS र Linux ले पहिले एउटा प्रयोग-जोडद्वारा 「कुनै पनि सुन्दैन」 र 「फाइल अझै प्रयोगमा छ」 लाई भिन्न गर्न सक्छन्, Windows को `AF_UNIX` नियम फरक हुन्छ; `hio_uds` ले आफैँ `remove_file` गर्यो भने सुन्नेमा रहेको पाथ वा अकारण फाइल मेट्न सक्छ।

बन्द गर्ने प्रक्रिया रैखिक छ। स्पष्ट `close().await` ले ड्राइभरले काम पूरा गर्ने प्रतीक्षा गर्छ र त्रुटि फर्काउँछ; विनाशका बेला `sock_drop` मार्फत कल गर्ने थ्रेडमै शून्य आवंटनसहित ह्यान्डल समकालिक रूपमा रिलिज हुन्छ, यसले एक्जिक्युटरमा निर्भर हुँदैन, र दुवै मार्गहरूमध्ये कुनैबाट पनि डिस्क्रिप्टर लिक हुँदैन। विभाजन एकल कोरभित्र मात्र हुन्छ: उधारो लिएका आधा भागहरू भनेका केवल दुई साझा सन्दर्भहरू हुन्; स्वामित्व भएका आधा भागहरूले `Rc` मार्फत एउटै गार्ड साझा गर्छन् र अन्तिम आधा भाग नष्ट हुँदा गार्ड समकालिक रूपमा रिलिज हुन्छ। पढ्ने र लेख्ने दिशाहरू एकअर्काबाट स्वतन्त्र छन्, तर तयारी तहले प्रत्येक दिशामा एउटा मात्र प्रतीक्षक राख्छ, त्यसैले दुई कार्यहरूले एउटै दिशाका लागि एकैसाथ प्रतीक्षा गर्न सक्दैनन्।
