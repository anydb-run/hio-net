[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

ស្រទាប់ Unix domain socket របស់ hio។ វាផ្តល់ stream ដែលបានភ្ជាប់, listener និងពាក់កណ្តាលអាន/សរសេរ នៅលើក្បាលផ្លូវ `UdsDriver` នៃ [hio_trait](https://docs.rs/hio_trait) ដើម្បីរៀបចំការប្តូរជំនួសទិន្នន័យក្នុងម៉ាស៊ីនតែមួយដូចជា IPC ក្នុងម៉ាស៊ីន និង SSH Agent ចូលក្នុង event loop មួយ core។

Interface ត្រឹមតែពឹងលើ `Path` មិនបង្ហាញ typeof descriptor រចនាសម្ព័ន្ធ address ឬ const កម្រិតផ្សារភ្ជាប់ទេ; សមត្ថភាពស្នូលទាំងអស់ត្រូវបានប្រគល់ទៅ driver ក្នុង crate មិនមានកម្មវិធីលក្ខណៈវិជ្ជមាន platform ទេ មិនពឹង TCP, UDP, DNS, ឯកសារ ឬ package ទំនាក់ទំនងទេ។

គ្រប់គ្រង handle តាមភាពជាម្ចាស់៖ `connect`, `accept` និង `accept_unbound` ប្រគល់ handle ដែលបានចុះឈ្មោះ ឬមិនទាន់ចុះឈ្មោះចេញទៅវិញ ចំណែក `close().await` រង់ចាំឱ្យ driver បញ្ចប់ការបិទ ហើយប្រគល់កំហុសត្រឡប់មកវិញ។ ពេល drop វានឹងបញ្ចេញ handle ដោយសមកាលកម្មតាមរយៈ `sock_drop` នៅលើ thread ដែលហៅ ដោយគ្មាន allocation។ ផ្នែកពាក់កណ្ដាលទាំងពីរដែលបានបំបែកចេញ ចែករំលែក guard តែមួយ ហើយការភ្ជាប់ត្រូវបានបិទតែពេលផ្នែកពាក់កណ្ដាលចុងក្រោយត្រូវបាន drop ប៉ុណ្ណោះ ដូច្នេះមិនចាំបាច់ប្រើការរាប់អាតូមិក ឬសោទេ។

## លក្ខណៈសំខាន់

- Path binding និង stale path: `UnixListener::bind` និង `bind_with_backlog` ត្រឹមតែប្រគល់ path ទៅ `UdsDriver::uds_bind`។ ថា stale entry អាច recycle បានទេ driver ជាអ្នកសម្រេច កញ្ចប់នេះមិនដែល delete ឯកសារដោយរើរលើទេ ដូច្នេះមិន overwrite socket ដែលកំពុង listen ឬឯកសារដែលមិនពាក់ព័ន្ធទេ។
- Accept loop ពីរប្រភេទ: `accept_unbound` ត្រឡប់ handle ដែលមិនទាន់ register អ្នកហៅអាច take over នៅ core បច្ចុប្បន្ន ឬប្រគល់ទៅ placement strategy ជាមុន; `accept` take over នៅ core បច្ចុប្បន្ន; `serve` handle connection ជា serial នៅកន្លែងដដែល; `serve_concurrent` spawn ការងារមួយ core សម្រាប់ connection មួយម្តង handler យឺតមិន block accept loop។
- ការ split រវាង borrow និង ownership: `split` borrow `ReadHalf` និង `WriteHalf` មិន allocate មិនបង្កើន reference count; `into_split` ប្រគល់ពាក់កណ្តាល ownership ពីរដែលនីមួយៗមាន shared guard ការអាន និងសរសេរអាចធ្វើទៅប្រកបគ្នានៅការងារពីរ handle បិទពេលពាក់កណ្តាលចុងក្រោយ drop។ `OwnedReadHalf::reunite` ក្រឡេកពាក់កណ្តាលទាំងពីរនៃ stream ដដែលត្រឡប់ទៅ `UnixStream` pairing រវាង stream ខ្លះក្រឡាត្រឡប់ `ReuniteError` ដែលមានពាក់កណ្តាលទាំងពីរ។
- Handle passing ជា option: ពេល driver បាន implement `UdsHandlePassDriver` ហើយ `send_with_handle` និង `recv_with_handle` ផ្ញើ/ទទួល native descriptor ជា atomic នៅក្នុង message មួយ សម្រាប់ប្រគល់ ឯកសារ ឬ socket ដែលបាន open ទៅកាន់ process ក្នុងម៉ាស៊ីនដដែល។

## រចនាសម្ព័ន្ធ module

- `src/lib.rs`: ការប្រកាស module និង re-export នៅរក្សា root របស់ crate។
- `src/error.rs`: ប្រភេទ failure របស់ `UdsError` ដូចជា `Net`, `Io`, `Closed` និងការ convert ទៅ `std::io::Error`។
- `src/stream.rs`៖ `UnixStream`, ការភ្ជាប់ និងការទទួលយកការគ្រប់គ្រង, ការបិទ, ការផ្ទេរ handle និងការបញ្ចេញ handle ដោយសមកាលកម្មពេល drop។
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` និង accept loop ពីរប្រភេទ។
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, shared guard ក្នុង និង `ReuniteError`។
- `examples/uds_agent.rs`: ការបង្ហាញ request-response mock SSH Agent ជា frame ដែលមាន length prefix។

## ឧទាហរណ៍ប្រើប្រាស់

ឧទាហរណ៍ពេញលេញដែលអាច run បានខាងក្រោមត្រូវគ្នានឹង `examples/uds_agent.rs` ដំណើរការលើ memory backend ដែល deterministic លក្ខណៈដំណើរការដូចគ្នានៅគ្រប់ platform:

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

## ផ្នែក design

ផ្លូវក្នុងម៉ាស៊ីនមិនមាន network address មានតែ path មួយ។ ពេល standardize address ទៅជា `Path` អ្នកហៅមិនចាំបាច់ដឹង typeof descriptor ការ encode `sockaddr_un` ឬ const កម្រិតផ្សារភ្ជាប់ទេ; bind, listen, accept និង connect ទាំងអស់ធ្វើលើ `UdsDriver` ដូច្នេះក្នុង crate មិនមានកម្មវិធីលក្ខណៈវិជ្ជមាន platform។

Semantics របស់ stale path ត្រូវបានប្រគល់ទៅ driver ព្រោះមានតែ driver ដឹងមូលហេតុ bind fail នៅ platform បច្ចុប្បន្ន។ macOS និង Linux អាច probe connection ម្តងដើម្បីអង្កេញ "គ្មាននរណា listen" ពី "ឯកសារកំពុងប្រើ" ចំណែក rules របស់ `AF_UNIX` នៅ Windows ខុសៗគ្នា; បើ `hio_uds` ធ្វើ `remove_file` ខ្លួនឯង វាអាចនឹង delete path ដែលកំពុង listen ឬឯកសារដែលមិនពាក់ព័ន្ធដាច់។

ការបិទមានលក្ខណៈជាលំដាប់លំដោយ។ ការហៅ `close().await` ជាក់លាក់រង់ចាំឱ្យ driver បញ្ចប់ ហើយប្រគល់កំហុសត្រឡប់មកវិញ ចំណែកពេល drop វានឹងបញ្ចេញ handle ដោយសមកាលកម្មតាមរយៈ `sock_drop` នៅលើ thread ដែលហៅ ដោយគ្មាន allocation និងមិនអាស្រ័យលើ executor ដែលផ្លូវទាំងពីរនេះសុទ្ធតែមិនបង្កឱ្យ descriptor លេចធ្លាយឡើយ។ ការបំបែកកើតឡើងតែក្នុង core តែមួយ៖ ផ្នែកពាក់កណ្ដាលដែលខ្ចី គឺជាសេចក្ដីយោងរួមពីរប៉ុណ្ណោះ ចំណែកផ្នែកពាក់កណ្ដាលដែលមានភាពជាម្ចាស់ ប្រើ `Rc` ដើម្បីចែករំលែក guard តែមួយ ហើយបញ្ចេញវាដោយសមកាលកម្មពេលផ្នែកពាក់កណ្ដាលចុងក្រោយត្រូវបាន drop។ ទិសអាន និងសរសេរ មានភាពឯករាជ្យដោយឡែកពីគ្នា ប៉ុន្តែស្រទាប់ readiness រក្សាទុកអ្នករង់ចាំតែមួយសម្រាប់ទិសនីមួយៗ ហើយភារកិច្ចពីរមិនអាចរង់ចាំលើទិសដូចគ្នាក្នុងពេលតែមួយបានទេ។
