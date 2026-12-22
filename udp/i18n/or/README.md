[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio ର UDP ସ୍ତର। ଏହା [hio_net](https://docs.rs/hio_net) ର ସକେଟ୍ ଭୂମି ଓ [hio_trait](https://docs.rs/hio_trait) ର ଡାଟାଗ୍ରାମ୍ ଡ୍ରାଇଭର ଚୁକ୍ତି ଉପରେ, ପୋର୍ଟ ପୁଲ୍ ବାଇନ୍ଡିଂ, ସଂଯୁକ୍ତ ସକେଟ୍, 64 ପାକେଟ୍ ବ୍ୟାଚ୍ ଅମ୍ବ/ପ୍ରାପ୍ତ, ସେଗମେଣ୍ଟେସନ ଓ ମର୍ଜିଂ ଡିସିଲୋଡିଂ ସଂଯୋଜନା, ଓ ଗରମ୍ ବର୍ଷ୍ତୁକ୍ସ ଅଧିନ କୋରୋଟେନ ସ୍ୱିଚ୍ ନକରିବା ଗୁଣର ଅଣ-ଅବରୋଧକ କ୍ୱିକ୍ ପାଥ୍ ପ୍ରଦାନ କରେ।

ଡାଟାଗ୍ରାମ୍ ଷ୍ଟାକ୍ ଦୁଇଟି ବେଗରେ କାମ କରେ। ଅସିଂକ୍ରନିକ୍ ଆଇନଟର୍ଫେସ୍ ଟାସ୍କ୍ ସସ୍ପେଣ୍ଡ୍ କରେ, କର୍ନେଲରେ ଅଗ୍ରଗତି ହେଲେ ଫିରିଆଏ; `try_` ଶ୍ରେଣୀ କେବଳ ଗୋଟିଏ ସିଷ୍ଟମ୍ କଲ୍ ପଠାଏ, ସକେଟ୍ ଖାଲି ଅଛିଲେ ତୁର୍ତ୍ତର `None` ଫେରାଏ। ସେହି ହ୍ୟାଣ୍ଡଲ୍ ସେଟ୍ ଦୁଟିଆକୁ ସମାନଭାବେ ପ୍ରଦାନ କରେ, ରିଆକ୍ଟର୍ ପ୍ରଥମେ ଡଝୋ `try_` ଚାଳନା କରି କ୍ୟୁ ପାତି କରେ, କେବଳ ସତ୍ୟରେ ଖାଲି ହେଲେ ଅସିଂକ୍ରନିକ୍ ଅପେକ୍ଷାରେ ଫିରିଆଏ।

## ମୂଳ ଗୁଣ

- ସମ୍ବନ୍ଧିତ ପୋର୍ଟ ପୁଲ୍: `UdpSock::bind_pool` `cnt` ଅନୁସାରେ କ୍ରମିକ ପୋର୍ଟ ବାଣ୍ଡ୍ କରେ। ପୋର୍ଟ `P` ନିର୍ଦ୍ଧାରିତ ହେଲେ `P, P+1, …` କ୍ରମାନୁସାରେ ବାଣ୍ଡ୍ ହୁଏ; ପୋର୍ଟ 0 ହେଲେ ପ୍ରଥମେ ଏକ ଅଧଃକାଳୀନ ପୋର୍ଟ ବାଣ୍ଡ୍ ହୁଏ, ତା'ପରେ କର୍ଣେଲ୍-ଚୟିତ ପୋର୍ଟ ଦ୍ୱାରା ପରବର୍ତ୍ତୀ ସ୍ଲଟ୍ଗୁଡ଼ିକୁ ବାଣ୍ଡ୍ କରାଯାଏ, ତେଣୁ ପୁଲ୍ ଭିତରେ ପୋର୍ଟଗୁଡ଼ିକ ସର୍ବଦା କ୍ରମିକ ରହେ। ପୋର୍ଟ ଶେଷ ହେଲେ କିମ୍ବା ଯେକୌଣସି ସ୍ଲଟ୍ ବିଫଳ ହେଲେ, ବାଣ୍ଡ୍ ହୋଇଥିବା ସମସ୍ତ ସକେଟ୍ ସମକାଳୀନ ଭାବେ ମୁକ୍ତ ହୁଏ, କୌଣସି ଡେସ୍କ୍ରିପ୍ଟର ଅବଶିଷ୍ଟ ନଥାଏ।
- ହ୍ୟାଣ୍ଡଲ୍ ଗ୍ରହଣ ଓ ପର୍ଟ୍ ହୋଲିଂ: `UdpSock::from_std` ବାଇନ୍ଡ୍ ହୋଇଥିବା ମାନକ ସକେଟ୍ ସିଧାସଳଖ ଗ୍ରହଣ କରେ, ଡେସ୍କ୍ରିପ୍ଟର ପୁନର୍ବାର ଖୋଲେ ନାହିଁ, ପର୍ଟ୍ ହୋଲିଂ ପର୍ଯ୍ୟାୟରେ ନିର୍ବଚିତ ପୋର୍ଟ ଓ କର୍ନେଲ୍ ଅବସ୍ଥା ମୂଳ ରୂପରେ ସଂରକ୍ଷିତ ରହେ; `from_unbound` ଡାଜିଷ୍ଟ ହୋଇନଥିବା ହ୍ୟାଣ୍ଡଲ୍ ଗ୍ରହଣ କରେ। `connect` ଡିଫଲ୍ଟ ପିଅର୍ ସ୍ଥିର କରେ, `into_connected` ସେହି ହ୍ୟାଣ୍ଡଲ୍ ଧାରଣ କରିଥିବା `ConnectedUdp` ହସ୍ତାନ୍ତର କରେ, ଯାହା ପିଅର୍ ପତ୍ତା ସଂରକ୍ଷିତ କରେ, ପରବର୍ତ୍ତୀ ଅମ୍ବ/ପ୍ରାପ୍ତରେ ଆଉ ପତ୍ତା ପଠାଯାଏ ନାହିଁ।
- ଗୋଟିଏ ସିଷ୍ଟମ୍ କଲ୍‌ର ବ୍ୟାଚ୍ ପ୍ରକ୍ରିୟା: `UdpSendBatch` `BATCH_CAP` (64) ସୀମାରେ ପେଲୋଡ୍ ଓ ଲକ୍ଷ୍ୟ ପତ୍ତା ଯୋଡ଼ି ଭାବରେ ସଂରକ୍ଷିତ କରେ, `UdpRecvBatch` ପ୍ରତି ସ୍ଲଟ୍ ପାଇଁ ଏକ ଲେଖାଯୋଗ୍ୟ ବଫର ଓ ଗୋଟିଏ ମେଟାଡାଟା ପ୍ରସ୍ତୁତ କରେ। ଦୁଟିଆ ପ୍ରତ୍ୟେକ `UdpBatch` ଓ `UdpBatchMut` ର ଅଧିକାର ଚୁକ୍ତି ପ୍ରୟୋଗ କରେ, କର୍ନେଲ୍ ପେଲୋଡ୍ ଧାରଣ କରୁଥିବା ସମୟରେ ବ୍ୟାଚ୍ କଣ୍ଟେନର୍ ସୁରକ୍ଷିତ ଭାବେ ଫେରିପାରେ। ଫେରିଥିବା କାଉଣ୍ଟ କର୍ନେଲ୍ ଗ୍ରହଣ କରିଥିବା ପାକେଟ୍ ସଂଖ୍ୟା, ଯାହା କ୍ୟୁ ଦୈର୍ଘ୍ୟଠାରୁ କମ୍ ହୋଇପାରେ; `drain_front` ପୂର୍ବ ପଠା ଶୃଙ୍ଖଳା ହଟାଇବା ପରେ ବାକି ଅଂଶ ପଠାଇବାକୁ ଜାରିଆଧାର କରିପାରେ, ଖାଲି କ୍ୟୁର ବ୍ୟାଚ୍ ଅମ୍ବ `EmptyBatch` ଦ୍ୱାରା ପ୍ରତିଷ୍ଟିତ ହୁଏ ଓ ଡ୍ରାଇଭରକୁ ପଠାଯାଏ ନାହିଁ।
- ପୁଲ୍ଡ ରିସିଭ୍ ସ୍ଲଟ୍: `UdpRecvBatch::from_net_pool` ନ୍ୟୁକ୍ଲିୟସ୍ ଭିତର `NetBufPool` ରୁ `SizeClass::K2` (2KB, ଏକ ଇଥରନେଟ୍ ଫ୍ରେମ୍ ପ୍ଲସ୍ ପ୍ରୋଟୋକଲ୍ ହେଡର) ଶ୍ରେଣୀର ବ୍ଲକ୍ ଉଦ୍ଧାର କରେ, ସ୍ଥିର ବର୍ଷ୍ତୁକ୍ସ ଅଧିନ କେବଳ ପୁଲ୍ ବ୍ଲକ୍ ପୁନଃପ୍ରାପ୍ତ କରେ, ନୂଆ ଆଲୋକାସନ ନକରେ। ପ୍ରତି ସ୍ଲଟ୍ ଲୋଡ୍ ସମୟରେ ଥରେ ଜିରୋ କଲ୍ ହୁଏ, ତେଣୁ `try_recv_batch` ସୁରକ୍ଷିତ ଭାବରେ ସମ୍ପୂର୍ଣ୍ଣ କ୍ୟାପାସିଟି କର୍ନେଲକୁ ଦେଇପାରେ।
- ଡିସିଲୋଡିଂ ସଂଯୋଜନା: `set_gro` ରିସିଭ୍ ମର୍ଜ୍ ଟିଗଳ କରେ, `gso_max_seg` ଏକକ ସେଗମେଣ୍ଟ ସର୍ବାଧିକ ପେଲୋଡ୍ ଗତିକରେ (1 ଅର୍ଥାନ୍ତ ନିଷ୍ପର୍ଯ୍ୟାୟ), `set_tos_ecn` ECN ବିଟ୍ ବହନ କରୁଥିବା ଟ୍ରାଫିକ୍ କ୍ଲାସ୍ ବାଇଟ୍ ସେଟ୍ କରେ। ନିଷ୍ପର୍ଯ୍ୟାୟ ପ୍ଲଟଫର୍ମ୍ ଅନୁରୋଧ ଗ୍ରହଣ କରି ପୂର୍ବ ଅଭାବ ବଜାୟ ରଖେ, କଲ୍ ଆକର ଦାୟିତ୍ୱରେ ପ୍ଲଟଫର୍ମ୍ ପ୍ରବେଦନ ଆବଶ୍ୟକ ନାହିଁ।
- ଅଣ-ଅବରୋଧକ ଖାଲିକରିବା: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` କଡ଼ାକଡ଼ି `WouldBlock` କିମ୍ବା `EAGAIN` ସମୟରେ କେବଳ `None` ଫେରାଏ, ଅନ୍ୟାଂଶ ଫଳ (ହାର୍ଡ ଏରର ସହୀତ) ସବୁ `Some` ରେ ବାଣ୍ଡେଲ୍ ହୁଏ, ରିଆକ୍ଟର୍ ହାର୍ଡ ଏରରକୁ "ସାମୟିକ ଭାବେ ତଥ୍ୟ ନାହିଁ" ଭାବି ରିଟ୍ରାଇ କରେ ନାହିଁ। `send_gso` ଓ `try_send_gso` ସେଗମେଣ୍ଟ ଦୈର୍ଘ୍ୟ 0 ଅଛିଲେ `InvalidSegSize` ଦ୍ୱାରା ପ୍ରତିଷ୍ଟିତ କରି ବଫର୍ ଫେରାଏ; ଗୋଟିଏ `try_send_gso` ସର୍ବାଧିକ `BATCH_CAP` ସେଗମେଣ୍ଟ୍ ଧାରଣ କରେ, ଅଧିକ ଦୈର୍ଘ୍ୟର ବଫର ଫେରିଥିବା ବାଇଟ୍ ସଂଖ୍ୟା ଅନୁସାରେ ଜାରିଆଧାର ଅମ୍ବ ହୁଏ।

## ମଡ୍ୟୁଲ୍ ଗଠନ

- `src/lib.rs`: ମଡ୍ୟୁଲ୍ ଘୋଷଣା ଓ କ୍ରେଟ୍ ମୂଳ ସମତଳ ପୁନଃ-ନିର୍ଗମନ।
- `src/error.rs`: `UdpError` ର ବିଫଳ ଶାଖା `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, ଏବଂ `std::io::Error` କୁ ପରିବର୍ତ୍ତନ।
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` ଓ ଦୁଇଟି ବ୍ୟାଚ୍ ଅଧିକାର ପ୍ରୟୋଗ।
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, କଲୋଜ୍ ଗାର୍ଡ ଓ ସମ୍ପୂର୍ଣ୍ଣ ଅମ୍ବ/ପ୍ରାପ୍ତ ପଥ।
- `examples/udp_batch.rs`: 64 ପାକେଟ୍ ବ୍ୟାଚ୍ ଅମ୍ବ, ବ୍ୟାଚ୍ ଖାଲିକରିବା ଓ ସେଗମେଣ୍ଟଡ୍ ଅମ୍ବର ସମ୍ପୂର୍ଣ୍ଣ ପ୍ରଦର୍ଶନ।

## ବ୍ୟବହାର ଉଦାହରଣ

ନିମ୍ନରେ ସମ୍ପୂର୍ଣ୍ଣ ଚାଳନଯୋଗ୍ୟ ଉଦାହରଣ `examples/udp_batch.rs` ସହ ସମ୍ପର୍କିତ:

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

## ଡିଜାଇନ୍ ପୃଷ୍ଠଭୂମି

ମହତ୍ତମ-ପାଥ୍ ଏକୀକରଣର ଥ୍ରୁପୁଟ୍ ଦୁଇଟି ବସ୍ତୁ ଉପରେ ନିର୍ଭର କରେ: ଗୋଟିଏ ୱାକ୍-ଅପ୍ କେତେ ଡାଟାଗ୍ରାମ୍ ନେଇଯାଇପାରେ, ଏବଂ ଗୋଟିଏ ସିଷ୍ଟମ୍ କଲ୍ କେତେ ସବ୍ମିଟ୍ କରିପାରେ। ପ୍ରତି-ପାକେଟ୍ ଅସିଂକ୍ରନିକ୍ ଅମ୍ବ/ପ୍ରାପ୍ତ ଗରମ୍ ବର୍ଷ୍ତୁକ୍ସ ଅଧିନ ପ୍ରତି ପାକେଟ୍ ପାଇଁ ଥରେ ଷ୍ଟେଟ୍-ମେସିନ୍ ୱାକ୍-ଅପ୍ ଦେଉଛି, ବ୍ୟାଚ୍ ଆଇନଟର୍ଫେସ୍ 64 ଟି ଡାଟାଗ୍ରାମ୍‌କୁ ଗୋଟିଏ ସିଷ୍ଟମ୍ କଲ୍‌ରେ ଚାପି ରଖେ, ହାର୍ଡୱେର ସେଗମେଣ୍ଟେସନ (Linux ର GSO, Windows ର USO, macOS ର `sendmsg_x`) ଓ ରିସିଭ୍ ମର୍ଜିଂ (GRO/URO/`recvmsg_x`) ସହ ଯୋଡ଼ି, ପ୍ରତି ୱାକ୍-ଅପ୍‌ରେ ବହନ ହେଉଥିବା ବାଇଟ୍ ସଂଖ୍ୟା କଡ଼ାକଡ଼ି ବଢ଼େ।

ବ୍ୟାଚ୍ କଣ୍ଟେନର୍ ତେଣୁ ଠିଆଁ ସୀମା ଅନୁସାରେ ଡିଜାଇନ୍ ହୋଇଛି। `BATCH_CAP` ଏକ କମ୍ପାଇଲ୍-ଟାଇମ୍ କୋଣ୍ଷ୍ଟାଣ୍ଟ୍, ଦୁଇଟି କଣ୍ଟେନରର ଟେବଲ୍ ଦୈର୍ଘ୍ୟ ଏହାଠାରୁ ଅଧିକ ହୁଏ ନାହିଁ, ବର୍ଷ୍ତୁକ୍ସ ମାପ କେବଳ ଗୋଟିଏ ଥାରେ ନିୟନ୍ତ୍ରିତ। ଅମ୍ବ ବ୍ୟାଚ୍ ପେଲୋଡ୍ ଓ ଲକ୍ଷ୍ୟ ପତ୍ତା ଦୁଇଟି ସମାନ୍ତରାଳ ଟେବଲ୍ରେ ରଖେ, ଇଣ୍ଡେକ୍ସ ଦ୍ୱାରା ପତ୍ତା ଗ୍ରହଣ କରେ, ଗଠନ ମଧ୍ୟରେ ଝପ୍ପେଟ୍ ଆବଶ୍ୟକ ନାହିଁ; ରିସିଭ୍ ବ୍ୟାଚ୍ ପ୍ରତି ସ୍ଲଟ୍ ପାଇଁ ଗୋଟିଏ ମେଟାଡାଟା ଦେଏ, ସୋର୍ସ ପତ୍ତା, ପେଲୋଡ୍ ଦୈର୍ଘ୍ୟ, ଡିସିଲୋଡେଡ୍ ସେଗମେଣ୍ଟ ଦୈର୍ଘ୍ୟ ଓ ECN ବିଟ୍ ଗୋଟିଏ ଥରେ ଫେରିଆଏ।

ରିସିଭ୍ ସ୍ଲଟ୍ ସିଧାସଳଖ ନ୍ୟୁକ୍ଲିୟସ୍ ଭିତର ପୁଲର 2KB ଶ୍ରେଣୀରୁ ଆସେ। 1500 ବାଇଟ୍ MTU ପ୍ଲସ୍ ପ୍ରୋଟୋକଲ୍ ହେଡର ଠିକ୍ ଗୋଟିଏ ବ୍ଲକ୍ରେ ଯାଏ, ପୁଲ୍ ବ୍ଲକ୍ ବର୍ଷ୍ତୁକ୍ସ ମଧ୍ୟରେ ପୁନଃପୁନଃ ପୁନଃପ୍ରାପ୍ତ ହୁଏ, ସ୍ଥିର ଅବସ୍ଥାରେ ରିସିଭ୍ ହିପ୍ ଆଲୋକାସନ ସୃଷ୍ଟି କରେ ନାହିଁ। ସ୍ଲଟ୍ ଲୋଡ୍ ସମୟରେ ଜିରୋ କଲ୍ ହୁଏ, ତେଣୁ ପୂର୍ଣ୍ଣ ବ୍ଲକ୍ କ୍ୟାପାସିଟି ସମ୍ପୂର୍ଣ୍ଣ ଇନିସିୟାଲାଇଜ୍ଡ ବାଇଟ୍, ଅଣ-ଅବରୋଧକ ବ୍ୟାଚ୍ ରିସିଭ୍ ରେବ୍ ସ୍ଲାଇସ୍ କର୍ନେଲକୁ ଦେଇପାରେ ଅନିନିସିୟାଲାଇଜଡ୍ ରିଡ୍ ନାହିଁ।

ଅଣ-ଅବରୋଧକ ଓ ଅସିଂକ୍ରନିକ୍ ସମାନ ବ୍ୟାଚ୍ ହ୍ୟାଣ୍ଡଲ୍ ଅଂଶୀଦାର୍, ପାର୍ଥକ୍ୟ କେବଳ ସେମାଣ୍ଟିକ୍ରେ। `try_` ଶ୍ରେଣୀ କଡ଼ାକଡ଼ି "କେବଳ `WouldBlock`/`EAGAIN` ହିଁ `None`" ଅବଲମ୍ବନ କରେ, ରିଆକ୍ଟର୍ ପ୍ରକୃତ ଏରରକୁ ଦେଖିଲେ ରିଟ୍ରାଇ ଲଭାଇ ହୁଏ ନାହିଁ; ଅସିଂକ୍ରନିକ୍ ଆଇନଟର୍ଫେସ୍ ସସ୍ପେଣ୍ଡ୍ ଓ ୱାକ୍-ଅପ୍ ଦାୟିତ୍ୱ ଯାଆଏ। କଲ୍ ଆକର ପ୍ରଥମେ ଖାଲିକରି ପରେ ଅପେକ୍ଷା କରିପାରେ, ୱାକ୍-ଅପ୍ ସଂଖ୍ୟାକୁ ବର୍ଷ୍ତୁକ୍ସ ସଂଖ୍ୟା ସହ ସମାନ କ୍ରମରେ ରଖିପାରେ।

ହ୍ୟାଣ୍ଡଲ୍ଗୁଡ଼ିକ ରେକୌଣୀୟ। `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` ଏକମାତ୍ର ମାଲିକତ୍ୱ ପ୍ରଦାନ କରେ, `close` ଓ `into_connected` ମୂଲ୍ୟ-ଦ୍ୱାରା ନେଇଯାଏ; ବିନଷ୍ଟି ପ୍ରକ୍ରିୟା `sock_drop` ମାଧ୍ୟମରେ ଆହ୍ୱାନ କରାହୁଏଥିବା ଥ୍ରେଡ୍‌ରେ ଶୂନ ଆବଣ୍ଟନ ସହିତ ସମକାଳୀନ ଭାବେ ମୁକ୍ତ ହୁଏ, ଉଦ୍ଦିଷ୍ଟ `close().await` ଡ୍ରାଇଭରର ଅସମକାଳୀନ ବନ୍ଦ ହେବାକୁ ଅପେକ୍ଷା କରି ତ୍ରୁଟି ପ୍ରଦାନ କରେ, ଉଭୟ ପଥରେ ଡେସ୍କ୍ରିପ୍ଟର ଲିକ୍ ହୁଏ ନାହିଁ।
