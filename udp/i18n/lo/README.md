[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

ຊັ້ນ UDP ຂອງ hio. ໃນພື້ນຖານ socket ຂອງ [hio_net](https://docs.rs/hio_net) ແລະ ສັນຍາ driver datagram ຂອງ [hio_trait](https://docs.rs/hio_trait), ມັນສະໜອງການ bind port pool, socket ທີ່ connect ແລ້ວ, ການສົ່ງ-ຮັບ batch 64 ໂປຣ, ການປັບ offload ແບ່ງສ່ວນ ແລະ ສະຫຼຸບ, ບວກກັບ non-blocking fast path ທີ່ບໍ່ສະຫຼັບ coroutine ໃນ hot burst.

ສັງຄັດ datagram ມີຄວາມໄວສອງແບບ. ອິນເຕີເຟສ async ຈະ suspend ໜ້າວຽກ, ລໍຖ້າຈົນ kernel ມີ progression ຈຶ່ງ wake; ລຸ້ນ `try_` ສົ່ງ system call ເລີດ 1 ຄັ້ງ, ເມື່ອ socket ຫວ່າງຈະກັບຄືນ `None` ເລີດ. ແຖບ handle ເກນດຽວສະໜອງທັງສອງພ້ອມກັນ, reactor ສາມາດສົ່ງ `try_` ເປັນຮ້ອຍຄັ້ງຕໍ່ເນື່ອງເພື່ອ drain ເຊູໄດ້, ສະເພາະເມື່ອຫວ່າງແທ້ຈິງຈຶ່ງກັບໄປລໍຖ້າ async.

## ຄຸນສົມບັດຫຼັກ

- ເຮຸ້ງໂປດຕໍ່ເນື່ອງ: `UdpSock::bind_pool` ຍຶດໂປດຕໍ່ເນື່ອງຕາມ `cnt`. ເມື່ອລະບຽບໂປດ `P` ຈະຍຶດຕໍ່ເນື່ອງຈາກ `P, P+1, …`; ເມື່ອໂປດເປັນ 0 ຈະຍຶດໂປດຊົ່ວຄາວໜຶ່ງກ່ອນ ແລ້ວໃຊ້ໂປດທີ່ kernel ເລືອກຕາມຄັນຢ່າງຕໍ່ໄປ, ໂປດໃນເຮຸ້ງດັ່ງນັ້ນຈຶ່ງຕໍ່ເນື່ອງສະໝ່ຮອຍ. ເມື່ອໂປດໝົດ ຫຼື ຕຳແໜ່ງໃດຕຳແໜ່ງໜຶ່ງລົ້ງ, ສະໂກເຊັດທີ່ຍຶດແລ້ວທັງໝົດຈະຖືກປ່ອຍອອກຢ່າງສະຫຼັບ, ບໍ່ເຫຼືອຕົວແທນ.
- ການຮັບປຸກ handle ແລະ hole punching: `UdpSock::from_std` ຈະຮັບ socket ລັບບໍລິມາດທີ່ bind ແລ້ວໂດຍກົງ, ບໍ່ເປີດ file descriptor ໃໝ່, port ທີ່ເລືອກໃນຂັ້ນ hole punching ແລະ ແຖວ kernel ຖືກຮັກສາໄວ້ຕາມເດີມ; `from_unbound` ຮັບ handle ທີ່ຍັງບໍ່ໄດ້ register. `connect` ຈະກຳນົດ default peer, `into_connected` ຈະໃຫ້ `ConnectedUdp` ທີ່ຮັກສາ handle ດຽວກັນ, ຫຼັງຈາກນັ້ນການສົ່ງ-ຮັບຈະບໍ່ຕ້ອງຖ່າຍ address.
- Batch ທີ່ໃຊ້ system call ເລີດ 1 ຄັ້ງ: `UdpSendBatch` ຈະບັນທຶກ payload ແລະ destination address ເປັນຄູ່ຕາມເດັ່ງຂອງ `BATCH_CAP` (64), `UdpRecvBatch` ຈະກຽມ buffer ທີ່ສາມາດຂຽນໄດ້ 1 ກ້ອນ ແລະ metadata 1 ຕົວ ສຳລັບແຕ່ລະ slot. ທັງສອງຈະ implement ສັນຍາ ownership ຂອງ `UdpBatch` ແລະ `UdpBatchMut` ແຍກກັນ, ໃນເວລາທີ່ kernel ຮັກສາ payload ຄື່ອ, batch container ສາມາດກັບຄືນໄດ້ຢ່າງປອດໄພ. ເລກທີ່ກັບຄືນແມ່ນຈຳນວນ ໂປຣ ທີ່ kernel ຮັບ, ອາດໜ້ອຍກວ່າຄວາມຍາວ queue; ຫຼັງຈາກ `drain_front` ຕັດ prefix ທີ່ສົ່ງໄປແລ້ວ ຈະສາມາດສືບຕໍ່ສົ່ງສ່ວນທີ່ເຫຼືອໄດ້, batch send ທີ່ queue ເປັນເວ່າຈະຖືກ refuse ດ້ວຍ `EmptyBatch` ແລະ ບໍ່ຈູງ pass ໄປຫາ driver.
- Reception slots ຈາກ pool: `UdpRecvBatch::from_net_pool` ຈະຊື້ນ block ຈາກ tier `SizeClass::K2` (2KB, ເຟີ ethernet 1 ຕົວ ພ້ອມ protocol header) ຂອງ `NetBufPool` ໃນ kernel, ໃນສະໄໝ stable burst ຈະສະແກນ pool block ເທົ່ານັ້ນ, ບໍ່ allocate ໃໝ່. ແຕ່ລະ slot ຈະ zero ເມື່ອ load ເລີດ 1 ຄັ້ງ, `try_recv_batch` ຈຶ່ງສາມາດໃຫ້ kernel ໃຊ້ capacity ທັງໝົດໄດ້ຢ່າງປອດໄພ.
- Offload tuning: `set_gro` ຈະ toggle ການເຊື່ອມການຮັບ, `gso_max_seg` ຈະ report max payload ຕໍ່ segment ໜຶ່ງ (1 ໝາຍເຖິງບໍ່ຮັບຮອງ), `set_tos_ecn` ຈະຕັ້ງ traffic class byte ທີ່ນຳ ECN bit. ແພລຖຸຟອຣມທີ່ບໍ່ຮັບຮອງຈະ accept ຂໍ້ມູນ ແລະ ຮັກສາເວທີດີມ, ຜູ້ກະທຳບໍ່ຕ້ອງ probe ແພລຖຸຟອຣມ.
- Non-blocking drain: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` ຈະກັບຄືນ `None` ເມື່ອເປັນ `WouldBlock` ຫຼື `EAGAIN` ເທົ່ານັ້ນ, ເຫຼັດຜົນອື່ນໆ (ລວມທັງ error ດີມ) ຖືກ wrap ໃນ `Some`, reactor ຈະບໍ່ນຳ error ດີມໄປເປັນ "ຍັງບໍ່ມີ data" ແລ້ວ retry. `send_gso` ແລະ `try_send_gso` ເມື່ອ segment length ເປັນ 0 ຈະ refuse ດ້ວຍ `InvalidSegSize` ແລະ ບາງ buffer ກັບ; ເລີດ 1 ຄັ້ງ `try_send_gso` ຈະ cover ໄປຫາ `BATCH_CAP` segments ສູງສຸດ, buffer ທີ່ຍາວກວ່າຈະສືບຕໍ່ສົ່ງຕາມຈຳນວນ byte ທີ່ກັບຄືນ.

## ໂຄງສ້າງ module

- `src/lib.rs`: ຄຳສະແດງ module ແລະ ເຊື່ອມ re-export ຈາກ crate root.
- `src/error.rs`: failure branches ຂອງ `UdpError` ເຊິ່ງຄື `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, ແລະ conversion ໄປຫາ `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` ແລະ ການ implement ownership ສຳລັບ batch ທັງ 2 ແບບ.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, close guard ແລະ ເສັ້ນທາງ I/O ທັງໝົດ.
- `examples/udp_batch.rs`: ຕົວຢ່າງສົມບູນການ batch send 64 ໂປຣ, batch drain ແລະ segmentation send.

## ຕົວຢ່າງການໃຊ້

ຕົວຢ່າງທັງສົມບູນສາມາດ run ໄດ້ ຕາມ `examples/udp_batch.rs`:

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

## ຄວາມແປກແຕກຂອງການອອກແບບ

ຄວາມໄວຂອງ multi-path aggregation ຂຶ້ນກັບ 2 ຢ່າງ: ຈຳນວນ datagram ທີ່ສາມາດນຳໄດ້ໃນເວລາ wake ເລີດ 1 ຄັ້ງ, ແລະ ຈຳນວນທີ່ສາມາດ commit ໄດ້ໃນ system call ເລີດ 1 ຄັ້ງ. I/O async ຕໍ່ package ໃນ hot burst ຈະຕ້ອງຈ່າຍ state machine wake ແຕ່ລະ package, batch I/O ຈະ compress 64 datagrams ເຂົ້າ system call ເລີດ 1 ຄັ້ງ, ຖ່າຍ hardware segmentation (GSO ໃນ Linux, USO ໃນ Windows, `sendmsg_x` ໃນ macOS) ແລະ reception coalescing (GRO/URO/`recvmsg_x`), ຈຳນວນ bytes ທີ່ນຳໄປຕໍ່ 1 wake ຈະເພີ່ມຂຶ້ນຫຼາຍເທົ່າ.

ດັ່ງນັ້ນ batch container ຈະອອກແບບຕາມ upper limit ດັ້ງເດີມ. `BATCH_CAP` ແມ່ນ compile-time constant, table length ຂອງ container ທັງ 2 ເພີ່ມບໍ່ໄດ້ເກີນມັນ, burst scale ຖືກກຳນົດໃນຈຸດດຽວ. Send batch ຈະໄວ້ payload ແລະ destination address ໃນ table 2 ເຈ້ນ, ບັນທຶກ address ໂດຍ index, ບໍ່ຕ້ອງ jump ລະຫວ່າງ struct; recv batch ຈະໃຫ້ metadata 1 ຕົວ ສຳລັບແຕ່ລະ slot, source address, payload length, offload segment length ແລະ ECN bit ຖືກນຳກັບມາໃນເລີດ 1 ຄັ້ງ.

Reception slots ມາໂດຍກົງຈາກ 2KB tier ຂອງ in-kernel pool. 1500 byte MTU ພ້ອມ protocol header ຈະພໍກັບ block ໜຶ່ງ, pool blocks ຈະຖືກ reuse ລະຫວ່າງ bursts, ໃນ steady state ການຮັບຈະບໍ່ເກີດ heap allocation. Slots ຈະ zero ເມື່ອ load, capacity ທັງໝົດຈຶ່ງແມ່ນ bytes ທີ່ initialize ແລ້ວ, non-blocking batch recv ສາມາດໃຫ້ raw slice ໄປຫາ kernel ໂດຍບໍ່ມີ uninitialized read.

Non-blocking ແລະ async ໃຊ້ handle batch ດຽວກັນ, ວ່າງແຕກແມ່ນແຕ່ semantics. ລຸ້ນ `try_` ລະບຽບຂ້າມ "ແຕ່ມີ `WouldBlock`/`EAGAIN` ຈຶ່ງເປັນ `None`" ເທົ່ານັ້ນ, reactor ຈະບໍ່ຖືກກະຕຸ້ນໃຫ້ retry ເມື່ອມີ error ດີມ; async I/O ຈະສືບຕໍ່ສະໜອງ suspend ແລະ wake. ຜູ້ກະທຳສາມາດ drain ກ່ອນຈຶ່ງລໍຖ້າ, ຫຼຸດຈຳນວນ wake ໃຫ້ຢູ່ໃນ same order ກັບ burst count.

ຫມູ່ຕົວແທນເປັນເສັ້ນ. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` ປ່ອຍໃຫ້ເຈົ້າຂອງດຽວ, `close` ແລະ `into_connected` ນຳເອົາໂດຍຄ່າ; ການລະເມີດຜ່ານ `sock_drop` ປ່ອຍອອກຢ່າງສະຫຼັບໃນ thread ທີ່ເອີ້ນໂດຍບໍ່ມີການສ້າງໂອເຈັກ, ການໃຊ້ `close().await` ຕົກແທ່ງຈຶ່ງລໍຖ້າຕົວປັບປຸງປິດຢ່າງຕາດຜ່ອນ ແລະ ຄືນຄ່າຂໍ້ຜິດພາດ, ດ້ານທັງສອງບໍ່ມີການຫາຍຕົວແທນ.
