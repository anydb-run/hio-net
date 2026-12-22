[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio की TCP परत। यह [hio_net](https://docs.rs/hio_net) की सॉकेट नींव पर लीनियर सॉकेट बिल्डर, लिसनर, कनेक्टेड स्ट्रीम और स्प्लिट हाफ उपलब्ध कराती है, तथा बाइंडिंग, कनेक्शन, प्राप्ति और प्रेषण को एकल-कोर इवेंट लूप में समेटती है।

इंटरफ़ेस को स्वामित्व के अनुसार डिज़ाइन किया गया है: कॉन्फ़िगरेशन मेथड बिल्डर को कंज़्यूम करके लौटाती हैं, `bind`, `listen`, `connect` हैंडल को वैल्यू के रूप में लेते हैं, और स्प्लिट किए गए दोनों हाफ एक ही डिस्क्रिप्टर साझा करते हैं तथा अंतिम हाफ के नष्ट होने पर कनेक्शन बंद कर देते हैं। इसलिए एक ही सॉकेट दो बार पंजीकृत नहीं होता, और हाफों के बीच एटॉमिक काउंटिंग या लॉक की आवश्यकता भी नहीं होती।

बंद करने के दो पथ हैं: स्पष्ट `close().await` ड्राइवर के पूर्ण होने का प्रतीक्षा करता है और बंद की त्रुटि लौटाता है, वियोजन में `sock_drop` के ज़रिए मुख्य थ्रेड पर शून्य आवंटन के साथ हैंडल सिंक रूप से रिलीज़ होता है, इवेंट लूप को ब्लॉक नहीं करता।

## मुख्य विशेषताएँ

- पंचिंग-शैली पुनर्बधन: `TcpSock` में `set_reuse_addr`, `set_reuse_port` से पुनर्बहाली विकल्प सेट होते हैं, `bind` स्थानीय पता खोलकर बाँधता है, `connect` पहले से बंधे हैंडल पर सीधे कनेक्शन करता है, स्थानीय पोर्ट कनेक्शन से पहले और बाद में अपरिवर्तित रहता है। जब बाँधा नहीं गया हो तो `connect` विकल्प पताओं के लिए एक-एक करके नए हैंडल खोलता है, जो असफल हो उसे पहले सिंक रूप से रिलीज़ करके अगला प्रयास करता है; `connect_with` पहला पेलोड हैंडशेक के साथ बाहर ले जाता है और सभी असफलता पथों पर बफ़र लौटाता है।
- दो-मोड लिसनिंग: `TcpListener::bind_reused` पते और पोर्ट दोनों का पुन: उपयोग सक्षम करता है, जिससे कई कोर एक ही पते को बाइंड कर सकते हैं और कर्नेल नए कनेक्शन उनकी अलग-अलग कतारों में बाँटता है; `TcpListener::bind` केवल पते का पुन: उपयोग सक्षम करता है, ताकि पुनः आरंभ हुआ सर्वर सीधे अपना मूल पोर्ट वापस ले सके। `accept_unbound` अभी पंजीकृत नहीं हुआ हैंडल लौटाता है, `accept` उसे वर्तमान कोर में अपने नियंत्रण में लेता है, `serve` उसी जगह क्रमिक रूप से प्रोसेस करता है, और `serve_concurrent` प्रत्येक कनेक्शन के लिए वर्तमान कोर पर एक टास्क स्पॉन करता है। `mesh` फीचर सक्षम करने पर `serve_dispatch` अनबाइंड हैंडल `SockCorePort` को सौंपता है, और प्लेसमेंट नीति उसे सबसे कम लोड वाले वर्कर कोर पर भेजती है।
- कॉम्पैक्ट स्ट्रीम और मैनेज्ड रिसीव: `TcpStream` निष्क्रिय होने पर कर्नेल बफर नहीं रखता; हैंडल, साझा ड्राइवर और पूल का स्वामी तथा एक वैकल्पिक रिसीव विंडो 128 बाइट से कम स्थिति में समा जाते हैं। `recv_managed` ड्राइवर पूल से ब्लॉक उधार लेता है, `AsyncReadManaged::fill_buf` और `consume` सीधे उसी ब्लॉक से पढ़ते हैं, और विंडो खाली होते ही ब्लॉक लौटा दिया जाता है।
- आवश्यकता-आधारित शून्य-कॉपी लेखन: `AsyncWriteRent::write` सदा सामान्य प्रेषण पथ से जाता है; `write_zc` स्पष्ट रूप से शून्य-कॉपी चुनता है, जब पेलोड `SEND_ZC_THRESHOLD` (4096 बाइट) तक पहुँचता है तो ड्राइवर की शून्य-कॉपी प्रेषणा को सौंप देता है, छोटे पेलोड को अब भी कर्नेल में कॉपी किया जाता है, ताकि छोटे फ्रेम के लिए रजिस्ट्रेशन और पूर्ता-प्रतिपूत फ़ंक्शन की लागत से बचा जा सके।
- एटॉमिक-रहित दो-हाफ फुल-डुप्लेक्स: `split` `ReadHalf` और `WriteHalf` उधार देता है, न आवंटन करता है न संदर्भ गिनती बढ़ाता है; `into_split` दो स्वामित्व वाले हाफ देता है, जिनमें से प्रत्येक एक साझा गार्ड रखता है। पढ़ना और लिखना साथ-साथ हो सकता है, और अंतिम हाफ नष्ट होने पर हैंडल बंद हो जाता है। `OwnedReadHalf::reunite` एक ही स्ट्रीम के दोनों हाफों को फिर से `TcpStream` में मिलाता है और अभी तक उपभोग न की गई रिसीव विंडो भी साथ ले आता है; अलग-अलग स्ट्रीम के हाफों को जोड़ने पर दोनों हाफों सहित `ReuniteError` लौटता है।

## फीचर गेटिंग

| फीचर | स्थिति | भूमिका |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| डिफ़ॉल्ट बिल्ड | कोई फीचर नहीं | स्थानीय बाइंडिंग, कनेक्शन, लिसनिंग, स्प्लिटिंग तथा प्राप्ति-प्रेषण; [hio_mesh](https://docs.rs/hio_mesh) पर निर्भरता नहीं |
| `mesh` | गैर-डिफ़ॉल्ट | `TcpListener::serve_dispatch` और `TcpError::Mesh` जोड़ता है, तथा [hio_mesh](https://docs.rs/hio_mesh) निर्भरता जोड़ता है |

## मॉड्यूल संरचना

- `src/lib.rs`: मॉड्यूल घोषणाएँ और क्रेट रूट के पुनः-निर्यात।
- `src/error.rs`: `TcpError` के विफलता वैरिएंट `Net`, `Io`, `Closed`, `ManagedPending` और `Mesh`, तथा `std::io::Error` में रूपांतरण।
- `src/sock.rs`: `TcpSock` बिल्डर तथा बाइंडिंग और कनेक्शन प्रवाह।
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` और तीन प्रकार के कनेक्शन-स्वीकृति लूप।
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, मैनेज्ड रिसीव विंडो और अनुकूली सेंडिंग।
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, आंतरिक साझा गार्ड और `ReuniteError`।
- `examples/tcp_echo.rs`: पुन: उपयोग लिसनिंग, होल-पंचिंग बाइंडिंग, स्प्लिट हाफ से इको और मैनेज्ड रीडिंग का पूरा डेमो।

## उपयोग का उदाहरण

निम्न पूर्ण, चलाने योग्य उदाहरण `examples/tcp_echo.rs` से मेल खाता है:

```rust
//! Echo one payload through a reused listener and a split, full-duplex stream.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, io, net::Ipv4Addr, rc::Rc};

use hio_buf::IoBufExt;
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_tcp::{OwnedReadHalf, OwnedWriteHalf, SEND_ZC_THRESHOLD, TcpListener, TcpSock};
use hio_trait::{AsyncReadManaged, AsyncReadRent, DriverCfg, TcpDriver};

/// Sends the whole initialized prefix through the shared write half.
///
/// A send may accept only part of the payload, so the unsent tail is retried as
/// a slice of the returned buffer.
async fn send<D: TcpDriver>(wr: &OwnedWriteHalf<D>, mut buf: Vec<u8>) -> io::Result<Vec<u8>> {
  let mut sent = 0;
  while sent < buf.len() {
    let (res, view) = wr.write_zc(buf.slice(sent..)).await;
    buf = view.into_inner();
    match res? {
      0 => return Err(io::Error::from(io::ErrorKind::WriteZero)),
      cnt => sent += cnt,
    }
  }
  Ok(buf)
}

/// Echoes every received byte back through the shared halves.
async fn echo<D: TcpDriver>(
  mut rd: &OwnedReadHalf<D>,
  wr: &OwnedWriteHalf<D>,
) -> io::Result<usize> {
  let mut total = 0;
  // One buffer is reused across iterations; a receive replaces its prefix.
  let mut buf = vec![0u8; SEND_ZC_THRESHOLD];
  loop {
    let (res, back) = rd.read(buf).await;
    let cnt = res?;
    buf = back;
    if cnt == 0 {
      return Ok(total);
    }
    total += cnt;
    // `write_zc` takes the zero-copy path at or above 4 KiB and copies below.
    buf = send(wr, buf).await?;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Address and port reuse lets several cores bind the same listening address.
  let listener = TcpListener::bind_reused(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let addr = listener.local_addr()?;

  exec.block_on(async move {
    // Reuse flags let the client pick its local port before connecting, so the
    // bound address survives the handshake.
    let bound = TcpSock::new_v4(core.clone())
      .set_reuse_addr(true)
      .set_reuse_port(true)
      .set_nodelay(true)
      .bind((Ipv4Addr::LOCALHOST, 0))?;
    let local = bound.local_addr()?;
    let client = bound.connect(addr).await?;

    let (server, peer) = listener.accept().await?;
    assert_eq!(peer, local);

    // The server halves run on their own task: one direction reads while the
    // other writes.
    let (rd, wr) = server.into_split();
    let echo_task = spawn_local(async move { echo(&rd, &wr).await });

    // The client writes from its own task while this task reads the echoes.
    let (mut crd, cwr) = client.into_split();
    let payload = vec![b'e'; SEND_ZC_THRESHOLD];
    let writer = spawn_local(async move {
      let buf = send(&cwr, payload).await?;
      Ok::<_, io::Error>((cwr, buf))
    });

    // Managed windows read the echo: fill, copy the bytes, then consume them.
    let mut got = Vec::with_capacity(SEND_ZC_THRESHOLD);
    while got.len() < SEND_ZC_THRESHOLD {
      let window = crd.fill_buf().await?;
      if window.is_empty() {
        return Err(io::Error::new(
          io::ErrorKind::UnexpectedEof,
          "echo ended before the payload came back",
        ));
      }
      let cnt = window.len().min(SEND_ZC_THRESHOLD - got.len());
      got.extend_from_slice(&window[..cnt]);
      crd.consume(cnt);
    }

    let (cwr, echoed) = writer.await??;
    assert_eq!(echoed, got);

    // Rejoining the halves restores one stream, which is closed explicitly.
    let stream = crd.reunite(cwr).expect("halves belong to the same stream");
    stream.close().await?;

    let total = echo_task.await??;
    assert_eq!(total, SEND_ZC_THRESHOLD);
    println!("echoed {total} bytes");

    // The same address stays reusable: a second live listener shares `addr`.
    let second = TcpListener::bind_reused(core, addr)?;
    assert_eq!(second.local_addr()?, addr);

    second.close().await?;
    listener.close().await?;
    Ok(())
  })?;
  Ok(())
}
```

## डिज़ाइन की पृष्ठभूमि

डिस्क्रिप्टर केवल एक बार पंजीकृत हो सकता है; यह बाधा इंटरफ़ेस का आकार तय करती है। `TcpSock` का `bind` स्वयं को कंज़्यूम करके लौटाता है; पहले से बाइंड किए मान को दोबारा बाइंड करने पर `InvalidInput` मिलता है; `listen` और `connect` हैंडल को वैल्यू के रूप में ले लेते हैं, जिससे कॉल करने वाला हैंडल सौंपने के बाद उसका उपयोग नहीं कर सकता। होल पंचिंग के लिए ज़रूरी तीन चरण पुन: उपयोग विकल्प, स्थानीय पते की बाइंडिंग और पीयर से कनेक्शन के रूप में तय कर दिए गए हैं।

एक ही पते पर लिसनर बाइंड होने पर कर्नेल नए कनेक्शन अलग-अलग कतारों में वितरित करता है, और कोरों के बीच कार्यभार बाँटने के लिए कोई डेटा स्थानांतरण नहीं करना पड़ता। `accept_unbound` अभी पंजीकृत नहीं हुआ हैंडल लौटाता है, इसलिए प्लेसमेंट नीति किसी भी कोर के उसे अपने नियंत्रण में लेने से पहले लक्ष्य पता देख सकती है; `serve_dispatch` हैंडल सीधे वर्कर कोर को सौंपता है, जिससे पहले रिसीविंग कोर पर पंजीकृत करने और फिर माइग्रेट करने की राउंड-ट्रिप बच जाती है।

स्ट्रीम कर्नेल बफ़र को असली ज़रूरत होने तक टालती है। प्रबंधित ग्रहण पूल ब्लॉक से एक पठन लाता है, विंडो खपत होते ही तुरंत लौटाता है, निष्क्रिय कनेक्शन ब्लॉक नहीं घेरते; सामान्य पठन अभी भी कॉलर के बफ़र को उधार लेता है। शून्य-कॉपी प्रेषण को स्मृति रजिस्टर करके पूर्ति का प्रतीक्षा करना पड़ता है, स्थिर लागत छोटे पेलोड पर फ़ायदेमंद नहीं है, इसलिए `write_zc` शून्य-कॉपी और कॉपी के बीच `SEND_ZC_THRESHOLD` पर स्विच करता है; `AsyncWriteRent::write` इस स्विच में भागीदारी नहीं करता, सदा सामान्य प्रेषण से जाता है।

विभाजन केवल एकल कोर के भीतर होता है। उधार आधा भाग संदर्भ गणक नहीं धारण करता; स्वामित्व आधा भाग `Rc` से एक रक्षक साझा करता है, अंतिम आधा भाग का वियोजन होने पर सिंक रूप से रिलीज़ होता है। पठन और लेखन दिशाएँ स्वतंत्र हैं, परंतु तैयारी स्तर पर प्रत्येक दिशा में केवल एक प्रतीक्षुक रहता है, दो कार्य एक ही दिशा पर एक साथ प्रतीक्षा नहीं कर सकते। रक्षक `sock_drop` के ज़रिए कॉलिंग थ्रेड पर सिंक रूप से हैंडल रिलीज़ करता है, कार्य नहीं आवंटित करता, एक्ज़ी्यूटर पर निर्भर नहीं करता, और लीक नहीं होता।
