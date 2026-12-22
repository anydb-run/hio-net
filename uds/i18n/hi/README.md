[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio की Unix डोमेन सॉकेट परत। यह [hio_trait](https://docs.rs/hio_trait) के `UdsDriver` पाथ इंटरफ़ेस पर कनेक्टेड स्ट्रीम, लिस्नर तथा रीड/राइट आधांश प्रदान करती है, जिससे स्थानीय IPC, SSH Agent जैसे एक ही मशीन के भीतर की संचार एकल-कोर इवेंट लूप में समाहित हो जाती है।

इंटरफ़ेस केवल `Path` को मान्यता देता है; डिस्क्रिप्टर प्रकार, एड्रेस संरचना या प्लेटफ़ॉर्म स्थिरांक प्रकट नहीं होते। निम्न-स्तरीय क्षमताएँ समस्त ड्राइवर को सौंपी गई हैं; crate में एक भी पंक्ति प्लेटफ़ॉर्म-निर्भर संयोजन नहीं है, न TCP, UDP, DNS, फ़ाइल या सिंक्रोनस पैकेज पर निर्भरता।

हैंडल स्वामित्व के आधार पर प्रबंधित होते हैं: `connect`, `accept` और `accept_unbound` पंजीकृत या अगृहीत हैंडल सौंपते हैं, `close().await` ड्राइवर के बंद करने पूरी होने की प्रतीक्षा करके त्रुटि लौटाता है, विनाश `sock_drop` के माध्यम से कॉल करने वाली थ्रेड में शून्य आवंटन के साथ सिंक्रोनस रूप से रिलीज़ होता है। विभाजित दोनों अर्धभाग एक ही गार्ड साझा करते हैं, आखिरी अर्धभाग के विनाश पर ही कनेक्शन बंद होता है, इसलिए एटॉमिक काउंटर या लॉक की आवश्यकता नहीं है।

## मूल विशेषताएँ

- पाथ बाइंडिंग तथा अवशेष पाथ: `UnixListener::bind` और `bind_with_backlog` केवल पाथ को `UdsDriver::uds_bind` को सौंपते हैं। अवशेष एंट्री पुनर्प्राप्त की जा सकती है या नहीं, यह निर्णय ड्राइवर लेता है; यह पैकेज कभी अंधाधुंध फ़ाइलें हटाता नहीं है, अतः सक्रिय सुनते सॉकेट या अविधुत फ़ाइल पर अधिलेखन नहीं होता।
- दो प्रकार के अग्रहण चक्र: `accept_unbound` अपंजीकृत हैंडल लौटाता है—कॉलर इसे वर्तमान कोर पर ग्रहण कर सकता है या पहले प्लेसमेंट नीति को सौंप सकता है; `accept` वर्तमान कोर पर ग्रहण करता है; `serve` उसी स्थान पर क्रमिक रूप से कनेक्शन प्रबंधित करता है; `serve_concurrent` प्रत्येक कनेक्शन के लिए एक लोकल-कोर टास्क व्युत्पन्न करता है, धीमे प्रोसेसर अग्रहण चक्र को नहीं रोकते।
- उधार तथा मालिकाना विभाजन: `split` `ReadHalf` और `WriteHalf` का उधार देता है—कोई आवंटन नहीं, संदर्भ-गणना नहीं बढ़ती; `into_split` दो मालिकाना आधांश प्रदान करता है, प्रत्येक में एक साझा गार्ड होता है; पढ़ना और लिखना एक साथ दो टास्क में चल सकते हैं, हैंडल अंतिम आधांश के विघटन पर बंद होता है। `OwnedReadHalf::reunite` एक ही स्ट्रीम के दो आधांश को पुनः `UnixStream` में मिला देता है; पार-स्ट्रीम युग्मन पर दो आधांश सहित `ReuniteError` लौटता है।
- वैकल्पिक हैंडल हस्तांतरण: जब ड्राइवर `UdsHandlePassDriver` कार्यान्वयन करता है, `send_with_handle` और `recv_with_handle` एक संदेश में एटोमिक रूप से नेटिव डिस्क्रिप्टर का भेजना/प्राप्त करना करते हैं, ताकि खोली गई फ़ाइल या सॉकेट को उसी मशीन की प्रक्रिया को सौंपा जा सके।

## मॉड्यूल संरचना

- `src/lib.rs`: मॉड्यूल घोषणाएँ तथा crate मूल पुनः-निर्याण।
- `src/error.rs`: `UdsError` की असफलता-शाखाएँ `Net`, `Io`, `Closed`, तथा `std::io::Error` में रूपांतरण।
- `src/stream.rs`: `UnixStream`, कनेक्शन और टेकओवर, बंद करना, हैंडल हस्तांतरण, तथा विनाश पर हैंडल का सिंक्रोनस रिलीज़।
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` तथा दो प्रकार के अग्रहण चक्र।
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, आंतरिक साझा गार्ड तथा `ReuniteError`।
- `examples/uds_agent.rs`: लंबाई-प्रतिबिम्ब फ्रेम वाला नक़ल SSH Agent अनुरोध-प्रतिक्रिया प्रदर्शन।

## उपयोग उदाहरण

नीचे पूर्ण चालित उदाहरण `examples/uds_agent.rs` से संबंधित है; यह निश्चितता-संभावनात्मक स्मृति बैकएंड पर चलता है, सभी प्लेटफ़ॉर्म पर समान प्रदर्शन करता है:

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

## डिज़ाइन पृष्ठभूमि

स्थानीय स्ट्रीम में नेटवर्क एड्रेस नहीं, केवल एक पाथ होता है। एड्रेस को `Path` में एकरूपीकृत करने के बाद, कॉलर को डिस्क्रिप्टर प्रकार, `sockaddr_un` की एन्कोडिंग-विधि या प्लेटफ़ॉर्म स्थिरांक की जानकारी नहीं चाहिए; बाइंडिंग, सुनना, अग्रहण तथा कनेक्शन समस्त `UdsDriver` पर निहित हैं, अतः crate में प्लेटफ़ॉर्म-निर्भर संयोजन नहीं है।

अवशेष पाथ के अर्थ को ड्राइवर को छोड़ा गया है, क्योंकि केवल ड्राइवर को इस प्लेटफ़ॉर्म पर बाइंडिंग-विफलता का कारण पता होता है। macOS और Linux में एक संचालन-संपर्क द्वारा "कोई सुन नहीं रहा" और "फ़ाइल अभी उपयोग में है" का भेद किया जा सकता है; Windows के `AF_UNIX` नियम भिन्न हैं; यदि `hio_uds` स्वयं `remove_file` चलाए, तो सक्रिय सुनते पाथ या अविधुत फ़ाइल हट सकती है।

बंद करना रैखिक है। स्पष्ट `close().await` ड्राइवर के पूर्ण होने की प्रतीक्षा करके त्रुटि लौटाता है; विनाश `sock_drop` के माध्यम से कॉल करने वाली थ्रेड में शून्य आवंटन के साथ सिंक्रोनस रूप से हैंडल रिलीज़ करता है, एक्सिक्युटर पर निर्भर नहीं, और दोनों पथों में डेस्क्रिप्टर लीक नहीं होता। विभाजन केवल एकल कोर के भीतर होता है: बोरो अर्धभाग केवल दो साझा संदर्भ हैं; ओनरशिप अर्धभाग `Rc` से एक गार्ड साझा करता है, आखिरी अर्धभाग के विनाश पर सिंक्रोनस रिलीज़ होती है। पढ़ने और लिखने की दिशाएँ अलग-अलग स्वतंत्र हैं, परंतु रेडीनेस लेयर में प्रत्येक दिशा में केवल एक वेटर रखा जाता है, दो कार्य एक ही दिशा में एक साथ प्रतीक्षा नहीं कर सकते।
