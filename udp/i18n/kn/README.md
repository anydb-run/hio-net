[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio ಯ UDP ಪದರ. ಇದು [hio_net](https://docs.rs/hio_net) ಸಾಕೆಟ್ ಮೂಲ ಮತ್ತು [hio_trait](https://docs.rs/hio_trait) ದತ್ತವಿಸ್ತು ಡ್ರೈವರ್ ಒಪ್ಪಂದದ ಮೇಲೆ ನಿಂತು, ಪೋರ್ಟ್ ಪೂಲ್ ಬಂಧನ, ಸಂಪರ್ಕಿತ ಸಾಕೆಟ್, 64 ಪ್ಯಾಕೆಟ್ ಬ್ಯಾಚ್ ಕಳುಹಿಕೆ/ಸ್ವೀಕರಣ, ವಿಭಜನೆ ಮತ್ತು ಮೆರ್ಜ್ ಓಫ್‌ಲೋಡ್ ಟ್ಯೂನಿಂಗ್, ಮತ್ತು ಉಷ್ಣ ಭರೆಯ ಸಂದರ್ಭದಲ್ಲಿ ಕೋರೋಟಿನ್ ಮಾರ್ಪಾಟು ಮಾಡದ ಬ್ಲಾಕ್-ಮುಕ್ತ ವೇಗದ ಮಾರ್ಗವನ್ನು ಒದಗಿಸುತ್ತದೆ.

ದತ್ತವಿಸ್ತು ಸ್ಟ್ಯಾಕಿಗೆ ಎರಡು ವೇಗಗಳಿವೆ. ಅಸಿಂಕ್ ಇಂಟರ್‌ಫೇಸ್ ಕಾರ್ಯಗಳನ್ನು ಸ್ಥಗಿತಗೊಳಿಸಿ, ಕರ್ನಲ್ ಪ್ರಗತಿ ಮಾಡಿದ ನಂತರ ವೇಕ್ ಮಾಡುತ್ತದೆ; `try_` ಸೆರೀಸ್ ಕೇವಲ ಒಂದು ಸಿಸ್ಟಮ್ ಕರೆ ಮಾಡಿ, ಸಾಕೆಟ್ ಖಾಲಿಯಾಗಿದ್ದರೆ ತಕ್ಷಣ `None` ಕೊಡುತ್ತದೆ. ಒಂದೇ ಹ್ಯಾಂಡಲ್ ಎರಡನ್ನೂ ಒದಗಿಸುತ್ತದೆ; ರಿಫಲ್ಟ್ ಮೊದಲು ಹಲವು `try_` ಕರೆಗಳನ್ನು ಬಾಚಿ ಕ್ಯೂವನ್ನು ಖಾಲಿ ಮಾಡಬಹುದು, ನಿಜವಾಗಿಯೂ ಖಾಲಿಯಾದಾಗ ಮಾತ್ರ ಅಸಿಂಕ್ ಕಾಯುವಿಕೆಗೆ ಮರಳಬಹುದು.

## ಪ್ರಮುಖ ವೈಶಿಷ್ಟ್ಯಗಳು

- ನಿರಂತರ ಪೋರ್ಟ್ ಪೂಲ್: `UdpSock::bind_pool` `cnt` ಆಧಾರದ ಮೇಲೆ ನಿರಂತರ ಪೋರ್ಟ್‌ಗಳನ್ನು ಬಂಧಿಸುತ್ತದೆ. ಪೋರ್ಟ್ `P` ಸೂಚಿಸಿದಾಗ `P, P+1, …` ಅನ್ನು ಕ್ರಮಬದ್ಧವಾಗಿ ಬಂಧಿಸಲಾಗುತ್ತದೆ; ಪೋರ್ಟ್ 0 ಆದಾಗ ಮೊದಲು ಒಂದು ಅರಚ್ಛಿಕ ಪೋರ್ಟ್‌ ಅನ್ನು ಬಂಧಿಸಿ, ನಂತರ ಕರ್ನಲ್ ಆಯ್ಕೆಮಾಡಿರುವ ಪೋರ್ಟ್‌ನಿಂದ ಅನುಕ್ರಮ ಸ್ಲಾಟ್‌ಗಳನ್ನು ಬಂಧಿಸಲಾಗುತ್ತದೆ, ಪೂಲ್‌ನಲ್ಲಿನ ಪೋರ್ಟ್‌ಗಳು ಆದ್ದರಿಂದ ಯಾವಾಗಲೂ ನಿರಂತರವಾಗಿರುತ್ತವೆ. ಪೋರ್ಟ್‌ಗಳು ಖಾಲಿಯಾದಾಗ ಅಥವಾ ಯಾವುದೇ ಸ್ಲಾಟ್ ವಿಫಲವಾದಾಗ, ಬಂಧಿಸಲಾದ ಎಲ್ಲಾ ಸಾಕೆಟ್‌ಗಳನ್ನು ಸಮಕಾಲೀನವಾಗಿ ಬಿಡುಗಡೆ ಮಾಡಲಾಗುತ್ತದೆ, ಯಾವುದೇ ಡಿಸ್ಕ್ರಿಪ್ಟರ್ ಉಳಿಯುವುದಿಲ್ಲ.
- ಹ್ಯಾಂಡಲ್ ವಹನ ಮತ್ತು ಹೋಲ್-ಪಂಚ್: `UdpSock::from_std` ಈಗಾಗಲೇ ಬಂಧಿಸಿದ ಸ್ಟ್ಯಾಂಡರ್ಡ್ ಸಾಕೆಟ್‌ನನ್ನು ನೇರವಾಗಿ ವಹಿಸಿಕೊಳ್ಳುತ್ತದೆ, ಡಿಸ್ಕ್ರಿಪ್ಟರ್ ಮರು-ಓಪನ್ ಮಾಡುವುದಿಲ್ಲ; ಹೋಲ್-ಪಂಚ್ ಹಂತದಲ್ಲಿ ಆಯ್ಕೆ ಮಾಡಿದ ಪೋರ್ಟ್ ಮತ್ತು ಕರ್ನಲ್ ಸ್ಥಿತಿ ಯಥಾತಃ ಉಳಿಯುತ್ತದೆ; `from_unbound` ಪೋರ್ಟ್‌ಗಳೇ ಬಂಧಿಸದ ಹ್ಯಾಂಡಲ್‌ಗಳನ್ನು ವಹಿಸಿಕೊಳ್ಳುತ್ತದೆ. `connect` ಡೀಫಾಲ್ಟ್ ಪೀರನ್ನು ಲಾಕು ಮಾಡುತ್ತದೆ, `into_connected` ಒಂದೇ ಹ್ಯಾಂಡಲ್‌ನೊಂದಿಗೆ `ConnectedUdp` ಅನ್ನು ಹೊರಡಿಸುತ್ತದೆ, ಇದು ಪೀರ್ ವಿಳಾಸವನ್ನು ಸಂಗ್ರಹಿಸಿ, ಮುಂದಿನ ಕಳುಹಿಕೆ/ಸ್ವೀಕರಣದಲ್ಲಿ ವಿಳಾಸ ಕಳುಹಿಸುವ ಅಗತ್ಯ ಇರುವುದಿಲ್ಲ.
- ಒಂದೇ ಸಿಸ್ಟಮ್ ಕರೆಯ ಬ್ಯಾಚ್ ಸಂಸ್ಕರಣೆ: `UdpSendBatch` `BATCH_CAP`(64) ಮಿತಿಗೆ ಪೇಲೋಡ್ ಮತ್ತು ಗುರಿ ವಿಳಾಸವನ್ನು ಜೋಡಿಗಳಲ್ಲಿ ಸಂಗ್ರಹಿಸುತ್ತದೆ, `UdpRecvBatch` ಪ್ರತಿ ಸ್ಲಾಟ್‌ಗೆ ಒಂದು ಲೇಖ್ಯ ಸಾಮರ್ಥ್ಯದ ಬಫರ್ ಮತ್ತು ಒಂದು ಮೆಟಾಡೇಟಾ ಸಿದ್ಧಪಡಿಸುತ್ತದೆ. ಎರಡೂ ಬೇರೆಬೇರೆಯಾಗಿ `UdpBatch` ಮತ್ತು `UdpBatchMut` ಸ್ವಾಧೀನ ಒಪ್ಪಂದಗಳನ್ನು ಅನುಸರಿಸುತ್ತವೆ; ಕರ್ನಲ್ ಪೇಲೋಡ್ ಹಿಡಿದಿರುವ ಅವಧಿಯಲ್ಲಿ ಬ್ಯಾಚ್ ಕಂಟೇನರ್ ಸುರಕ್ಷಿತವಾಗಿ ವಾಪಸ್ ನೀಡಬಹುದು. ವಾಪಸ್ ನೀಡಿದ ಲೆಕ್ಕ ಕರ್ನಲ್ ಸ್ವೀಕರಿಸಿದ ಪ್ಯಾಕೆಟ್‌ಗಳ ಸಂಖ್ಯೆ, ಕ್ಯೂ ಉದ್ದಕ್ಕಿಂತ ಕಡಿಮೆ ಇರಬಹುದು; `drain_front` ಈ ಕಳುಹಿಸಿದ ಮುಂಗಡ ಭಾಗವನ್ನು ತೆಗೆದ ನಂತರ ಉಳಿದ ಭಾಗವನ್ನು ಮುಂದುವರಿಸಬಹುದು, ಖಾಲಿ ಕ್ಯೂದ ಬ್ಯಾಚ್ ಕಳುಹಿಕೆ `EmptyBatch` ನಿರಾಕರಿಸಿ ಡ್ರೈವರ್‌ಗೆ ಕಳುಹಿಸುವುದಿಲ್ಲ.
- ಪೂಲ್ ಆದ ಸ್ವೀಕರಣ ಸ್ಲಾಟ್: `UdpRecvBatch::from_net_pool` ಕರ್ನಲ್ ಒಳಗಿನ `NetBufPool` ಇಂದ `SizeClass::K2`(2KB, ಒಂದು ಎಥರ್ನೆಟ್ ಫ್ರೇಮ್ ಮತ್ತು ಪ್ರೋಟೋಕಾಲ್ ಹೆಡರ್) ಶ್ರೇಣಿಯ ಬ್ಲಾಕುಗಳನ್ನು ಸಾಲ ಮಾಡುತ್ತದೆ, ಸ್ಥಿರ ಭರೆಯ ಸಂದರ್ಭದಲ್ಲಿ ಪೂಲ್ ಬ್ಲಾಕುಗಳನ್ನು ಮಾತ್ರ ಮರುಹಿಂತಿರುಳಿಸುತ್ತದೆ, ಇನ್ನೊಮ್ಮೆ ಅಲೋಕೇಟ್ ಮಾಡುವುದಿಲ್ಲ. ಪ್ರತಿ ಸ್ಲಾಟ್ ಲೋಡ್ ಆದಾಗ ಒಮ್ಮೆ ಶೂನ್ಯಗೊಳಿಸಲ್ಪಡುತ್ತದೆ, `try_recv_batch` ಇದರಿಂದ ಇಡೀ ಬ್ಲಾಕ್ ಸಾಮರ್ಥ್ಯವನ್ನು ಕರ್ನಲ್‌ಗೆ ಸುರಕ್ಷಿತವಾಗಿ ವಹಿಸಬಹುದು.
- ಓಫ್‌ಲೋಡ್ ಟ್ಯೂನಿಂಗ್: `set_gro` ಸ್ವೀಕರಣ ಮೆರ್ಜ್‌ನ ಆನ್/ಆಫ್ ಮಾಡುತ್ತದೆ, `gso_max_seg` ಒಂದು ಸೆಗ್ಮೆಂಟಿನ ಗರಿಷ್ಠ ಪೇಲೋಡ್‌ನ ವರದಿ ಮಾಡುತ್ತದೆ(1 ಎಂದರೆ ಅಮಾನ್ಯ), `set_tos_ecn` ECN ಬಿಟ್‌ಗಳನ್ನು ಒಯ್ಯುವ ಟ್ರಾಫಿಕ್ ಕ್ಲಾಸ್ ಬೈಟ್‌ನನ್ನು ಸೆಟ್ ಮಾಡುತ್ತದೆ. ಅಮಾನ್ಯ ಪ್ಲಾಟ್‌ಫಾರ್ಮ್‌ಗಳು ವಿನಂತಿಯನ್ನು ಅಂಗೀಕರಿಸಿ ಮೂಲ ವರ್ತನೆಯನ್ನು ಉಳಿಸಿಕೊಳ್ಳುತ್ತವೆ, ಕರಿಯವರು ಪ್ಲಾಟ್‌ಫಾರ್ಮ್ ಪತ್ತೆ ಮಾಡಬೇಕಾದ ಅಗತ್ಯವಿಲ್ಲ.
- ಬ್ಲಾಕ್-ಮುಕ್ತ ಖಾಲಿ ಮಾಡುವಿಕೆ: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` ಕಟ್ಟುನಿರ್ಬಲವಾಗಿ `WouldBlock` ಅಥವಾ `EAGAIN` ಸಂದರ್ಭಗಳಲ್ಲಿ ಮಾತ್ರ `None` ವಾಪಸ್ ನೀರುತ್ತವೆ, ಉಳಿದೆಲ್ಲಾ ಫಲಿತಾಂಶಗಳು(ಕಠಿಣ ದೋಷಗಳ ಸೇರಿದಂತೆ) `Some` ನಲ್ಲಿ ಒರೆಯಲ್ಪಡುತ್ತವೆ, ರಿಫಲ್ಟ್ ಕಠಿಣ ದೋಷಗಳನ್ನು "ಯಾಂಕಾಲಿಕವಾಗಿ ದತ್ತಾಂಶ ಇಲ್ಲ" ಎಂದು ಪರಿಗಣಿಸಿ ಮರುಪ್ರಯತ್ನ ಮಾಡುವುದಿಲ್ಲ. `send_gso` ಮತ್ತು `try_send_gso` ಸೆಗ್ಮೆಂಟ್ ಉದ್ದ 0 ಇದ್ದಾಗ `InvalidSegSize` ನಿರಾಕರಿಸಿ ಬಫರ್ ಮರುಹೊತ್ತುತ್ತದೆ; ಒಂದು `try_send_gso` ಗರಿಷ್ಠವಾಗಿ `BATCH_CAP` ಸೆಗ್ಮೆಂಟ್‌ಗಳನ್ನು ಆವರಿಸಬಹುದು, ಹೆಚ್ಚಿನ ಬಫರ್‌ಗಳನ್ನು ವಾಪಸ್ ನೀಡಿದ ಬೈಟ್ ಸಂಖ್ಯೆ ಪ್ರಕಾರ ಮುಂದುವರಿಸಬಹುದು.

## ಮಾಡ್ಯೂಲ್ ರಚನೆ

- `src/lib.rs`: ಮಾಡ್ಯೂಲ್ ಘೋಷಣೆ ಮತ್ತು ಕ್ರೇಟ್ ರೂಟ್ ಸಮತಲ ಮರು-ಎಕ್ಸ್‌ಪೋರ್ಟ್.
- `src/error.rs`: `UdpError` ಯ ವಿಫಲ ಶಾಖೆಗಳು `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, ಮತ್ತು `std::io::Error` ಗೆ ಪರಿವರ್ತನೆ.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` ಮತ್ತು ಎರಡು ಬ್ಯಾಚ್ ಸ್ವಾಧೀನ ಅಭಿವೃದ್ಧಿಗಳು.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, ಮುಚ್ಚುವಿಕೆ ಗಾರ್ಡ್ ಮತ್ತು ಎಲ್ಲಾ ಕಳುಹಿಕೆ/ಸ್ವೀಕರಣ ಮಾರ್ಗಗಳು.
- `examples/udp_batch.rs`: 64 ಪ್ಯಾಕೆಟ್ ಬ್ಯಾಚ್ ಕಳುಹಿಕೆ, ಬ್ಯಾಚ್ ಖಾಲಿ ಮಾಡುವಿಕೆ ಮತ್ತು ಸೆಗ್ಮೆಂಟೆಡ್ ಕಳುಹಿಕೆಯ ಪೂರ್ಣ ಪ್ರದರ್ಶನ.

## ಬಳಕೆಯ ಉದಾಹರಣೆಗಳು

ಕೆಳಗಿನ ಪೂರ್ಣ ರನ್-ಮಾಧ್ಯ ಉದಾಹರಣೆ `examples/udp_batch.rs` ಗೆ ಅನುರೂಪ:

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

## ವಿನ್ಯಾಸ ಹಿನ್ನೆಲೆ

ಬಹು-ಮಾರ್ಗ ಸಮಗ್ರಣದ ಥ್ರೂಪುಟ್ ಎರಡು ವಿಷಯಗಳ ಮೇಲೆ ನಿರ್ಣಿತ್: ಒಂದು ವೇಕ್-ಅಪ್ ಎಷ್ಟು ದತ್ತವಿಸ್ತುಗಳನ್ನು ತೆಗೆದುಕೊಳ್ಳಬಲ್ಲದು, ಮತ್ತು ಒಂದು ಸಿಸ್ಟಮ್ ಕರೆ ಎಷ್ಟನ್ನು ಸಲ್ಲಿಸಬಲ್ಲದು. ಪ್ಯಾಕೆಟ್‌ವಾರು ಅಸಿಂಕ್ ಕಳುಹಿಕೆ/ಸ್ವೀಕರಣ ಉಷ್ಣ ಭರೆಯ ಸಂದರ್ಭದಲ್ಲಿ ಪ್ರತಿ ಪ್ಯಾಕೆಟ್‌ಗೆ ಒಂದು ಸ್ಟೇಟ್-ಮಷಿನ್ ವೇಕ್-ಅಪ್ ಪಾವತಿಸುತ್ತದೆ; ಬ್ಯಾಚ್ ಇಂಟರ್‌ಫೇಸ್ 64 ದತ್ತವಿಸ್ತುಗಳನ್ನು ಒಂದೇ ಸಿಸ್ಟಮ್ ಕರೆಯಲ್ಲಿ ಸೇರಿಸುತ್ತದೆ, ಹಾರ್ಡ್‌ವೇರ್ ವಿಭಜನೆ(Linux GSO, Windows USO, macOS `sendmsg_x`) ಮತ್ತು ಸ್ವೀಕರಣ ಮೆರ್ಜ್(GRO/URO/`recvmsg_x`) ಜೊತೆ, ಪ್ರತಿ ವೇಕ್-ಅಪ್‌ನಲ್ಲಿ ಕಳೆದ ಬೈಟ್‌ಗಳ ಸಂಖ್ಯೆ ಗುಣಿತ್ವವಾಗಿ ಏರುತ್ತದೆ.

ಬ್ಯಾಚ್ ಕಂಟೇನರ್‌ಗಳನ್ನು ಇದರಿಂದ ಸ್ಥಿರ ಮಿತಿ ಪ್ರಕಾರ ವಿನ್ಯಾಸಗೊಳಿಸಲಾಗಿದೆ. `BATCH_CAP` ಕಂಪೈಲ್-ಟೈಮ್ ಸ್ಥಿರಾಂಕ, ಎರಡು ಕಂಟೇನರ್‌ಗಳ ಕೋಲು ಉದ್ದಗಳು ಅದಕ್ಕಿಂತ ಹೆಚ್ಚಿಲ್ಲ, ಭರೆಯ ಪ್ರಮಾಣ ಒಂದೇ ಜಾಗದಲ್ಲಿ ನಿರ್ಬಂಧಿತ. ಕಳುಹಿಕೆ ಬ್ಯಾಚ್ ಪೇಲೋಡ್ ಮತ್ತು ಗುರಿ ವಿಳಾಸಗಳನ್ನು ಎರಡು ಪ್ಯಾರಲೆಲ್ ಕೋಲುಗಳಲ್ಲಿ ಇರಿಸಿ, ಇಂಡೆಕ್ಸ್ ಪ್ರಕಾರ ವಿಳಾಸ ತೆಗೆದುಕೊಳ್ಳುತ್ತದೆ, ರಚನೆಗಳ ನಡುವೆ ಜಂಪ್ ಅಗತ್ಯವಿಲ್ಲ; ಸ್ವೀಕರಣ ಬ್ಯಾಚ್ ಪ್ರತಿ ಸ್ಲಾಟ್‌ಗೆ ಒಂದು ಮೆಟಾಡೇಟಾ ಹಚ್ಚುತ್ತದೆ, ಮೂಲ ವಿಳಾಸ, ಪೇಲೋಡ್ ಉದ್ದ, ಓಫ್‌ಲೋಡ್ ಸೆಗ್ಮೆಂಟ್ ಉದ್ದ ಮತ್ತು ECN ಬಿಟ್ ಒಂದೇ ಬಾರಿ ತೆರಗುತ್ತದೆ.

ಸ್ವೀಕರಣ ಸ್ಲಾಟ್‌ಗಳು ಕರ್ನಲ್ ಪೂಲ್‌ನ 2KB ಶ್ರೇಣಿಯಿಂದ ನೇರವಾಗಿಯೇ ಬರುತ್ತವೆ. 1500 ಬೈಟ್ MTU ಗೆ ಪ್ರೋಟೋಕಾಲ್ ಹೆಡರ್ ಕೂಡಿಸಿದರೆ ನಿಖರವಾಗಿ ಒಂದು ಬ್ಲಾಕಿನಲ್ಲಿ ಹೋಗುತ್ತದೆ, ಪೂಲ್ ಬ್ಲಾಕುಗಳು ಭರೆಯ ನಡುವೆ ಮರುಹಿಂತಿರುಳಿಸಲ್ಪಡುತ್ತವೆ, ಸ್ಥಿರ ಸ್ಥಿತಿಯಲ್ಲಿ ಸ್ವೀಕರಣವು ಹೀಪ್ ಅಲೋಕೇಷನ್ ಮಾಡುವುದಿಲ್ಲ. ಸ್ಲಾಟ್ ಲೋಡ್ ಆದಾಗ ಶೂನ್ಯಗೊಳಿಸಲ್ಪಡುತ್ತದೆ, ಇಡೀ ಬ್ಲಾಕ್ ಸಾಮರ್ಥ್ಯವೂ ಆರಂಭಿಕರೂಹಿತ ಬೈಟ್‌ಗಳಾಗಿರುತ್ತದೆ, ಬ್ಲಾಕ್-ಮುಕ್ತ ಬ್ಯಾಚ್ ಸ್ವೀಕರಣ ರಾ ಒಲೆಟ್‌ಗಳನ್ನು ಕರ್ನಲ್‌ಗೆ ವಹಿಸಬಹುದು, ಆರಂಭಿಕರೂಹಿತ ಓದು ಇರುವುದಿಲ್ಲ.

ಬ್ಲಾಕ್-ಮುಕ್ತ ಮತ್ತು ಅಸಿಂಕ್ ಒಂದೇ ಹ್ಯಾಂಡಲ್‌ಗಳನ್ನೇ ಬಳಸಿಕೊಳ್ಳುತ್ತವೆ, ವ್ಯತ್ಯಾಸ ಕೇವಲ ಸಾರ್ಥದಲ್ಲಿ. `try_` ಸೆರೀಸ್ "ಕೇವಲ `WouldBlock`/`EAGAIN` ಗೆ ಮಾತ್ರ `None`" ಎಂಬ ನಿಯಮವನ್ನು ಕಟ್ಟುನಿರ್ಬಲವಾಗಿ ಪಾಲಿಸುತ್ತದೆ, ರಿಫಲ್ಟ್ ನಿಜವಾದ ದೋಷವನ್ನು ಪತ್ತೆ ಮಾಡಿದಾಗ ಮರುಪ್ರಯತ್ನಕ್ಕೆ ಮೋಡುಹೋಗುವುದಿಲ್ಲ; ಅಸಿಂಕ್ ಇಂಟರ್‌ಫೇಸ್ ಮುಂದುವರಿಸಿದಂತೆ ಸ್ಥಗಿತ ಮತ್ತು ವೇಕ್-ಅಪ್ ಏಳಿಸಿಕೊಳ್ಳುತ್ತದೆ. ಕರಿಯವರು ಮೊದಲು ಖಾಲಿ ಮಾಡಿ ಮುಂದೆ ಕಾಯಬಹುದು, ವೇಕ್-ಅಪ್‌ಗಳ ಸಂಖ್ಯೆಯನ್ನು ಭರೆಯ ಸಂಖ್ಯೆಗೆ ಸಮಾನ ಕ್ರಮಕ್ಕೆ ಇಡಬಹುದು.

ಹ್ಯಾಂಡಲ್‌ಗಳು ರೇಖೀಯವಾಗಿವೆ. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` ಏಕೈಕ ಮಾಲೀಕತ್ವವನ್ನು ಹಸ್ತಾಂತರಿಸುತ್ತವೆ; `close` ಮತ್ತು `into_connected` ಮೌಲ್ಯದ ಆಧಾರದ ಮೇಲೆ ತೆಗೆದುಕೊಳ್ಳುತ್ತವೆ; ವಿಘಟನೆ `sock_drop` ಮೂಲಕ ಕರೆಯುವ ಥ್ರೆಡ್‌ನಲ್ಲಿ ಶೂನ್ಯ ಅಲೋಕೇಶನ್‌ನೊಂದಿಗೆ ಸಮಕಾಲೀನವಾಗಿ ಬಿಡುಗಡೆಯಾಗುತ್ತದೆ; ಸ್ಪಷ್ಟ `close().await` ಮಾತ್ರ ಡ್ರೈವರ್‌ನ ಅಸಮಕಾಲೀನ ಮುಚ್ಚುವಿಕೆಗೆಾಯಿಸಿ ದೋಷವನ್ನು ಪರಿಸ್ಥಿಸುತ್ತದೆ; ಎರಡೂ ಮಾರ್ಗಗಳಲ್ಲಿಯೂ ಡಿಸ್ಕ್ರಿಪ್ಟರ್‌ಗಳ ಲೀಕ್ ಆಗುವುದಿಲ್ಲ.
