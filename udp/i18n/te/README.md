[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio యొక్క UDP పొర. ఇది [hio_net](https://docs.rs/hio_net) యొక్క సాక్‌సెట్ పునాది నిర్మాణం మరియు [hio_trait](https://docs.rs/hio_trait) యొక్క డేటాగ్రామ్ డ్రైవర్ సంధి పై ఆధారపడి, పోర్ట్ పూల్ బైండింగ్, కనెక్టెడ్ సాక్‌సెట్, 64 ప్యాకెట్ బ్యాచ్ సెండ్/రిసీవ్, సెగ్‌మెంటేషన్ మరియు మర్జ్ ఓఫ్‌లోడ్ ట్యూనింగ్, అలాగే హోట్ బర్స్ట్ సమయంలో కోరూటీన్‌లను మార్చకుండా ఉన్న నాన్-బ్లాకింగ్ ఫాస్ట్ పాస్‌ను అందిస్తుంది.

డేటాగ్రామ్ స్టాక్‌కు రెండు వేగాలు ఉన్నాయి. అసింక్ ఇంటర్‌ఫేస్ టాస్క్‌ను స్పర్క్ చేసి, కర్నల్ ప్రగతి సాధించేవరకు ఆగి ఉంటుంది; `try_` సీరీస్ ఒకసారి మాత్రమే సిస్టమ్ కాల్ జారీ చేస్తుంది, సాక్‌సెట్ ఖాళీగా ఉన్నప్పుడు వెంటనే `None` తిరిగి ఇస్తుంది. ఒకే హాండు ఈ రెండూ అందిస్తుంది; రియాక్టర్ ముందుగా అనేక `try_` లను క్రమంగా పంపి క్యూను ఖాళీ చేస్తుంది, నిజంగా ఖాళీ అయినప్పుడు మాత్రమే అసింక్ వేచి ఉండటానికి వెళ్తుంది.

## ముఖ్య లక్షణాలు

- నిరంతర పోర్ట్ పూల్: `UdpSock::bind_pool` `cnt` ఆధారంగా నిరంతర పోర్ట్‌లను బైండ్ చేస్తుంది. పోర్ట్ `P` నిర్దిష్టంగా ఇవ్వబడితే `P, P+1, …` వరుసగా బైండ్ అవుతాయి; పోర్ట్ 0 అయితే ముందుగా ఒక తాత్కాలిక పోర్ట్‌ను బైండ్ చేసి, తర్వాత కర్నెల్ ఎంచుకున్న పోర్ట్‌తో మిగిలిన స్లాట్‌లను బైండ్ చేస్తుంది, ఫలితంగా పూల్‌లోని పోర్ట్‌లు ఎల్లప్పుడూ నిరంతరంగా ఉంటాయి. పోర్ట్‌లు అయిపోతే లేదా ఏదైనా స్లాట్ విఫలమైతే, బైండ్ చేయబడిన అన్ని సాకెట్‌లను సమకాలీకృతంగా విడుదల చేసి, ఫైల్ డిస్క్రిప్టర్‌లు మిగలవు.
- హాండు హ్యాండ్‌వర్ మరియు NAT ట్రవర్సల్: `UdpSock::from_std` అనేది ఇప్పటికే బైనడ్ చేయబడిన స్టాండర్డ్ సాక్‌సెట్‌ను ప్రత్యక్షంగా స్వీకరిస్తుంది, డిస్క్‌రిప్టర్‌ను మళ్లీ తెరవదు, NAT ట్రవర్సల్ దశలో ఎంచుకున్న పోర్ట్ మరియు కర్నల్ స్థితి అలాగే ఉంటాయి; `from_unbound` అనేది ఇంకా రిజిస్టర్ చేయని హాండును స్వీకరిస్తుంది. `connect` అనేది డిఫాల్ట్ పీర్‌ను స్థిరపరుస్తుంది, `into_connected` అనేది అదే హాండును కలిగి ఉన్న `ConnectedUdp` ని అందిస్తుంది, ఇది పీర్ చిరునామాను నిల్వ చేస్తుంది, తరువాతి సెండ్/రిసీవ్‌లలో చిరునామాను పంపాల్సిన అవసరం లేదు.
- ఏకైక సిస్టమ్ కాల్‌తో బ్యాచ్ ప్రాసెసింగ్: `UdpSendBatch` అనేది `BATCH_CAP` (64) పరిమితిలో పేలోడ్ మరియు లక్ష్య చిరునామాను జోడలుగా నిల్వ చేస్తుంది, `UdpRecvBatch` ప్రతి స్లాట్‌కు రైటేబుల్ బఫర్ మరియు ఒక మెటాడేటాను సిద్ధం చేస్తుంది. ఇవి రెండూ వరుసగా `UdpBatch` మరియు `UdpBatchMut` యొక్క ఓనర్‌షిప్ సంధిని అమలు చేస్తాయి, కర్నల్ పేలోడ్‌ను కలిగి ఉన్నప్పుడు బ్యాచ్ కంటైనర్ సేఫ్‌గా తిరిగి ఇవ్వవచ్చు. తిరిగి వచ్చే కౌంట్ అనేది కర్నల్ ఆమోదించిన ప్యాకెట్ల సంఖ్య, క్యూ పొడవు కంటే తక్కువగా ఉండవచ్చు; `drain_front` అనేది పంపిన అంచును తొలగించిన తరువాత మిగిలిన భాగాన్ని పంపడం కొనసాగించవచ్చు, ఖాళీ క్యూ బ్యాచ్ సెండ్ `EmptyBatch` తో తిరస్కరించబడుతుంది మరియు డ్రైవర్‌కు పంపబడదు.
- పూల్ చేసిన రిసీవ్ స్లాట్‌లు: `UdpRecvBatch::from_net_pool` అనేది కర్నల్‌లోని `NetBufPool` నుండి `SizeClass::K2` (2KB, ఒక ఇథర్‌నెట్ ఫ్రేమ్ మరియు ప్రోటోకాల్ హెడ్స్) గ్రేడ్ బ్లాక్‌లను అప్పు తీసుకుంటుంది, స్థిర బర్స్ట్ సమయంలో పూల్ బ్లాక్‌లను మాత్రమే రిసైకిల్ చేస్తుంది, మళ్లీ అలొకేట్ చేయదు. ప్రతి స్లాట్ లోడ్ చేసినప్పుడు ఒకసారి మిమ్ చేయబడుతుంది, అందువల్ల `try_recv_batch` పూర్తి బ్లాక్ క్యాపాసిటీని కర్నల్‌కు సేఫ్‌గా అందించవచ్చు.
- ఓఫ్‌లోడ్ ట్యూనింగ్: `set_gro` అనేది రిసీవ్ మర్జ్‌ను టాగుల్ చేస్తుంది, `gso_max_seg` అనేది సింగిల్ సెగ్‌మెంట్ గరిష్ట పేలోడ్‌ను నివేదిస్తుంది (1 అంటే అండర్‌పోర్ట్ చేయబడలేదు), `set_tos_ecn` అనేది ECN బిట్‌లను మోసే ట్రాఫిక్ క్లాస్ బైట్‌ను సెట్ చేస్తుంది. అండర్‌పోర్ట్ చేయబడని ప్లాట్‌ఫార్మ్‌లు రిక్వెస్ట్‌ను ఆమోదించి మూల ప్రవర్తనను కొనసాగిస్తాయి, కాలర్‌కు ప్లాట్‌ఫార్మ్‌ను గుర్తించాల్సిన అవసరం లేదు.
- నాన్-బ్లాకింగ్ డ్రెయిన్: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` ఖచ్చితంగా `WouldBlock` లేదా `EAGAIN` సమయంలో మాత్రమే `None` తిరిగి ఇస్తాయి, మిగిలిన ఫలితాలు (హార్డ్ ఎర్రర్‌లు వాటితో సహా) `Some` లో క్యాప్‌చర్ చేయబడతాయి, రియాక్టర్ హార్డ్ ఎర్రర్‌లను "ఇప్పుడు డేటా లేదు" అని భావించి మళ్లీ ప్రయత్నించదు. `send_gso` మరియు `try_send_gso` సెగ్‌మెంట్ పొడవు 0 అయినప్పుడు `InvalidSegSize` తో తిరస్కరించి బఫర్‌ను తిరిగి ఇస్తాయి; ఒకసారి `try_send_gso` గరిష్టంగా `BATCH_CAP` సెగ్‌మెంట్‌లను కవర్ చేస్తుంది, పొడవైన బఫర్‌లు తిరిగి వచ్చిన బైట్ల సంఖ్య ప్రకారం కొనసాగిస్తాయి.

## మోడ్యుల్ నిర్మాణం

- `src/lib.rs`: మోడ్యుల్ ప్రకటనలు మరియు క్రేట్ రూట్ ఫ్లాట్ రీ-ఎక్స్‌పోర్ట్‌లు.
- `src/error.rs`: `UdpError` యొక్క విఫల బ్రాంచులు `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, మరియు `std::io::Error` కి ట్రాన్స్‌ఫార్మేషన్.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` మరియు రెండు బ్యాచ్ ఓనర్‌షిప్ అంప్లిమెంటేషన్‌లు.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, క్లోజ్ గార్డ్ మరియు అన్ని సెండ్/రిసీవ్ పాస్‌లు.
- `examples/udp_batch.rs`: 64 ప్యాకెట్ బ్యాచ్ సెండ్, బ్యాచ్ డ్రెయిన్ మరియు సెగ్‌మెంటెడ్ సెండ్‌ యొక్క పూర్తి డెమో.

## ఉపయోగ ఉదాహరణలు

క్రింది పూర్తిగా పనిచేసే ఉదాహరణ `examples/udp_batch.rs` కి సంబంధించినది:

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

## డిజైన్ నేపథ్యం

మల్టీ-పాథ్ అగ్రిగేషన్ యొక్క థ్రూ‌పుట్ రెండు విషయాలపై ఆధారపడుతుంది: ఒకసారి వేక్‌అప్‌తో ఎన్ని డేటాగ్రామ్‌లను తీసుకోవచ్చు, మరియు ఒకసారి సిస్టమ్ కాల్‌లో ఎన్ని పంపవచ్చు. ప్యాకెట్-బై-ప్యాకెట్ అసింక్ సెండ్/రిసీవ్ హోట్ బర్స్ట్ సమయంలో ప్రతి ప్యాకెట్‌కు ఒక స్టేట్ మెషిన్ వేక్‌అప్ చెల్లించబడుతుంది, బ్యాచ్ ఇంటర్‌ఫేస్ 64 డేటాగ్రామ్‌లను ఒక సిస్టమ్ కాల్‌లో నెలుస్తుంది, హార్డ్‌వేర్ సెగ్‌మెంటేషన్ (Linux యొక్క GSO, Windows యొక్క USO, macOS యొక్క `sendmsg_x`) మరియు రిసీవ్ మర్జ్ (GRO/URO/`recvmsg_x`) తో కలిసి, ప్రతి వేక్‌అప్‌తో మోసే బైట్లు అనేక రెట్లు పెరుగుతాయి.

బ్యాచ్ కంటైనర్‌లు అందువల్ల ఫిక్స్డ్ క్యాప్‌తో రూపొందించబడ్డాయి. `BATCH_CAP` అనేది కంపైల్-టైమ్ కన్‌స్టెంట్, రెండు కంటైనర్‌ల టేబుల్ పొడవు కూడా దీని కంటే ఎక్కువ కాదు, బర్స్ట్ సైజ్ ఒకే చోట నియంత్రించబడుతుంది. సెండ్ బ్యాచ్ పేలోడ్ మరియు లక్ష్య చిరునామాను రెండు సమాంతర టేబుల్‌లలో ఉంచుతుంది, ఇండెక్స్‌తో చిరునామాను పొందుతుంది, నిర్మాణాల మధ్య జంప్ అవసరం లేదు; రిసీవ్ బ్యాచ్ ప్రతి స్లాట్‌కు ఒక మెటాడేటాను కేటాయిస్తుంది, మూల చిరునామా, పేలోడ్ పొడవు, ఓఫ్‌లోడ్ సెగ్‌మెంట్ పొడవు మరియు ECN బిట్‌లు ఒకసారి తిరిగి వస్తాయి.

రిసీవ్ స్లాట్‌లు ప్రత్యక్షంగా కర్నల్ పూల్ యొక్క 2KB గ్రేడ్ నుండి వస్తాయి. 1500 బైట్ల MTU మరియు ప్రోటోకాల్ హెడ్స్ ఖచ్చితంగా ఒక బ్లాక్‌లో సరిపోలుతుంది, పూల్ బ్లాక్‌లు బర్స్ట్‌ల మధ్య పునరవలోహనం చేయబడతాయి, స్టేడీ-స్టేట్‌లో రిసీవ్ హీప్ అలొకేషన్‌లు చేయదు. స్లాట్‌లు లోడ్ చేసినప్పుడు మిమ్ చేయబడతాయి, అందువల్ల పూర్తి బ్లాక్ క్యాపాసిటీ ఇనిషియలైజ్డ్ బైట్‌లు, నాన్-బ్లాకింగ్ బ్యాచ్ రిసీవ్ నేరే స్లైస్‌ను కర్నల్‌కు అందించవచ్చు ఇనిషియలైజ్డ్-నాట్ రీడ్ లేకుండా.

నాన్-బ్లాకింగ్ మరియు అసింక్ ఒకే బ్యాచ్ హాండు‌లను పంచుకుంటాయి, తేడా సెమెంటిక్స్‌లో మాత్రమే ఉంటుంది. `try_` సీరీస్ "కేవలం `WouldBlock`/`EAGAIN` మాత్రమే `None`" ని కఠినంగా పాటిస్తుంది, రియాక్టర్ నిజమైన ఎర్రర్‌ను కలపాల్సిన ప్రయత్నంగా భ్రమించదు; అసింక్ ఇంటర్‌ఫేస్ వేచి ఉండటం మరియు వేక్‌అప్‌ను కొనసాగిస్తుంది. కాలర్ ముందుగా డ్రెయిన్ చేసి తరువాత వేచి ఉండవచ్చు, వేక్‌అప్ కౌంట్‌ను బర్స్ట్ కౌంట్‌తో సమాన స్థాయిలోకు తగ్గించవచ్చు.

హ్యాండ్ల్‌లు రేఖీయంగా ఉంటాయి. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` ఏకైక యజమాన్యం అందిస్తాయి; `close` మరియు `into_connected` విలువ ప్రకారం తీసుకుంటాయి; డీస్ట్రక్టర్ `sock_drop` ద్వారా పిలవే ద్రేష్ఠిలో శూన్యం-అలొకేషన్ సమకాలీకృత విడుదల చేస్తుంది, ప్రత్యక్ష `close().await` మాత్రమే డ్రైవర్‌ను అసింక్‌గా మూసివేసి లోపాన్ని తిరిగి ఇస్తుంది, రెండు మార్గలలోనూ డిస్క్రిప్టర్ లీక్‌లు ఉండవు.
