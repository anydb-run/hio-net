[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio හි UDP මට්ටම. එය [hio_net](https://docs.rs/hio_net) හි socket පදනම් සහ [hio_trait](https://docs.rs/hio_trait) හි දත්තාරාම driver ගිවිසුම ඉහළින්, port pool බන්ඩිං, සම්බන්ධිත socket, 64-packet ඛණ්ඩාකාර සම්ප්‍රේෂණ/ප්‍රාප්තය, segmentation සහ coalescing offload සමාදූර්ණීකරණය, සහ තාප burst අතරේ coroutine මාරු නොකර non-blocking fast path සපයයි.

දත්තාරාම stack එකට වේගය දෙකක් ඇත. async interface එක task එක suspend කර, kernel එකට progression වෙද්දී wake කරයි; `try_` series එක syscalls එකක් පමණක් issue කර, socket කුඩුරු නම් `None` ඉක්මනින් return කරයි. handle එකම set එක සඳහා දෙකම provide කරයි; reactor එක මුලින් `try_` කිහිප දහසක් back-to-back කර queue drain කර, සැබවින්ම empty වූ විට පමණක් async wait එකට fallback කරයි.

## මූලික ලක්ෂණ

- ඛණ්ඩාතිර පෝර්ට් පූල්: `UdpSock::bind_pool` යනු `cnt` අනුව ඛණ්ඩාතිර පෝර්ට් බැඳේ. පෝර්ට් `P` නියම කළ විට `P, P+1, …` අනුපිපිලියෙන් බැඳේ; පෝර්ට් 0 නම් මුලින් තාවකාලික පෝර්ට් එකක් බැඳ, ඉන්පසු න්‍යෂ්ටිය තෝරාගත් පෝර්ට් භාවිතයෙන් ඉතිරි ඉඩකඩ අනුපිපිලියෙන් බැඳේ, ඒ අනුව පූලය තුළ පෝර්ට් සෑම විටම ඛණ්ඩාතිර වේ. පෝර්ට් අවසන් වුවහොත් හෝ ඉඩකඩකින් එකක් අසාර්ථක වුවහොත්, බැඳ ඇති සියලුම සොකට් එකවර සමමුඛව මුදාහැරෙන අතර, දෛර්ගික කිසිවක් ඉතිරි නොවේ.
- handle takeover සහ hole-punching: `UdpSock::from_std` already bound standard socket එක direct takeover කරයි, descriptor නැවත open නොකර, hole-punching අදියරේ තෝරාගත් port සහ kernel state පරිමැණිතිව maintain වේ; `from_unbound` register වී නොවූ handle එක takeover කරයි. `connect` default peer එක fix කරයි, `into_connected` එකම handle එක maintain කරන `ConnectedUdp` hand off කරයි, එය peer address store කරයි, subsequent send/recv එකට address ඉල්ලා නොගනී.
- single syscall batching: `UdpSendBatch` `BATCH_CAP` (64) උපරිමය ලෙස payload සහ destination address pairs maintain කරයි, `UdpRecvBatch` එක එක් slot සඳහා writable buffer එකක් සහ metadata entry එකක් prep කරයි. දෙවනු `UdpBatch` සහ `UdpBatchMut` ownership contract implement කරයි, kernel එක payload hold කරන කාලයේ batch container එක safe return කළ හැක. returned count එක kernel එක accept කළ packets ගණනයි, queue length ට අඩු විය හැක; `drain_front` already sent prefix එක remove කර, remaining portion send කරගත හැක; empty queue batch send එක `EmptyBatch` විලාශ කර driver එකට propagate නොකරයි.
- pooled receive slots: `UdpRecvBatch::from_net_pool` kernel-internal `NetBufPool` වෙතින් `SizeClass::K2` (2KB, Ethernet frame එකක් සහ protocol headers) tier blocks borrow කරයි, stable burst සහිත අවස්ථාවේ pool blocks පමණක් recycle වී, allocation නොවේ. එක එක් slot load වන විට එක් වරක් zero කරන නිසා, `try_recv_batch` full block capacity එක kernel එකට safe ලෙස hand off කළ හැක.
- offload සමාදූර්ණීකරණය: `set_gro` receive coalescing toggle කරයි, `gso_max_seg` single segment max payload report කරයි (1 වේ නම් unsupported), `set_tos_ecn` ECN bits transport කරන traffic class byte set කරයි. unsupported platforms එක request accept කර initial behavior maintain කරයි, caller වලට platform detect කිරීම අවශ්‍ය නොවේ.
- non-blocking drain: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` හරියටම `WouldBlock` හෝ `EAGAIN` විට පමණක් `None` return කරයි; අනෙක් ප්‍රතිඵල (hard errors ඇතුළුව) සියල්ල `Some` තුළ wrap වේ, reactor එක hard error එකක් "temporarily no data" ලෙස interpret කර retry නොකරයි. `send_gso` සහ `try_send_gso` segment length 0 විට `InvalidSegSize` විලාශ කර buffer එක return කරයි; single `try_send_gso` `BATCH_CAP` segments ට max cover කරයි, අඩිතරගය buffer return වූ bytes ගණන අනුව continue send කරයි.

## මොඩ්‍යූල ව්‍යුහය

- `src/lib.rs`: module declarations සහ crate root flat re-exports.
- `src/error.rs`: `UdpError` failure variants `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, සහ `std::io::Error` ට conversion.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` සහ batch ownership implementations දෙක.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, close guard සහ send/recv paths සියල්ල.
- `examples/udp_batch.rs`: 64-packet batch send, batch drain සහ segmented send සඳහා complete demo.

## භාවිතා උදාහරණ

පහත complete runnable example එක `examples/udp_batch.rs` ට අදාළයි:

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

## සැලසුම් පසුබිම

multi-path aggregation throughput එක දේව දෙකක මත රඳා පවතී: single wakeup එකෙන් data grams කීයක් take කරන්නට අවශ්‍ය ද, සහ single syscall එකෙන් කීයක් submit කරන්නට අවශ්‍ය ද. Per-packet async send/recv hot burst එකේදී එක් packet එකකට state machine wakeup එකක් pay කරයි; batch interface එක 64 data grams single syscall එකකට compress කර, hardware segmentation (Linux GSO, Windows USO, macOS `sendmsg_x`) සහ receive coalescing (GRO/URO/`recvmsg_x`) සමඟ, per-wakeup moved bytes ගණන multiple fold වැඩිවේ.

batch container එක fixed cap design කළාය. `BATCH_CAP` compile-time constant එකකි, container දෙකේ table length ට ඉහළ නොවේ; burst size එකක් ස්ථානයකටම constrain වේ. send batch එක payload සහ destination address separate parallel tables දෙකක save කර, index අනුව address fetch කරයි; structures අතර jump නොවේ. receive batch එක එක එක් slot එකට metadata entry එකක් assign කරයි; source address, payload length, offload segment length සහ ECN bits single pass එකකට return වේ.

receive slots kernel-internal pool 2KB tier ට direct ලෙස අයත් වේ. 1500 byte MTU protocol headers සමඟ exact එක block එකකට fit වේ; pool blocks burst අතර recycle වන අතර, steady state එකේදී receive එක heap allocation generate නොකරයි. slots load වන විට zero වන නිසා, full block capacity initialized bytes වේ, non-blocking batch receive bare slice kernel එකට hand off කළ හැක uninitialized reads නොමැතිව.

non-blocking සහ async එකම batch handle set එක use කරයි, වෙනස semantic පමණි. `try_` series එක "sir `WouldBlock`/`EAGAIN` විට පමණක් `None`" strict පරිනිපුණ්‍යෙන් follow කරයි, reactor එක real error එකක් encounter වන විට mislead වී retry නොකරයි; async interface එක suspend සහ wake duties maintain කරයි. Callers ප්‍රථමයෙන් drain කර, සීන්ගේම wait කර, wakeup count burst count සමඟ same order තුළ keep කරයි.

හැන්ඩල් රේඛීය වේ. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` යන ඒවා එකම අයිතිකරු පාරදා, `close` සහ `into_connected` අගය මත ගෙන යයි; විනාශකරණය `sock_drop` හරහා උද්භවක තන්ත්‍රයේ ශුන්‍ය වෙන්කිරීම් සමමුඛව මුදාහැරීම, ප්‍රජාප්තව `close().await` භාවිතයෙන් ඩ්‍රයිවර් අසංයෝගිකව වැසීම රැඳී සිටීම සහ දෝෂයක් ආපසු ලබා දීම, මග දෙකම දෛර්ගික රිංගීමක් නොකරයි.
