[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

ຂັ້ນ TCP ຂອງ hio. ມັນໃຫ້ linear socket builder, listener, connected stream ແລະ split halves ເທິພື້ນຖານ socket ຂອງ [hio_net](https://docs.rs/hio_net), ລວມ bind, connect, receive ແລະ send ເຂົ້າໃນ single-core event loop ດຽວ.

API ໂດຍການອອກແບບຕາມ ownership: ແບບແກ້ໄຂ consume ແລະ ຄືນ builder, `bind`, `listen`, `connect` ສົ່ງ handle ດ້ວຍ value, split halves ສອງເນື່ອງມາ share ຕົວ descriptor ດຽວກັນ ແລະ close connection ເມື່ອ half ທ້າຍ drop. ດັ່ງນັ້ນ socket ດຽວເຊັ່ນກັນຈະບໍ່ຖືກ register ເກີນ 2 ເທື່ອ, ລະຫວ່າງ halves ບໍ່ຕ້ອງ atomic counter ຫຼື lock.

ການປິດມີສອງເສັ້ນທາງ: ການປິດແບບຊຳໜາ `close().await` ຈະລໍຖ້າໃຫ້ driver ສຳເລັດ ແລະກັບຄືນຂໍ້ຜິດພາດການປິດ, ສ່ວນ destructor ຈະໃຊ້ `sock_drop` ເພື່ອປ່ອຍ handle ໂດຍປະຈັດພ້ອມໆໃນ main thread ໂດຍບໍ່ມີ allocation, ບໍ່ຫັກຫິວ event loop.

## ລັກສະນະຫຼັກ

- ການ bind ແບບ reuse ສຳລັບ hole-punching: `TcpSock` ໃຊ້ `set_reuse_addr`, `set_reuse_port` ເພື່ອຕັ້ງຕົວເລືອດ reuse, `bind` ຈະປິດ ແລະ bind ເວລາທີ່ address ຢ່າງກົງ, `connect` ຈະ connect ໂດຍກົງເທິ handle ທີ່ໄດ້ bind ໄວ້ແລ້ວ, local port ຈະບໍ່ປ່ຽນແປງກ່ອນ-ຫຼັງ connect. ຖ້າຍັງບໍ່ໄດ້ bind, `connect` ຈະປິດ handle ໃໝ່ເລື້ອຍໆຕາມ candidate address, ຕໍາທີ່ fail ຈະປ່ອຍແບບປະຈັດພ້ອມໆກ່ອນຈະລອງຕໍ່ໜ້າ; `connect_with` ໃຫ້ payload ເທື່ອທຳອິດໄປແທ່ງ handshake, ແລະກັບຄືນ buffer ໃນທາງ fail ທັກທາງ.
- Listening ສອງໂໝດ: `TcpListener::bind_reused` ໃຊ້ address ແລະ port reuse ພ້ອມກັນ, ຫຼາຍ core ສາມາດ bind ຕຸມດຽວກັນ, kernel ແຈກ connection ໃໝ່ ເຂົ້າ queue ຂອງແຕ່ລະ core; `TcpListener::bind` ໃຊ້ address reuse ເທົ່ານັ້ນ, ສຳລັບ server ທີ່ restart ໃຫ້ຄືນ port ດຽວເດີມ. `accept_unbound` ຄືນ handle ທີ່ຍັງບໍ່ register, `accept` ຮັບໃຊ້ ໃນ core ດຽວນີ້, `serve` ລຳດັບ serial, `serve_concurrent` ສ້າງ core task ເປັນບົດສຳລັບ connection ແຕ່ລະ. ເມື່ອ enable `mesh` feature, `serve_dispatch` ສົ່ງ handle ທີ່ຍັງບໍ່ bind ເຂົ້າ `SockCorePort`, ໃຫ້ placement strategy ສົ່ງເຂົ້າ worker core ທີ່ load ນ້ອຍສຸດ.
- Stream ບາງເຈັບ ແລະ managed receive: `TcpStream` ບໍ່ hold kernel buffer ເມື່ອ idle, handle, shared driver ແລະ pool owner ກັບ optional receive window ຕັ້ງຢູ່ໃນ state ທີ່ນ້ອຍກວ່າ 128 bytes. `recv_managed` ນຳ block ຈາກ driver pool, `AsyncReadManaged::fill_buf` ແລະ `consume` ຕອກໃນ block ດຽວນີ້ໂດຍກົງ, ເມື່ອ window ເຫາງ ຄືນທັນທີ.
- ການຂຽນ zero-copy ຕາມຄວາມຕ້ອງການ: `AsyncWriteRent::write` ມີແຕ່ໃຊ້ send ແບບປົກກະຕິເທົ່ານັ້ນ; `write_zc` ເລືອກ zero-copy ແບບຊຳໜາ, ຕາມທີ່ payload ຮອດ `SEND_ZC_THRESHOLD` (4096 ແບດ) ຈະນຳໄປໃຫ້ zero-copy send ຂອງ driver, payload ນ້ອຍກວ່ານັ້ນຍັງ copy ເຂົ້າ kernel, ເພື່ອຫຼຸດຜ່ອນ overhead ຂອງ register ແລະ completion callback ສຳລັບ frame ນ້ອຍ.
- Zero-atomic dual-half full duplex: `split` borrow `ReadHalf` ແລະ `WriteHalf`, ບໍ່ allocate ບໍ່ເພີ່ມ reference count; `into_split` ຈ່ 2 halves ທີ່ແຕ່ລະ hold shared guard ownership, read ແລະ write ໃຊ້ພ້ອມກັນໄດ້, handle close ເມື່ອ half ທ້າຍ drop. `OwnedReadHalf::reunite` ຮວມ 2 halves ຂອງ stream ດຽວກັນ ເຂົ້າ `TcpStream`, ແລະ ນຳ receive window ທີ່ຍັງບໍ່ consume; cross-stream pairing ຄືນ `ReuniteError` ທີ່ມີ 2 halves.

## Feature gating

| ລັກສະນະ | ສະຖານະ | ວຽກໆ |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Build ເບື້ອງຕົ້ນ | ບໍ່ມີ feature | local bind, connect, listen, split ແລະ send/receive, ບໍ່ຕ້ອງໃຊ້ [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh` | ບໍ່ default | ເພີ່ມ `TcpListener::serve_dispatch` ແລະ `TcpError::Mesh`, ພ້ອມ [hio_mesh](https://docs.rs/hio_mesh) dependency |

## ໂຄງສ້າງ module

- `src/lib.rs`: ຄຳແຈ້ງ module ແລະ crate root re-export.
- `src/error.rs`: ແຄ້ວ fail ຂອງ `TcpError` ແມ່ນ `Net`, `Io`, `Closed`, `ManagedPending` ແລະ `Mesh`, ແລະ conversion ເຂົ້າ `std::io::Error`.
- `src/sock.rs`: `TcpSock` builder ແລະ bind, connect flow.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` ແລະ accept loop ສາມແບບ.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, managed receive window ແລະ adaptive send.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, internal shared guard ແລະ `ReuniteError`.
- `examples/tcp_echo.rs`: demo ທັງໝົດ ຂອງ reuse listen, hole-punch binding, split-half echo ແລະ managed read.

## ຕົວຢ່າງໃຊ້

ຕົວຢ່າງ run ທັງໝົດ ທີ່ຕ້ອງຕາມ `examples/tcp_echo.rs` ຫໍ່ງຕໍ່ໄປ:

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

## ຖານະ design

Descriptor ສາມາດ register ໄດ້ແຕ່ 1 ເທື່ອ, constraint ນີ້ ແຕ້ມ shape ຂອງ interface. `bind` ຂອງ `TcpSock` consume ແລະ ຄືນຕົນເອງ, ຄ່າທີ່ bind ແລ້ວ bind ຊ້າງຄືນ `InvalidInput`; `listen` ແລະ `connect` ເອີ້ນຜ່ານ value ໂດຍກົງ, caller ບໍ່ສາມາດໃຊ້ຕໍ່ ຫຼັງຈາກ hand-off. 3 ຂັ້ນຕອນ ທີ່ hole-punch ຕ້ອງການ ໂດຍ fixed: reuse options, bind local address, connect remote.

ເມື່ອ listener bind ຕຸມດຽວກັນ, kernel ຮັບໃຊ້ ແຈກ connection ໃໝ່ ເຂົ້າ queue ຕ່າງກັນ, cross-core distribution ບໍ່ສ້າງ data copy ເທື່ອດຶ່ນ. `accept_unbound` ຄືນ handle ທີ່ຍັງບໍ່ register, placement strategy ຈຶ່ງເຫັນ target address ງ່າງ core ຮັບໃຊ້; `serve_dispatch` ສົ່ງ handle ໂດຍກົງ ເຂົ້າ worker core, ຫຼີກລ່ຽງ round-trip ຂອງ register ທີ່ receiver core ແລ້ວ move.

stream ຈະຖອຍ kernel buffer ອອກໄປຈົນກະທັ່ງຈິງຕ້ອງການ. ການຮັບແບບ managed ໃຊ້ pool block ຫາງສຳລັບການເອີ້ນຫາງດັ່ງ, ເມື່ອ window ແລ້ວຈະກັບຄືນທັນທີ, ການເຊື່ອມຕໍ່ທີ່ idle ບໍ່ໄດ້ໃຊ້ block; ການເອີ້ນຫາງປົກກະຕິຍັງໃຊ້ buffer ຂອງ caller ຕໍ່. zero-copy send ຕ້ອງການ register memory ແລະລໍຖ້າສຳເລັດ, fixed overhead ທີ່ຕາມ payload ນ້ອຍບໍ່ເໝາະສົມ, ດັ່ງນັ້ນ `write_zc` ຈະປ່ຽນປະມານ `SEND_ZC_THRESHOLD` ລະຫວ່າງ zero-copy ແລະ copy; `AsyncWriteRent::write` ບໍ່ມີສ່ວນຮ່ວມໃນການປ່ຽນນີ້, ມີແຕ່ໃຊ້ send ແບບປົກກະຕິ.

ການ split ເກີດຂຶ້ນພາຍໃນ single-core ເທົ່ານັ້ນ. ເຄິ່ງແບບ borrow ບໍ່ໄດ້ມີ reference count; ເຄິ່ງແບບ ownership ໃຊ້ `Rc` ແບ່ງປັນ guard ເອກະສະພາບ, ເມື່ອເຄິ່ງສຸດທ້າຍ destructor ຈະປ່ອຍແບບປະຈັດພ້ອມໆ. ທາງອ່ານ, ທາງຂຽນ ຕ່າງອິດເປັນເອກະສະພາບ, ແຕ່ ready layer ທຸກທາງຈະມີແຕ່ waiter ເອກະສະພາບ, ອົງການສອງບໍ່ສາມາດລໍຖ້າທາງດຽວກັນພ້ອມກັນໄດ້. guard ຈະໃຊ້ `sock_drop` ເພື່ອປ່ອຍ handle ໂດຍປະຈັດພ້ອມໆໃນ calling thread, ບໍ່ແຈກ task, ບໍ່ຂຶ້ນກັບ executor, ແລະບໍ່ມີ leak.
