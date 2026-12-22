[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio-இன் Unix டொமென்சோட் சாக்கெட் அடுக்கு. இது [hio_trait](https://docs.rs/hio_trait)-இன் `UdsDriver` பாதை இடைமுகத்தின் மீது இணைக்கப்பட்ட ஓட்டங்கள், கேட்குநர்கள் மற்றும் படி/எழுத்து பாதிகள் ஆகியவற்றை வழங்குகிறது; உள்ளூர் IPC, SSH Agent போன்ற ஒரே இயந்திரத்தின் கரத்தில் நிகழும் தொடர்புகளை ஒற்றைக் கர்ன் நிகழ்வுச் சுழலைக்குள் கொண்டு செல்கிறது.

இடைமுகம் `Path` மட்டுமே அங்கீகரிக்கிறது; விளக்கியர் வகைகள், முகவரி கட்டமைப்புகள் அல்லது தள மாறிலிகள் வெளியிடப்படுவதில்லை; அடிப்படைத் திறன்கள் அனைத்தும் ஓட்டுநருக்கு ஒப்புவிக்கப்படுகின்றன; crate-இன் ஒரு வரி தள-சார்பு தொகுப்பு கூட இல்லை, மேலும் TCP, UDP, DNS, கோப்பு அல்லது ஒத்திசைவு தொகுப்புகளில் சார்பும் இல்லை.

கண்டளிகள் உரிமை அடிப்படையில் நிர்வகிக்கப்படுகின்றன: `connect`, `accept`, `accept_unbound` பதிவுசெய்யப்பட்டவையோ அல்லது பதிவுசெய்யப்படாதவையோ கண்டளிகளை வழங்குகின்றன; `close().await` டிரைவர் மூடுதலை முடிக்கக் காத்திருந்து பிழையைத் திரும்பித் தருகிறது; நீக்குதல் `sock_drop` வழியாக அழைக்கும் திரைவரிகையில் சுழல்-விநியோகம் இல்லாமல் ஒத்திசைவாக விடுவிக்கிறது. பிளவுபெறும் இரண்டு பகுதிகள் ஒரே காப்பாற்போரைப் பகிர்ந்து கொள்கின்றன, கடைசி பகுதி நீக்கப்படும்போது மட்டுமே இணைப்பு மூடப்படுகிறது, எனவே அணு எண்ணிக்கை அல்லது குறுக்கீடு தேவையில்லை.

## முக்கிய அம்சங்கள்

- பாதை இணைப்பு மற்றும் பழைய பாதைகள்: `UnixListener::bind` மற்றும் `bind_with_backlog` பாதையை `UdsDriver::uds_bind`-க்கு மட்டுமே கொடுத்துவிடுகின்றன. பழைய குறிப்புகளை மீட்கலாமா என்பதை ஓட்டுநர் முடிவு செய்யுகிறது; இந்த தொகுப்பு கட்டமைப்பின்றி கோப்புகளை நீக்குவதில்லை; எனவே கேட்கப்பட்டு கொண்டிருக்கும் சாக்கெட்டு அல்லது தொடர்பற்ற கோப்புகள் மீது அழுத்தப்படாது.
- இரண்டு ஏற்புச் சுழல்கள்: `accept_unbound` இன்னும் பதிவு செய்யப்படாத கையிருப்பை திருப்புகிறது; அழைப்பாளர் தற்போதைய கர்னில் ஏற்கலாம் அல்லது முன்முக வைப்புக் கொள்கைக்கு முதலில் சேர்த்துக் கொடுக்கலாம்; `accept` தற்போதைய கர்னில் ஏற்கிறது; `serve` இணைப்புகளை அப்படியே தொடர்ச்சியாகச் செயலாக்குகிறது; `serve_concurrent` ஒவ்வொரு இணைப்பிற்கும் ஒரு கர்ன்-அடையிறுதி பணி விதைக்கிறது; மெது செயலகிகள் ஏற்புச் சுழலைத் தாமதிக்காது.
- கடன் மற்றும் சொந்தப் பிரிதல்: `split` `ReadHalf` மற்றும் `WriteHalf`-ஐ கடன் கொடுக்கிறது; ஒதுக்கல் இல்லை, குறிப்பு எண்ணிக்கை உயர்வு இல்லை; `into_split` ஒவ்வொன்றும் பங்கிடப்பட்ட காவலரைக் கொள்ளும் இரண்டு சொந்தப் பாதிகளை வழங்குகிறது; படிப்பு மற்றும் எழுத்து ஒரே நேரத்தில் இரண்டு பணிகளில் நிகழலாம்; கையிருப்பு கடைசி பாதியின் சிதைவில் மூடப்படுகிறது. `OwnedReadHalf::reunite` ஒரே ஓட்டத்தின் இரண்டு பாதிகளை `UnixStream`-ல் மீண்டும் இணைக்கிறது; குறுக்கு-ஓட்ட ஜோடித்தல் இரண்டு பாதிகளையும் கொண்ட `ReuniteError`-ஐ திருப்புகிறது.
- விருப்ப கையிருப்பு அனுப்புதல்: ஓட்டுநர் `UdsHandlePassDriver`-ஐ செயல்படுத்தும் போது, `send_with_handle` மற்றும் `recv_with_handle` ஒரு செய்தியில் அணுநுண்மையாக அடிப்படை விளக்கியர்களை அனுப்ப/பெறுகின்றன; இதன் மூலம் திறக்கப்பட்ட கோப்பு அல்லது சாக்கெட் ஒரே இயந்திரத்தில் உள்ள முன்னெழினுக்கு வழங்கப்படுகிறது.

## தொகுப்பு அமைப்பு

- `src/lib.rs`: தொகுப்பு புகட்டல்கள் மற்றும் crate-இன் மூல மீள்வழிப்புகள்.
- `src/error.rs`: `UdsError`-இன் தோல்வி கிளைகள் `Net`, `Io`, `Closed`, மற்றும் `std::io::Error`-க்கு மாற்றுதல்.
- `src/stream.rs`: `UnixStream`, இணைப்பு மற்றும் பிடிப்பு, மூடுதல், கண்டல் கடத்தல், மேலும் நீக்குதல் போது ஒத்திசைவாகக் கண்டல் விடுதலை.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` மற்றும் இரண்டு ஏற்புச் சுழல்கள்.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, உள்ளடக்கமான பங்கிடப்பட்ட காவலர் மற்றும் `ReuniteError`.
- `examples/uds_agent.rs`: நீள முன்சூட்டுக் கட்டங்கள் கொண்ட மாதிரி SSH Agent கேள்வி-பதில் விளக்கம்.

## பயன்பாட்டு எடுத்துக்காட்டுகள்

கீழே உள்ள முழுமையான செயல்படுத்தக்கூடிய எடுத்துக்காட்டு `examples/uds_agent.rs`-க்கு உரியது; நிர்ணயமான நினைவக பின்னிருப்பு மீது இயங்குகிறது; அனைத்து தளங்களிலும் செயல்பாடு ஒரே மாதிரி:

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

## வடிவமைப்பு பின்னணி

உள்ளூர் ஓட்டங்களுக்கு வலை முகவரிகள் இல்லை; ஒரு பாதை மட்டுமே உண்டு. முகவரியை `Path`-ஆக ஒரே மாதிரிப்படுத்திய பிறகு, அழைப்பாளருக்கு விளக்கியர் வகைகள், `sockaddr_un` கோட்படுத்தல் முறை அல்லது தள மாறிலிகள் தெரியத் தேவையில்லை; இணைப்பு, கேட்குதல், ஏற்பு மற்றும் இணைதல் அனைத்தும் `UdsDriver` மீதுதான் அமையும்; எனவே crate-இல் தள-சார்பு தொகுப்பு இல்லை.

பழைய பாதைகளின் பொருள்வரைவு ஓட்டுநருக்கு ஒப்புவிக்கப்படுகிறது; ஏனெனில் இந்தத் தளத்தின் இணைப்பு தோல்வி காரணங்களை ஓட்டுநர் மட்டுமே அறிவார். macOS மற்றும் Linux இரண்டிலும் ஒரு சோதனை இணைப்பு மூலம் "யாரும் கேட்கவில்லை" மற்றும் "கோப்பு இன்னும் பயன்பாட்டில் உள்ளது" ஆகியவற்றை வேறுபடுத்த முடியும்; Windows-இன் `AF_UNIX` விதிகள் வேறுபட்டுள்ளன; `hio_uds` தானாக `remove_file` பயன்படுத்தினால், கேட்கப்பட்டு கொண்டிருக்கும் பாதையை அல்லது தொடர்பற்ற கோப்புகளை நீக்கக் கூடும்.

மூடுதல் எளியது. வெளிப்படையான `close().await` டிரைவர் முடிவதை எதிர்பார்த்து பிழையைத் திரும்பித் தருகிறது; நீக்குதல் `sock_drop` வழியாக அழைக்கும் திரைவரிகையில் சுழல்-விநியோகம் இல்லாமல் ஒத்திசைவாகக் கண்டல் விடுவிக்கிறது, நடைபயிரிசாளில் நம்பாவிடம் இல்லாமல், இரு வழிகளும் விவரணகத்தைக் கசிந்துவிடாது. பிளவு ஒரே கருவரையில் மட்டுமே நடக்கிறது: கிடைப்பதன் பகுதி இரண்டு பகிர்வு குறிப்புகளாக மட்டுமே; உரிமை பகுதி `Rc` மூலம் ஒரு காப்பாற்போரைப் பகிர்ந்து கொள்கிறது, கடைசி பகுதி நீக்கப்படும்போது ஒத்திசைவாக விடுவிக்கிறது. படிப்பு, எழுத்து திசைகள் தனித்தனியாக உள்ளன, ஆனால் தயார் அடுக்கில் ஒவ்வொரு திசையிலும் ஒரு காத்திருப்பான் மட்டுமே வைக்கப்படுகிறான், இரண்டு பணிகள் ஒரே திசையை ஒரே நேரத்தில் காத்திருக்க முடியாது.
