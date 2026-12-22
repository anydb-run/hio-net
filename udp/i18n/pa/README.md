[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio ਦਾ UDP ਪਰਤਾ। ਇਹ [hio_net](https://docs.rs/hio_net) ਦੇ ਸਾਕਟ ਆਧਾਰ ਅਤੇ [hio_trait](https://docs.rs/hio_trait) ਦੇ ਡਾਟਾਗ੍ਰਾਮ ਡ੍ਰਾਈਵਰ ਸਮਝੌਤੇ ਉੱਪਰ, ਪੋਰਟ ਪੂਲ ਬਾਈਡਿੰਗ, ਜੁੜੇ ਸਾਕਟ, 64 ਪੈਕ ਬੈਚ ਭੇਜਣ-ਪ੍ਰਾਪਤੀ, ਖੰਡ-ਕਰਤਵ ਅਤੇ ਮਿਲਾਓ-ਆਫਲੋਡ ਟਿਊਨਿੰਗ, ਅਤੇ ਗਰਮ ਬ੍ਰਸਟ ਵਿੱਚ ਕੋਰੋਕਿਨ ਬਦਲੇ ਬਿਨਾਂ non-blocking ਤੇਜ਼ ਪਾਠ ਪ੍ਰਦਾਨ ਕਰਦਾ ਹੈ।

ਡਾਟਾਗ੍ਰਾਮ ਸਟੈਕ ਦੀਆਂ ਦੋ ਰਫ਼ਤਾਰਾਂ ਹਨ। ਅਸਿੰਕ੍ਰੋਨਸ ਇੰਟਰਫੇਸ ਕਾਰਜ ਨੂੰ ਲਟਕਾ ਦਿੰਦਾ ਹੈ, ਕਰਨਲ ਵਿੱਚ ਤਰੱਕੀ ਹੋਣ 'ਤੇ ਜਾਗਾਉਂਦਾ ਹੈ; `try_` ਸਿਲਸਿਲਾ ਸਿਰਫ਼ ਇੱਕ system call ਭੇਜਦਾ ਹੈ, ਸਾਕਟ ਖਾਲੀ ਹੋਣ 'ਤੇ ਤੁਰੰਤ `None` ਵਾਪਸ ਕਰਦਾ ਹੈ। ਇੱਕੋ handle ਦੋਵੇਂ ਸਹੀ ਹੋਂਦ ਪ੍ਰਦਾਨ ਕਰਦਾ ਹੈ, reactor ਪਹਿਲਾਂ ਦੱਜਣ `try_` ਲਗਾ ਕੇ ਕਿਊ ਖਾਲੀ ਕਰ ਸਕਦਾ ਹੈ, ਅਸਲ ਵਿੱਚ ਖਾਲੀ ਹੋਣ 'ਤੇ ਹੀ ਅਸਿੰਕ੍ਰੋਨਸ ਉਡਾਅ 'ਤੇ ਰਿਜ਼ੌਟ ਕਰਦਾ ਹੈ।

## ਮੁੱਖ ਵਿਸ਼ੇਸ਼ਤਾਵਾਂ

- ਲਗਾਤਾਰ ਪੋਰਟ ਪੂਲ: `UdpSock::bind_pool` `cnt` ਅਨੁਸਾਰ ਲਗਾਤਾਰ ਪੋਰਟ ਬਾਈਂਡ ਕਰਦਾ ਹੈ। ਪੋਰਟ `P` ਨਿਰਧਾਰਿਤ ਕਰਨ 'ਤੇ `P, P+1, …` ਕ੍ਰਮਵਾਰ ਬਾਈਂਡ ਕੀਤੇ ਜਾਂਦੇ ਹਨ; ਪੋਰਟ 0 ਹੋਣ 'ਤੇ ਪਹਿਲਾਂ ਇੱਕ ਅਸਥਾਈ ਪੋਰਟ ਬਾਈਂਡ ਕੀਤਾ ਜਾਂਦਾ ਹੈ, ਫਿਰ ਕਰਨਲ ਵੱਲੋਂ ਚੁਣੇ ਪੋਰਟ ਤੋਂ ਅੱਗੇ ਦੇ ਸਲਾਟ ਬਾਈਂਡ ਕੀਤੇ ਜਾਂਦੇ ਹਨ, ਇਸ ਲਈ ਪੂਲ ਦੇ ਪੋਰਟ ਹਮੇਸ਼ਾ ਲਗਾਤਾਰ ਰਹਿੰਦੇ ਹਨ। ਪੋਰਟ ਖਤਮ ਹੋ ਜਾਣ ਜਾਂ ਕਿਸੇ ਵੀ ਸਲਾਟ ਵਿੱਚ ਅਸਫਲਤਾ ਆਉਣ 'ਤੇ, ਪਹਿਲਾਂ ਬਾਈਂਡ ਕੀਤੇ ਸਾਰੇ ਸਾਕਟ ਸਿੰਕ੍ਰੋਨਸ ਤੌਰ 'ਤੇ ਰਿਲੀਜ਼ ਕਰ ਦਿੱਤੇ ਜਾਂਦੇ ਹਨ, ਕੋਈ ਡਿਸਕ੍ਰਿਪਟਰ ਬਾਕੀ ਨਹੀਂ ਰਹਿੰਦਾ।
- handle ਹਸਤਾਫ਼ਤੀ ਅਤੇ hole-punching: `UdpSock::from_std` ਪਹਿਲਾਂ ਹੀ ਬਾਈਡ ਕੀਤੇ standard socket ਨੂੰ ਸਿੱਧੇ ਹਸਤਾਏ, descriptor ਦੁਬਾਰਾ ਖੋਲ੍ਹ ਨਹੀਂ, hole-punching ਪੜਾਅ ਵਿੱਚ ਚੁਣੇ ਪੋਰਟ ਅਤੇ ਕਰਨਲ ਸਥਿਤੀ ਅਜੇਵੇਂ ਰਹਿੰਦੇ ਹਨ; `from_unbound` ਅਜੇ ਰਜਿਸਟਰ ਨਹੀਂ ਹੋਇਆ handle ਹਸਤਾਏ। `connect` ਡਿਫ਼ੌਲਟ peer ਤੈਅ ਕਰਦਾ ਹੈ, `into_connected` ਇੱਕੋ handle ਰੱਖਣ ਵਾਲਾ `ConnectedUdp` ਸੌਂਪਦਾ ਹੈ, ਜੋ peer address ਸੰਭਾਲਦਾ ਹੈ, ਬਾਅਦ ਵਿੱਚ ਭੇਜਣ-ਪ੍ਰਾਪਤੀ ਵਿੱਚ address ਨਹੀਂ ਪਾਉਣਾ ਪੈਂਦਾ।
- ਇੱਕ system call ਵਿੱਚ batch processing: `UdpSendBatch` `BATCH_CAP` (64) ਦੇ ਚੂੜੇ ਤੱਕ payload ਅਤੇ destination address ਜੋੜੇ ਸੰਭਾਲਦੇ ਹਨ, `UdpRecvBatch` ਹਰ ਸਲਾਟ ਲਈ ਇੱਕ ਲਿਖਣਯੋਗ buffer ਅਤੇ ਇੱਕ metadata ਤਿਆਰ ਕਰਦਾ ਹੈ। ਦੋਵੇਂ ਕ੍ਰਮਵਾਰ `UdpBatch` ਅਤੇ `UdpBatchMut` ਦੇ ਮਾਲਕੀ ਸਮਝੌਤੇ ਨਿਭਾਉਂਦੇ ਹਨ, ਕਰਨਲ payload ਦੀ ਰੱਖਿਆ ਵਿੱਚ batch container ਨਿਰਾਮਦ ਰਿਟਰਨ ਕਰ ਸਕਦਾ ਹੈ। ਰਿਟਰਨ ਕੀਤੇ ਗਏ count ਕਰਨਲ ਦੁਆਰਾ ਸਵੀਕਾਰ ਕੀਤੇ ਪੈਕ ਦੀ ਗਿਣਤੀ ਹੈ, ਜੋ ਕਿਊ ਦੀ ਲੰਬਾਈ ਤੋਂ ਘੱਟ ਹੋ ਸਕਦੀ ਹੈ; `drain_front` ਉਸ ਭੇਜੇ ਚੁੱਕੇ ਪਹਿਲੇ ਹਿੱਸੇ ਨੂੰ ਹਟਾਉਣ ਬਾਅਦ ਬਾਕੀ ਹਿੱਸਾ ਭੇਜਦਾ ਰਹਿੰਦਾ ਹੈ, ਖਾਲੀ ਕਿਊ ਦਾ batch ਭੇਜਣ `EmptyBatch` ਨਾਲ ਖਾਰਜ ਕੀਤਾ ਜਾਂਦਾ ਹੈ ਅਤੇ driver ਤੱਕ ਨਹੀਂ ਜਾਂਦਾ।
- pool ਕੀਤੇ receive slots: `UdpRecvBatch::from_net_pool` ਕਰਨਲ-ਅੰਦਰੂਨੀ `NetBufPool` ਤੋਂ `SizeClass::K2` (2KB, ਇੱਕ Ethernet frame ਜੋੜ protocol headers) tier ਦੇ blocks ਲੈਂਦਾ ਹੈ, stable burst ਵਿੱਚ ਸਿਰਫ਼ pool blocks ਵਾਪਸ ਕੀਤੇ ਜਾਂਦੇ ਹਨ, ਨਵੇਂ allocation ਨਹੀਂ ਹੁੰਦੇ। ਹਰ slot ਭਰਨ ਸਮੇਂ ਇੱਕ ਵਾਰ zero ਕੀਤਾ ਜਾਂਦਾ ਹੈ, ਇਸ ਲਈ `try_recv_batch` ਨਿਰਾਮਦ whole capacity ਨੂੰ ਕਰਨਲ ਨੂੰ ਸੌਂਪ ਸਕਦਾ ਹੈ।
- ਆਫਲੋਡ ਟਿਊਨਿੰਗ: `set_gro` receive merging ਚਾਲੂ ਕਰਦਾ ਹੈ, `gso_max_seg` ਇੱਕ segment ਦਾ ਅੱਧਾ max payload ਰਿਪੋਰਟ ਕਰਦਾ ਹੈ (1 ਦਾ ਮਤਲਬ ਅਸਮਰੱਥ), `set_tos_ecn` ECN bit ਵਾਲੇ traffic class byte ਸੈੱਟ ਕਰਦਾ ਹੈ। ਅਸਮਰੱਥ ਪਲੈਟਫਾਰਮ ਬੇਨਤੀ ਸਵੀਕਾਰ ਕਰਕੇ ਪਹਿਲਾਂ ਦੀ ਹਾਲਤ ਰੱਖਦਾ ਹੈ, caller ਨੂੰ ਪਲੈਟਫਾਰਮ ਦੀ ਜਾਂਚ ਕਰਨੀ ਨਹੀਂ ਪੈਂਦੀ।
- non-blocking drain: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` ਕਿੱਸੇ ਵੀ ਸਿਰਫ਼ `WouldBlock` ਜਾਂ `EAGAIN` ਹੋਣ 'ਤੇ `None` ਰਿਟਰਨ ਕਰਦੇ ਹਨ, ਬਾਕੀ ਸਾਰੇ ਨਤਿਜੇ (hard errors ਸਮੇਤ) `Some` ਵਿੱਚ wrap ਹੁੰਦੇ ਹਨ, reactor hard error ਨੂੰ "ਅਸਮਾਂ ਬਿਨਾਂ data" ਮੰਨ ਕੇ retry ਨਹੀਂ ਕਰਦਾ। `send_gso` ਅਤੇ `try_send_gso` segment length 0 ਹੋਣ 'ਤੇ `InvalidSegSize` ਨਾਲ ਖਾਰਜ ਕਰਕੇ buffer ਵਾਪਸ ਕਰਦੇ ਹਨ; ਇੱਕ `try_send_gso` ਤੇਜ਼ੀ ਨਾਲ `BATCH_CAP` segments ਛੋਹਦਾ ਹੈ, ਲੰਬੇ buffer ਲਈ ਰਿਟਰਨ ਕੀਤੇ byte count ਅਨੁਸਾਰ ਅਗਲਾ ਭੇਜਣ ਕਰਦਾ ਹੈ।

## module construction

- `src/lib.rs`: module declarations ਅਤੇ crate root ਦੇ flat re-exports।
- `src/error.rs`: `UdpError` ਦੇ ਅਸਫਲਤਾ branches `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, ਅਤੇ `std::io::Error` ਤੱਕ ਕਨਵਰਜ਼ਨ।
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` ਅਤੇ ਦੋ batch ownership implementations।
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, close guards ਅਤੇ ਸਾਰੇ send/receive paths।
- `examples/udp_batch.rs`: 64 ਪੈਕ batch send, batch drain ਅਤੇ segment send ਦਾ ਪੂਰਾ demo।

## ਵਰਤੋਂ ਦੇ ਨਮੂਨੇ

ਹੇਠ ਲਿਖਿਆ ਪੂਰਾ ਚਲਾਇਆ ਜਾ ਸਕਣ ਵਾਲਾ example `examples/udp_batch.rs` ਨਾਲ ਮੇਲ ਖਾਂਦਾ ਹੈ:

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

## ਡਿਜ਼ਾਈਨ ਪਿਛੋਕੜ

multi-path aggregation ਦੀ throughput ਦੋ ਗੱਲਾਂ 'ਤੇ ਨਿਰਭਰ ਹੈ: ਇੱਕ wake-up ਵਿੱਚ ਕਿੰਨੇ datagrams ਲੈ ਕੇ ਜਾਣ, ਅਤੇ ਇੱਕ system call ਵਿੱਚ ਕਿੰਨੇ submit ਕਰਨ। ਪੈਕ-ਦਰ-ਪੈਕ async send/receive hot burst ਵਿੱਚ ਹਰ ਪੈਕ ਲਈ ਇੱਕ ਵਾਰ state machine wake-up ਭੁਗਤਾਨ ਕਰਦੀ ਹੈ, batch interface 64 datagrams ਨੂੰ ਇੱਕ system call ਵਿੱਚ ਢੋਂਦਾ ਹੈ, hardware segmentation (Linux ਦਾ GSO, Windows ਦਾ USO, macOS ਦਾ `sendmsg_x`) ਅਤੇ receive merging (GRO/URO/`recvmsg_x`) ਦੇ ਨਾਲ, ਪ੍ਰਤੀ wake-up ਘੇਲੀ bytes ਬਹੁਗੁਣਾ ਵਧਦੀ ਹੈ।

batch containers ਇਸ ਲਈ fixed cap 'ਤੇ ਡਿਜ਼ਾਈਨ ਕੀਤੇ ਗਏ ਹਨ। `BATCH_CAP` ਇੱਕ compile-time constant ਹੈ, ਦੋਵਾਂ containers ਦੀ table length ਇਸ ਤੋਂ ਵੱਧ ਨਹੀਂ ਹੁੰਦੀ, burst size ਸਿਰਫ਼ ਇੱਕ ਥਾਂ 'ਤੇ constraints ਕੀਤੀ ਜਾਂਦੀ ਹੈ। send batch payload ਅਤੇ destination address ਨੂੰ ਦੋ parallel tables ਵਿੱਚ ਰੱਖਦਾ ਹੈ, index ਤੋਂ address ਲਿਆਉਂਦਾ ਹੈ, structures ਵਿਚਕਾਰ jump ਨਹੀਂ ਪੈਂਦਾ; receive batch ਹਰ slot ਲਈ ਇੱਕ metadata ਦਿੰਦਾ ਹੈ, source address, payload length, offload segment length ਅਤੇ ECN bit ਇੱਕ ਵਾਰੀ ਵਿੱਚ ਵਾਪਸ।

receive slots ਸਿੱਧੇ ਕਰਨਲ pool ਦੇ 2KB tier ਤੋਂ ਆਉਂਦੇ ਹਨ। 1500 bytes ਦਾ MTU ਜੋੜ protocol headers ਇੱਕ block ਵਿੱਚ ਬਿਲਕੁਲ ਫਿੱਟ ਹੁੰਦਾ ਹੈ, pool blocks bursts ਵਿਚਕਾਰ ਦੁਬਾਰਾ ਵਾਪਸ ਕੀਤੇ ਜਾਂਦੇ ਹਨ, steady-state ਵਿੱਚ receive ਕੋਈ heap allocation ਨਹੀਂ ਪੈਦਾ ਕਰਦਾ। slot ਭਰਨ ਸਮੇਂ zero ਕੀਤਾ ਜਾਂਦਾ ਹੈ, ਇਸ ਲਈ whole capacity initialized bytes ਹੈ, non-blocking batch receive raw slice ਨੂੰ ਕਰਨਲ ਨੂੰ ਸੌਂਪ ਸਕਦਾ ਹੈ without uninitialized reads।

non-blocking ਅਤੇ async ਇੱਕੋ handle set ਵੰਡਦੇ ਹਨ, ਅੰਤਰ ਸਿਰਫ਼ semantics ਵਿੱਚ ਹੈ। `try_` series ਸਖਤੀ ਨਾਲ "ਸਿਰਫ਼ `WouldBlock`/`EAGAIN` ਹੀ `None` ਹੋ ਸਕਦੀ ਹੈ" ਦਾ ਪਾਲਣ ਕਰਦਾ ਹੈ, reactor real error 'ਤੇ ਮੁੜ-ਕੋਸ਼ਿਸ਼ ਵਿੱਚ ਬਣਾਉਣੀ ਨਹੀਂ; async interface suspend ਅਤੇ wake-up ਦਾ ਕੰਮ ਜਾਰੀ ਰੱਖਦਾ ਹੈ। caller ਪਹਿਲਾਂ drain ਕਰਕੇ ਫਿਰ wait ਕਰ ਸਕਦਾ ਹੈ, wake-up counts ਨੂੰ burst counts ਦੇ same order ਤੱਕ ਘਟਾ ਸਕਦਾ ਹੈ।

ਹੈਂਡਲ ਲੀਨੀਅਰ ਹੁੰਦੇ ਹਨ। `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` ਇਕੋ-ਇੱਕ ਮਾਲਕ ਸੌਂਪਦੇ ਹਨ, `close` ਅਤੇ `into_connected` ਇਸਨੂੰ ਵੈਲਯੂ ਅਨੁਸਾਰ ਖਪਾਉਂਦੇ ਹਨ; ਡਿਸਟ੍ਰਕਸ਼ਨ `sock_drop` ਰਾਹੀਂ ਕਾਲ ਕਰਨ ਵਾਲੇ ਥਰਿੱਡ 'ਤੇ ਬਿਨਾਂ ਕਿਸੇ ਐਲੋਕੇਸ਼ਨ ਦੇ ਸਿੰਕ੍ਰੋਨਸ ਤੌਰ 'ਤੇ ਰਿਲੀਜ਼ ਕਰਦਾ ਹੈ, ਸਿਰਫ਼ ਸਪਸ਼ਟ `close().await` ਹੀ ਡਰਾਈਵਰ ਦੇ ਏਸਿੰਕ੍ਰੋਨਸ ਬੰਦ ਹੋਣ ਦੀ ਉਡੀਕ ਕਰਦਾ ਹੈ ਅਤੇ ਗਲਤੀ ਵਾਪਸ ਕਰਦਾ ਹੈ, ਦੋਵੇਂ ਰਸਤੇ ਕੋਈ ਡਿਸਕ੍ਰਿਪਟਰ ਲੀਕ ਨਹੀਂ ਕਰਦੇ।
