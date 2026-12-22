[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio ၏ Unix domain socket layer။ ၎င်းသည် [hio_trait](https://docs.rs/hio_trait) ၏ `UdsDriver` path interface အပေါ်တွင် connected stream၊ listener နှင့် read/write halves များကို provide လုပ်ပေးပြီး၊ local IPC၊ SSH Agent စသည့် တစ် machine တစ်လုံးအတွင်း communication များကို single-core event loop တွင်းသို့ ယူဆောင်သွင်းပေးသည်။

interface သည် `Path` ကိုသာ recognize လုပ်ပြီး၊ descriptor type၊ address structure သို့မဟုတ် platform constant များကို expose မလုပ်ပါ။ အောက်ခြေ capability များအားလုံးကို driver ထံသို့ delegate လုပ်ထားပြီး၊ crate တွင် platform-conditional compilation တစ်ကြောင်းမျှမရှိသလို TCP၊ UDP၊ DNS၊ file သို့မဟုတ် sync package များကို dependency မရှိပါ။

handle များကို ownership မှတဆင့် manage လုပ်သည်။ `connect`၊ `accept` နှင့် `accept_unbound` များသည် registered ဖြစ်နေသော သို့မဟုတ် registered မဖြစ်သေးသော handle များကို ပေးအပ်ပြီး၊ `close().await` သည် driver က close လုပ်ပြီးသည်အထိ wait လုပ်ကာ error ကို return ပေးသည်။ drop အခါတွင် `sock_drop` မှတစ်ဆင့် calling thread တွင် zero-allocation ဖြင့် synchronously release လုပ်ပေးသည်။ split ချထားသော halves နှစ်ခုသည် guard တစ်ခုတည်းကို share လုပ်ထားပြီး၊ last half drop ရသည့်အခါမှ connection ကို close လုပ်သဖြင့် atomic counter သို့မဟုတ် lock မလိုအပ်ပါ။

## Core Features

- Path binding နှင့် stale path များ - `UnixListener::bind` နှင့် `bind_with_backlog` များသည် path ကို `UdsDriver::uds_bind` ထံသို့သာ hand over လုပ်ပေးသည်။ stale entry များကို reclaim လုပ်နိုင်မလားဆိုသည်ကို driver က determine လုပ်ပြီး၊ ဤ package သည် file များကို blindly delete မလုပ်ပါ၊ ထို့ကြောင့် actively listening နေသော socket သို့မဟုတ် unrelated file များကို overwrite မလုပ်ပါ။
- accept loop နှစ်မျိုး - `accept_unbound` သည် registered မဖြစ်သေးသော handle ကို return လုပ်ပေးပြီး၊ caller သည် this core တွင် take over လုပ်မလည်း၊ placement policy ထံသို့ပေးအပ်မလည်း ရသည်။ `accept` သည် this core တွင် take over လုပ်ပေးသည်။ `serve` သည် connection များကို in-place တွင် serially process လုပ်ပေးသည်။ `serve_concurrent` သည် connection တစ်ခုစီအတွက် this core တွင် task တစ်ခု spawn လုပ်ပေးပြီး၊ slow handler များသည် accept loop ကို block မလုပ်ပါ။
- borrow နှင့် ownership split - `split` သည် `ReadHalf` နှင့် `WriteHalf` များကို borrow လုပ်ပေးပြီး၊ allocation မရှိ၊ reference count မရှိ။ `into_split` သည် shared guard ကိုစီအလိုက် hold လုပ်ထားသော owned halves နှစ်ခုကို ပေးအပ်ပြီး၊ read နှင့် write များကို tasks နှစ်ခုတွင် simultaneously လုပ်ဆောင်နိုင်သည်။ handle သည် last half drop ရသည့်အခါ close လုပ်သည်။ `OwnedReadHalf::reunite` သည် same stream ၏ halves နှစ်ခုကို `UnixStream` သို့ပြန်စုပေးပြီး၊ cross-stream pairing အခါတွင် halves နှစ်ခုပါသော `ReuniteError` ကို return လုပ်ပေးသည်။
- optional handle passing - driver က `UdsHandlePassDriver` ကို implement လုပ်ထားပါက၊ `send_with_handle` နှင့် `recv_with_handle` များသည် message တစ်ခုတည်းတွင် native descriptor များကို atomically send/recv လုပ်ပေးပြီး၊ opened file သို့မဟုတ် socket များကို same-machine process များထံ hand over လုပ်ရန်အတွက် အသုံးပြုသည်။

## Module Structure

- `src/lib.rs` - module declaration များ နှင့် crate root re-export များ။
- `src/error.rs` - `UdsError` ၏ failure branches များဖြစ်သော `Net`၊ `Io`၊ `Closed` နှင့် `std::io::Error` သို့ conversion။
- `src/stream.rs` - `UnixStream`၊ connection နှင့် take-over၊ close၊ handle passing နှင့် drop အခါတွင် handle ကို synchronously release လုပ်ခြင်း။
- `src/listener.rs` - `UnixListener`၊ `DEFAULT_BACKLOG` နှင့် accept loop နှစ်မျိုး။
- `src/split.rs` - `ReadHalf`၊ `WriteHalf`၊ `OwnedReadHalf`၊ `OwnedWriteHalf`၊ internal shared guard နှင့် `ReuniteError`။
- `examples/uds_agent.rs` - length-prefixed frame များဖြင့် simulated SSH Agent request-response demo။

## Usage Example

အောက်ပါ complete runnable example သည် `examples/uds_agent.rs` နှင့် correspondence ရပြီး၊ deterministic in-memory backend တွင် run လုပ်ကာ၊ platform များအားလုံးတွင် consistent behavior ဖြစ်သည် -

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

## Design Background

local stream များသည် network address မရှိဘဲ path တစ်ခုတည်းသာရှိသည်။ address ကို `Path` တစ်ခုတည်းသို့ unify လုပ်ပြီးနောက်၊ caller များသည် descriptor type၊ `sockaddr_un` encoding သို့မဟုတ် platform constant များကို သိစေလိုအပ်ခြင်းမရှိတော့ပါ။ binding၊ listening၊ accepting နှင့် connecting များအားလုံးကို `UdsDriver` ၏ပေါ်တွင် ထားရှိသဖြင့် crate တွင် platform-conditional compilation မရှိပါ။

stale path ၏ semantics ကို driver ထံသို့ delegate လုပ်ထားသည်မှာ driver သာသည့် platform ၏ binding failure reason များကို သိရှိလျှောရသောကြောင့်ဖြစ်သည်။ macOS နှင့် Linux တွင် probe connection တစ်ကြိမ်ဖြင့် "no one listening" နှင့် "file still in use" ကို distinguish လုပ်နိုင်ပြီး၊ Windows ၏ `AF_UNIX` rules သည် ကွဲပြားသည်။ `hio_uds` သည် own က `remove_file` လုပ်ပါက actively listening နေသော path သို့မဟုတ် unrelated file ကို delete လုပ်နိုင်ပါသည်။

closing သည် linear ဖြစ်သည်။ explicit `close().await` သည် driver က complete လုပ်ပြီးသည်အထိ wait လုပ်ကာ error ကို return ပေးပြီး၊ drop အခါတွင် `sock_drop` မှတစ်ဆင့် calling thread တွင် zero-allocation ဖြင့် synchronously handle ကို release လုပ်ပေးသည်၊ executor ကို dependency မရှိဘဲ၊ paths နှစ်ခုလုံးတွင် descriptor များ leak မဖြစ်ပါ။ split သည် single-core တွင်းတွင်သာ ဖြစ်ပေါ်သည် - borrowed halves များသည် merely shared references နှစ်ခုသာဖြစ်ပြီး၊ owned halves များသည် `Rc` ဖြင့် guard တစ်ခုကို share လုပ်ထားကာ၊ last half drop ရသည့်အခါတွင် synchronously release လုပ်ပေးသည်။ read နှင့် write direction များသည် independently function လုပ်ပြီး၊ readiness layer တွင် direction တစ်ခုစီတွင် waiter တစ်ဦးတည်းသာ retain လုပ်ထားသဖြင့် tasks နှစ်ခုသည် same direction တွင် simultaneously wait လုပ်၍မရပါ။
