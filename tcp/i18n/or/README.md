[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio ର TCP ସ୍ତର। ଏହା [hio_net](https://docs.rs/hio_net) ର ସୋକେଟ୍ ଭିତ୍ତି ଉପରେ ରୈଖିକ ସୋକେଟ୍ ବଣ୍ଟାକର୍ତ୍ତା, ଲିଷ୍ଟେନର, ସଂଯୋଜିତ ସ୍ଟ୍ରିମ୍ ଓ ବିଭକ୍ତ ଅର୍ଦ୍ଧଭାଗ ପ୍ରଦାନ କରେ, ବାଇଣ୍ଡିଂ, କଣେକ୍ସନ୍, ରିସିଭିଂ ଓ ସେଣ୍ଡିଂକୁ ଏକ-କୋର୍ ଇଭେଣ୍ଟ ଲୁପ୍‌ରେ ସୀମାବଦ୍ଧ କରେ।

ଇଣ୍ଟରଫେସ୍ ମାଲିକିଆ ନିୟମ ଅନୁସାରେ ଡିଜାଇନ୍ କରାଯାଇଛି: ବିକଳ୍ପ ପଦ୍ଧତିଗୁଡ଼ିକ ବଣ୍ଟାକର୍ତ୍ତାକୁ ସେବା କରି ପ୍ରତିସ୍ଥାପନ କରେ, `bind`, `listen`, `connect` ମୂଲ୍ୟ ଅନୁସାରେ ହ୍ୟାଣ୍ଡଲ୍ ପ୍ରଦାନ କରେ, ବିଭକ୍ତ ଦୁଇଟି ଅର୍ଦ୍ଧଭାଗ ସମାନ ଡେସ୍କ୍ରିପ୍ଟର ସାଧାରଣ କରେ ଓ ଅନ୍ତିମ ଅର୍ଦ୍ଧଭାଗ ବିନଷ୍ଟ ହେଲେ ସଂଯୋଗ ବନ୍ଦ ହୁଏ। ଏକା ସୋକେଟ୍ ତେଣୁ ଦୁଇଥର ରେଜିଷ୍ଟର ହୁଏ ନାହିଁ, ଅର୍ଦ୍ଧଭାଗ ମଧ୍ୟରେ ଆଟମିକ୍ ଗଣନା କିମ୍ବା ଲକ୍ ଆବଶ୍ୟକ ନାହିଁ।

ବନ୍ଧ ହେବା ଦୁଇଟି ପଥ ରହିଛି: ସ୍ପଷ୍ଟ `close().await` ଡ୍ରାଇଭର ସମ୍ପୂର୍ଣ୍ଣ ହେବା ପର୍ଯ୍ୟନ୍ତ ପ୍ରତୀକ୍ଷା କରେ ଏବଂ ବନ୍ଧ ତ୍ରୁଟି ପ୍ରତିଦାନ କରେ, ଅବମୂଲ୍ୟ ହେଉଥିବା ହ୍ୟୁଲ୍‌କୁ `sock_drop` ମାଧ୍ୟମରେ ମୁଖ୍ୟ ଥ୍ରେଡ୍‌ରେ ଶୂନ ଆଲୋକାସନ୍ ସହିତ ସମକ୍ରୀୟ ଭାବେ ମୁକ୍ତ କରେ, ଇଭେଣ୍ଟ ଲୁପ୍‌କୁ ଅବରୋଧ କରେ ନାହିଁ।

## ମୌଳିକ ବୈଶିଷ୍ଟ୍ୟ

- ହୋଲ୍-ପଚ୍ ଷ୍ଟାଇଲ୍ ରିଉଜ୍ ବାନ୍ଡିଙ୍ଗ୍: `TcpSock` `set_reuse_addr`, `set_reuse_port` ମାଧ୍ୟମରେ ରିଉଜ୍ ବିକଳ୍ପ ସେଟ୍ କରେ, `bind` ସ୍ଥାନୀୟ ପ୍ରେସ୍ତାପତି ଉଠାଏ ଏବଂ ବାନ୍ଡ୍ କରେ, `connect` ପୂର୍ବରୁ ବାନ୍ଡ୍ କରାଯାଇଥିବା ହ୍ୟୁଲ୍ ଉପରେ ସିଧାସଳଳ କନେକ୍ଟ କରେ, ସ୍ଥାନୀୟ ପୋର୍ଟ କନେକ୍ସନ୍ ପୂର୍ବରେ ଓ ପରରେ ଅପରିବର୍ତ୍ତିତ ରହେ। ଅ-ବାନ୍ଡ୍ ଅବସ୍ଥାରେ, `connect` ପ୍ରତ୍ୟେକ ପ୍ରାର୍ଥୀ ପ୍ରେସ୍ତାପତି ଅନୁସାରେ ଗୋଟିଏ ଗୋଟିଏ ନୂଆ ହ୍ୟୁଲ୍ ଉଠାଏ, ବିଫଳ ସମୟରେ ପ୍ରଥମେ ସମକ୍ରୀୟ ଭାବେ ମୁକ୍ତ କରି ପରେ ପରବର୍ତ୍ତୀକୁ ଅଗ୍ରସର ହୁଏ; `connect_with` ପ୍ରଥମ ପେଲୋଡ୍‌କୁ ହ୍ୟାଣ୍ଡଶେକ୍ ସହିତ ବାହାର ଆଣିଥାଏ, ଏବଂ ସମସ୍ତ ବିଫଳ ପଥରେ ବୁଫର ମୁକ୍ତ କରେ।
- ଦ୍ୱି-ମୋଡ୍ ଲିଷ୍ଟେନିଂ: `TcpListener::bind_reused` ଆଡ୍ରେସ୍ ଓ ପୋର୍ଟ ଉଭୟ ଦୌରାୟୋଗକୁ ସକ୍ରିୟ କରେ, ଏକାଧିକ କୋର୍ ସମାନ ଆଡ୍ରେସ୍‌କୁ ବାଇଣ୍ଡ୍ କରିପାରେ, କର୍ନେଲ୍ ନୂଆ ସଂଯୋଗକୁ ପ୍ରତ୍ୟେକ କ୍ୟୁକୁ ବିତରଣ କରେ; `TcpListener::bind` କେବଳ ଆଡ୍ରେସ୍ ଦୌରାୟୋଗ ସକ୍ରିୟ କରେ, ପୁନଃ-ସ୍ଥାପିତ ସର୍ଭର ପାଇଁ ମୂଳ ପୋର୍ଟ ପୁଣି ଅଧିକାର କରିବା ପାଇଁ। `accept_unbound` ଅ-ରେଜିଷ୍ଟର ହ୍ୟାଣ୍ଡଲ୍ ପ୍ରଦାନ କରେ, `accept` ବର୍ତ୍ତମାନ ଥିବା କୋର୍‌ରେ ଅଧିକାର କରେ, `serve` ସ୍ଥାନୀୟ କ୍ରମାନ୍ୱୟରେ ପ୍ରକ୍ରିୟା କରେ, `serve_concurrent` ପ୍ରତ୍ୟେକ ସଂଯୋଗ ପାଇଁ ଏକ କୋର୍-ଲକାଲ୍ ଟାସ୍କ ଗଢେ। `mesh` ଫିଚର୍ ସକ୍ରିୟ କଲେ, `serve_dispatch` ଅ-ବନ୍ଧିତ ହ୍ୟାଣ୍ଡଲ୍‌କୁ `SockCorePort`‌କୁ ପ୍ରଦାନ କରେ, ପ୍ଲେସମେଣ୍ଟ ନୀତି ସର୍ବନିମ୍ନ ଭାରଯୁକ୍ତ ଓରକର କୋର୍‌କୁ ପଠାଏ।
- ସଂକଳ୍ପ ସ୍ଟ୍ରିମ୍ ଓ ପରିଚାଳିତ ରିସିଭ: `TcpStream` ଶୂନ୍ୟକାଳରେ କର୍ନେଲ୍ ବୁଫର ରଖେ ନାହିଁ, ହ୍ୟାଣ୍ଡଲ୍, ସାଧାରଣ ଡ୍ରାଇଭର ଓ ପୁଲ୍ ମାଲିକ ଏବଂ ଏକ ବିକଳ୍ପ ରିସିଭ୍ ୱିଣ୍ଡୋ ୧୨୮ ବାଇଟ୍‌ରୁ କମ୍ ଅବସ୍ଥାରେ ଗୋଛ ହୁଏ। `recv_managed` ଡ୍ରାଇଭର ପୁଲ୍‌ରୁ ବ୍ଲକ୍ ବାବତ କରେ, `AsyncReadManaged::fill_buf` ଓ `consume` ସେହି ବ୍ଲକ୍‌ରେ ସିଧାସଳଖ ପଢ଼େ, ୱିଣ୍ଡୋ ଖାଲି ହେଲେ ତାପରେ ପ୍ରତିସ୍ଥାପନ ହୁଏ।
- ଆବଶ୍ୟକତା ଅନୁସାରେ ଶୂନ-କପ୍ ଲେଖ: `AsyncWriteRent::write` ସର୍ବଦା ସାଧାରଣ ପଠାଉଥିବା ପଥରେ ଯାଏ; `write_zc` ସ୍ପଷ୍ଟ ଭାବରେ ଶୂନ-କପ୍ ନିର୍ଦ୍ଧାରଣ କରେ, ପେଲୋଡ୍ `SEND_ZC_THRESHOLD` (4096 ବାଇଟ୍) ଆସିଲେ ଡ୍ରାଇଭରର ଶୂନ-କପ୍ ପଠାଉଥିବାରେ ଭାଗ କରେ, କ୍ଷୁଦ୍ର ପେଲୋଡ୍‌କୁ ଏହା ଯେପରିକି କର୍ନେଲ୍‌ରେ କପ୍ କରେ, କ୍ଷୁଦ୍ର ଫ୍ରେମ୍ ପାଇଁ ପଞ୍ଜିକରଣ ଏବଂ ସମ୍ପୂର୍ଣ୍ଣତା ପ୍ରତିକ୍ରିୟାର ଖର୍ଚ୍ଚ ଟାଳିଆଇଥାଏ।
- ଜିରୋ-ଆଟମିକ୍ ଦ୍ୱି-ଅର୍ଦ୍ଧଭାଗ ପୂର୍ଣ୍ଣ-ଦ୍ୱିଦିଗ: `split` `ReadHalf` ଓ `WriteHalf` ଉଦାର କରେ, ଅଲୋକେସନ୍ କିମ୍ବା ପରିସନ୍ଦର୍ଶନ ଗଣନା ବୱ୍ଧିତା ନାହିଁ; `into_split` ଦୁଇଟି ମାଲିକିଆ ଅର୍ଦ୍ଧଭାଗ ପ୍ରଦାନ କରେ ଯେଉଁଗୁଡ଼ିକ ପ୍ରତ୍ୟେକ ସାଧାରଣ ଗାର୍ଡ ଅଧିକାର କରେ, ପଢ଼ିବା ଓ ଲେଖିବା ଏକାସାଙ୍ଗରେ ଚାଲିପାରେ, ହ୍ୟାଣ୍ଡଲ୍ ଅନ୍ତିମ ଅର୍ଦ୍ଧଭାଗ ବିନଷ୍ଟ ହେଲେ ବନ୍ଦ ହୁଏ। `OwnedReadHalf::reunite` ସମାନ ସ୍ଟ୍ରିମ୍‌ର ଦୁଇଟି ଅର୍ଦ୍ଧଭାଗକୁ `TcpStream`‌ରେ ପୁଣି ଯୋଡ଼େ, ଏବଂ ଅ-ଉପଭୋଗିତ ରିସିଭ୍ ୱିଣ୍ଡୋକୁ ନେଇଯାଏ; କ୍ରସ୍-ସ୍ଟ୍ରିମ୍ ଯୋଡ଼େବଣ ଦୁଇଟି ଅର୍ଦ୍ଧଭାଗ ସହ `ReuniteError` ପ୍ରଦାନ କରେ।

## ଫିଚର୍ ଗେଟିଂ

| ଫିଚର୍ | ଅବସ୍ଥା | କାର୍ଯ୍ୟ |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| ଡିଫଲ୍ଟ ଗଠନ | କୌଣସି ଫିଚର୍ ନାହିଁ | ସ୍ଥାନୀୟ ବାଇଣ୍ଡିଂ, କଣେକ୍ସନ୍, ଲିଷ୍ଟେନିଂ, ବିଭାଜନ ଓ ପ୍ରସ୍ତାବନ-ଗ୍ରହଣ, [hio_mesh](https://docs.rs/hio_mesh) ଉପରେ ନିର୍ଭର କରେ ନାହିଁ |
| `mesh` | ଅ-ଡିଫଲ୍ଟ | `TcpListener::serve_dispatch` ଓ `TcpError::Mesh` ଯୋଡ଼େ, [hio_mesh](https://docs.rs/hio_mesh) ନିର୍ଭରତା ଆଣେ |

## ମୋଡ୍ୟୁଲ୍ ସଂରଚନା

- `src/lib.rs`: ମୋଡ୍ୟୁଲ୍ ଘୋଷଣା ଓ କ୍ରେଟ୍ ଉତ୍ସ ପୁନଃ-ପ୍ରସ୍ତାବନ।
- `src/error.rs`: `TcpError` ର ବିଫଳତା ଶାଖା `Net`, `Io`, `Closed`, `ManagedPending` ଓ `Mesh`, ଏବଂ `std::io::Error` କୁ ରୂପାନ୍ତର।
- `src/sock.rs`: `TcpSock` ବଣ୍ଟାକର୍ତ୍ତା ଓ ବାଇଣ୍ଡିଂ, କଣେକ୍ସନ୍ ପ୍ରବାହ।
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` ଓ ତିନି ପ୍ରକାର ଗ୍ରହଣ ଚକ୍ର।
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, ପରିଚାଳିତ ରିସିଭ୍ ୱିଣ୍ଡୋ ଓ ଅଦାପ୍ଟିଭ୍ ପ୍ରସ୍ତାବନ।
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ଭ୍ୟୁତ୍ତର ସାଧାରଣ ଗାର୍ଡ ଓ `ReuniteError`।
- `examples/tcp_echo.rs`: ଦୌରାୟୋଗ ଲିଷ୍ଟେନିଂ, ହୋଲ୍-ପଞ୍ଚିଂ ବାଇଣ୍ଡିଂ, ବିଭକ୍ତ ଅର୍ଦ୍ଧଭାଗ ଇକୋ ଓ ପରିଚାଳିତ ପଢ଼ିବାର ସମ୍ପୂର୍ଣ୍ଣ ପ୍ରଦର୍ଶନ।

## ବ୍ୟବହାର ଉଦାହରଣ

ନିମ୍ନରେ ସମ୍ପୂର୍ଣ୍ଣ ଚାଳନୀୟ ଉଦାହରଣ `examples/tcp_echo.rs` ସହ ସମ୍ପୃକ୍ତ:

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

## ଡିଜାଇନ୍ ପୃଷ୍ଠଭୂମି

ଡେସ୍କ୍ରିପ୍ଟର କେବଳ ଥରେ ରେଜିଷ୍ଟର ହୋଇପାରେ, ଏହି ସ୍ଥଳାବସ୍ଥା ଇଣ୍ଟରଫେସ୍‌ର ଆକୃତି ନିର୍ଦ୍ଧାରଣ କରେ। `TcpSock` ର `bind` ନିଜକୁ ସେବା କରି ପ୍ରତିସ୍ଥାପନ କରେ, ବାଇଣ୍ଡ୍ ହୋଇଥିବା ମୂଲ୍ୟ ପୁଣି ବାଇଣ୍ଡ୍ କଲେ `InvalidInput` ପ୍ରାପ୍ତ; `listen` ଓ `connect` ମୂଲ୍ୟ ଅନୁସାରେ ହ୍ୟାଣ୍ଡଲ୍ ପ୍ରାପ୍ତ କରେ, ଅଭିବ୍ୟକ୍ତକାରୀ ପରେ ଅଧିକାରରେ ବ୍ୟବହାର କରିପାରେ ନାହିଁ। ହୋଲ୍-ପଞ୍ଚିଂ ପାଇଁ ଆବଶ୍ୟକ ତିନି ପଦକ୍ଷେପ ଦୌରାୟୋଗ ବିକଳ୍ପ, ସ୍ଥାନୀୟ ଆଡ୍ରେସ୍ ବାଇଣ୍ଡିଂ, ପରସ୍ପର ପକ୍ଷକୁ କଣେକ୍ସନ୍ ଭାବରେ ଦୃଢୀଭୁତ ହୋଇଛି।

ଲିଷ୍ଟେନର ସମାନ ଆଡ୍ରେସ୍‌ରେ ବାଇଣ୍ଡ୍ କଲେ, କର୍ନେଲ୍ ନୂଆ ସଂଯୋଗକୁ ଭିନ୍ନ କ୍ୟୁରେ ବିତରଣ କରିବାର ଦାୟିତ୍ୱ ନେଇଥାଏ, କ୍ରସ୍-କୋର୍ ବିଭାଜନରେ ଥିଏ ଡାଟା ସ୍ଥାନାନ୍ତରଣ ହୁଏ ନାହିଁ। `accept_unbound` ଅ-ରେଜିଷ୍ଟର ହ୍ୟାଣ୍ଡଲ୍ ପ୍ରଦାନ କରେ, ପ୍ଲେସମେଣ୍ଟ ନୀତି ତେଣୁ ଯେକୌଣସି କୋର୍ ଅଧିକାର ପୂର୍ବରୁ ଲକ୍ଷ୍ୟ ଆଡ୍ରେସ୍ ଦେଖିପାରେ; `serve_dispatch` ହ୍ୟାଣ୍ଡଲ୍‌କୁ ସିଧାସଳଖ ଓରକର କୋର୍‌କୁ ପ୍ରଦାନ କରେ, ପ୍ରଥମେ ଗ୍ରହଣ କୋର୍‌ରେ ରେଜିଷ୍ଟର କରି ପରେ ସ୍ଥାନାନ୍ତରଣର ଯାତ୍ରା ଏକାଠି କରେ।

ପ୍ରବାହ କର୍ନେଲ୍ ବୁଫରକୁ ପ୍ରକୃତ ଭାବରେ ଆବଶ୍ୟକ ହେବା ପର୍ଯ୍ୟନ୍ତ ରକ୍ଷା କରେ। ପରିଚାଳିତ ଗ୍ରହଣ ପୁଲ୍ ବ୍ଲକ୍ ଦ୍ୱାରା ଏକ ପଢ଼ିବା ସମୟଧାରକ ରଖେ, ଉଇନ୍ଡୋ ଖପ୍ ହୋଇଗଲେ ତୁରନ୍ତ ଫେରାଏ, ନୀହାଳ କନେକ୍ସନ୍ କୌଣସି ବ୍ଲକ୍ ଅସ୍ଥାୟୀ କରେ ନାହିଁ; ସାଧାରଣ ପଢ଼ିବା କଲରର ବୁଫରକୁ ଅଗ୍ରାହଣ କରେ। ଶୂନ-କପ୍ ପଠାଉଥିବା ପାଇଁ ମେମୋରୀ ପଞ୍ଜିକରଣ ଏବଂ ସମ୍ପୂର୍ଣ୍ଣତା ପର୍ଯ୍ୟନ୍ତ ପ୍ରତୀକ୍ଷା ଆବଶ୍ୟକ, ଥିକ୍ ଖର୍ଚ୍ଚ କ୍ଷୁଦ୍ର ପେଲୋଡ୍ ଉପରେ ଅର୍ଥହୀନ, ତେଣୁ `write_zc` `SEND_ZC_THRESHOLD` ଅନୁସାରେ ଶୂନ-କପ୍ ଓ କପ୍ ମଧ୍ୟରେ ସଞ୍ଚାଳନ କରେ; `AsyncWriteRent::write` ସେହି ସଞ୍ଚାଳନରେ ଅଂଶ ଗ୍ରହଣ କରେ ନାହିଁ, ସର୍ବଦା ସାଧାରଣ ପଠାଉଥିବା ପଥରେ ଯାଏ।

ବିଭାଜନ କେବଳ ଏକକ କୋର ଭିତରେ ଘଟେ। ଅଗ୍ରାହଣ ଅର୍ଧ ଡ଼ିଗ୍‌ରେ ପ୍ରତି-ଗଣନା ଧରି ରଖେ ନାହିଁ; ମଲ୍ତିକ୍ ଅର୍ଧ `Rc` ଦ୍ୱାରା ଏକ ଗାର୍ଡ ସାଂବଂଧ୍ୟ କରେ, ସର୍ବଶେଷ ଅର୍ଧ ଅବମୂଲ୍ୟ ହେଲେ ସମକ୍ରୀୟ ଭାବେ ମୁକ୍ତ ହୁଏ। ପଢ଼ିବା, ଲେଖିବା ଦିଗ ପୃଥକ ଭାବରେ ସ୍ୱାଧୀନ, କିନ୍ତୁ ପ୍ରସ୍ତୁତି ସ୍ତର ପ୍ରତ୍ୟେକ ଦିଗରେ କେବଳ ଏକ ଚାକାସୀ ରଖେ, ଦୁଇଟି କାମ ଏକତ୍ର ସେହି ଦିଗକୁ ଚାକାସୀ କରିପାରିବ ନାହିଁ। ଗାର୍ଡ `sock_drop` ମାଧ୍ୟମରେ କଲ୍ ଥ୍ରେଡ୍ ଉପରେ ସମକ୍ରୀୟ ଭାବେ ହ୍ୟୁଲ୍ ମୁକ୍ତ କରେ, କୌଣସି କାମ ଆଲୋକାସନ୍ କରେ ନାହିଁ, ଏକସିକ୍ୟୁଟର ଉପରେ ନିର୍ଭର କରେ ନାହିଁ, ଏବଂ ନଷ୍ଟ ହୁଏ ନାହିଁ।
