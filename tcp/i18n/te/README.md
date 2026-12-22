[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio యొక్క TCP స్థరం. ఇది [hio_net](https://docs.rs/hio_net) యొక్క సోకెట్ ప్రాథమిక సౌకర్యంపై లీనియర్ సోకెట్ బిల్డర్లు, లిస్టనర్లు, కనెక్టెడ్ స్ట్రీమ్‌లు మరియు స్ప్లిట్ అర్థాలును అందిస్తుంది; బైండ్, కనెక్ట్, రీస్వ్, సెండ్‌ను అన్నిటినీ సింగల్-కోర్ ఈవెంట్ లూప్‌లో చేరుస్తుంది.

ఇంటర్‌ఫేస్‌ను ఆయాస్‌పీర్టీ (ownership) ఆధారంగా రూపొందించారు: కాన్ఫిగరేషన్ మెథడ్‌లు బిల్డర్‌ను ఖర్చు చేసి తిరిగి అందిస్తాయి, `bind`, `listen`, `connect` హాండ్ల్‌ను బై-వ్యూ పంపిస్తాయి, స్ప్లిట్ చేసిన రెండు అర్థాలు ఒకే డెస్క్రిప్టర్‌ను పంచుకుంటాయి, చివరి అర్థం డ్రాప్ అయినప్పుడు కనెక్షన్ మూసిపోతుంది. అందువల్ల ఒకే సోకెట్ రెండుసార్లు రిజిస్టర్ కాలదు, అర్థాల మధ్య అటామిక్ కౌంటర్లు లేదా లాక్‌లు అవసరం లేదు.

మూసివేతకు రెండు మార్గాలు ఉన్నాయి: explicit `close().await` డ్రైవర్ పూర్తి అవడం వరకు అవేట్ చేసి మూసివేత లోపాన్ని తిరిగి అందిస్తుంది; డెస్ట్రక్టర్ మాత్రం `sock_drop` ద్వారా మెయిన్ థ్రెడ్‌పై జీరో-అలోకేషన్‌తో సైనక్‌క్రనస్‌గా హ్యాండ్లే‌ను విడుదల చేస్తుంది, ఈవెంట్ లూప్‌ను బ్లాక్ చేయదు.

## ప్రధాన లక్షణాలు

- పంచ్-స్టైల్ రీయూస్ బైండింగ్: `TcpSock` `set_reuse_addr`, `set_reuse_port` ఉపయోగించి రీయూస్ ఆప్షన్లను సెట్ చేస్తుంది, `bind` లోకల్ అడ్రస్‌ను ఓపెన్‌ చేసి బైండ్ చేస్తుంది, `connect` ఇప్పటికే బైండ్ చేయబడిన హ్యాండ్లే‌పై నేరుగా కనెక్ట్ చేస్తుంది; లోకల్ పోర్ట్ కనెక్షన్ ముందు తర్వాత మార్పు కలదు. బైండ్ లేకపోతే, `connect` ప్రతి క్యాండిడేట్ అడ్రస్‌కు కొత్త హ్యాండ్లే ఓపెన్‌ చేస్తుంది, విఫలమైనది ముందుగా సైనక్‌క్రనస్‌గా విడుదల చేసి తర్వాతిదాన్ని ప్రయత్నిస్తుంది; `connect_with` మొదటి పేలోడ్‌ను హ్యాండ్‌షేక్‌తో కలిసి బయటకు పంపడానికి అనుమతిస్తుంది, అన్ని విఫల మార్గాల్లో బఫర్‌లను తిరిగి అందిస్తుంది.
- డ్యుయల్-మోడ్ లిస్టనింగ్: `TcpListener::bind_reused` అడ్రస్ మరియు పోర్ట్ రెండింటినీ రీయూస్ చేస్తుంది, ఎక్కువ కోర్లు అదే అడ్రస్‌ను బైండ్ చేయగలవు, కర్నెల్ కొత్త కనెక్షన్‌లను వాటి respective యూలస్‌కు పంపుతుంది; `TcpListener::bind` అడ్రస్ రీయూస్ మాత్రమే సెట్ చేస్తుంది, రీస్టార్ట్ అయిన సర్వర్లు అసలు పోర్ట్‌ను తిరిగి పొందడానికి. `accept_unbound` రిజిస్టర్ కాలేని హాండ్ల్‌ను తిరుస్తుంది, `accept` ఈ కోర్‌పై స్వీకరిస్తుంది, `serve` అదే చోట సిరియల్ ప్రాసెసింగ్ చేస్తుంది, `serve_concurrent` ప్రతి కనెక్షన్‌కు ఒక కోర్-టాస్క్‌ను స్పాన్ చేస్తుంది. `mesh` ఫీచర్ చేత, `serve_dispatch` బైండ్ కాలేని హాండ్ల్‌ను `SockCorePort`కు అందిస్తుంది, ప్లేస్మెంట్ పాలసీ సబాన్-లోడ్ వర్కర్ కోర్‌కు పంపుతుంది.
- కాంపాక్ట్ స్ట్రీమ్ మరియు మానిజ్డ్ రిసీవ్: `TcpStream` ఐడిల్‌గా ఉన్నప్పుడు కర్నెల్ బఫర్‌ను ఉంచదు; హాండ్ల్, షేర్డ్ డ్రైవర్ మరియు పూల్ ఓనర్, ఓప్షనల్ రిసీవ్ విండో 128 బైట్‌ల కంటే తక్కువ స్టేట్‌లో ముగుస్తుంది. `recv_managed` డ్రైవర్ పూల్‌నుండి బ్లాక్‌ను లోన్ చేస్తుంది, `AsyncReadManaged::fill_buf` మరియు `consume` ఆ బ్లాక్‌పై నేరుగా చదువుతాయి, విండో ఖాళీ అయినప్పుడు తిరిగి ఇస్తుంది.
- అవసరం వచ్చినప్పుడు జీరో-కాపీ రైటింగ్: `AsyncWriteRent::write` ఎల్లప్పుడూ సాధారణ సెండ్ మార్గంలోనే వెళ్ళుతుంది; `write_zc` explicit గా జీరో-కాపీని ఎంచుకుంటుంది, పేలోడ్ `SEND_ZC_THRESHOLD` (4096 బైట్లు) చేరగానే డ్రైవర్ జీరో-కాపీ సెండ్‌కు అందిస్తుంది, చిన్న పేలోడ్‌లు ఇంకా కెర్నల్‌లోకి కాపీ అవుతాయి, చిన్న ఫ్రేమ్‌ల కోసం రిజిస్ట్రేషన్ మరియు కాంప్లీషన్ కాల్‌బ్యాక్ ఖర్చులను తప్పించుకుంటాయి.
- జీరో-అటామిక్ డ్యుయల్-హాఫ్ ఫుల్-డప్లిక్స్: `split` `ReadHalf` మరియు `WriteHalf`‌ను బ్రో క్ చేస్తుంది, అలొకేషన్ లేదా రిఫ్-కౌంట్ పెంచదు; `into_split` రెండు ఓన్‌డ్ హాఫ్‌లను షేర్డ్ గార్డ్‌తో అందిస్తుంది, రిడ్ మరియు వ్రైట్ ఒకేసారి సాధ్యం, హాండ్ల్ చివరి అర్థం డ్రాప్ అయినప్పుడు మూసిపోతుంది. `OwnedReadHalf::reunite` అదే స్ట్రీమ్‌లో రెండు అర్థాలను `TcpStream`గా కలుపుతుంది, అతీవరించని రిసీవ్ విండో‌ను తీసుకుపోతుంది; క్రాస్-స్ట్రీమ్ జంటలు రెండు అర్థాలతో `ReuniteError` తిరుస్తాయి.

## ఫీచర్ గేట్‌లు

| ఫీచర్     | స్థితి   | పని                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| డిఫాల్ట్ బిల్డ్ | ఫీచర్ లేదు | లోకల్ బైండింగ్, కనెక్షన్, లిస్టనింగ్, స్ప్లిట్ మరియు రిసీవ్-సెండ్, [hio_mesh](https://docs.rs/hio_mesh) పై ఆధారపడదు                          |
| `mesh`   | నాన్-డిఫాల్ట్ | `TcpListener::serve_dispatch` మరియు `TcpError::Mesh` చేరుస్తుంది, [hio_mesh](https://docs.rs/hio_mesh) ఆధారం తీసుకుంటుంది |

## మోడ్యుల్ నిర్మాణం

- `src/lib.rs`: మోడ్యుల్ డిక్లరేషన్‌లు మరియు క్రేట్ రూట్ రీ-ఎక్స్‌పోర్ట్.
- `src/error.rs`: `TcpError` విఫల బ్రాంచులు `Net`, `Io`, `Closed`, `ManagedPending` మరియు `Mesh`, `std::io::Error`కు ట్రాన్స్‌ఫార్మ్.
- `src/sock.rs`: `TcpSock` బిల్డర్ మరియు బైండింగ్, కనెక్షన్ ప్రక్రియలు.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` మరియు మూడు అక్సెప్ట్ లూప్‌లు.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, మానిజ్డ్ రిసీవ్ విండో మరియు అడాప్టివ్ సెండ్.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ఇంటర్నల్ షేర్డ్ గార్డ్ మరియు `ReuniteError`.
- `examples/tcp_echo.rs`: రీయూస్ లిస్టనింగ్, పంచ్-త్రూ బైండింగ్, స్ప్లిట్ హాఫ్ ఎకో మరియు మానిజ్డ్ రిడ్ యొక్క పూర్తి డెమో.

## ఉపయోగ ఉదాహరణలు

క్రింది పూర్తి రన్నబుల్ ఉదాహరణ `examples/tcp_echo.rs`కు సంబంధించినది:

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

## డిజైన్ నేపథ్యం

డెస్క్రిప్టర్ ఒకసారి మాత్రమే రిజిస్టర్ అవ్వగలదు, ఈ పరిమితి ఇంటర్‌ఫేస్ ఆకారాన్ని నిర్ణయిస్తుంది. `TcpSock` యొక్క `bind` తననే ఖర్చు చేసి తిరుస్తుంది, బైండ్ చేయబడిన విలువ మళ్ళీ బైండ్ చేస్తే `InvalidInput` వస్తుంది; `listen` మరియు `connect` హాండ్ల్‌ను బై-వ్యూ తీసుకునిపోతాయి, కాల్‌అర్ తర్వాత ఉపయోగించలేరు. పంచ్-త్రూ‌కు అవసరమైన మూడు దశలు రీయూస్ ఆప్షన్‌లు, లోకల్ అడ్రస్ బైండ్, పెయర్‌కు కనెక్ట్‌గా స్థిరపడ్డాయి.

లిస్టనర్లు అదే అడ్రస్‌ను బైండ్ చేసినప్పుడు, కర్నెల్ కొత్త కనెక్షన్‌లను వేరే యూలస్‌కు పంపే బాధ్యత నిలుపుతుంది, క్రాస్-కోర్ విభజన డేటా కాపీ ఖర్చు చేయదు. `accept_unbound` రిజిస్టర్ కాలేని హాండ్ల్‌ను తిరుస్తుంది, ప్లేస్మెంట్ పాలసీ ఏ కోర్ స్వీకరించే ముందు లక్ష్య అడ్రస్‌ను చూడగలదు; `serve_dispatch` హాండ్ల్‌ను నేరుగా వర్కర్ కోర్‌కు అందిస్తుంది, ముందు రిసీవ్ కోర్‌లో రిజిస్టర్ చేసి తర్వాత మైగ్రేట్ చేయడం అనే రౌండ్-ట్రైప్‌ను నివారించడానికి.

స్ట్రీమ్ కెర్నల్ బఫర్‌ను నిజంగా అవసరమైనప్పుడు వరకు ఆపివేస్తుంది. మేనేజ్డ్ రిసీవ్ పూల్ బ్లాక్‌లను ఒకసారి రీడ్‌కోసం ఉపయోగించుకుంటుంది, విండో ముగిసిన వెంటనే తిరిగి అందిస్తుంది; ఖాళీ కనెక్షన్లు బ్లాక్‌లను ఆక్రమించవు. సాధారణ రీడ్స్ కాల్‌లర్ బఫర్‌ను ఇంకా బోరో చేస్తాయి. జీరో-కాపీ సెండ్‌కు మెమరీని రిజిస్టర్ చేసి కాంప్లీషన్ కోసం ఎంచుకోవడం అవసరం, చిన్న పేలోడ్‌లపై ఫిక్స్డ్ ఖర్చు సరికాదు; `write_zc` అందువల్ల `SEND_ZC_THRESHOLD` ఆధారంగా జీరో-కాపీ మరియు కాపీ మధ్య స్విచ్ చేస్తుంది. `AsyncWriteRent::write` ఆ స్విచ్‌లో పాల్గొనదు, ఎల్లప్పుడూ సాధారణ సెండ్‌లోనే వెళ్ళుతుంది.

విభజన ఒకే కోర్ లోపల మాత్రమే జరుగుతుంది. బోరో చేసిన అర్ధం రిఫరెన్స్ కౌంట్‌ను హోల్డ్ చేయదు; ఓనర్‌షిప్ అర్ధం `Rc` ద్వారా ఒక గార్డుని షేర్ చేస్తుంది, చివరి అర్ధం డెస్ట్రక్ట్ అయినప్పుడు సైనక్‌క్రనస్‌గా విడుదల చేస్తుంది. రీడ్, వ్రైట్ దిశలు ఒక్కోదీ స్వతంత్రం, కానీ రెడీనెస్స్ లేయర్ ప్రతి దిశకు ఒకే ఒక వేటర్‌ను నిలుపుతుంది, రెండు టాస్క్‌లు ఒకే దిశపై సమకాలంలో వేచి ఉండలేవు. గార్డు `sock_drop` ద్వారా కాల్లింగ్ థ్రెడ్‌పై సైనక్‌క్రనస్‌గా హ్యాండ్లే‌ను విడుదల చేస్తుంది, టాస్క్‌లను అలోకేట్ చేయదు, ఎగ్జీక్యూటర్‌పై ఆధారపడదు, లీక్ అయ్యేలా వుండదు.
