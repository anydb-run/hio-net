[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Ang UDP na layer ng hio. Sa ibabaw ng socket foundation ng [hio_net](https://docs.rs/hio_net) at datagram driver contract ng [hio_trait](https://docs.rs/hio_trait), nag-aalok ito ng port pool binding, connected sockets, 64-packet batch send/receive, tuning para sa segmentation at merge offload, at non-blocking fast path na hindi nagbabago ng coroutine sa panahon ng hot burst.

May dalawang bilis ang datagram stack. Ang asynchronous interface ay nagpapahinga ng task at naghihintay ng progress ng kernel bago muling patakbuhin; ang serye ng `try_` ay naglalakad lang ng isang system call, at kapag walang laman ang socket agad na `None` ang ibinabalik. Ang parehong set ng handle ay magkasama nag-aalok ng parehong dalawang, kaya ang reactor ay maaaring magpadala ng mahigit na `try_` bago pagwaain ang queue, at pag-iba sa asynchronous wait lang kapag talagang walang laman na.

## Mga Pangunahing Katangian

- Patubig na Pool ng Porta: ang `UdpSock::bind_pool` ay nagbubuklod ng mga patubig na porta ayon sa `cnt`. Kapag itinakda ang porta `P`, susunod-sunod na bubuklod ang `P, P+1, …`; kapag ang porta ay 0, una ay nagbubuklod ng isang pansamantlagang porta, tapos ginagamit ang piniling porta ng kernel upang ituloy ang pagbubuklod ng mga sumusunod na slot, kaya't laging patubig ang mga porta sa loob ng pool. Kapag naubos ang mga porta o may isang slot na nabigo, ang lahat ng naka-buklod na socket ay sabay-sabay na pinaglalagay, walang naiiwanang descriptor.
- Pag-kinasalo ng handle at hole punching: Ang `UdpSock::from_std` ay direktang kumukuha ng na-bound na standard socket, hindi muling buksan ang descriptor; ang port na napili sa hole punching phase at kernel state ay mananatiling ganito. Ang `from_unbound` ay kumukuha ng handle na hindi pa naka-register. Ang `connect` ay nagpapatibay ng default peer, ang `into_connected` ay naglalabas ng `ConnectedUdp` na may iisang handle, ang huling ito ay naglalaman ng peer address, at ang susunod na send/receive ay hindi na kailangang magpadala ng address.
- Single system call batch processing: Ang `UdpSendBatch` ay nagsasagawa ng batch base sa `BATCH_CAP` (64) bilang upper limit, pinapanatili ang payload at destination address sa mga pair; ang `UdpRecvBatch` ay nagpapakasya ng isang writable buffer at isang metadata para sa bawat slot. Ang dalawang ito ay magkasama nag-iimplement ng ownership contract ng `UdpBatch` at `UdpBatchMut`, kaya habang hawak ng kernel ang payload, ang batch container ay safe na mababalik. Ang count na ibinabalik ay bilang ng mga packet na tinanggap ng kernel, maaaring mas kaunti kaysa sa queue length; pagtanggal ng sent na prefix gamit ang `drain_front`, maaari pa ring magpadala ng natitira, at ang batch send ng empty queue ay tinutanggi gamit ang `EmptyBatch` at hindi isasama sa driver.
- Pooled receive slots: Ang `UdpRecvBatch::from_net_pool` ay humihiram ng block ng `SizeClass::K2` (2KB, isang Ethernet frame plus protocol headers) mula sa `NetBufPool` ng kernel; sa stable burst ay naibubalik lang ang pool blocks, walang bagong allocation. Ang bawat slot ay isang zero-out pagka-load, kaya ang `try_recv_batch` ay safe na ipasa ang buong capacity sa kernel.
- Offload tuning: Ang `set_gro` ay nagbuks/nagsara ng receive merge, ang `gso_max_seg` ay nag-uulat ng max payload per segment (1 ay walang suporta), ang `set_tos_ecn` ay nagseset ng DSCP byte na may ECN bits. Ang mga platform na walang suporta ay tumatanggap ng request at nananatili ng original behavior, hindi kailangan ng caller na suriin ang platform.
- Non-blocking drain: Ang `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` ay talagang `None` lang kapag `WouldBlock` o `EAGAIN`; ang ibang lahat ng resulta (kasama ang hard errors) ay nasa loob ng `Some`, kaya hindi ang reactor na magmaling sa pag-try ng real errors bilang "wala pa dati" at muling subukan. Ang `send_gso` at `try_send_gso` ay tinutanggi gamit ang `InvalidSegSize` at ibinabalik ang buffer kapag 0 ang segment length; isang `try_send_gso` ay pumupuntang `BATCH_CAP` segments lang, ang mas mahaba ay magpapatuloy ng send base sa ibinalik na byte count.

## Estruktura ng Modulo

- `src/lib.rs`: Mga declaration ng modulo at flat re-export ng crate root.
- `src/error.rs`: Mga failure branches ng `UdpError` na `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, at conversion papunta sa `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` at ang dalawang batch ownership implementations.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, close guard at lahat ng send/receive paths.
- `examples/udp_batch.rs`: Kumpletong demo ng 64-packet batch send, batch drain, at segmented send.

## Mga Halimbawa ng Paggamit

Ang kasunod na buong runnable example ay katumbas ng `examples/udp_batch.rs`:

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

## Background ng Disenyo

Ang throughput ng multi-path aggregation ay nakadepende sa dalawang bagay: ilang datagram ang maawain sa isang wake-up, at ilang packet ang mapipilitan sa isang system call. Ang per-packet asynchronous send/receive ay may cost ng isang state machine wake-up per packet sa hot burst; ang batch interface ay pumipikit ng 64 datagrams sa isang system call, kasama ang hardware segmentation (GSO sa Linux, USO sa Windows, `sendmsg_x` sa macOS) at receive merge (GRO/URO/`recvmsg_x`), ang bytes per wake-up ay pumapaganda nang marami.

Ang batch containers ay dinisenyo base sa fixed limit. Ang `BATCH_CAP` ay compile-time constant, ang table length ng dalawang container ay hindi lalampas dito, ang burst size ay limitado sa isang lugar lang. Ang send batch ay naglalagay ng payload at destination address sa dalawang parallel tables, pinupili ang address base sa index, walang need na lumipat sa pagitan ng structures; ang receive batch ay may isang metadata per slot, ang source address, payload length, offload segment length, at ECN bits ay isang beses ibinabalik.

Ang receive slots ay direktang galing sa 2KB tier ng kernel pool. Ang 1500-byte MTU plus protocol headers ay eksaktong nauubos sa isang block; ang pool blocks ay paulit-ulit na naibubalik sa pagitan ng bursts, walang heap allocation sa receive sa steady state. Ang slot ay zero-out pagka-load, kaya ang buong capacity ay initialized bytes; ang non-blocking batch receive ay maaaring magpasok ng raw slice sa kernel na walang uninitialized read.

Ang non-blocking at asynchronous ay magkakasama sa parehong set ng handle, ang ibang-iba lang ang semantics. Ang serye ng `try_` ay sumusunod nang matatag sa "ang `None` ay `WouldBlock`/`EAGAIN` lang," hindi ang reactor na magmaling sa pag-try ng real errors; ang asynchronous interface ay patuloy na magsasagawa ng suspend at wake. Ang caller ay maaaring unahin ang pagwaain bago maghintay, mabawasan ang bilang ng wake-ups hanggang sa parehong antas ng bilang ng bursts.

Liniyar ang mga handle. Ang `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` ay naglilipat ng tanging may-ari; ang `close` at `into_connected` ay kukuha nito bilang halaga. Ang pagpapawas ay nasa pamamagitan ng `sock_drop`—zero-allocation na sabay-sabay na paglalagay sa tumatawag na thread; ang eksplicitong `close().await` lamang ay naghihintay ng asinkronong pagsasara ng driver at nagbabalik ng error. Ang dalawang daan ay hindi nagpapalayag ng descriptor.
