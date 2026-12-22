[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

ชั้น TCP ของ hio สร้างอยู่บนฐานซ็อกเก็ตของ [hio_net](https://docs.rs/hio_net) โดยให้บิลเดอร์ซ็อกเก็ตเชิงลำดับ listener สตรีมที่เชื่อมต่อแล้ว และครึ่งที่แยก (split half) รวมการ bind connect รับ และส่ง เข้าไว้ใน event loop ของคอร์เดียว

interface ออกแบบตามหลัก ownership: วิธีกำหนดค่า consume แล้วคืนบิลเดอร์ `bind`, `listen`, `connect` ส่ง handle แบบ move, ครึ่งทั้งสองที่แยกใช้ sharing descriptor เดียวกัน และปิดการเชื่อมต่อเมื่อครึ่งสุดท้ายถูก destruct ซ็อกเก็ตเดียวกันจึงไม่ถูก register ซ้ำ และระหว่างครึ่งก็ไม่ต้องใช้ atomic counter หรือ lock

การปิดมีสองเส้นทาง: `close().await` อย่างชัดเจน รอให้ driver ดำเนินการเสร็จและคืนค่า error การปิด ส่วน destructor ปล่อย handle แบบ zero-allocation synchronous ผ่าน `sock_drop` บน main thread โดยไม่บล็อก event loop.

## ลักษณะหลัก

- Reuse binding แบบ hole-punching: `TcpSock` ใช้ `set_reuse_addr`, `set_reuse_port` ตั้งค่าตัวเลือก reuse, `bind` เปิดและ bind address ในเครื่อง, `connect` เชื่อมต่อโดยตรงบน handle ที่ bind แล้ว พอร์ตในเครื่องไม่เปลี่ยนแปลงก่อนและหลังเชื่อมต่อ กรณีไม่ได้ bind, `connect` เปิด handle ใหม่ตาม candidate address ทีละตัว ครั้งที่ไม่สำเร็จจะปล่อยแบบ synchronous ก่อนแล้วค่อยลองตัวถัดไป; `connect_with` ให้ payload แรกออกพร้อม handshake และคืน buffer บนทุกเส้นทางที่ล้มเหลว.
- dual-mode listening: `TcpListener::bind_reused` เปิดการ reuse ทั้งที่อยู่และพอร์ตพร้อมกัน คอร์หลายตัว bind ที่อยู่อันเดียวกันได้ โดย kernel กระจาย connection ใหม่ไปยังคิวของตัวต่างหาก `TcpListener::bind` เปิดแค่การ reuse ที่อยู่ เพื่อให้เซิร์ฟเวอร์ที่ restart แล้วเรียกคืนพอร์ตเดิมได้โดยตรง `accept_unbound` คืน handle ที่ยังไม่ได้ register, `accept` รับการควบคุมบนคอร์ปัจจุบัน, `serve` ประมวลผลแบบ serial ในที่, `serve_concurrent` สร้าง task บนคอร์นี้ให้กับ connection แต่ละสาย เมื่อเปิด feature `mesh` แล้ว `serve_dispatch` ส่ง handle ที่ไม่ได้ bind ไปให้ `SockCorePort` โดย placement strategy จะส่งไปยัง worker core ที่มี load น้อยที่สุด
- compact stream กับ managed receive: `TcpStream` ไม่ถือ kernel buffer เมื่อ idle handle, driver และ pool owner ที่ share พร้อมรับ window ที่ optional ถูกบรรจุใน state ใต้ 128 ไบต์ `recv_managed` ยืม block จาก driver pool, `AsyncReadManaged::fill_buf` กับ `consume` อ่านตรงบน block นั้น เมื่อ window ถูกอ่านจนว่างแล้วคืนทันที
- การเขียนแบบ zero-copy ตามความจำเป็น: `AsyncWriteRent::write` ใช้เส้นทางส่งปกติเสมอ; `write_zc` เลือก zero-copy อย่างชัดเจน เมื่อ payload ถึง `SEND_ZC_THRESHOLD` (4096 ไบต์) จะส่งต่อให้ zero-copy send ของ driver, payload ที่เล็กกว่านี้ยังคง copy เข้า kernel เพื่อหลีกเลี่ยง overhead การลงทะเบียนและ completion callback สำหรับ frame เล็ก.
- zero-atomic dual-half full duplex: `split` ยืม `ReadHalf` กับ `WriteHalf` ออก ไม่ allocate และไม่ได้เพิ่ม reference count, `into_split` ส่งครึ่งที่มี ownership สองครึ่งซึ่งแต่ละอันถือ shared guard อ่านและเขียนทำได้พร้อมกัน handle ถูกปิดเมื่อครึ่งสุดท้ายถูก destruct `OwnedReadHalf::reunite` รวมครึ่งทั้งสองของสตรีมเดียวกันกลับเป็น `TcpStream` พร้อมรับ window ที่ยังไม่ได้ consume การจับคู่ข้ามสตรีมคืน `ReuniteError` พร้อมครึ่งทั้งสอง

## Feature Gate

| Feature | สถานะ | บทบาท |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| default build | ไม่มี feature | bind ท้องถิ่น, connect, listen, split และรับ-ส่ง ไม่ขึ้นกับ [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh` | non-default | เพิ่ม `TcpListener::serve_dispatch` กับ `TcpError::Mesh` ติดตั้งการขึ้นกับ [hio_mesh](https://docs.rs/hio_mesh) |

## โครงสร้างโมดูล

- `src/lib.rs`: คำประกาศโมดูลและ re-export ที่ราก crate
- `src/error.rs`: แขนล้มเหลวของ `TcpError` ได้แก่ `Net`, `Io`, `Closed`, `ManagedPending` และ `Mesh` พร้อม conversion ไป `std::io::Error`
- `src/sock.rs`: บิลเดอร์ `TcpSock` กับ flow ของ bind และ connect
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` และ loop รับสามแบบ
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, managed receive window และ adaptive send
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, shared guard ภายใน และ `ReuniteError`
- `examples/tcp_echo.rs`: การสาธิตครบถ้วนของ reuse listen, hole-punch bind, split-half echo และ managed read

## ตัวอย่างการใช้งาน

ตัวอย่างที่รันได้สมบูรณ์ด้านล่างตรงกับ `examples/tcp_echo.rs`:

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

## พื้นหลังการออกแบบ

descriptor register ได้แค่ครั้งเดียว ข้อจำกัดนี้กำหนดรูปร่างของ interface `bind` ของ `TcpSock` consume แล้วคืนตัวเอง ค่าที่ bind แล้ว bind ซ้ำจะได้ออกมาเป็น `InvalidInput` `listen` กับ `connect` รับ handle แบบ move ผู้เรียกใช้จึงไม่สามารถใช้ต่อได้หลังส่งมอบ สามขั้นตอนที่ hole-punch ต้องการถูกตรึงเป็นตัวเลือก reuse, bind ที่อยู่ท้องถิ่น, connect ฝั่งตรงข้าม

เมื่อ listener bind ที่อยู่อันเดียวกัน kernel จะกระจาย connection ใหม่ไปยังคิวต่างกัน การแบ่ง load ข้ามคอร์จึงไม่เกิดการขนส่งข้อมูลสักครั้ง `accept_unbound` คืน handle ที่ยังไม่ได้ register ทำให้ placement strategy มองเห็นที่อยู่เป้าหมายได้ก่อนที่คอร์ไหนจะรับต่อ `serve_dispatch` ส่ง handle ไปยัง worker core โดยตรง หลีกเลี่ยงการ register ที่ receive core ก่อนแล้วค่อย migrate

Stream เลื่อน buffer ของ kernel ออกไปจนกว่าจะต้องการจริง การรับแบบ managed ใช้ pool block รับการอ่านครั้งเดียว เมื่อ window ใช้หมดจะคืนทันที, connection ว่างไม่กิน block; การอ่านแบบปกติยังคงยืม buffer ของ caller การส่งแบบ zero-copy ต้องลงทะเบียนหน่วยความจำและรอ completion, overhead คงที่ตกกับ payload เล็กไม่คุ้มค่า `write_zc` จึงสลับระหว่าง zero-copy กับ copy ตาม `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` ไม่เข้าร่วมการสลับนี้, ใช้เส้นทางส่งปกติเสมอ.

Split เกิดขึ้นภายใน single core เท่านั้น Half แบบ borrow ไม่ถือ reference count; half แบบ ownership ใช้ `Rc` แชร์ guard ตัวเดียว เมื่อ half ตัวสุดท้ายถูก destructor จะปล่อยแบบ synchronous ทิศอ่านและทิศเขียนแยกจากกัน แต่ readiness layer แต่ละทิศคงผู้รอไว้เพียงหนึ่ง task, สอง task ไม่สามารถรอทิศเดียวกันพร้อมกันได้ Guard ปล่อย handle แบบ synchronous ผ่าน `sock_drop` บน thread ที่เรียก, ไม่ allocate task, ไม่ขึ้นกับ executor, และไม่ leak.
