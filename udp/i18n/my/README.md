[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio ၏ UDP လွှာ။ [hio_net](https://docs.rs/hio_net) ၏ socket အခြေခံနှင့် [hio_trait](https://docs.rs/hio_trait) ၏ datagram driver ညှိနှိုင်းချက်ပေါ်တွင်၊ port pool bind၊ connected socket၊ 64 packet batch I/O၊ segmentation/merging offload tuning၊ နှင့် hot burst ၌ coroutine မပြောင်းဘဲ non-blocking fast path တို့ကို ပေးသည်။

Datagram stack တွင် အလျင်နှစ်ခုရှိသည်။ Async interface သည် task ကို suspend လုပ်ပြီး kernel က progress ရမှ ပြန် wake ခေါ်သည်။ `try_` series သည် system call တစ်ကြိမ်သာ ထုတ်ပြီး၊ socket အသားဖြစ်ချင်း `None` ပြန်ပေးသည်။ အတူတူ handle တစ်ခုတွင် နှစ်ခုလုံးကို ပေးထားသည်၊ reactor သည် `try_` များကို ဆက်တိုက်ထုတ်ပြီး queue ကို ခြစ်သွားအောင် လုပ်နိုင်ပြီး၊ တကယ်အသားမှ async wait ပြန်သွားသည်။

## အဓိက လက္ခဏာများ

- ဆက်တိုက် ပေါက် pool: `UdpSock::bind_pool` သည် `cnt` အရ ဆက်တိုက် ပေါက်များကို bind လုပ်သည်။ ပေါက် `P` ကို သတ်မှတ်ပါက `P, P+1, …` ဖြင့် အစဉ်လိုက် bind လုပ်မည်။ ပေါက် 0 ဖြစ်ပါက ယာယီပေါက်တစ်ခုကို အရင် bind လုပ်ပြီး၊ kernel က ရွေးချယ်ပေးသော ပေါက်ဖြင့် နောက်ပိုင်း slot များကို ဆက် bind လုပ်သည်၊ ထို့ကြောင့် pool အတွင်း ပေါက်များသည် အမြဲ ဆက်တိုက် ဖြစ်နေမည်။ ပေါက်များ ကုန်သွားခြင်း သို့မဟုတ် slot တစ်ခုမဆို မအောင်မြင်ပါက၊ bind ပြီးသော socket များအားလုံးကို synchronous ဖြင့် release လုပ်မည်၊ descriptor များ မကျန်ရှိစေမည်။
- Handle takeover နှင့် hole punching: `UdpSock::from_std` သည် bind ပြီးသော standard socket ကို တိုက်ရိုက် လက်ခံရရှိသည်၊ descriptor ကို ပြန်မဖွင့်၊ hole punching အဆင့်တွင် ခွဲဝေသော port နှင့် kernel state များ မပြောင်းပဲ ရှိသည်။ `from_unbound` သည် မသွင်းစာရင်းသေးသော handle ကို လက်ခံရရှိသည်။ `connect` သည် default peer ကို fixed လုပ်သည်၊ `into_connected` သည် အတူတူ handle ကို ဆောင်သော `ConnectedUdp` ကို ပေးသည်၊ နောက်လေးက peer address ကို မှတ်သားထားပြီး၊ နောက်ဆက် I/O တွင် address မပေးတော့ပါ။
- Single system call batch processing: `UdpSendBatch` သည် `BATCH_CAP` (64) ကို အတိုင်းအတာထားပြီး payload နှင့် destination address တို့ကို pair ဖြင့် မှတ်သားထားသည်၊ `UdpRecvBatch` သည် slot တစ်ခုချင်းအတွက် writable buffer တစ်ခုနှင့် metadata တစ်ခုကို ပြင်ဆင်ထားသည်။ နှစ်ခုလုံးသည် `UdpBatch` နှင့် `UdpBatchMut` ownership ညှိနှိုင်းချက်များကို အစဉ်လိုက် အတည်ပြုသည်၊ kernel က payload ကို ဆောင်နေစဉ် batch container ကို လုံလုံနေနေ ပြန်ပေးနိုင်သည်။ ပြန်ပေးသော count သည် kernel က လက်ခံသော packet နှုန်းဖြစ်ပြီး၊ queue အရှည်ထက် နည်းနိုင်သည်။ `drain_front` ဖြင့် ပြီးခဲ့သော prefix ကို ဖယ်လိုက်နောက်တွင် ကျန်အပိုင်းကို ဆက်ပို့နိုင်သည်၊ empty queue batch send ကို `EmptyBatch` ဖြင့် ငြင်းပယ်ပြီး driver သို့ မသွင်းပါ။
- Pooled receive slot: `UdpRecvBatch::from_net_pool` သည် kernel အတွင်း `NetBufPool` မှ `SizeClass::K2` (2KB, ethernet frame တစ်ခုနှင့် protocol header) အရွယ် block ကို ယืมယူသည်၊ stable burst ၌ pool block များကို ပြန်ရရှိသာလျှင်၊ ပြန်မဖန်တီးပါ။ Slot တစ်ခုချင်းသည် load ချသည့်အခါ zero ချသည်၊ `try_recv_batch` ထို့ကြောင့် block capacity အတက်အကျကို kernel သို့ လုံလုံနေနေ ပေးနိုင်သည်။
- Offload tuning: `set_gro` သည် receive merging ကို toggle လုပ်သည်၊ `gso_max_seg` သည် single segment မှာ မှတ်သားထားသော max payload ကို တင်ပြသည် (1 ဆိုသည်မှာ မမောက်သည်ဟု ဆိုလိုသည်)၊ `set_tos_ecn` သည် ECN bit ကို ဆောင်သော traffic class byte ကို set လုပ်သည်။ မမောက်သော platform များသည် request ကို လက်ခံပြီး မူလ behavior ကို ဆက်ထိန်းသည်၊ caller သည် platform ကို မကြည့်ရှုဘူး။
- Non-blocking drain: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` များသည် `WouldBlock` သို့မဟုတ် `EAGAIN` ဖြစ်မှသာ `None` ပြန်ပေးပြီး၊ ကျန်ရလဒ်များ (hard error များပါဝင်) သည် `Some` တွင် မှတ်သားထားသည်၊ reactor သည် hard error ကို "ဒေအကြာ data မရှိ"ဟု မယူဆပြီး retry မလုပ်ပါ။ `send_gso` နှင့် `try_send_gso` သည် segment size 0 ဖြစ်ပါက `InvalidSegSize` ဖြင့် ငြင်းပယ်ပြီး buffer ကို ပြန်ပေးသည်။ `try_send_gso` တစ်ကြိမ်တွင် `BATCH_CAP` segments ထက် မကျော်ဘဲ ကာဝယ်နိုင်သည်၊ အရှည် buffer များကို ပြန်ပေးသော byte နှုန်းအရ ဆက်ပို့သည်။

## Module ဖွဲ့စည်းပုံ

- `src/lib.rs`: module declaration နှင့် crate root flat re-export။
- `src/error.rs`: `UdpError` ၏ failure branch များ `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`၊ နှင့် `std::io::Error` သို့ conversion။
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` နှင့် batch ownership အတည်ပြုချက် နှစ်ခု။
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, close guard နှင့် I/O အားလုံး။
- `examples/udp_batch.rs`: 64 packet batch send, batch drain နှင့် segmented send ၏ တစ်ပြည့်အဝ demo။

## အသုံးပြု ဥပမာများ

အောက်တွင် တစ်ပြည့်အဝ တပ်ဆင်နိုင်သော ဥပမာသည် `examples/udp_batch.rs` ကို ဆက်သွယ်သည်။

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

## Design Background

Multi-path aggregation ၏ throughput သည် အရာနှစ်ခုပေါ်တွင် မူတည်သည်။ wake တစ်ကြိမ်တွင် datagram ဘယ်လောက်သွယ်နိုင်သလဲ၊ system call တစ်ကြိမ်တွင် ဘယ်လောက် submit နိုင်သလဲ။ packet တစ်ခုချင်း async I/O သည် hot burst ၌ packet တစ်ခုတိုင်းအတွက် state machine wake တစ်ကြိမ် ပေးသည်။ Batch interface သည် datagram 64 ခုကို system call တစ်ကြိမ်တွင် ဖိစီးသည်။ Hardware segmentation (Linux GSO, Windows USO, macOS `sendmsg_x`) နှင့် receive merging (GRO/URO/`recvmsg_x`) နှင့်ပေါင်းတွင် wake တစ်ကြိမ်သို့ ခြောက်သွင်းသော byte နှုန်း အဆနည်းနည်း ပိုကြီးလာသည်။

Batch container များကို fixed cap ဖြင့် design လုပ်ထားသည်။ `BATCH_CAP` သည် compile-time constant ဖြစ်ပြီး၊ container နှစ်ခုလုံး၏ table length များသည် ၎င်းထက် မကျော်ဘူး၊ burst size သည် နေရာတစ်ခုတည်းတွင် ကာလေးခံသည်။ Send batch သည် payload နှင့် destination address များကို parallel table နှစ်ခုတွင် ထားသည်၊ index ဖြင့် address ကို ယူသည်၊ structure တွင် ချင်းမခုန်ပါ။ Receive batch သည် slot တစ်ခုချင်းအတွက် metadata တစ်ခုကို ပေးသည်၊ source address, payload length, offload segment length နှင့် ECN bit တို့ကို တစ်ကြိမ်တွင် ပြန်လှည့်ပေးသည်။

Receive slot များသည် kernel အတွင်း pool ၏ 2KB အရွယ်မှ တိုက်ရိုက် လာသည်။ 1500 byte MTU နှင့် protocol header များသည် block တစ်ခုတည်းတွင် ထိမိပြီး၊ pool block များသည် burst အကြားတွင် ပြန်ရရှိခွင့်၊ steady state ၌ receive သည် heap allocation မဖြစ်ပါ။ Slot များသည် load ချသည့်အခါ zero ချသဖြင့်၊ block capacity အားလုံးသည် initialized byte များဖြစ်ပြီး၊ non-blocking batch receive သည် raw slice ကို kernel သို့ ပေးနိုင်ပြီး uninitialized read မဖြစ်ပါ။

Non-blocking နှင့် async သည် အတူတူ batch handle များကို တစ်စုံတစ်ရာ အသုံးပြုသည်၊ ကွာခြားချက်မှာ semantics မျှသာ။ `try_` series သည် " `WouldBlock`/`EAGAIN` ဖြစ်မှသာ `None`" ကို တိတိကျကျ လိုက်နာသည်၊ reactor သည် real error တွေကို တွေ့ပါက retry ဟု မထင်ပါ။ Async interface သည် suspend နှင့် wake ကို ဆက်တက် တာဝန်ယူသည်။ Caller သည် ဦး drain လုပ်ပြီးမှ wait လုပ်နိုင်သည်၊ wake count ကို burst count နှင့် တစ်ဆင့်တန်း ပြောင်းနိုင်သည်။

handle သည် linear ဖြစ်သည်။ `bind`၊ `bind_with_cfg`၊ `bind_pool`၊ `from_std`၊ `from_unbound` သည် unique owner တစ်ဦးတည်းကို ပေးအပ်မည်၊ `close` နှင့် `into_connected` သည် by-value ဖြင့် ယူမည်။ destructor သည် `sock_drop` မှတစ်ဆင့် ခေါ်ဆိုသူ thread တွင် allocation မရှိဘဲ synchronous ဖြင့် release လုပ်မည်၊ explicit `close().await` လုပ်မှသာ driver ကို async close ဆဲလျှင် မျှော်လင့်ပြီး error ပြန်ပေးမည်၊ နှစ်လမ်းစလုံးတွင် descriptor မleak ဖြစ်ပါ။
