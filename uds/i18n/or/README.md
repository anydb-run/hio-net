[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio ର Unix ଡୋମେନ୍ ସଂଯୋଗୀ ସ୍ତର। ଏହା [hio_trait](https://docs.rs/hio_trait) ର `UdsDriver` ପାଥ୍ ଇଣ୍ଟରଫେସ୍ ଉପରେ ସଂଯୁକ୍ତ ଫ୍ଲୋ, ଲିସ୍ଟେନର୍ ଓ ପଠନ-ଲେଖନ ଅର୍ଦ୍ଧଭାଗ ପ୍ରଦାନ କରେ, ଏକ ପାଲ ମେସିନ୍ ଭିତର ସ୍ଥାନୀୟ IPC, SSH Agent ପରି ସଂଯୋଗକୁ ଏକ-କୋର୍ ଇଭେଣ୍ଟ ଲୁପ୍‌ରେ ସଂଗ୍ରହ କରେ।

ଇଣ୍ଟରଫେସ୍ କେବଳ `Path` ଉପରେ ଆଧାରିତ, ଡେସ୍କ୍ରିପ୍ଟର୍ ପ୍ରକାର, ଏଡ୍ରେସ୍ ଗଠନ କିମ୍ବା ପ୍ଲାଟଫର୍ମ ନିର୍ଦ୍ଦିଷ୍ଠାଙ୍କ ପ୍ରଦର୍ଶନ କରେ ନାହିଁ; ତଳସ୍ତର ସମସ୍ତ କ୍ଷମତା ଡ୍ରାଇଭରକୁ ଆପୋନ୍ନୀ, କ୍ରେଟ୍ ଭିତରେ ଗୋଟିଏ ଲାଇନ୍ ମଧ୍ୟ ପ୍ଲାଟଫର୍ମ-ପରିସର ସମ୍ପାଦନ ନାହିଁ, ଏବଂ TCP, UDP, DNS, ଫାଇଲ୍ କିମ୍ବା ସିଙ୍କ୍ ପ୍ୟାକେଜ୍ ଉପରେ ନିର୍ଭର୍ୟତା ନାହିଁ।

ହ୍ୟାଣ୍ଡିଲ୍ ମାଲିକୀୟତା ଅନୁଯାୟୀ ପରିଚାଳିତ: `connect`、`accept` ଓ `accept_unbound` ପଞ୍ଜୀକୃତ କିମ୍ବା ଅପଞ୍ଜୀକୃତ ହ୍ୟାଣ୍ଡିଲ୍ ହସ୍ତାନ୍ତର କରେ, `close().await` ଡ୍ରାଇଭରର ବନ୍ଦକରିବା ସମ୍ପୂର୍ଣ୍ଣ ହେବା ପର୍ଯ୍ୟନ୍ତ ଅପେକ୍ଷା କରି ତ୍ରୁଟି ଫେରାଏ, ଡେସ୍ଟ୍ରକ୍ଟର `sock_drop` ମାଧ୍ୟମରେ କଲିଂ ଥ୍ରେଡ୍‌ରେ ଶୂନ ଅଲୋକେସନ ସମକ୍ରମାଣକ ଭାବେ ମୁକ୍ତ କରେ। ବିଭକ୍ତ ଦୁଇଟି ଅର୍ଦ୍ଧାଂଶ ସମାନ ଗାର୍ଡଟିଏ ସେୟାର କରେ, ସର୍ବଅନ୍ତମ ଅର୍ଦ୍ଧାଂଶର ଡେସ୍ଟ୍ରକ୍ସନ୍ ସମୟରେ ହିଁ ସଂଯୋଗ ବନ୍ଦ ହୁଏ, ତେଣୁ ଆଟୋମିକ୍ ଗଣନା କିମ୍ବା ଲକ୍‌ର ଆବଶ୍ୟକତା ନାହିଁ।

## ମୁଖ୍ୟ ଗୁଣ

- ପାଥ୍ ବାଇଣ୍ଡିଂ ଓ ପୁରାତନ ପାଥ୍: `UnixListener::bind` ଓ `bind_with_backlog` କେବଳ ପାଥ୍‌କୁ `UdsDriver::uds_bind` କୁ ସୁପରିତ କରେ। ପୁରାତନ ଆଇଟେମ୍ ଗୁଡ଼ିକ ପୁନର୍ବେତ୍ସନୀୟ କିମ୍ବା ନୁହେଁ ତାହା ଡ୍ରାଇଭର ନିର୍ଦ୍ଧାରଣ କରେ, ଏହି ପ୍ୟାକେଜ୍ କେବେ ଅନ୍ଧକୂଳରେ ଫାଇଲ୍ ବିଲୋପ କରେ ନାହିଁ, ତେଣୁ ଲିସ୍ଟେନିଂ ସଂଯୋଗୀ କିମ୍ବା ଅନସମ୍ବନ୍ଧିତ ଫାଇଲ୍ ଉପରେ ଲିଖିତ ହୁଏ ନାହିଁ।
- ଦୁଇ ପ୍ରକାର ଆକ୍ସେପ୍ଟ ଲୁପ୍: `accept_unbound` ଅନିସ୍ତାରିତ ହ୍ୟାଣ୍ଡଲ୍ ପ୍ରତ୍ୟାହାନ କରେ, କଲର ନିଜ କୋର୍‌ରେ ସମ୍ଭାଳିପାରେ, କିମ୍ବା ପ୍ରଥମେ ପ୍ଲେସମେଣ୍ଟ ନୀତିକୁ ଧରି ଦେଇପାରେ; `accept` ନିଜ କୋର୍‌ରେ ସମ୍ଭାଳେ; `serve` ସ୍ଥାନୀୟ ଭାବେ କ୍ରମାନୁସାରେ ସଂଯୋଗ ପ୍ରକ୍ରିୟା କରେ; `serve_concurrent` ପ୍ରତି ସଂଯୋଗ ପାଇଁ ଏକ କୋର୍-ଟାସ୍କ୍ ଉତ୍ପାଦନ କରେ, ଧୀର ପ୍ରୋସେସର ଆକ୍ସେପ୍ଟ ଲୁପ୍‌କୁ ଅଟକାଏ ନାହିଁ।
- ବ୍ୟବହାର ଓ ମାଲିକାନା ବିଭାଜନ: `split` `ReadHalf` ଓ `WriteHalf` ବ୍ୟବହାର କରିଦିଏ, ଅଲୋକେସନ କରେ ନାହିଁ, ରେଫରେନ୍ସ ଗଣନା ବଢ଼ାଏ ନାହିଁ; `into_split` ଦୁଇଟି ମାଲିକାନା ଅର୍ଦ୍ଧଭାଗ ସୁପରିତ କରେ ଯାହା ପ୍ରତ୍ୟେକ ଏକ ସାହାଯ୍ୟ ଗାର୍ଡ ରଖେ, ପଠନ ଓ ଲେଖନ ଦୁଇଟି ଟାସ୍କ୍‌ରେ ସମମନ୍ତ୍ରୀ ଭାବେ ଚାଲିପାରେ, ହ୍ୟାଣ୍ଡଲ୍ ସର୍ବଶେଷ ଅର୍ଦ୍ଧଭାଗ ବିନଷ୍ଟି ସମୟରେ ବନ୍ଦ ହୁଏ। `OwnedReadHalf::reunite` ଏକା ଫ୍ଲୋର ଦୁଇ ଅର୍ଦ୍ଧଭାଗକୁ ପୁଣି `UnixStream`‌ରେ ଏକୀକୃତ କରେ, କ୍ରସ୍-ଫ୍ଲୋ ଯୋଡ଼ା ଦୁଇ ଅର୍ଦ୍ଧଭାଗ ସହ `ReuniteError` ପ୍ରତ୍ୟାହାନ କରେ।
- ବିକଳ୍ପ ହ୍ୟାଣ୍ଡଲ୍ ହସ୍ତାନ୍ତର: ଡ୍ରାଇଭର `UdsHandlePassDriver` ଅବ୍ୟବହାରିତ କଲେ, `send_with_handle` ଓ `recv_with_handle` ଗୋଟିଏ ସନ୍ଦେଶରେ ପରମାଣୁ ଭାବେ ନେଟିଭ୍ ଡେସ୍କ୍ରିପ୍ଟର୍ ପଢ଼ାଏ-ପଢ଼ାଏ, ଖୋଲା ଫାଇଲ୍ କିମ୍ବା ସଂଯୋଗୀକୁ ସମ-ମେସିନ୍ ପ୍ରକ୍ରିୟାକୁ ଦେବା ପାଇଁ ବ୍ୟବହୃତ।

## ମୋଡ୍ୟୁଲ୍ ଗଠନ

- `src/lib.rs`: ମୋଡ୍ୟୁଲ୍ ଘୋଷଣା ଓ କ୍ରେଟ୍ ମୂଳ ପୁନଃ-ନିର୍ଯ୍ୟକ୍ତ।
- `src/error.rs`: `UdsError` ର ବିଫଳ ଶାଖା `Net`, `Io`, `Closed`, ଏବଂ `std::io::Error` କୁ ରୂପାନ୍ତର।
- `src/stream.rs`: `UnixStream`、ସଂଯୋଗ ଓ ଗ୍ରହଣ、ବନ୍ଦକରିବା、ହ୍ୟାଣ୍ଡିଲ୍ ପରିବହନ, ଏବଂ ଡେସ୍ଟ୍ରକ୍ସନ୍ ସମୟରେ ହ୍ୟାଣ୍ଡିଲ୍‌କୁ ସମକ୍ରମାଣକ ଭାବେ ମୁକ୍ତକରିବା।
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` ଓ ଦୁଇ ପ୍ରକାର ଆକ୍ସେପ୍ଟ ଲୁପ୍।
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ଆଭ୍ୟନ୍ତରୀଣ ସାହାଯ୍ୟ ଗାର୍ଡ ଓ `ReuniteError`।
- `examples/uds_agent.rs`: ଦୈର୍ଘ୍ୟ-ପ୍ରାଧିକ୍ରମ ଫ୍ରେମ୍‌ର ସାଇମୁଲେଟେଡ୍ SSH Agent ଆବେଦନ-ଉତ୍ତର ପ୍ରଦର୍ଶନ।

## ବ୍ୟବହାର ଉଦାହରଣ

ନିମ୍ନସ୍ଥ ଗୋଟିଏ ସମ୍ପୂର୍ଣ୍ଣ ଚାଲିଥିବା ଉଦାହରଣ `examples/uds_agent.rs` ସହ ମେଳ ଖାଏ, ନିର୍ଦ୍ଦିଷ୍ଟ ମେମୋରୀ ବ୍ୟାକ୍-ଏଣ୍ଡ୍‌ରେ ଚାଳିତ, ସମସ୍ତ ପ୍ଲାଟଫର୍ମରେ ସମାନ ପରିଣାମ:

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

## ଡିଜାଇନ୍ ପୃଷ୍ଠଭୂମି

ସ୍ଥାନୀୟ ଫ୍ଲୋର ନେଟୱାର୍କ ଏଡ୍ରେସ୍ ନାହିଁ, କେବଳ ଗୋଟିଏ ପାଥ୍ ଅଛି। ଏଡ୍ରେସ୍‌କୁ `Path` ଭାବେ ଏକୀକୃତ କରିବା ପରେ, କଲରଙ୍କୁ ଡେସ୍କ୍ରିପ୍ଟର୍ ପ୍ରକାର, `sockaddr_un` ର ଏଣ୍କୋଡିଂ ପଦ୍ଧତି କିମ୍ବା ପ୍ଲାଟଫର୍ମ ନିର୍ଦ୍ଦିଷ୍ଠାଙ୍କ ଜାଣିବାର ଆବଶ୍ୟକତା ନାହିଁ; ବାଇଣ୍ଡିଂ, ଲିସ୍ଟେନ୍, ଆକ୍ସେପ୍ଟ ଓ ସଂଯୋଗ ସମସ୍ତ `UdsDriver` ଉପରେ ରହିଛି, ତେଣୁ କ୍ରେଟ୍ ଭିତରେ ପ୍ଲାଟଫର୍ମ-ପରିସର ସମ୍ପାଦନ ନାହିଁ।

ପୁରାତନ ପାଥ୍ ର ଅର୍ଥ ଡ୍ରାଇଭର ଉପରେ ଛାଡ଼ା ହୋଇଛି, କାରଣ କେବଳ ଡ୍ରାଇଭର ନିଜ ପ୍ଲାଟଫର୍ମର ବାଇଣ୍ଡିଂ ବିଫଳତା କାରଣ ଜାଣେ। macOS ଓ Linux ପ୍ରଥମେ ଗୋଟିଏ ପ୍ରୋ-କଞ୍ଜେକ୍ସନ୍ ଦ୍ୱାରା "କାହାକୁ ଶୁଣୁନାହିଁ" ଓ "ଫାଇଲ୍ ହାତରେ ଅଛି" ମଧ୍ୟରେ ପାର୍ଥକ୍ୟ ଜଣାଇପାରେ, Windows ର `AF_UNIX` ନିୟମ ଭିନ୍ନ; `hio_uds` ନିଜେ `remove_file` କଲେ, ଲିସ୍ଟେନିଂ ପାଥ୍ କିମ୍ବା ଅନସମ୍ବନ୍ଧିତ ଫାଇଲ୍ ବିଲୋପ କରିପାରେ।

ବନ୍ଦକରିବା ରୈଖିକ। ସ୍ପଷ୍ଟ `close().await` ଡ୍ରାଇଭର ସମ୍ପୂର୍ଣ୍ଣ ହେବା ପର୍ଯ୍ୟନ୍ତ ଅପେକ୍ଷା କରି ତ୍ରୁଟି ଫେରାଏ; ଡେସ୍ଟ୍ରକ୍ସନ୍ `sock_drop` ମାଧ୍ୟମରେ କଲିଂ ଥ୍ରେଡ୍‌ରେ ଶୂନ ଅଲୋକେସନ ସମକ୍ରମାଣକ ଭାବେ ହ୍ୟାଣ୍ଡିଲ୍ ମୁକ୍ତ କରେ, ଏକ୍ସିକ୍ୟୁଟର ଉପରେ ନିର୍ଭର କରେ ନାହିଁ, ଦୁଇଟି ପଥରେ ମଧ୍ୟ ଡେସ୍କରିପ୍ଟର ଲିକ୍ ହୁଏ ନାହିଁ। ବିଭାଜନ କେବଳ ଏକ୍ କୋର ମଧ୍ୟରେ ଘଟେ: ବୋରୋ ଅର୍ଦ୍ଧାଂଶ କେବଳ ଦୁଇଟି ସେୟାର୍ଡ ରେଫରେନ୍ସ; ମାଲିକୀୟତା ଅର୍ଦ୍ଧାଂଶ `Rc` ଦ୍ୱାରା ଗୋଟିଏ ଗାର୍ଡ ସେୟାର କରେ, ସର୍ବଅନ୍ତମ ଅର୍ଦ୍ଧାଂଶର ଡେସ୍ଟ୍ରକ୍ସନ୍ ସମୟରେ ସମକ୍ରମାଣକ ଭାବେ ମୁକ୍ତ କରେ। ପଢ଼ିବା、ଲେଖିବା ଦିଗ ପୃଥକ, କିନ୍ତୁ ରେଡିନେସ୍ସ ସ୍ତରରେ ପ୍ରତି ଦିଗରେ କେବଳ ଗୋଟିଏ ଅପେକ୍ଷକାରୀ ରହେ, ଦୁଇଟି ଟାସ୍କ ଏକ ସମୟରେ ସମାନ ଦିଗର ଅପେକ୍ଷା କରିପାରିବ ନାହିଁ।
