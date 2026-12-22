[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio ची यूनिक्स डोमेन सोकेट पातळी. ही [hio_trait](https://docs.rs/hio_trait) मधील `UdsDriver` पाथ इंटरफेसवर जोडलेल्या स्ट्रीम्स, लिस्टनर आणि वाचन-लिखन अर्धभाग पुरवते, आणि स्थानिक IPC, SSH Agent यांसारख्या एकाच मशीनवरील संवादांना एकल-न्युक्लस इव्हेंट लूपमध्ये सामावून घेते.

इंटरफेस फक्त `Path` मानते, डिस्क्रिप्टर प्रकार, पत्ता संरचना किंवा प्लॅटफॉर्म स्थिरांक बाहेर काढत नाही; मूलभूत क्षमता सर्व चालकाला सौभार करण्यात येतात, क्रेटमध्ये प्लॅटफॉर्म-प्रतिबंधित संश्लेषणाची एकही ओळ नाही, आणि TCP, UDP, DNS, फाइल किंवा सिंक पॅकेजवर अवलंबून नाही.

हँडल मालकीयेनुसार व्यवस्थापित केले जातात: `connect`, `accept` आणि `accept_unbound` नोंद केलेला किंवा अद्याप नोंद न केलेला हँडल देतात, `close().await` ड्रायव्करने बंद करण्याची प्रक्रिया पूर्ण होईपर्यंत प्रतीक्षा करतो आणि त्रुटी परत करते, विनाश `sock_drop` द्वारे कॉलिंग थ्रेडवर शून्य अलाउक्ेशनने सिंक्रोनस रिहाई करतो. विभाजित केलेले दोन आधे एकाच गार्डचा वापर करतात, शेवटचा अर्धा भाग विनाश होईपर्यंत कनेक्शन बंद केला जात नाही, त्यामुळे अटॉमिक काउंट किंवा लॉकची गरज नाही.

## मुख्य वैशिष्ट्ये

- पाथ बंधन आणि जुने पाथ: `UnixListener::bind` आणि `bind_with_backlog` फक्त पाथ `UdsDriver::uds_bind` कडे देतात. जुनी नोंद पुन्हा वापरायची आहे का हे ठरवण्याचे काम चालकाला सोपवले आहे, या पॅकेजकडून कधीही विनाधन फाइल काढून टाकली जात नाही, त्यामुळे सध्या लिस्टन करत असलेले सोकेट किंवा अनंमिक फाइल वर लिहिले जात नाही.
- दोन स्वीकारन लूप: `accept_unbound` अद्याप नोंदवले नसलेला हँडल परत देतो, कॉल करणारा सध्याच्या न्युक्लसवर तो जतन करू शकतो किंवा आधी प्लेसमेंट धोरणाकडे देऊ शकतो; `accept` सध्याच्या न्युक्लसवर जतन करतो; `serve` त्याच जागी कनेक्शन एकत्रित प्रक्रिया करतो; `serve_concurrent` प्रत्येक कनेक्शनसाठी एक सध्या-न्युक्लस कार्य निर्माण करतो, मंद प्रोसेसर स्वीकारन लूपला मागोवा घेण्यात येत नाही.
- बॉरो आणि मालकी विखोळणी: `split` `ReadHalf` आणि `WriteHalf` उधार करते, वितरण करत नाही, संदर्भ मोजदाद वाढवत नाही; `into_split` दोन स्वतंत्र मालकी अर्धभाग बाहेर देतो, प्रत्येक एका सामायिक पालकाचा वापर करतो, वाचन आणि लिखन दोन वेगवेगळ्या कार्यांमध्ये एकवर्त चालू असू शकतात, हँडल शेवटचा अर्धभाग विनाश होताना बंद होतो. `OwnedReadHalf::reunite` एकाच स्ट्रीमचे दोन अर्धभाग परत `UnixStream` मध्ये जोडतो, विविध स्ट्रीमच्या जोड्यासाठी दोन अर्धभागांसह `ReuniteError` परत देतो.
- ऐच्छिक हँडल हस्तांतरण: चालकाने `UdsHandlePassDriver` अंमलबजावणी केल्यास, `send_with_handle` आणि `recv_with_handle` एका संवादात मूलभूत डिस्क्रिप्टर एकत्रित पाठवत-मिळतात, उघडलेली फाइल किंवा सोकेट समान मशीनवरील प्रक्रियेकडे देण्यासाठी.

## मॉड्यूल रचना

- `src/lib.rs`: मॉड्यूल घोषणा आणि क्रेट मूळ पुनः-निर्यात.
- `src/error.rs`: `UdsError` च्या असफलता शाखा `Net`, `Io`, `Closed`, आणि `std::io::Error` मध्ये रूपांतरण.
- `src/stream.rs`: `UnixStream`, कनेक्शन आणि हद्दी, बंद करणे, हँडल हस्तांतरण, आणि विनाशाच्या वेळी हँडलची सिंक्रोनस रिहाई.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` आणि दोन स्वीकारन लूप.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, आतमकी सामायिक पालक आणि `ReuniteError`.
- `examples/uds_agent.rs`: लांबी-पूर्वाग्रह फ्रेमचा अनुकरण SSH एजंट विनंती-प्रतिसाद प्रदर्शन.

## वापर उदाहरण

खालील पूर्ण चालवता येणारे उदाहरण `examples/uds_agent.rs` शी जुळते, निर्धारक स्मृती बॅकएंडवर चालते, सर्व प्लॅटफॉर्मवर समान वागणुक:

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

## डिझाइन पार्श्वभूमी

स्थानिक स्ट्रीमकडे जाळे पत्ता नाही, फक्त एक पाथ आहे. पत्ता `Path` मध्ये एकरूप केले की, कॉल करणाऱ्याला डिस्क्रिप्टर प्रकार, `sockaddr_un` चे एन्कोडिंग किंवा प्लॅटफॉर्म स्थिरांक माहीत असणे आवश्यक नसते; बंधन, लिस्टन, स्वीकार आणि कनेक्शन सर्व `UdsDriver` वर आधारित आहेत, त्यामुळे क्रेटमध्ये प्लॅटफॉर्म-प्रतिबंधित संश्लेषण नाही.

जुन्या पाथच्या अर्थशास्त्राचे काम चालकाला सोपवले आहे, कारण फक्त चालकाला या प्लॅटफॉर्मवर बंधन असफलतेचे कारण माहीत आहे. macOS आणि Linux एक संभाव्य कनेक्शनने 'कोणी ऐकत नाही' आणि 'फाइल आणखी वापरात आहे' यांच्यात फरक करू शकतात, Windows चे `AF_UNIX` नियम वेगळे आहेत; `hio_uds` ने स्वतः `remove_file` केले असते तर लिस्टन करत असलेला पाथ किंवा अनंमिक फाइल काढून टाकली असती.

बंद करणे रेषीय आहे. स्पष्ट `close().await` ड्रायव्कर पूर्ण होईपर्यंत प्रतीक्षा करतो आणि त्रुटी परत करते; विनाश `sock_drop` द्वारे कॉलिंग थ्रेडवर शून्य अलाउक्ेशनने सिंक्रोनस रिहाई करतो, एक्सिक्युटरवर अवलंबून राहत नाही, दोन्ही मार्गांनी डिस्क्रिप्टर लीक होत नाही. विभाजन फक्त एका कोरमध्ये होते: लोन अर्धा भाग फक्त दोन शेअर्ड संदर्ह आहेत; मालकीयेचा अर्धा भाग `Rc` वापरून एक गार्ड शेअर करतो, शेवटचा अर्धा भाग विनाश होताना सिंक्रोनस रिहाई होते. वाचन आणि लेखन दिशा स्वतंत्रपणे काम करतात, परंतु रेडीनेस स्तरावर प्रत्येक दिशेला फक्त एक अपेक्षक ठेवला जातो, दोन टास्क एकाच दिशेला एकूळ प्रतीक्षा करू शकत नाहीत.
