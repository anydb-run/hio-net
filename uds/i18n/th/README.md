[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

เลเยอร์ Unix domain socket ของ hio บนอินเทอร์เฟซเส้นทางของ `UdsDriver` ใน [hio_trait](https://docs.rs/hio_trait) ระบุให้ทำงานร่วมกับสตรีมที่เชื่อมต่อแล้ว listner และครึ่งส่วนอ่าน/เขียน ทำให้การสื่อสารภายในเครื่องเดียวกัน เช่น IPC ระดับโลคัล หรือ SSH Agent ถูกดึงเข้ามาอยู่ใน event loop แบบ single-core เดียว

อินเทอร์เฟซยอมรับเพียง `Path` เท่านั้น ไม่เปิดเผย type ของ descriptor โครงสร้าง address หรือ platform constant ความสามารถระดับล่างทั้งหมดถูก delegate ให้ driver ภายใน crate ไม่มี platform conditional compilation เลยสักบรรทัด และไม่ขึ้นกับ TCP, UDP, DNS, file หรือ sync package

การจัดการ handle ตาม ownership: `connect`, `accept` และ `accept_unbound` ส่งคืน handle ที่ลงทะเบียนแล้วหรือยังไม่ลงทะเบียน, `close().await` รอให้ driver ปิดเสร็จแล้วคืน error, destructor ปล่อย handle แบบซิงโครนัสบน calling thread ผ่าน `sock_drop` โดย zero-allocation สอง half ที่แยกมา share guard เดียวกัน จะปิด connection เฉพาะเมื่อ half สุดท้ายถูกทำลาย จึงไม่จำเป็นต้องใช้ atomic counter หรือ lock

## คุณสมบัติหลัก

- การ bind เส้นทางและ stale path: `UnixListener::bind` และ `bind_with_backlog` ส่งเฉพาะเส้นทางไปให้ `UdsDriver::uds_bind` เท่านั้น การตัดสินว่า stale entry ใดเรียกคืนได้เป็นหน้าที่ของ driver แพ็กเกจนี้ไม่เคยลบไฟล์แบบสุ่ม จึงไม่ทับ socket ที่กำลัง listen อยู่หรือไฟล์ที่ไม่เกี่ยวข้อง
- ลูป accept สองแบบ: `accept_unbound` คืน handle ที่ยังไม่ได้ลงทะเบียน ผู้เรียกใช้สามารถรับต่อใน core นี้ หรือส่งต่อให้ placement strategy ก่อนก็ได้ `accept` รับต่อใน core นี้ `serve` ประมวลผล connection แบบ serial ที่เดิม `serve_concurrent` spawn task ใน core นี้สำหรับ connection แต่ละ connection ดังนั้น handler ที่ช้าจะไม่ถ่วงลูป accept
- การ borrow กับ ownership split: `split` ให้ `ReadHalf` และ `WriteHalf` ออกแบบ borrow ไม่ allocate ไม่เพิ่ม refcount `into_split` ส่งครึ่งส่วน ownership สองฝั่งที่แต่ละฝั่งถือ shared guard อยู่ สามารถอ่านและเขียนพร้อมกันได้ใน task สองตัว handle จะปิดเมื่อครึ่งสุดท้ายถูก drop `OwnedReadHalf::reunite` รวมครึ่งสองฝั่งของ stream เดียวกลับเป็น `UnixStream` การจับคู่ข้าม stream จะคืน `ReuniteError` พร้อมครึ่งสองฝั่ง
- การส่ง handle แบบ optional: เมื่อ driver ทำหน้าที่ของ `UdsHandlePassDriver` อยู่ `send_with_handle` และ `recv_with_handle` จะส่ง/รับ native descriptor แบบ atomic ใน message เดียว ใช้สำหรับส่ง file หรือ socket ที่เปิดไว้ให้ process ในเครื่องเดียวกัน

## โครงสร้างโมดูล

- `src/lib.rs`: การประกาศโมดูลและการ re-export ระดับรากของ crate
- `src/error.rs`: branches การล้มเหลวของ `UdsError` ได้แก่ `Net`, `Io`, `Closed` รวมถึงการแปลงไปเป็น `std::io::Error`
- `src/stream.rs`: `UnixStream`, การเชื่อมต่อและการ take ownership, การปิด, การส่งผ่าน handle, และการปล่อย handle แบบซิงโครนัสเมื่อถูกทำลาย
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` และลูป accept สองแบบ
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, shared guard ภายใน และ `ReuniteError`
- `examples/uds_agent.rs`: Demo การ request/response จำลอง SSH Agent ใช้ length-prefixed frame

## ตัวอย่างการใช้งาน

ตัวอย่าง runnable ฉบับสมบูรณ์ด้านล่างตรงกับ `examples/uds_agent.rs` ทำงานบน deterministic in-memory backend ผลลัพธ์เหมือนกันทุกแพลตฟอร์ม:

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

## บริบทการออกแบบ

สตรีมโลคัลไม่มี network address มีเพียงเส้นทางเดียว เมื่อ unify address เป็น `Path` แล้ว ผู้เรียกใช้ไม่ต้องรู้ type ของ descriptor, การ encode ของ `sockaddr_un` หรือ platform constant การ bind, listen, accept และ connect ทั้งหมดอยู่ที่ `UdsDriver` ดังนั้นใน crate จึงไม่มี platform conditional compilation

ความหมายของ stale path ถูกทิ้งไว้ให้ driver เป็นเพราะ driver เท่านั้นที่รู้สาเหตุที่ bind ล้มเหลวในแพลตฟอร์มนั้น macOS กับ Linux อาจใช้ probe connect ครั้งเดียวเพื่อยกเว้น "ไม่มีใครฟังอยู่" กับ "ไฟล์ยังถูกใช้งาน" ส่วนกฎ `AF_UNIX` ของ Windows ก็ต่างออกไป หาก `hio_uds` ทำ `remove_file` เอง อาจลบเส้นทางที่กำลัง listen อยู่หรือไฟล์ที่ไม่เกี่ยวข้อง

การปิดเป็นแบบ linear `close().await` แบบ explicit รอให้ driver เสร็จแล้วคืน error; destructor ปล่อย handle แบบซิงโครนัสบน calling thread ผ่าน `sock_drop` โดย zero-allocation ไม่พึ่งพา executor ทั้งสอง path ไม่ทำให้ descriptor leak การแยกเกิดใน single-core เท่านั้น: borrowed half เป็นแค่ shared reference สองตัว; owning half ใช้ `Rc` share guard เดียว ปล่อยแบบซิงโครนัสเมื่อ half สุดท้ายถูกทำลาย ทิศทาง read และ write แยกอิสระกัน แต่ readiness layer เก็บ waiter ไว้ทิศทางละหนึ่งตัว task สองตัวไม่สามารถรอในทิศทางเดียวกันพร้อมกันได้
