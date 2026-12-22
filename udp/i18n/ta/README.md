[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio-இன் UDP அடுக்கு. இது [hio_net](https://docs.rs/hio_net) சாக்கெட் அடித்தளமும் [hio_trait](https://docs.rs/hio_trait) டேட்டாகிராம் டிரைவர் ஒப்பந்தமும் மேலாக, போர்டு குளம் இணைப்பு, இணைக்கப்பட்ட சாக்கெட், 64-பேக் மொத்த அனுப்பு/பெறு, பிரிவினை மற்றும் இணைப்பு அப்சரேட் சீரமைப்பு, மேலும் வெப்ப புரிவினைகளில் கொரூட் மாற்றமின்றி அசங்கியமான விரைவு பாதை ஆகியவற்றை வழங்குகிறது.

டேட்டாகிராம் அடுக்குக்கு இரண்டு வேகங்கள் உள்ளன. அசங்கியமான இடைமுகம் பணித்தொகையைத் தங்க வைத்து, கர்னல் முன்னேற்றம் கிடைக்கும் வரை எழுப்புகிறது; `try_` தொடர் ஒரே ஒரு சிஸ்டம் அழைப்பை அனுப்புகிறது, சாக்கெட் காலியானால் உடனே `None` திருப்புகிறது. ஒரே கிளாஸால் இரண்டும் கிடைக்கின்றன — ரிஅக்டர் முதலில் சில `try_` களைத் தொடர்ச்சியாக அனுப்பி வரிசையைக் காலி செய்து, உண்மையில் காலி ஆகும்போது மட்டுமே அசங்கியமான காத்திருப்புக்குத் திரும்புகிறது.

## முக்கிய அம்சங்கள்

- தொடர்முனை தொகுதி: `UdpSock::bind_pool` என்பது `cnt` அடிப்படையில் தொடர்முனைகளைப் பிணைக்கும். முனை `P` குறிப்பிடப்பட்டால் `P, P+1, …` முனைகளை வரிசையாகப் பிணைக்கும்; முனை 0 எனில் முதலில் ஒரு தற்காலிக முனையைப் பிணைத்து, பின்னர் கர்னல் தேர்ந்தெடுக்கும் முனையுடன் அடுத்த தளங்களையும் தொடர்ந்து பிணைக்கும், இதனால் தொகுதியிலுள்ள முனைகள் எப்போதும் தொடர்ச்சியாக இருக்கும். முனைகள் நிரப்பப்பட்டால் அல்லது எந்தத் தளமும் தோல்வியடைந்தால், பிணைக்கப்பட்ட அனைத்துச் சோகெட்களும் ஒரே நேரத்தில் விடுவிக்கப்பட்டு, விவரிப்பான் எதுவும் மீதம் இருக்காது.
- கிளாஸ் கைமாற்றமும் டோலுப்பிங்க்கும்: `UdpSock::from_std` இணைக்கப்பட்ட தரவு சாக்கெட்டை நேரடியாகக் கைப்பற்றுகிறது, டிஸ்க்ரிப்டரை மீண்டும் திறப்பது இல்லை, டோலுப்பிங் நிலையில் தேர்ந்தெடுத்த போர்டும் கர்னல் நிலையும் மாற்றமின்றி சேமிக்கப்படுகிறது; `from_unbound` பதிவு செய்யப்படாத கிளாஸைக் கைப்பற்றுகிறது. `connect` இயல்பு சேரிகையை நிலைப்படுத்துகிறது, `into_connected` ஒரே கிளாஸைக் கொண்டிருக்கும் `ConnectedUdp`-ஐ அனுப்புகிறது, இது சேரிகை முகவரியைச் சேமிக்கிறது, பிந்தைய அனுப்பு/பெறல்களில் முகவரி தேவையில்லை.
- ஒரே சிஸ்டம் அழைப்பில் மொத்தம் செயலாக்கம்: `UdpSendBatch` `BATCH_CAP` (64) வரம்புடன் சுமை மற்றும் கோட்பாடு முகவரியை இணையாகச் சேமிக்கிறது, `UdpRecvBatch` ஒவ்வொரு தளத்திற்கும் ஒரு எழுதக்கூடிய வரைவு மற்றும் ஒரு சிறுதரவைத் தயார் செய்கிறது. இரண்டும் முறையே `UdpBatch` மற்றும் `UdpBatchMut` சொத்து ஒப்பந்தங்களைச் செயல்படுத்துகின்றன, கர்னல் சுமைகளை வைத்திருக்கும்போது மொத்தக் கனத்தை பாதுகாப்பாகத் திருப்ப முடியும். திருப்பப்படும் எண்ணிக்கை கர்னல் ஏற்கும் பேக்குகள், வரிசை நீளத்தை விடக் குறைவாக இருக்கலாம்; `drain_front` அனுப்பப்பட்ட முன்னோடிகளை நீக்கி மீதமானதை அனுப்பத் தொடரலாம், காலி வரிசையின் மொத்த அனுப்பு `EmptyBatch` மூலம் நிராகரிக்கப்பட்டு டிரைவருக்கு அனுப்பப்படாது.
- குளப்படுத்தப்பட்ட பெறல் தளங்கள்: `UdpRecvBatch::from_net_pool` கர்னல் உள் `NetBufPool` இலிருந்து `SizeClass::K2` (2KB, ஒரு ஈத்தரநெட் பிரேம் மற்றும் நுழைவாயில் தலைப்புகள்) தரத்தில் துண்டுகளைக் கொடுக்கிறது, நிலையான புரிவினைகளில் குளத்துண்டுகள் மீட்கப்பட்டு மீண்டும் ஒதுக்கப்படாது. ஒவ்வொரு தளமும் ஏற்றப்படும்போது பூஜ்யமாக்கப்படுகிறது, எனவே `try_recv_batch` முழு வரைவையும் கர்னலுக்கு பாதுகாப்பாக ஒப்படைக்கலாம்.
- அப்சரேட் சீரமைப்பு: `set_gro` பெறல் இணைப்பை இயக்குகிறது, `gso_max_seg` ஒற்றை பிரிவு அதிகபட்ச சுமையை (1 = ஆதரவு இல்லை) தெரிவிக்கிறது, `set_tos_ecn` ECN இடங்கள் கொண்ட டிஎஸ் வகை நுழைவாயிலை அமைக்கிறது. ஆதரவு இல்லாத தளங்கள் கோரியை ஏற்று இயல்பான நடத்தைகளை வைத்திருக்கும், அழைப்பாளர் தளத்தைக் கண்டறிய வேண்டியதில்லை.
- அசங்கியான காலி: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` கடுமையாக `WouldBlock` அல்லது `EAGAIN` மட்டுமே `None` திருப்புகின்றன, மற்ற முடிவுகள் (கடினப் பிழைகள் உள்ளடங்கலாக) `Some`-ல் மூடப்படுகின்றன, ரிஅக்டர் கடினப் பிழைகளை "தற்காலிகமாக டேட்டா இல்லை" என மீண்டும் முயற்சி செய்யாது. `send_gso` மற்றும் `try_send_gso` பிரிவு நீளம் 0 ஆக இருந்தால் `InvalidSegSize` மூலம் நிராகரித்து வரைவைத் திருப்புகின்றன; ஒரு `try_send_gso` அதிகபட்சம் `BATCH_CAP` பிரிவுகளைக் கவனிக்கும், நீளமான வரைவுகளைத் திருப்பப்பட்ட பைட் எண்ணிக்கைக்கு ஏற்ப தொடர் அனுப்பலாம்.

## மட்டு அமைப்பு

- `src/lib.rs`: மட்டு அறிமுகங்கள் மற்றும் crate உச்சத்தின் தட்டச்சு மீட்டமைப்புகள்.
- `src/error.rs`: `UdpError` தோல்வி கிளைகள் `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, மற்றும் `std::io::Error` ஆகியவற்றிற்கான மாற்றுகள்.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` மற்றும் இரு மொத்தம் சொத்து செயல்பாடுகள்.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, மூடல் காப்பாளர் மற்றும் அனைத்து அனுப்பு/பெறு பாதைகள்.
- `examples/udp_batch.rs`: 64-பேக் மொத்த அனுப்பு, மொத்தக் காலி மற்றும் பிரிவு அனுப்பு ஆகியவற்றின் முழுமையான விளக்கம்.

## பயன்பாட்டு உதாரணங்கள்

கீழே முழுமையான இயக்கக்கூடிய உதாரணம் `examples/udp_batch.rs` உடன் பொருந்துகிறது:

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

## வடிவமைப்பு பின்னணி

பன்முக இணைப்பின் வேகம் இரண்டு விஷயங்களைச் சார்ந்தது: ஒரு எழுப்பலால் எத்தனை டேட்டாகிராம்களை எடுத்துச் செல்ல முடியும், மற்றும் ஒரு சிஸ்டம் அழைப்பில் எவ்வளவு சமர்ப்பிக்க முடியும். பேக்-சார்ந்த அசங்கியான அனுப்பு/பெறு வெப்ப புரிவினைகளில் ஒவ்வொரு பேக்டிற்கும் ஒரு நிலை இயந்திர எழுப்பு செலவைச் செலுத்துகிறது, மொத்த இடைமுகம் 64 டேட்டாகிராம்களை ஒரு சிஸ்டம் அழைப்பில் அழுத்துகிறது, கருவியியல் பிரிவினை (Linux-இல் GSO, Windows-இல் USO, macOS-இல் `sendmsg_x`) மற்றும் பெறல் இணைப்பு (GRO/URO/`recvmsg_x`) ஆகியவற்றோடு, ஒரு எழுப்பலுக்கு எடுத்துச் செல்லப்படும் பைட் எண்ணிக்கை மடங்கி உயரும்.

எனவே மொத்தக் கனங்கள் நிலையான வரம்புடன் வடிவமைக்கப்படுகின்றன. `BATCH_CAP` கompiler-கால மாறிலி, இரு கனங்களின் அட்டவணை நீளமும் அதை மீறாது, புரிவினை அளவு ஒரு இடத்தில் மட்டுமே தடை செய்யப்படுகிறது. அனுப்பு மொத்தம் சுமை மற்றும் கோட்பாடு முகவரியை இரண்டு இணை அட்டவணைகளில் வைக்கி, குறியீட்டால் முகவரியை எடுக்கிறது, அமைப்புகளுக்கு இடையே குதிக்க வேண்டியதில்லை; பெறல் மொத்தம் ஒவ்வொரு தளத்திற்கும் ஒரு சிறுதரவை ஒதுக்குகிறது, மூல முகவரி, சுமை நீளம், அப்சரேட் பிரிவு நீளம் மற்றும் ECN இடம் ஒரே நேரத்தில் திருப்பப்படுகிறது.

பெறல் தளங்கள் கர்னல் குளத்தின் 2KB தரத்திலிருந்து நேரடியாக வருகின்றன. 1500 பைட் MTU மற்றும் நுழைவாயில் தலைப்புகள் ஒரு துண்டில் இறுதியாகப் பொருந்தும், குளத்துண்டுகள் புரிவினைகளுக்கு இடையே மீட்கப்படுகின்றன, நிலைநிலையில் பெறல் திரள் ஒதுக்கீடு இல்லை. தளம் ஏற்றப்படும்போது பூஜ்யமாக்கப்படுகிறது, முழு வரைவும் ஆரம்பிக்கப்பட்ட பைட்கள், எனவே அசங்கியான மொத்தம் பெறல் கரவு துண்டை கர்னலுக்கு ஒப்படையலாம் ஆரம்பிக்கப்படாத படிப்புகள் இல்லாமல்.

அசங்கியானது மற்றும் அசங்கியான இரண்டும் ஒரே கிளாஸைப் பகிர்ந்து கொள்கின்றன, வேறுபாடு அர்த்தத்தில் மட்டுமே. `try_` தொடர் "நேரல் `WouldBlock`/`EAGAIN` மட்டுமே `None`" என்ற விதியைக் கண்டிப்பாகப் பின்பற்றுகிறது, ரிஅக்டர் உண்மையான பிழைகளைக் கண்டால் மீண்டும் முயற்சி செய்யுமாறு பொறாமைப்படுத்தப்படாது; அசங்கியான இடைமுகம் தங்க வைப்பு மற்றும் எழுப்பு கடமையைத் தொடர்ந்து தாங்குகிறது. அழைப்பாளர் முதலில் காலி செய்து பின்னர் காத்திருக்கலாம், எழுப்பு முறைகளை புரிவினை முறைகளுக்குச் சம அளவில் அழுத்தலாம்.

கையாள்வி நேர்கோட்டு அமைப்பாகும். `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` தனி உரிமையாளரை விடுவிக்கின்றன; `close` மற்றும் `into_connected` மதிப்பால் எடுக்கின்றன; நீக்குதல் `sock_drop` வழியாக அழைக்கும் திரிவில் பூஜ்ஜிய ஒதுக்கீட்டுடன் ஒரே நேரத்தில் விடுவிக்கிறது; தெளிவான `close().await` மட்டுமே ஊட்டியின் காலப்பிரச்சினை அடைவைக் காத்திருத்துகிறது மற்றும் பிழையைத் திருப்புகிறது; இரண்டு பாதைகளும் விவரிப்பானைக் கசிவிடாது.
