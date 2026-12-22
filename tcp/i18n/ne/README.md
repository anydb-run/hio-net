[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio को TCP स्तर। यसले [hio_net](https://docs.rs/hio_net) को सकेट आधारमा रेखीय सकेट बिल्डर, लिस्नर, जोडिएको स्ट्रिम र स्प्लिट आधा-भागहरू प्रदान गर्छ, जसले बाइन्ड, कनेक्ट, रिसेइभ र सेन्डलाई एकल-कोर इभेन्ट लुपमा समेट्छ।

इन्टरफेस स्वामित्व अनुसार डिजाइन गरिएको छ: सेटिङ मेथडहरू बिल्डर खान्छ र फर्काउँछ, `bind`, `listen`, `connect` ले ह्यान्डल मानुसँग पठाउँछन्, स्प्लिट भएका दुई आधा-भागहरूले एउटै डिस्क्रिप्टर साझा गर्छन् र अन्तिम आधा-भाग डीस्ट्रक्ट हुँदा कनेक्सन बन्द हुन्छ। त्यसैले एउटै सकेट दुई पटक रेजिस्टर हुँदैन, र आधा-भागहरूबीच परमाणु गणना वा लक आवश्यक पर्दैन।

बन्द हुनका लागि दुई पथ छन्: स्पष्ट `close().await` ले ड्राइवर पूरा हुनसम्म पर्खिन्छ र बन्द त्रुटि फर्काउँछ, डिस्ट्रक्सन भने `sock_drop` हुँदै मुख्य थ्रेडमा शून्य आवंटनसँग सिङक्रोनस रूपमा ह्यान्डल रिलीज गर्छ, इभेन्ट लुप ब्लक हुँदैन।

## मुख्य विशेषताहरू

- होल-पन्चिङ रीयुज बाउन्डिङ: `TcpSock` ले `set_reuse_addr`, `set_reuse_port` प्रयोग गरेर रीयुज विकल्पहरू सेट गर्छ, `bind` ले स्थानीय ठेगाना खुलाएर बाउन्ड गर्छ, `connect` ले पहिले नै बाउन्ड गरिएको ह्यान्डलमा सिधै कनेक्ट गर्छ, स्थानीय पोर्ट कनेक्सन अघिपछि नबदलिएको रहन्छ। बाउन्ड नगरिएकामा, `connect` ले क्यानडिडेट ठेगानाहरू अनुसार एउटैएउटै गरी नयाँ ह्यान्डल खोल्छ, असफल भएको पटक पहिले सिङक्रोनस रूपमा रिलीज गरेर अर्को प्रयास गरिन्छ; `connect_with` ले पहिलो पेडलोड हाँड्सहकसँगै बाहिर पठाउँछ र सबै असफलता पथहरूमा बफर फिर्ता गर्छ।
- डुअल-मोड लिस्टनिङ: `TcpListener::bind_reused` ले ठेगाना र पोर्ट रिइजु दुवै एउटैपनामा सक्षम बनाउँछ, धेरै कोरहरूले एउटै ठेगाना बाइन्ड गर्न सक्छन्, र केरलले नयाँ कनेक्सनहरूलाई सम्बन्धित क्युमा विभाजन गर्छ; `TcpListener::bind` ले मात्र ठेगाना रिइजु सक्षम बनाउँछ, रिरस्ट सञ्चालन हुने सर्भरले मूल पोर्ट सिधै फिर्ता लिने गरि। `accept_unbound` ले अहिलेसम्म रेजिस्टर नभएको ह्यान्डल फर्काउँछ, `accept` ले यही कोरमा जिम्मा लिन्छ, `serve` ले स्थानीय रूपमा कस्रात्मक प्रशोधन गर्छ, र `serve_concurrent` ले प्रत्येक कनेक्सनको लागि एक कोर-ट्यासक बनाउँछ। `mesh` फिचर सक्षम गरेपछि, `serve_dispatch` ले बाइन्ड नभएको ह्यान्डल `SockCorePort` लाई हस्तान्तरण गर्छ, र प्लेसमेन्ट नीतिले सबैभन्दा कम लोड भएको वर्क-कोरमा पठाउँछ।
- सघन स्ट्रिम र म्यानेज्ड रिसेप्सन: `TcpStream` ले खाली अवस्थामा केरल बफर राख्दैन, ह्यान्डल, साझा ड्राइभ र पूल स्वामी, र एक वैकल्पिक रिसेपसन विन्डो १२८ बाइटभन्दा कमको स्टेटमा समावेश छ। `recv_managed` ले ड्राइभ पूलबाट ब्लक उधारो लिन्छ, `AsyncReadManaged::fill_buf` र `consume` ले त्यही ब्लकमा सिधै पढ्छन्, विन्डो खाली हुँदा तुरुन्तै फिर्ता गर्छ।
- आवश्यकताअनुसार जीरो-कपी लेखन: `AsyncWriteRent::write` सधैं साधारण सन्देश पठाउने पथबाट जान्छ; `write_zc` ले स्पष्ट रूपमा जीरो-कपी छान्छ, पेडलोड `SEND_ZC_THRESHOLD` (४०९६ बाइट) पुग्दा ड्राइवरको जीरो-कपी सन्देश पठाउनेमा हस्तान्तरण गर्छ, साना पेडलोडहरू अझै किर्नेलमा कपी गरिन्छ, साना फ्रेमका लागि दर्ता र सम्पति कलब्याकको खर्च टाल्छ।
- जीरो-एटम दुई-आधा फुल-डुप्लेक्स: `split` ले `ReadHalf` र `WriteHalf` उधारो दिन्छ, कसै पनि अलोकेशन वा रेफरन्स काउन्ट वृद्धि गर्दैन; `into_split` ले दुई स्वामित्व-आधा-भागहरू हस्तान्तरण गर्छ जुन कसै पनि साझा गार्ड राख्छन्, पढ्न र लेख्न एकैपनामा हुन सक्छ, र ह्यान्डल अन्तिम आधा-भाग डीस्ट्रक्ट हुँदा बन्द हुन्छ। `OwnedReadHalf::reunite` ले एउटै स्ट्रिमका दुई आधा-भागहरू फेरि `TcpStream` मा जोड्छ, र अहिलेसम्म खाने नभएको रिसेपसन विन्डो पनि सँगै लैजान्छ; स्ट्रिम-पार जोडीले दुई आधा-भागसहितको `ReuniteError` फर्काउँछ।

## फिचर गेट

| फिचर       | अवस्था | कार्य                                                                                            |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| डिफ़ोल्ट बिल्ड | फिचर नभई | लोकल बाइन्ड, कनेक्ट, लिस्टन, स्प्लिट र रेसिभ/सेन्ड, [hio_mesh](https://docs.rs/hio_mesh) मा निर्भर हुँदैन |
| `mesh` | डिफ़ोल्ट बाहिर | `TcpListener::serve_dispatch` र `TcpError::Mesh` थप्छ, [hio_mesh](https://docs.rs/hio_mesh) निर्भरता ल्याउँछ |

## मोड्युल संरचना

- `src/lib.rs`: मोड्युल घोषणा र क्रेट रूट रि-एक्सपोर्ट।
- `src/error.rs`: `TcpError` का विफलता शाखाहरू `Net`, `Io`, `Closed`, `ManagedPending` र `Mesh`, साथै `std::io::Error` मा रूपान्तरण।
- `src/sock.rs`: `TcpSock` बिल्डर र बाइन्ड, कनेक्ट प्रक्रिया।
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` र तीन प्रकारका अक्सेप्ट लुप।
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, म्यानेज्ड रिसेपसन विन्डो र ढिल्ली-योग्य सेन्ड।
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, आन्तरिक साझा गार्ड र `ReuniteError`।
- `examples/tcp_echo.rs`: रिइजु लिस्टनिङ, पोर्च-थ्रू ब्याइन्डिङ, स्प्लिट आधा-भाग इको र म्यानेज्ड रेडिङको पूर्ण प्रदर्शन।

## प्रयोग उदाहरण

तलको पूर्ण रन-योग्य उदाहरण `examples/tcp_echo.rs` सँग मेल खान्छ:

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

## डिजाइन पृष्ठभूमि

डिस्क्रिप्टर एक पटक मात्र रेजिस्टर गर्न सकिन्छ, यो प्रतिकाराले इन्टरफेसको आकार निर्धारण गर्छ। `TcpSock` को `bind` ले आफैँ खान्छ र फर्काउँछ, बाइन्ड भइसकेको मान फेरि बाइन्ड गर्दा `InvalidInput` आउँछ; `listen` र `connect` ले ह्यान्डल मानुसँग लिइन्छन्, र कलकर्ताले हस्तान्तरण पछि प्रयोग गर्न सक्दैन। पोर्च-थ्रूको लागि आवश्यक तीन चरणहरू रिइजु OPTIONS, लोकल ठेगाना बाइन्ड, र क्यु अगाडिको कनेक्टमा स्थिर भएका छन्।

लिस्नरले एउटै ठेगाना बाइन्ड गर्दा, केरल नयाँ कनेक्सनहरूलाई विभिन्न क्युमा विभाजन गर्दाको जिम्मा जम्मा गर्छ, र कोर-पार बाँडफाँडमा तथ्याङक सार्वजनिक हुँदैन। `accept_unbound` ले अहिलेसम्म रेजिस्टर नभएको ह्यान्डल फर्काउँछ, त्यसैले प्लेसमेन्ट नीतिले कुनै पनि कोरले जिम्मा लिन अघि नै लक्ष्य ठेगाना देख्न सक्छ; `serve_dispatch` ले ह्यान्डल सिधै वर्क-कोरमा हस्तान्तरण गर्छ, र रिसेपसन कोरमा पहिले रेजिस्टर गरेर फेरि सार्ने गोचर टाँसन्छ।

स्ट्रिमले किर्नेल बफर वास्तवमै आवश्यक पर्दासम्म विस्तार गर्छ। क्यारड रिसेप्टले पूल ब्लकबाट एउटा पढाइ बोक्छ, विन्डो खपत पूरा भएर तुरुन्तै फिर्ता गर्छ, सुटिल कनेक्सनले ब्लक ओक्युपाइ गर्दैन; साधारण पढाइले कलरको बफर उधारो लिन्छ। जीरो-कपी सन्देश पठाउनेले मेमोरी दर्ता र सम्पति पर्खन आवश्यक पर्छ, स्थिर खर्च सानो पेडलोडमा पर्दा लाभदायक हुँदैन, त्यसैले `write_zc` ले `SEND_ZC_THRESHOLD` अनुसार जीरो-कपी र कपी बीच स्विच गर्छ; `AsyncWriteRent::write` ले त्यो स्विचमा भाग लिँदैन, सधैं साधारण सन्देश पठाउने पथबाट जान्छ।

स्प्लिट एउटै कोरभित्र मात्र हुन्छ। उधारो आधा भागले रेफरन्स काउन्ट राख्दैन; स्वामित्व आधा भागले `Rc` मार्फत एउटा गार्ड साझेदारी गर्छ, अन्तिम आधा भाग डिस्ट्रक्ट हुँदा सिङक्रोनस रूपमा रिलीज गरिन्छ। पढ्न, लेख्न दिशाहरूले एक-अर्काबाट स्वतन्त्र छन्, तर रेडीनेस लेयरले प्रत्येक दिशामा एक पर्ख्ने मात्र राख्छ, दुईटा टास्क एउटै दिशामा एकैसाथ पर्ख्न सक्दैनन्। गार्ड `sock_drop` हुँदै कल गर्ने थ्रेडमा सिङक्रोनस रूपमा ह्यान्डल रिलीज गर्छ, टास्क आवंटन गर्दैन, एक्सिक्युटरमा निर्भर हुँदैन, र लीक पनि हुँदैन।
