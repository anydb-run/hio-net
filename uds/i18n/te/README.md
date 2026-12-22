[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio యొక్క Unix డోమెన్ సాకెట్ పొర. ఇది [hio_trait](https://docs.rs/hio_trait) లోని `UdsDriver` పాస్ అంతర్జాతీయం పై కనెక్టెడ్ స్ట్రీమ్‌లు, లీస్నర్లు, అనువాచన-పఠన అర్ధం‌లను అందిస్తుంది, స్థానిక IPC, SSH Agent వంటి ఒకే యంత్రంలో సమాచారాన్ని ఏకకర్ణ ఇవెంట్ లూప్‌లో చేరుస్తుంది.

అంతర్జాతీయం `Path` ను మాత్రమే గుర్తిస్తుంది; వివర్ణక రకం, చిరునామా నిర్మాణం లేదా ప్లాట్‌ఫారం స్థిరాంకాలను బయటపెట్టదు; అంతర్గత దక్షతలు అంతా డ్రైవర్‌కు అప్పగించబడ్డాయి, క్రేట్ లో ఒక వరుస కూడా ప్లాట్‌ఫారం పరిస్థితీబద్ధ సంకలనం లేదు, TCP, UDP, DNS, ఫైల్‌లు లేదా సమకాలిక ప్యాకేజీలపై ఆధారపడదు.

హ్యాండ్‌లెస్‌లు ఓనర్‌షిప్ ఆధారంగా నిర్వహించబడతాయి: `connect`, `accept` మరియు `accept_unbound` రిజిస్టర్ చేయబడిన లేదా ఇంకా రిజిస్టర్ చేయబడని హ్యాండ్‌లెస్‌లను అందిస్తాయి, `close().await` డ్రైవర్ క్లోజర్ పూర్తి చేసుకుని ఎండర్ రిటర్న్ చేసే వరకు వేచి ఉంటుంది, డిస్‌ట్రక్టర్ `sock_drop` ద్వారా కాల్ థ్రెడ్‌లో జీరో-అలొకేషన్ సింక్రొనిస్‌డ్ విడుదల చేస్తుంది. విభజించిన రెండు అర్ధం ఒకే గార్డ్‌ను భాగస్వామ్యం చేస్తాయి, చివరి అర్ధం డిస్‌ట్రక్ట్ అయినప్పుడు మాత్రమే కనెక్షన్ క్లోజ్ అవుతుంది, కాబట్టి అటామిక్ కౌంట్ లేదా లాక్ అవసరం లేదు.

## ప్రధాన లక్షణాలు

- పాస్ బైండింగ్ మరియు పాత పాస్‌లు: `UnixListener::bind` మరియు `bind_with_backlog` పాస్‌ను మాత్రమే `UdsDriver::uds_bind` కు అందిస్తాయి. పాత ఎంట్రీలు రీసైకిల్ చేయదామో లేదో డ్రైవర్ నిర్ణయిస్తుంది, ఈ ప్యాకేజ్ ఎప్పుడూ అంధంగా ఫైల్‌లను తొలగించదు, కాబట్టి లీస్నింగ్‌లో ఉన్న సాకెట్ లేదా సంబంధితం లేని ఫైల్‌లను ఓవర్‌రైట్ చేయదు.
- రెండు అక్సెప్ట్ లూప్‌లు: `accept_unbound` ఇంకా నమోదు చేయని హ్యాండ్‌ల్‌ను తిరిగి ఇస్తుంది, పిలవడాల్సిన వారు ప్రస్తుత కర్ణంలో అనుసరించవచ్చు, ముందుగా ప్లేస్‌మెంట్ క్రియాశీలతకు అప్పగించవచ్చు; `accept` ప్రస్తుత కర్ణంలో అనుసరిస్తుంది; `serve` అదే స్థానంలో క్రమబద్ధంగా కనెక్షన్‌లను ప్రాసెస్ చేస్తుంది; `serve_concurrent` ప్రతి కనెక్షన్‌కు ఒక ప్రస్తుత కర్ణం టాస్క్‌ను ఉత్పత్తి చేస్తుంది, నెమ్మదిగా పనిచేసే ప్రాసెసర్ అక్సెప్ట్ లూప్‌ను ఆపగొట్టదు.
- రిఫరెన్స్ మరియు ఆధిపత్యం విభజన: `split` `ReadHalf` మరియు `WriteHalf` ను రిఫరెన్స్‌గా అందిస్తుంది, ఆలوكేషన్ లేదు, రిఫరెన్స్ సెంట్ కౌంట్ పెరగదు; `into_split` రెండు విభిన్న ఆధిపత్య అర్ధం‌లను అందిస్తుంది, ప్రతి ఒక్కటి పంచుకున్న గార్డ్‌ను కలిగి ఉంటుంది, అనువాచనం మరియు పఠనం రెండు టాస్క్‌లలో ఒకేసారి జరిగవచ్చు, హ్యాండ్‌ల్ చివరి అర్ధం వినశించినప్పుడు మూయబడుతుంది. `OwnedReadHalf::reunite` ఒకే స్ట్రీమ్‌కు చెందిన రెండు అర్ధం‌లను `UnixStream` లోకి వెనక్కి కలుపుతుంది, వేరే స్ట్రీమ్‌ల జోడికి రెండు అర్ధం‌లతో `ReuniteError` తిరిగి ఇస్తుంది.
- ఎంపిక హ్యాండ్‌ల్ వాహకం: డ్రైవర్ `UdsHandlePassDriver` ను అమలు చేసినప్పుడు, `send_with_handle` మరియు `recv_with_handle` ఒకే సందేశంలో అణువుగా నేటివ్ వివర్ణకాలను పంపుతాయి మరియు అందుకుంటాయి, ఒకే యంత్రంలోని ప్రసెస్‌లకు ఖోలించిన ఫైల్ లేదా సాకెట్‌ను అందించడానికి ఉపయోగిస్తాయి.

## మాడ్యుల్ నిర్మాణం

- `src/lib.rs`: మాడ్యుల్ ప్రకటనలు మరియు క్రేట్ మూల రీ-ఎక్స్‌పోర్టు.
- `src/error.rs`: `UdsError` విఫల పరిపాఠనలు `Net`, `Io`, `Closed`, మరియు `std::io::Error` కు మార్పిడి.
- `src/stream.rs`: `UnixStream`, కనెక్షన్ మరియు టేక్‌ఓవర్, క్లోజర్, హ్యాండ్‌లెస్ హాండింగ్, మరియు డిస్‌ట్రక్షన్ సమయంలో సింక్రొనిస్‌డ్ హ్యాండ్‌లెస్ విడుదల.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` మరియు రెండు అక్సెప్ట్ లూప్‌లు.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, అంతర్గత పంచుకున్న గార్డ్ మరియు `ReuniteError`.
- `examples/uds_agent.rs`: పొడవు-ముందుసక్తి ఫ్రేమ్‌లతో సౌరభాన్ని గల SSH Agent అభ్యర్థన-సమాధానం ప్రదర్శన.

## ఉపయోగ ఉదాహరణలు

క్రింది పూర్తిగా చలించే ఉదాహరణ `examples/uds_agent.rs` తో సమానం, ఖచ్చితత్వం గుణాత్మక మెమరీ బ్యాక్‌ఎండ్ పై పనిచేస్తుంది, అన్ని ప్లాట్‌ఫారం‌లలో ఒకే వ్యవహారం:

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

## రూపకల్పన పీఠిక

స్థానిక స్ట్రీమ్‌కు నెట్‌వర్క్ చిరునామా ఉండదు, ఒకే ఒక పాస్ మాత్రమే ఉంటుంది. చిరునామాను `Path` గా ఐక్యం చేసిన తర్వాత, పిలవడాల్సిన వారు వివర్ణక రకం, `sockaddr_un` యొక్క ఎన్‌కోడింగ్ పద్ధతి లేదా ప్లాట్‌ఫారం స్థిరాంకాలను తెలుసుకోవాల్సిన అవసరం లేదు; బైండింగ్, లీస్నింగ్, అక్సెప్ట్ మరియు కనెక్షన్ అన్నీ `UdsDriver` పై ఉన్నాయి, క్రేట్ లో అందువల్ల ప్లాట్‌ఫారం పరిస్థితీబద్ధ సంకలనం లేదు.

పాత పాస్ సార్థకతను డ్రైవర్‌కు అప్పగించడానికి కారణం, ఈ ప్లాట్‌ఫారంలో బైండింగ్ విఫల కారణాలను డ్రైవర్ మాత్రమే తెలుసుకోవచ్చు. macOS మరియు Linux ముందుగా ఒక ప్రోబ్ కనెక్షన్ ద్వారా "ఎవరూ వింటున్నారు" మరియు "ఫైల్ ఇంకా ఉపయోగంలో ఉంది" లను వేరు చేయవచ్చు, Windows యొక్క `AF_UNIX` నియమాలు వేరైనవి; `hio_uds` తాళుగా `remove_file` చేస్తే, లీస్నింగ్‌లో ఉన్న పాస్ లేదా సంబంధితం లేని ఫైల్‌ను తొలగించవచ్చు.

క్లోజర్ లీనియర్. ఇక్సిప్లిషిట్ `close().await` డ్రైవర్ పూర్తి చేసుకుని ఎండర్ రిటర్న్ చేసే వరకు వేచి ఉంటుంది; డిస్‌ట్రక్టర్ `sock_drop` ద్వారా కాల్ థ్రెడ్‌లో జీరో-అలొకేషన్ సింక్రొనిస్‌డ్ హ్యాండ్‌లెస్ విడుదల చేస్తుంది, ఎగ్జెక్యూటర్‌పై ఆధారపడదు, రెండు మార్గాలూ డిస్క్రిప్టర్ లీక్ చేయవు. విభజన ఒకే కోర్‌లో మాత్రమే జరుగుతుంది: బోరో అర్ధం రెండు షేర్డ్ రెఫరెన్స్‌ల మాత్రమే; ఓనర్‌షిప్ అర్ధం `Rc` ద్వారా ఒక గార్డ్‌ను భాగస్వామ్యం చేస్తుంది, చివరి అర్ధం డిస్‌ట్రక్ట్ అయినప్పుడు సింక్రొనిస్‌డ్ విడుదల జరుగుతుంది. రీడ్, రైట్ దిశలు ప్రతి ఒక్కటి స్వతంత్రంగా ఉంటాయి, కానీ రెడీ లెవల్ ప్రతి దిశలో ఒకే వెయిటర్‌ను ఉంచుతుంది, రెండు టాస్క్‌లు ఒకే దిశపై ఒకేసారి వేచి ఉండలేవు.
