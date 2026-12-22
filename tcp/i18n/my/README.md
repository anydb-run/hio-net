[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio ၏ TCP အလွှာဖြစ်သည်။ ၎င်းသည် [hio_net](https://docs.rs/hio_net) ၏ socket အခြေခံပ平台上 linear socket builder၊ listener၊ ချိတ်ဆက်ပြီးသား stream များနှင့် ခွဲထားသော half များကို ပံ့ပိုးပေးပြီး bind၊ connect၊ receive နှင့် send လုပ်ငန်းများကို core တစ်ခုတည်း၏ event loop အတွင်း စုစည်းထားသည်။

Interface ကို ownership ကို အခြေခံ၍ ဒီဇိုင်းရေးထားသည်။ Configuration method များသည် builder ကို consume လုပ်ပြီး ပြန်ပေးကာ `bind`၊ `listen`၊ `connect` တို့သည် handle ကို value အဖြစ် လွှဲပြောင်းယူသည်။ ခွဲထုတ်လိုက်သော half နှစ်ခုက descriptor တစ်ခုတည်းကို မျှဝေအသုံးပြုပြီး နောက်ဆုံး half ဖျက်ဆီးခံရသည့်အခါ connection ကို ပိတ်သည်။ ထို့ကြောင့် socket တစ်ခုတည်းကို နှစ်ကြိမ် register လုပ်မိမှု မရှိပဲ half များအကြားတွင်လည်း atomic counting သို့မဟုတ် lock မလိုအပ်ပါ။

ပိတ်ခြင်းတွင် လမ်းကြောင်းနှစ်ခုရှိသည် - တိုက်ရိုက် `close().await` သည် driver ပြီးဆုံးရန် စောင့်ပြီး ပိတ်ခြင်း error ကို ပြန်လည်ပေးသည်၊ destructor သည် `sock_drop` မှတစ်ဆင့် main thread တွင် allocation သုညဖြင့် handle ကို တစ်ပြိုင်နက် release လုပ်ပြီး event loop ကို block မဖြစ်စေ။

## အဓိက အင်္ဂါရပ်များ

- Hole-punching reuse binding - `TcpSock` သည် `set_reuse_addr`၊ `set_reuse_port` ဖြင့် reuse options များကို သတ်မှတ်သည်၊ `bind` သည် local address ကို ဖွင့်၍ bind လုပ်သည်၊ `connect` သည် bind ထားပြီးသော handle ပေါ်တွင် တိုက်ရိုက် connect လုပ်သည်၊ local port သည် connect ခင်/နောက်တွင် မပြောင်းလဲ။ bind မလုပ်ထားလျှင် `connect` သည် candidate address များအလိုက် handle အသစ်များကို တစ်ခုချင်း ဖွင့်သည်၊ မအောင်မြင်ပါက ထို handle ကို ပထမဦးစွာ တစ်ပြိုင်နက် release လုပ်မှ နောက်တစ်ခုကို ကြိုးစားသည်၊ `connect_with` သည် payload ပထမအကြိမ်ကို handshake နှင့်အတူ ပို့ပြီး failure paths အားလုံးတွင် buffer ကို ပြန်လည်ပေးသည်။
- Listening mode နှစ်ခု − `TcpListener::bind_reused` သည် address နှင့် port reuse ကို တစ်ပြိုင်နက် ဖွင့်ပေးသဖြင့် core အများအပြားက address တစ်ခုတည်းကို bind လုပ်နိုင်ပြီး kernel က connection အသစ်များကို ၎င်းတို့၏ queue များသို့ ခွဲဝေပေးသည်။ `TcpListener::bind` ကမူ address reuse ကိုသာ ဖွင့်ပေးသဖြင့် restart လုပ်ထားသော server များက မူရင်း port ကို တိုက်ရိုက် ပြန်လည်ရယူနိုင်သည်။ `accept_unbound` သည် register မလုပ်ရသေးသော handle ကို ပြန်ပေးပြီး `accept` က လက်ရှိ core တွင် လွှဲယူသည်။ `serve` သည် နေရာတကယ် အစဉ်လိုက် လုပ်ဆောင်ပြီး `serve_concurrent` က connection တစ်ခုချင်းစီအတွက် လက်ရှိ core ၏ task တစ်ခုစီကို ဖန်တီးသည်။ `mesh` feature ကို ဖွင့်ထားပြီးနောက် `serve_dispatch` သည် bind မလုပ်ရသေးသော handle ကို `SockCorePort` သို့ လွှဲပေးပြီး placement policy က ဝန်အနည်းဆုံး worker core သို့ ပို့ဆောင်သည်။
- Compact stream နှင့် managed receive − `TcpStream` သည် idle အခြေအနေတွင် kernel buffer ကို မကိုင်ဆောင်ထားဘဲ handle၊ shared driver နှင့် pool owner၊ optional receive window တစ်ခုတို့ကို 128 byte ထက်နည်းသော state အတွင်း ထည့်သွင်းထားသည်။ `recv_managed` သည် driver pool မှ block တစ်ခုကို ငှားယူပြီး `AsyncReadManaged::fill_buf` နှင့် `consume` တို့က ထို block ပေါ်တွင် တိုက်ရိုက် ဖတ်ရှုကာ window ရှင်းသွားသည်နှင့် block ကို ချက်ချင်း ပြန်ပေးသည်။
- လိုအပ်သည့်အခါ zero-copy write - `AsyncWriteRent::write` သည် အမြဲ normal send path ကို သွားသည်၊ `write_zc` သည် တိုက်ရိုက် zero-copy ကို ရွေးချယ်ပြီး payload သည် `SEND_ZC_THRESHOLD` (4096 byte) သို့ ရောက်ပါက driver ၏ zero-copy send သို့ လွှဲပြောင်းသည်၊ သေးငယ်သော payload များသည် kernel ထဲသို့ ပုံချိုးစာရင်း ဆက်လက်ထားပြီး၊ သေးငယ်သော frame များအတွက် registration နှင့် completion callback overhead ကို ရှောင်ရှားသည်။
- Atomic မလိုအပ်သော half နှစ်ခု full-duplex − `split` သည် `ReadHalf` နှင့် `WriteHalf` ကို ချေးငှားပေးရာတွင် memory allocate လုပ်ခြင်း သို့မဟုတ် reference count တိုးခြင်း မပြုဘဲ `into_split` က shared guard ကို တစ်ခုချင်းစီ ကိုင်ဆောင်ထားသော ownership half နှစ်ခုကို လွှဲပေးသဖြင့် read နှင့် write ကို တစ်ပြိုင်နက် လုပ်ဆောင်နိုင်ပြီး နောက်ဆုံး half ဖျက်ဆီးခံရသည့်အခါ handle ပိတ်သွားသည်။ `OwnedReadHalf::reunite` သည် stream တစ်ခုတည်း၏ half နှစ်ခုကို `TcpStream` အဖြစ် ပြန်ပေါင်းစပ်ပြီး မစားသုံးရသေးသော receive window ကိုလည်း အတူယူဆောင်လာသည်။ Stream ကွဲပြားသည့် half များကို တွဲစပ်ပါက half နှစ်ခုလုံး ပါဝင်သည့် `ReuniteError` ကို ပြန်ပေးသည်။

## Feature Gate များ

| Feature     | အခြေအနေ   | လုပ်ဆောင်ချက်                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| ပုံသေ build | Feature မပါ | Local bind၊ connect၊ listen၊ split နှင့် send/receive လုပ်နိုင်ပြီး [hio_mesh](https://docs.rs/hio_mesh) ကို မမှီခို                          |
| `mesh`   | ပုံသေမဟုတ် | `TcpListener::serve_dispatch` နှင့် `TcpError::Mesh` ကို ထည့်သွင်းပြီး [hio_mesh](https://docs.rs/hio_mesh) dependency ကို ယူဆောင်လာသည် |

## မော်ဂျူး ဖွဲ့စည်းပုံ

- `src/lib.rs`：မော်ဂျူး ကြေညာချက်များနှင့် crate root re-export များ။
- `src/error.rs`：`TcpError` ၏ ချို့ယွင်းချက် variant များဖြစ်သည့် `Net`၊ `Io`၊ `Closed`၊ `ManagedPending` နှင့် `Mesh` အပြင် `std::io::Error` သို့ ပြောင်းလဲခြင်း။
- `src/sock.rs`：`TcpSock` builder နှင့် bind၊ connect လုပ်ငန်းစဉ်များ။
- `src/listener.rs`：`TcpListener`၊ `DEFAULT_BACKLOG` နှင့် connection လက်ခံသည့် loop သုံးမျိုး။
- `src/stream.rs`：`TcpStream`၊ `SEND_ZC_THRESHOLD`၊ managed receive window နှင့် adaptive send။
- `src/split.rs`：`ReadHalf`၊ `WriteHalf`၊ `OwnedReadHalf`၊ `OwnedWriteHalf`၊ internal shared guard နှင့် `ReuniteError`။
- `examples/tcp_echo.rs`：Reuse listening၊ hole-punching binding၊ half ခွဲ၍ echo လုပ်ခြင်းနှင့် managed reading တို့၏ ပြည့်စုံသော သရုပ်ပြမှု။

## အသုံးပြုမှုဥပမာ

အောက်ပါ အပြည့်အစုံ run နိုင်သော ဥပမာသည် `examples/tcp_echo.rs` နှင့် ကိုက်ညီသည်။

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

## ဒီဇိုင်း နောက်ခံ

Descriptor ကို တစ်ကြိမ်သာ register လုပ်နိုင်ပြီး ဤကန့်သတ်ချက်က interface ၏ ပုံစံကို ဆုံးဖြတ်သည်။ `TcpSock` ၏ `bind` သည် မိမိကိုယ်ကို consume လုပ်ပြီး ပြန်ပေးသဖြင့် bind လုပ်ပြီးသား တန်ဖိုးကို ထပ် bind လုပ်ပါက `InvalidInput` ရရှိသည်။ `listen` နှင့် `connect` က handle ကို value အဖြစ် လွှဲယူသောကြောင့် ခေါ်ဆိုသူသည် လွှဲပြောင်းပြီးနောက် ဆက်လက် အသုံးပြု၍ မရပေ။ Hole-punching အတွက် လိုအပ်သည့် အဆင့်သုံးဆင့်ကို reuse option များ သတ်မှတ်ခြင်း၊ local address bind လုပ်ခြင်းနှင့် peer သို့ connect လုပ်ခြင်းဟု အတည်ပြုထားသည်။

Listener များက address တစ်ခုတည်းကို bind လုပ်သည့်အခါ kernel က connection အသစ်များကို queue ကွဲပြားစေ ခွဲဝေပေးသောကြောင့် core အကြား ဝန်ခွဲဝေခြင်းအတွက် data ကို တစ်ကြိမ်မျှ ရွှေ့ပြောင်းရန် မလိုအပ်ပါ။ `accept_unbound` သည် register မလုပ်ရသေးသော handle ကို ပြန်ပေးသောကြောင့် placement policy က core တစ်ခုခု မလွှဲယူမီ target address ကို မြင်နိုင်သည်။ `serve_dispatch` က handle ကို worker core သို့ တိုက်ရိုက် လွှဲပေးသဖြင့် လက်ခံ core တွင် ဦးစွာ register လုပ်ပြီးမှ migrate လုပ်ရသည့် လည်ပတ်မှုကို လွတ်မြောက်စေသည်။

Stream သည် kernel buffer များကို တကယ်လိုအပ်သည့်အချိန်ထိ ငြိမ်းချမ်းစေသည်။ Managed receive သည် pool block ဖြင့် ဖတ်ခြင်းတစ်ကြိမ်ကို ယူဆောင်ပြီး၊ window ကို သုံးဆုံးသည်နှင့်အမျှ ပြန်လည်ပေးသည်၊ idle connection များသည် block မကိုမသုံး၊ normal read သည် caller ၏ buffer ကို ဆက်လက်သုံးသည်။ Zero-copy send သည် memory ကို register လုပ်ပြီး completion ကို စောင့်ရသည်၊ fixed overhead သည် သေးငယ်သော payload များပေါ်တွင် ကျသဖြင့် မတန်တော်၊ ထို့ကြောင့် `write_zc` သည် `SEND_ZC_THRESHOLD` အလိုက် zero-copy နှင့် copy ကို ဘက်တွဲဖြတ်သည်၊ `AsyncWriteRent::write` သည် ထိုဖြတ်လှမ်းမှုတွင် မပါဝင်ဘဲ အမြဲ normal send ကို သွားသည်။

ခွဲခြားခြင်းသည် single core အတွင်းတွင်သာ ဖြစ်ပေါ်သည်။ Borrowed half သည် reference count ကို မထိန်း၊ ownership half သည် `Rc` ဖြင့် guard တစ်ခုကို မျှဝေပြီး၊ နောက်ဆုံး half ကို destroy မှ တစ်ပြိုင်နက် release လုပ်သည်။ Read, write ဘက်များသည် သီးသန့်ပင် ဖြစ်သော်လည်း readiness layer တွင် ဘက်တစ်ခုလျှင် waiter တစ်ဦးသာ ထားရှိသည်၊ task နှစ်ခုသည် ဘက်တစ်ခုတည်းအတွက် တစ်ပြိုင်နက် မစောင့်နိုင်။ Guard သည် `sock_drop` မှတစ်ဆင့် calling thread တွင် handle ကို တစ်ပြိုင်နက် release လုပ်ပြီး၊ task မassign၊ executor ကို မမှီခို၊ leak မဖြစ်စေ။
