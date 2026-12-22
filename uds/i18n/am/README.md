[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio ወሰን Unix ሶኬት ንጥረ ክፍል። በ [hio_trait](https://docs.rs/hio_trait) ሙጫ `UdsDriver` መስመር ኢንተርፍስ ላይ ገብቶ ያሉ ፍሰቶችን፣ መጠባበቂዎችን እና ማንቸካያ/ጽሮፈያ ግማሾችን ይሰጣል፤ ውስጣዊ IPC፣ SSH Agent ዓይነቱ በአንድ ማሽን ውስጥ ያሉ ግንኙነቶችን ወደ አንድ-ኒውክሊስ ኢቨንት ሎፕ ያስገባል።

ኢንተርፍሱ `Path` ብቻ ይታወቃል፣ መግለጫ ዓይነቶችን፣ አድራሻ መዋቅሮችን ወይም መዋቅር ቋሚዎችን አያርጋ። ዝቅተኛ አቅሞች በሙሉ ወደ ሞቀረጡ ይጨረሳሉ፤ በክሬቱ ውስጥ መዋቅር ሁኔታዊ ኮድ ማምረት አልባል፣ በ TCP፣ UDP፣ DNS፣ ፋይሎች ወይም ሲንክ ፓኬጆች ላይ አይጠመቅም።

ሁግኖች በስብዝቤት ይስተዋሉ፦ `connect`፣ `accept` እና `accept_unbound` ተመዝግቦ ወይም ያልተመዘገቡ ሁግኖችን ያሳጣሉ፣ `close().await` መሪው ማድረስ ያጠናቀቀ በመጠበቅ ስህተት ይመልሳል፣ ማጣል ግን በ`sock_drop` በሚሰጥ ትሪድ ዜሮ ኣልክሌሽን በሚገባ ያልፈትሳል። የተከፋፈሉት ሁለት ግማሾች አንድ ጠባቂን ይጋራሉ፣ መጨረሻው ግማሽ ሲጣል ግን ግጭቱ ይዘጋላል፣ ስለዚህ አቶሚክ ዋጋ ወይም ሎክ አያስፈልግም።

## ዋና ባህሪያት

- መስመር ግንኙነት እና ጥራት ዘግቷል መስመሮች፦ `UnixListener::bind` እና `bind_with_backlog` መስመሩን ወደ `UdsDriver::uds_bind` ብቻ ያስገባሉ። ጥራት ዘግቷል ዘገባ ማን ይቀባል ማለት ሞቀረጡ ይወስናል፤ ይህ ፓኬጅ ምንም ፋይል በድንቅ አያጣ፣ ስለዚህ በሂደት ላይ ያሉ ሶኬቶችን ወይም ያልተዛመዱ ፋይሎችን አይቆራጭም።
- ሁለት ተቀባይ ዑደቶች፦ `accept_unbound` አልተመዘገበም የሚለውን ሐንደገት ይመልሳል፣ ጠቃሚው በአሁኑ ኒውክሊስ ላይ ይቀበላል ወይም ወደ ስፋት ስትራቴጂ ይሰጣል፤ `accept` በአሁኑ ኒውክሊስ ላይ ይቀበላል፤ `serve` በመጠን ሰንጠረዥ ግንኙነቶችን ያደርሳል፤ `serve_concurrent` ለእያንዳንዱ ግንኙነት አንድ ኒውክሊስ ሃይማኖት ያሰጣል፣ ቀስታ አቀናጅ ደግሞ ተቀባይ ዑደቱን አያሳልፋም።
- ምዝገባ እና ባለብዛዕት ክፍፍል፦ `split` `ReadHalf` እና `WriteHalf` ይሰጣል፣ አይመዘግብም፣ ማጣመሪያ ጊዜቢያን አያደርም፤ `into_split` እያንዳንዳቸው ጋራ ጥበቃ ያላቸውን ሁለት ባለብዛዕት ግማሾች ይሰጣል፣ ማንቸቃ እና ጽሮፈያ በሁለት ሃይማኖቶች ለአንድ ጊዜ ይጠናዋሉ፣ ሐንደገቱ የመጨረሻው ግማሽ ሲብሰተ ይዘጋል። `OwnedReadHalf::reunite` ከአንድ ፍሰት የመጡትን ሁለት ግማሾች ወደ `UnixStream` ይመልሳል፣ ከፍሰት የተለየ ጥምረት ሁለት ግማሾችን ያለው `ReuniteError` ይመልሳል።
- አማራጭ ሐንደገት ማስያዝ፦ ሞቀረጡ `UdsHandlePassDriver` ሲፈጽም፣ `send_with_handle` እና `recv_with_handle` በአንድ መልክቶአለቅ ውስጥ አቶሚክ በሆነ ሁኔታ ነባሪ መግለጫዎችን ያሳልፋሉ፣ የተከፈቱ ፋይሎች ወይም ሶኬቶችን ለአንድ ማሽን ላይ ያሉ ሃይማኖቶች ለማስያዝ ይጠቀማሉ።

## ኮፍሪን መዋቅር

- `src/lib.rs`፦ ኮፍሪን መግለጫ እና ክሬት ጠቅ ደጋፊ መላኪያ።
- `src/error.rs`፦ `UdsError` አላስፈልገኛ ክፍሎች `Net`፣ `Io`፣ `Closed`፣ እና ወደ `std::io::Error` መለወጥ።
- `src/stream.rs`፦ `UnixStream`፣ ግጭት እና ማሸጋገር፣ ማድረስ፣ ሁግኝ ማሳደር፣ እና ማጣል ጊዜ ሁግኝ በሚገባ ማልፈጥ።
- `src/listener.rs`፦ `UnixListener`፣ `DEFAULT_BACKLOG` እና ሁለት ተቀባይ ዑደቶች።
- `src/split.rs`፦ `ReadHalf`፣ `WriteHalf`፣ `OwnedReadHalf`፣ `OwnedWriteHalf`፣ ውስጣዊ ጋራ ጥበቃ እና `ReuniteError`።
- `examples/uds_agent.rs`፦ ከፍጥቃዕታ ልኬት ፍረዝ በአማካኝ SSH Agent ጥያቄ-መልስ ማሳያ።

## ጥቅም ማሳያ

የታወቀው ሙሉ የሚሰራ ማሳያ `examples/uds_agent.rs` ይመሰልጣል፣ በወጣ ሁኔታ ላሊ ማሳያ ይሰራል፣ በሁሉም መዋቅሮች ላይ ሰፊ አፈጻጸም እንዳለው፦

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

## ናይቻ ማሳያ

ውስጣዊ ፍሰቶች ከጂ ፀረፍ አልባል፣ አንድ መስመር ብቻ አለው። አድራሻው ወደ `Path` ከተገጠጠ በኋላ፣ ጠቃሚው መግለጫ ዓይነትን፣ `sockaddr_un` ኮዲንግን ወይም መዋቅር ቋሚዎችን ማወቅ አያስፈልገውም፤ ግንኙነት፣ ማስታወቅያ፣ ተቀባይነት እና ግንኙነት ሁሉ በ `UdsDriver` ላይ ይወድቃል፣ ስለዚህ በክሬቱ ውስጥ መዋቅር ሁኔታዊ ኮድ ማምረት አልባል።

ጥራት ዘግቷል መስመሮች ግላጽነት ወደ ሞቀረጡ ተላካል፣ ጥንታዊው መዋቅር ግንኙነት ሲገፋ ለምን እንዳለ ማወቅ የሚችለው ሞቀረጡ ብቻ ስለሆነ። macOS እና Linux አንድ ፍለጋ ግንኙነት በመጠቀም «ያኖረ ገና አልባል» እና «ፋይሉ ቀጥሎ በአገልግሎት ላይ አለ» ሊለይ ይችላሉ፣ Windows `AF_UNIX` ሕግዎች ግን የተለያዩ ናቸው፤ `hio_uds` ራሱን `remove_file` ከጠቀመ፣ በሂደት ላይ ያለ መስመር ወይም ያልተዛመደ ፋይል ይጥፋ ሊችል ይችላል።

ማድረስ መስመራዊ ነው። ተግባራዊ `close().await` መሪው ያጠናቀቀ በመጠበቅ ስህተት ይመልሳል፤ ማጣል በ`sock_drop` በሚሰጥ ትሪድ ዜሮ ኣልክሌሽን በሚገባ ሁግኝ ያልፈትሳል፣ በኤጂክውተር ላይ አይምራም፣ ሁለቱም መንገዶች ደስክሪፐተሮችን አይጣፉም። ማከፋፈል በአንድ ኮር ውስጥ ብቻ ይከሰታል፦ የተባለ ግማሽ ሁለት የጋራ መጠቀሚያዎች ብቻ ነው፤ የስብዝቤት ግማሽ `Rc` ይጠቀማል አንድ ጠባቂን ለማካፈል፣ መጨረሻው ግማሽ ሲጣል በሚገባ ያልፈትሳል። የገባ እና የወጣ አቅጣጫዎች እያንዳንዳቸው ነጻ ናቸው፣ ግን የማድረስ ንጥህ በእያንዳንድ አቅጣጫ አንድ ተጠቢኝ ብቻ ይቆጣል፣ ሁለት ተግባራት በአንድ አቅጣጫ በአንድ ጊዜ ሊጠብቁ አይችሉም።
