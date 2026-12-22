[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

เลเยอร์ UDP ของ hio ทำงานบนฐานซ็อกเก็ตจาก [hio_net](https://docs.rs/hio_net) และสัญญาทังก์ datagram driver contract จาก [hio_trait](https://docs.rs/hio_trait) โดยให้ port pool binding, connected socket, batch send/receive 64 แพ็กเก็ต, การปรับแต่ง offload ด้าน segmentation และ merging รวมถึง non-blocking fast path ที่ไม่สลับโครูตินในสภาวะ burst ร้อน

datagram stack มีสองความเร็ว อินเทอร์เฟซแบบ asynchorous จะ suspend task รอให้ kernel มี progress ก่อนถึงจะ wake up ส่วน `try_` family ส่ง system call เพียงครั้งเดียว หากซ็อกเก็ตว่างจะ return `None` ทันที handle ชุดเดียวกันให้ทั้งสองโหมดพร้อมกัน reactor จึงยิง `try_` หลายสิบครั้งติดเพื่อ drain queue หมด แล้ว fallback ไป wait แบบ asynchorous ก็ต่อเมื่อว่างจริงๆ

## จุดเด่นหลัก

- พูลพอร์ตต่อเนื่อง: `UdpSock::bind_pool` จับพอร์ตต่อเนื่องตาม `cnt` เมื่อระบุพอร์ต `P` จะจับ `P, P+1, …` ตามลำดับ; เมื่อพอร์ตเป็น 0 จะจับพอร์ตชั่วคราวก่อน แล้วใช้พอร์ตที่เคอร์เนลเลือกมาจับสล็อตที่เหลือ ทำให้พอร์ตในพูลต่อเนื่องอยู่เสมอ เมื่อพอร์ตหมดหรือสล็อตใดล้มเหลว ซ็อกเก็ตที่จับแล้วทั้งหมดจะปล่อยแบบซิงโครนัส ไม่เหลือดีสคริปเตอร์
- การรับไม้ handle และการเจาะช่อง (hole punching): `UdpSock::from_std` รับ std socket ที่绑ไว้แล้วโดยตรงโดยไม่เปิด descriptor ใหม่ port ที่เลือกในช่วง hole punching และ kernel state ถูกรักษาไว้ตามเดิม `from_unbound` รับ handle ที่ยังไม่ได้ register ส่วน `connect` กำหนด peer โดย default และ `into_connected` ส่งมอบ `ConnectedUdp` ที่ถือ handle เดียวกัน ซึ่งเก็บ peer address ไว้ การ send/receive ถัดไปจึงไม่ต้องส่ง address อีก
- Batch processing ครั้งเดียวจบ: `UdpSendBatch` เก็บ payload กับ destination address เป็นคู่โดยจำกัดที่ `BATCH_CAP` (64) ส่วน `UdpRecvBatch` เตรียม buffer ที่เขียนได้กับ metadata 1 ชิ้นต่อ slot ทั้งสอง implements ownership contract ของ `UdpBatch` และ `UdpBatchMut` ตามลำดับ ในระหว่างที่ kernel ถือ payload อยู่ batch container สามารถ return ได้อย่างปลอดภัย ตัวเลขที่ return คือจำนวนแพ็กเก็ตที่ kernel รับซึ่งอาจน้อยกว่าความยาว queue `drain_front` ตัด prefix ที่ส่งไปแล้วออกแล้วส่งส่วนที่เหลือต่อ batch send จาก queue ว่างจะถูกปฏิเสธด้วย `EmptyBatch` โดยไม่ลงไปถึง driver
- Pooled receive slots: `UdpRecvBatch::from_net_pool` อยืม block ขนาด `SizeClass::K2` (2KB — 1 Ethernet frame + protocol headers) จาก `NetBufPool` ใน kernel ในสภาวะ burst เสถียรจะ recycle block ใน pool เท่านั้น ไม่ allocate ใหม่ ทุก slot จะถูก zeroed ครั้งเดียวตอนติดตั้ง `try_recv_batch` จึงส่ง capacity ทั้ง block ให้ kernel ได้อย่างปลอดภัย
- Offload tuning: `set_gro` เปิด/ปิด receive merging, `gso_max_seg` รายงาน max payload ต่อ segment (1 = ไม่ support), `set_tos_ecn` ตั้งค่า TOS byte ที่นำ ECN bits ไปด้วย แพลตฟอร์มที่ไม่ support จะรับ request ไว้แล้วคงพฤติกรรมเดิม ผู้เรียกไม่ต้องตรวจสอบแพลตฟอร์มเอง
- Non-blocking drain: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` return `None` เฉพาะเมื่อ `WouldBlock` หรือ `EAGAIN` เท่านั้น ผลอื่น (รวม hard error) จะถูก wrap ไว้ใน `Some` reactor จึงไม่เข้าใจว่า hard error คือ "ยังไม่ค่อยมีข้อมูล" แล้ว retry `send_gso` และ `try_send_gso` จะปฏิเสธด้วย `InvalidSegSize` และคืน buffer เมื่อ segment length = 0 ส่วน `try_send_gso` ครั้งเดียวครอบคลุมสูงสุด `BATCH_CAP` segments buffer ที่ยาวกว่าจะส่งต่อตามจำนวน bytes ที่ return

## โครงสร้างโมดูล

- `src/lib.rs`: module declarations และ flat re-export ที่ crate root
- `src/error.rs`: failure variants ของ `UdpError` ได้แก่ `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` รวมถึง conversion ไป `std::io::Error`
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` และ batch ownership implementations สองตัว
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, close guard และ send/receive paths ทั้งหมด
- `examples/udp_batch.rs`: ตัวอย่างครบเครื่องสำหรับ batch send 64 แพ็กเก็ต, batch drain และ segmented send

## ตัวอย่างการใช้งาน

ตัวอย่างรันได้ครบถ้วนด้านล่างตรงกับ `examples/udp_batch.rs`:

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

## พื้นหลังการออกแบบ

Throughput ของ multipath aggregation ขึ้นกับสองอย่าง: datagram กี่แพ็กเก็ตที่เอาออกได้ต่อ wake-up ครั้งเดียว และ system call ครั้งเดียว submit ได้มากแค่ไหน send/receive แบบ asynchorous ทีละแพ็กเก็ตในสภาวะ burst ร้อนต้องจ่าย state machine wake-up ทุกแพ็กเก็ต ส่วน batch interface ซ้อน datagram 64 แพ็กเก็ตเข้าไปใน system call ครั้งเดียว เมื่อรวมกับ hardware segmentation (GSO บน Linux, USO บน Windows, `sendmsg_x` บน macOS) และ receive merging (GRO/URO/`recvmsg_x`) จำนวน bytes ต่อ wake-up จึงเพิ่มเป็นหลายเท่า

Batch container จึงออกแบบตาม ceiling คงที่ `BATCH_CAP` เป็น compile-time constant ความยาวตารางของ container ทั้งสองไม่เกินตัวนี้ burst scale จำกัดอยู่ที่จุดเดียว send batch เก็บ payload กับ destination address ในตารางขนานสองชุด แยกเอา address ตาม index ไม่ต้องข้ามไปมากลับระหว่าง struct ส่วน receive batch ให้ metadata 1 รายการต่อ slot ซ่อน source address, payload length, offload segment length และ ECN bits กลับมาพร้อมกัน

Receive slot มาตรงจาก 2KB class ใน kernel pool MTU 1500 bytes + protocol headers พอดีกับ 1 block, block ใน pool ถูกรีไซเคิลซ้ำระหว่าง burst ใน steady state receive ไม่เกิด heap allocation เลย slot ถูก zeroed ตอนติดตั้ง capacity ทั้ง block จึงเป็น initialized bytes ทุกตัว non-blocking batch receive ส่ง raw slice ให้ kernel ได้โดยไม่ต้องกังวล uninitialized read

Non-blocking กับ asynchorous ใช้ handle ชุดเดียวกัน ความต่างอยู่ที่ semantics เท่านั้น `try_` family ยึดกฎ "return `None` เฉพาะเมื่อ `WouldBlock`/`EAGAIN`" อย่างเคร่งครัด reactor จึงไม่ถูกหลอกให้ retry เมื่อเจอ error จริง ส่วน asynchorous interface ยังคงทำหน้าที่ suspend กับ wake-up ผู้เรียก drain ก่อนแล้วค่อย wait ลดจำนวน wake ให้เทียบเท่าจำนวน burst

แฮนเดิลเป็นแบบลีนियาร์ `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` ส่งมอบความเป็นเจ้าของที่เดียว `close` และ `into_connected` รับค่าแบบย้าย; การทำลายผ่าน `sock_drop` ปล่อยแบบซิงโครนัสในเธรดที่เรียกโดยไม่มีจัดสรรหน่วยความจำ ส่วน `close().await` ที่เรียกชัดจะรอให้ไดรเวอร์ปิดแบบแอสซินโครนัสและคืนค่าผิดพลาด ทั้งสองเส้นทางไม่รั่วดีสคริปเตอร์
