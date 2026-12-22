[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

ຊັບຊ່ວງ Unix Domain Socket ຂອງ hio. ມັນໃຫ້ stream ທີ່ເຊື່ອມຕໍ່ແລ້ວ, listener ແລະ ສ່ວນຄ່ອນ/ຂຽນ ຢູ່ເທິ interface ເບີໂທລະສັບຂອງ `UdsDriver` ໃນ [hio_trait](https://docs.rs/hio_trait), ລວບລວມການສື່ສານໃນກ້ອງມາກຊີ້ດຽວເຊັ່ນ local IPC, SSH Agent ຕິ່ງເອັບເວັງຕົມບັງດາວດຽວ.

Interface ຮັບແຕ່ `Path`, ບໍ່ແຈະ type ຕົວແປ, ໂຄງສ້າງທີ່ຢູ່ ຫຼື ຄ່າຄົງທີ່ຂອງກະດານ; ຄວາມສາມາດພື້ນຖານທັງໝົດມອບໄວ້ໃຫ້ driver, ໃນ crate ນີ້ບໍ່ມີແຖບຕົວແປງທາງເພດແຕ່ຮູ້, ບໍ່ຕ້ອງການ TCP, UDP, DNS, ໄຟລ໌ ຫຼື package ຊຳນຶກ.

ຕົວແຈະຈັດການຕາມ ownership: `connect`, `accept` ແລະ `accept_unbound` ໃຫ້ handle ທີ່ດາວທິບການແລ້ວ ຫຼື ທີ່ຍັງບໍ່ດາວທິບການ, `close().await` ຍຸດດາວ driver ສຳເລັດການປິດ ແລະ ກັບຄືນ error, ການເພີ່ງຕາມ `sock_drop` ເລກເບີເຕີສໍາເລັດໃນ thread ທີ່ຕະລຸມ ເວົ້າບໍ່ມີ allocation. ສ່ວນທັງສອງທີ່ແບ່ງອອກມາໃຊ້ guard ດຽວກັນ, ປິດການເຊື່ອມຕໍ່ໃນເວລາທີ່ສ່ວນສຸດທ້າຍເພີ່ງ, ດັ່ງນັ້ນບໍ່ຕ້ອງການ atomic counter ຫຼື lock.

## ຂໍ້ສໍາຄັນຫຼັກ

- ການຕໍ່ເບີໂທລະສັບ ແລະ ເບີໂທລະສັບເກົ່າ: `UnixListener::bind` ແລະ `bind_with_backlog` ບັງໃຫ້ເບີໂທລະສັບໄປຫາ `UdsDriver::uds_bind` ເທົ່ານັ້ນ. ຂໍ້ເກົ່າສາມາດຍຶດກັບໄດ້ຫຼືບໍ່ driver ຕັດສິນ, ຊັບນີ້ບໍ່ເຄີຍລ້າງໄຟລ໌ໂດຍບໍ່ຄາດຄະເນ, ດັ່ງນັ້ນຈຶ່ງບໍ່ກວາງຕົວເບີໂທລະສັບທີ່ກຳລັງດັງ ຫຼື ໄຟລ໌ທີ່ບໍ່ກ່ືວ.
- ການຮັບແບບດັບ: `accept_unbound` ກັບຄືນ handle ທີ່ຍັງບໍ່ດາວທິບການ, ຜູ້ໃຊ້ສາມາດໃຊ້ໃນ core ເດືອດນີ້, ຫຼື ບັງໄວ້ໃຫ້ placement policy; `accept` ໃຊ້ໃນ core ເດືອດນີ້; `serve` ຄວບຄຸມການເຊື່ອມຕໍ່ຕາມລໍາດັບ; `serve_concurrent` ສ້າງ task ໃນ core ເດືອດນີ້ສໍາລັບການເຊື່ອມຕໍ່ແຕ່ລະໂຕ, ຜູ້ດຳເນີນງານເຊ້ງສະຫຼັບບໍ່ຈະກີດການຮັບ.
- ການໃຊ້ ແລະ ການແບ່ງ ownership: `split` ໃຫ້ `ReadHalf` ແລະ `WriteHalf` ໂດຍບໍ່ມີ allocation, ບໍ່ເພີ່ມ reference count; `into_split` ໃຫ້ສ່ວນທັງສອງທີ່ມີ ownership ໂດຍແຕ່ລະສ່ວນມີ guard ລວມກັນ, ການຄ່ອນ ແລະ ຂຽນສາມາດເຮັດພ້ອມກັນໃນ task ດັ່ງ, handle ປິດໃນເວລາທີ່ສ່ວນສຸດທ້າຍເພີ່ງ. `OwnedReadHalf::reunite` ລວມສ່ວນທັງສອງຂອງ stream ດຽວກັນກັບເປັນ `UnixStream`, ການລວມຂ້າມ stream ກັບຄືນ `ReuniteError` ທີ່ມີສ່ວນທັງສອງ.
- ການສົ່ງ handle ທີ່ເລືອກໄດ້: ເມື່ອ driver ຜັງທາງ `UdsHandlePassDriver`, `send_with_handle` ແລະ `recv_with_handle` ສົ່ງ ແລະ ຮັບ native descriptor ໂດຍ atomic ໃນ message ດຽວ, ເພື່ອບັງ file ຫຼື socket ທີ່ເປີດແລ້ວໄປຫາ process ໃນກ້ອງມາກຊີ້ດຽວ.

## ໂຄງສ້າງ module

- `src/lib.rs`: ຄາຖິບ module ແລ້ວ re-export ຈາກ crate root.
- `src/error.rs`: ແຖບ fail ຂອງ `UdsError` ຄື `Net`, `Io`, `Closed`, ແລະ ການປ່ຽນເປັນ `std::io::Error`.
- `src/stream.rs`: `UnixStream`, ການເຊື່ອມຕໍ່ ແລະ ການດຶງເຂົ້າມາ, ການປິດ, ການສົ່ງ handle, ແລະ ການປ່ອຍ handle ໂດຍສະຖາບິດໃນເວລາ drop.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` ແລະ ວົງຈອນ accept ສອງແບບ.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, guard ສ່ວນໃຊ້ລວມພາຍໃນ ແລະ `ReuniteError`.
- `examples/uds_agent.rs`: ຕົວຢ່າງ mock SSH Agent request-response ທີ່ມີ length prefix frame.

## ຕົວຢ່າງການໃຊ້

ຕົວຢ່າງເຕັມທີ່ສາມາດດາວໄດ້ລຽນຕໍ່ໄປນີ້ຕໍ່ໃຫ້ `examples/uds_agent.rs`, ດາວໃນ deterministic in-memory backend, ເຮັດວຽກດຽວກັນໃນທຸກ platform:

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

## ສັນຊາຂອງການອອກແບບ

Local stream ບໍ່ມີ network address, ມີສະເພາະເບີໂທລະສັບເທົ່ານັ້ນ. ເມື່ອບັງ address ເປັນ `Path` ແລ້ວ, ຜູ້ເອີ້ງບໍ່ຕ້ອງຮູ້ type ຂອງ descriptor, ເຄື່ອງໂຫຼດຂອງ `sockaddr_un` ຫຼື ຄ່າຄົງທີ່ຂອງ platform; ການ bind, listen, accept ແລະ connect ທັງໝົດມອບໄວ້ໃຫ້ `UdsDriver`, ດັ່ງນັ້ນໃນ crate ນີ້ບໍ່ມີ platform conditional compilation.

ສັນຊາຂອງເບີໂທລະສັບເກົ່າມອບໄວ້ໃຫ້ driver, ເພາະວ່າມີເພາະ driver ເທົ່ານັ້ນທີ່ຮູ້ເຫດທີ່ bind ຜິດພາດໃນ platform ນີ້. macOS ແລະ Linux ສາມາດໃຊ້ probe connection ຄັ້ງເພື່ອແຍກ "ບໍ່ມີໃຜກຳລັງ listen" ກັບ "ໄຟລ໌ຍັງໃຊ້ຢູ່", ຂໍ້ກົດ `AF_UNIX` ໃນ Windows ກໍ່ແຕກຕ່າງ; ຖ້າ `hio_uds` ເຮັດ `remove_file` ໂດຍຕົນເອງ, ອາດຈະລ້າງເບີໂທລະສັບທີ່ກຳລັງ listen ຫຼື ໄຟລ໌ທີ່ບໍ່ກ່ືວ.

ການປິດເປັນ linear. ເຮັດ `close().await` ໂດຍເດັດຂາດ ຍຸດ driver ສຳເລັດ ແລະ ກັບຄືນ error; drop ຜ່ານ `sock_drop` ປ່ອຍ handle ໂດຍສະຖາບິດໃນ thread ທີ່ເອີ້ງ ໂດຍບໍ່ມີ allocation, ບໍ່ຕ້ອງການ executor, ແລ່ນທັງສອງບໍ່ມີ descriptor ຖືກຫາຍ. ການແບ່ງເຮັດແຕ່ໃນ core ເດືອດນີ້: ສ່ວນທີ່ໃຊ້ພຽງແຕ່ two shared references; ສ່ວນ ownership ໃຊ້ `Rc` ສ່ວນໃຊ້ guard ເກນ, ປ່ອຍໃນເວລາທີ່ສ່ວນສຸດທ້າຍ drop. ການຄ່ອນ ແລະ ຂຽນແຕກຕ່າງກັນ, ແຕ່ readiness layer ລົງຕັ້ງແຕ່ລະພາກພຽງເກນ, task ດັ່ງບໍ່ສາມາດຢູ່ແລ້ວພາກດຽວກັນ.
