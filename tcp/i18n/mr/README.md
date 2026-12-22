[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio चा TCP टप्पा. [hio_net](https://docs.rs/hio_net) च्या सॉकेट पायावर तो रेषीय सॉकेट बिल्डर, लिस्नर, कनेक्टेड स्ट्रीम व स्प्लिट अर्धभाग प्रदान करतो, व बाइंड, कनेक्ट, रिसेव्ह व सेंड हे सर्व एकल-कोर इव्हेंट लूपमध्ये समेटवतो.

इंटरफेस स्वतंत्रतेनुसार (ownership) डिझाइन केले आहे: कॉन्फिगरेशन पद्धती बिल्डर खपवून परत देतेत, `bind`, `listen`, `connect` हँडल व्हॅल्यूनुसार हस्तांतरण करतात, विभागलेल्या दोन अर्धभागांना एकच डिस्क्रिप्टर सामायिक असून शेवटचा अर्धभाग विनासृत झाल्यावर कनेक्शन बंद होते. त्यामुळे एकाच सॉकेटची नोंद दोनदा केली जात नाही, व अर्धभागांमध्ये अटॉमिक काउंटर्स किंवा लॉक्सची गरजही उरत नाही.

बंद करण्याचे दोन मार्ग आहेत: स्पष्ट `close().await` ड्रायव्हर पूर्ण होण्याची आणि बंद करणे त्रुटी परत येण्याची वाट पाहतो, तर डीस्ट्रक्टरने `sock_drop` द्वारे मुख्य थ्रेडवर शून्य आवंटनाने हँडल समक्रमितपणे मुक्त केला जातो, इव्हेंट लूप ब्लॉक होत नाही.

## मुख्य वैशिष्ट्ये

- होल-पंचिंग शैली पुनर्वापर बंधन: `TcpSock` ने `set_reuse_addr`, `set_reuse_port` वापरून पुनर्वापराचे पर्याय सेट केले जातात, `bind` केल्याने स्थानिक पत्ता उघडून बंधित केला जातो, `connect` ने आधीच बंधित असलेल्या हँडलवर थेट कनेक्शन स्थापित होते, स्थानिक पोर्ट कनेक्शनपूर्वी आणि कनेक्शननंतर दोन्ही वेळी अपरिवर्तित राहतो. बंधित नसताना, `connect` ने उमेदवार पत्त्यांनुसार नवीन हँडल एकपाठून उघडले जातात, अपयशी प्रयत्न आधी समक्रमितपणे मुक्त केल्यानंतर पुढील प्रयत्न केला जातो; `connect_with` ने पहिला पेलोड हँडशेकेच्याबरोबर बाहेर सोडतो आणि सर्व अपयशी मार्गांवर बफर परतवतो.
- डुअल-मोड लिस्टनिंग: `TcpListener::bind_reused` पत्ता व पोर्ट पुनर्वापर दोन्ही सुरू करते, अनेक कोर एकाच पत्त्यावर बाइंड करू शकतात, कर्नल नवीन कनेक्शन त्यांच्या स्वतःच्या क्यूमध्ये विभाजित करते; `TcpListener::bind` फक्त पत्ता पुनर्वापर सुरू करते, पुनरारंभ केलेल्या सर्व्हरला मूळ पोर्ट थेट परत घेण्यासाठी. `accept_unbound` नोंदवलेला नसलेला हँडल परत देतो, `accept` स्थानिक कोरवर स्वीकारतो, `serve` त्याच ठिकाणी सिरियल प्रोसेसिंग करते, `serve_concurrent` प्रत्येक कनेक्शनसाठी स्थानिक कोर टास्क वाढवतो. `mesh` फीचर सुरू केल्यावर, `serve_dispatch` बाइंड न केलेले हँडल `SockCorePort` ला देतो, व प्लेसमेंट पॉलिसी त्या सर्वाधिक कार्यप्रसाराच्या वर्कर कोरकडे पाठवते.
- संक्षिप्त स्ट्रीम व व्यवस्थापित प्राप्ती: `TcpStream` सुटकेत कर्नल बफर धरून राहत नाही; हँडल, सामायिक ड्राइव्हर व पूल मालक आणि एक वैकल्पिक रिसिव्ह विंडो १२८ बायटहून कमी स्थितीमध्ये मावळते. `recv_managed` ड्राइव्हर पूलमधून ब्लॉक कर्ज घेतो, `AsyncReadManaged::fill_buf` व `consume` त्या ब्लॉकवर थेट वाचतात, विंडो खाली आल्यावर ब्लॉक परत दिला जातो.
- आवश्यकतेनुसार शून्य-कॉपी लेखन: `AsyncWriteRent::write` ने हमिर्ने सामान्य प्रेषण मार्ग वापरला जातो; `write_zc` ने स्पष्टपणे शून्य-कॉपी निवडतो, जेव्हा पेलोड `SEND_ZC_THRESHOLD` (४०९६ बाइट्स) गाठतो तेव्हा ड्रायव्हरच्या शून्य-कॉपी प्रेषणाला हक्क सोपवला जातो, लहान पेलोड अजूनही कर्नेलमध्ये कॉपी केले जातात, यामुळे लहान फ्रेम्ससाठी नोंदणी आणि पूर्णता कॉलबॅकचा खर्च टाळला जातो.
- शून्य-अटॉमिक ड्युअल-हाफ फुल-डुप्लेक्स: `split` `ReadHalf` व `WriteHalf` उधारा देतो, अॅलॉकेशन न करता व रेफरन्स काउंट वाढवत नाही; `into_split` दोन स्वतंत्रता अर्धभाग देतो ज्यांपैकी प्रत्येक सामायिक गार्ड धरून राहते, वाचन व लेखन एकाच वेळी चालू असू शकतात, हँडल शेवटचा अर्धभाग विनासृत झाल्यावर बंद होतो. `OwnedReadHalf::reunite` एकाच स्ट्रीमचे दोन अर्धभाग परत `TcpStream` मध्ये एकत्र करते, व अजून खपवले नसलेले रिसिव्ह विंडो घेऊन जाते; क्रॉस-स्ट्रीम जोडीकार्यासाठी दोन अर्धभागांसह `ReuniteError` परत दिले जाते.

## फीचर गेटिंग

| फीचर     | स्थिती   | कार्य                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| डिफॉल्ट बिल्ड | फीचर नाही | स्थानिक बाइंड, कनेक्ट, लिस्टन, स्प्लिट व पाठवणे-प्राप्ती, [hio_mesh](https://docs.rs/hio_mesh) वर अवलंबून नाही                          |
| `mesh`   | नेहेमी | `TcpListener::serve_dispatch` व `TcpError::Mesh` जोडते, [hio_mesh](https://docs.rs/hio_mesh) अवलंबित्व आणते |

## मॉड्यूल रचना

- `src/lib.rs`: मॉड्यूल घोषणा व crate मूळ पुन्हा-निर्यात.
- `src/error.rs`: `TcpError` च्या अपयश शाखा `Net`, `Io`, `Closed`, `ManagedPending` व `Mesh`, तसेच `std::io::Error` मध्ये रूपांतर.
- `src/sock.rs`: `TcpSock` बिल्डर व बाइंड, कनेक्ट प्रक्रिया.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` व तीन स्वीकार लूप.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, व्यवस्थापित रिसिव्ह विंडो व अनुकूलनशील सेंड.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, अंतर्गत सामायिक गार्ड व `ReuniteError`.
- `examples/tcp_echo.rs`: पुनर्वापर लिस्टनिंग, होल-पंचिंग बाइंडिंग, स्प्लिट अर्धभाग इको व व्यवस्थापित वाचन यांचा पूर्ण डेमो.

## वापराचे उदाहरण

खालील पूर्ण चालू उदाहरण `examples/tcp_echo.rs` वर आधारित आहे:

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

## डिझाइन पार्श्वभूमी

डिस्क्रिप्टर एकदाच नोंदवता येतो, ही मर्यादा इंटरफेसच्या रूपा ठरवते. `TcpSock` ची `bind` स्वतःला खपवून परत देते, आधी बाइंड केलेल्या मूल्याला पुन्हा बाइंड केल्यास `InvalidInput` मिळते; `listen` व `connect` हँडल व्हॅल्यूनुसार घेऊन जातात, कॉलर हस्तांतर्यानंतर पुढे वापरू शकत नाही. होल-पंचिंगसाठी आवश्यक असलेल्या तीन पायऱ्या पुनर्वापर पर्याय, स्थानिक पत्ता बाइंड, दुसऱ्या प्रेअरशी कनेक्ट अशी ठरवल्या आहेत.

लिस्नर एकाच पत्त्यावर बाइंड केला असता, कर्नल नवीन कनेक्शन वेगवेगळ्या क्यूमध्ये वाटप करण्याची जबाबदारी घेतो; क्रॉस-कोर विभाजनमुळे डेटा कॉपी होत नाही. `accept_unbound` नोंदवलेला नसलेला हँडल परत देतो, त्यामुळे प्लेसमेंट पॉलिसीला कोणताही कोर स्वीकारण्याआधी लक्ष्य पत्ता पाहता येतो; `serve_dispatch` हँडल थेट वर्कर कोरकडे देतो, आधी रिसेव्ह कोरवर नोंद करून नंतर स्थानांतरित करण्याच्या वळणापासून बचाव होतो.

स्ट्रीमने कर्नेल बफर्स खरोखर आवश्यक होत असतानापर्यंत मागे टाकले आहेत. व्यवस्थापित प्राप्तिकरणने पूल ब्लॉक वापरून एक वाचन संभालते, विंडोने वापरून संपवल्यानंतर त्वर परतवले जाते, निष्क्रिय कनेक्शन ब्लॉक व्यापत नाहीत; सामान्य वाचन अजूनही कॉलरच्या बफरचा उधार घेत राहतो. शून्य-कॉपी प्रेषणाला मेमरी नोंदणी आणि पूर्णतेची वाट पाहणे आवश्यक असते, स्थिर खर्च लहान पेलोडवर लावणे फائدदेशक नाही, म्हणून `write_zc` ने `SEND_ZC_THRESHOLD` ला शून्य-कॉपी आणि कॉपीमध्ये बदल करतो; `AsyncWriteRent::write` त्या बदलात सहभागी होत नाही, हमिर्ने सामान्य प्रेषण वापरतो.

विभाजन फक्त एका कोरमध्येच घडते. उधार घेलेली आर्धी संदर्भ-गणक धरत नाही; मालकी आर्धीने `Rc` वापरून एक गार्ड समुक्त केला जातो, शेवटीची आर्धी डीस्ट्रक्ट झाल्यावर समक्रमितपणे मुक्त केले जाते. वाचन आणि लेखन दिशा स्वतंत्र असतात, पण तयारी स्तर प्रत्येक दिशेसाठी फक्त एक प्रतीक्षक ठेवतो, दोन कार्ये एकाच दिशेवर एकत्र प्रतीक्षा करू शकत नाहीत. गार्डने `sock_drop` वापरून कॉलिंग थ्रेडवर हँडल समक्रमितपणे मुक्त केला जातो, कार्य आवंटित करत नाही, एक्झेक्टरवर अवलंबून नाही, आणि लीक होत नाही.
