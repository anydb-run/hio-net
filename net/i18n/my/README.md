# hio_net

hio network stack ၏ shared foundation ဖြစ်သည်။ transport backend များတွင် မျှဝေအသုံးပြုသော အပိုင်းများကို layer တစ်ခုတည်းအောက်တွင် စုစည်းထားသည် - address literal များကို in-place parse လုပ်ခြင်း၊ core တစ်ခုလျှင် လိုအပ်မှသာ create လုပ်သော buffer pool များ၊ socket option builder၊ နှင့် core မည်သည့်ခုမှမသိမ်းယူသေးသော linear socket handle များ။

API သည် core တစ်ခုတည်းသော event loop ပတ်၍ သွင်္ကျိထားသည်။ `NetCore<D>` သည် driver တစ်ခုနှင့် buffer pool တစ်ခုကို ချိတ်ဆက်ထားပြီး၊ `Unbound<D>` သည် မိတ်ဆက်ပြီးသော် registration မပြုလုပ်သေးသော socket ကို ကိုယ်စားပြုကာ၊ `ToSockAddr` သည် numeric address များကိုသာ parsing လုပ်ပြီး domain မှာရန် မလုပ်ပါ။

## Performance Benchmark

${ ./bench.md }

## အဓိက အရည်အချင်း

- သုတ်မကန် address parsing - `ToSockAddr` ၏ `to_sock_addr` နှင့် `first_sock_addr` သည် text ကို in-place ဖြင့် `SocketAddr` အဖြစ် parse လုပ်ပြီး domain မှာရန် မလုပ်ပါ။ `SingleAddrIter` သည် ရလဒ်ကို stack ပေါ်ရှိ `Option<SocketAddr>` တွင် သိမ်းဆည်းထားပြီး၊ `size_hint`၊ `count` နှင့် `ExactSizeIterator::len` များသည် ဤ field တစ်ခုတည်းမှ ဆက်ဆံသည်။ `str`၊ `String`၊ `SocketAddr`၊ `SocketAddrV4`၊ `SocketAddrV6`၊ `(IpAddr, u16)`၊ `(Ipv4Addr, u16)`၊ `(Ipv6Addr, u16)`၊ `([u8; 4], u16)`၊ `([u8; 16], u16)`၊ `(&str, u16)`၊ `(String, u16)`၊ `[SocketAddr; N]` နှင့် `&T` တွင် implement ပြီးပါသည်။ text မှားယွင်းပါက `NetError::InvalidAddr` ပြန်အမ်းပြီး၊ မစ်ဆင်း မရှိပါက `NetError::EmptyAddr` ပြန်အမ်းသည်။
- Lazy buffer pool - `NetBufPool<D>` သည် `OnceCell` နှစ်ခုဖြင့် driver managed pool နှင့် local arena pool ကို အသီးသီး သိမ်းဆည်းထားသည်။ `NetBufPool::new` နှင့် `NetCore::new` သည် အခန်းလေးကွာသာ ဖွင့်တင်ပြီး buffer မှ allocation မလုပ်ပါ။ `driver_pool` သည် ပထမဆုံး invocation တွင်သာ `NetDriver::buf_pool_new` မှ ချိတ်ဆက်ပြီး၊ မအောင်မြင်ပါက cache မသိမ်းဘဲ ถောက် invocation တွင် ထောက်ကြိုးရှာသည်။ `local_pool` သည် ပထမဆုံး invocation တွင်သာ `BufPool::with_cfg` ဖြင့် pool ကို ဖွင့်တင်သည်။ `alloc(size)` သည် `size` ကို ဖြစ်နိုင်အောင် အသေးဆုံး `SizeClass` ကို မြှောက်ပြီး၊ `alloc_class(class)` သည် ချိတ်ဆက်ထားသော size class ကို တိုက်ရိုက်ယူသည်။
- 1 Hz reclaim hook - local pool ကို create လုပ်သည့်အခါ `hio_exec::CoreContext` တွင် နောက်ဝင်ရောက်ပြီးဖြစ်ပါက `hio_exec::try_register_reclaim` မှတဆင့် `ReclaimHook` အဖြစ် register လုပ်စေပြီး၊ executor ၏ per-second reclaim tick သည် `on_reclaim` ကို call လုပ်ကာ idle arena ကို release လုပ်သည်။ `is_reclaim_registered` သည် registration outcome ကို report လုပ်သည်။ context တွင် မဝင်ရောက်ပါက pool သည် unregistered ဟန်တည်ပြီး၊ startup loop ကြို pool ကို create လုပ်နိုင်သည်။ `trim_idle_rss(now_ns)` သည် pool တည်ရှိပြီးဖြစ်ပါက လက်ဖြင့် reclaim process ကို trigger လုပ်သည်၊ create မလုပ်သေးသော pool သည် ဤကြောင့် create ခံရမည်မဟုတ်။ `NetBufPool` ၏ destructor မှ hook ကို deregister လုပ်သည်။
- Linear socket handle - `Unbound<D>` သည် `NetDriver::UnboundSock` ကို wrap လုပ်ပြီး၊ value အဖြစ် cross-thread move လုပ်နိုင်သည်။ `adopt` သည် handle ကို consume လုပ်ပြီး target core တွင် `NetDriver::sock_adopt` ကို call လုပ်ကာ၊ same descriptor ကို twice register လုပ်နိုင်မည်မဟုတ်။ `OwnedSock<D>` သည် registered handle ၏ owner ဖြစ်ပြီး，handle ကို `ManuallyDrop` တွင် သိမ်းထားကာ destructor မှ synchronous release လုပ်သည်၊ `close` နှင့် `into_parts` မှ value အဖြစ် handle ကို driver ၏ completion callback သို့ သို့မဟုတ် အခြား wrapper ထဲသို့ hand off လုပ်သည်။ `SockOpt` သည် `SockCfg` ၏ copyable builder ဖြစ်ပြီး，`with_reuse_addr`၊ `with_reuse_port`၊ `with_reuse_addr_port`၊ `with_nodelay`၊ `with_snd_buf`၊ `with_rcv_buf`၊ `with_buf_size` နှင့် `with_v6_only` များကို ပေးဝေသည်။ batch set method ၏ ႏှစ်ခုသည် `SockCfg` ၏ implementation ကို directly reuse လုပ်သည်။ `NetCore<D>` သည် `Rc` ႏှစ်ခုဖြင့် driver နှင့် pool ကို share လုပ်ပြီး，`clone` သည် reference count ကို increment လုပ်ခြင်းသာဖြစ်သည်။
- Low coupling နှင့် threadless synchronization - crate သည် `thiserror` အပြင် `hio_trait`၊ `hio_buf` နှင့် `hio_exec` ကိုသာ dependency လုပ်ပြီး၊ `hio_sync`၊ `hio_dns` သို့မဟုတ် protocol crate များကို dependency မလုပ်ပါ။ `NetBufPool` သည် `PhantomData<*mut ()>` ကိုသုံးကာ `!Send + !Sync` ကို ထိန်းသိမ်းသည်，`NetCore<D>` သည် ထိုအတွင်း `Rc<NetBufPool<D>>` မှတဆင့် တူသော constraint ကို inherit လုပ်သည်။ cross-thread တွင် `Unbound<D>` ၏ ownership ကို move လုပ်ခြင်းသာဖြစ်သည်။ Pool ၏ internal state သည် `Rc`၊ `Cell` နှင့် `RefCell` များဖြင့် organize လုပ်ထားပြီး၊ atomic instruction သို့မဟုတ် lock များ မပါဝင်ပါ။

## File Layout

- `src/lib.rs` - module ကြေငြာချက်များ၊ crate ဖြန့်သော documentation၊ global lint constraint များနှင့် crate root မှ ပြန်ဖြန့်သွင်းမှု။
- `src/error.rs` - `NetError` ၏ မအောင်မြင် branches၊ `Result<T>` alias နှင့် `std::io::Error` သို့ conversion။
- `src/addr.rs` - `ToSockAddr`၊ `SingleAddrIter` နှင့် address မစ်ဆင်း များအားလုံး၏ implementation များ။
- `src/pool.rs` - `NetBufPool`၊ `NetBufPoolCfg`၊ `DEFAULT_DRIVER_BUF_CAP` နှင့် `DEFAULT_DRIVER_BUF_LEN`။
- `src/sock.rs` - `SockOpt`၊ `Unbound<D>`၊ `OwnedSock<D>` နှင့် `NetCore<D>`။
- `src/split.rs` - `SockDropGuard<D>`၊ generic `ReuniteError<R, W>`၊ နှင့် `forward_half!`၊ `split_io!` macro ႏှစ်ခု။ TCP နှင့် UDS ၏ borrow/ownership half များနှင့် read/write trait implementation များကို ၎င်းတို့မှ reuse လုပ်သည်။
- `src/serve.rs` - `Acceptor`၊ `serve`၊ `serve_with`၊ `serve_concurrent` နှင့် `DEFAULT_BACKLOG`။ TCP နှင့် UDS listener များ မျှဝေအသုံးပြုသည်။ serial loop သည် accept failure တွင်သာ terminate လုပ်ပြီး，handler failure သည် ထို connection တစ်ခုကိုသာ impact လုပ်သည်။ `serve_with` သည် handler failure တစ်ခုစီကို callback ထဲသို့ hand off လုပ်သည်။
- `examples/net_base.rs` - address parsing၊ lazy buffer pool နှင့် unbound socket ၏ တစ်ပြည့်အစွာ demo။

## Usage and Interface

အောက်ပါ တစ်ပြည့်အစွာ execute လုပ်နိုင်သော ဥပမာသည် `examples/net_base.rs` နှင့် ကိုက်ညီသည် -

```rust
//! Socket address များကို in-place parse လုပ်ကာ，lazy create လုပ်ထားသော pool buffer များကို borrow လုပ်ပြီး，single core တစ်ခုတွင် linear unbound socket ကို adopt လုပ်သည်။

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Text နှင့် value sources များကို parse လုပ်ရာတွင် heap မထိလုပ်သည်။
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Text literal များကို in-place parse လုပ်သည် - DNS lookup မလုပ်，intermediate string မထုတ်။ IPv4 နှင့် IPv6
  // literal များသည် entry point တစ်ခုတည်းကို မျှဝေအသုံးပြုသည်။
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Address value နှင့် port သည် memory တွင် နောက်ရှိပြီး，tuple source သည် ၎င်းကို `SocketAddr` အဖြစ် wrap လုပ်ခြင်းသာဖြစ်သည်။
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// ပထမအကြိမ် use လုပ်သည့်အခါ pool ႏှစ်ခုကို create လုပ်ပြီး unbound socket တစ်ခုကို adopt လုပ်သည်။
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` သည် uninitialized pool ကို wrap လုပ်သည် - fallback pool ႏှစ်ခုလုံး နောက်မတည်ရှိသေး，ထို့ကြောင့် core ကို construct လုပ်ရာတွင်
  // buffer storage မည်သည့် allocation မှမလုပ်။
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // ပထမအကြိမ် local borrow တွင် arena pool ကို create လုပ်သည်။ ဤအချိန်တွင် kernel context ထဲတွင် နောက်ရှိသောကြောင့် pool သည်လည်း
  // ၎င်း၏ 1 Hz reclaim hook ကို register လုပ်သည်။
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` သည် request size ကို နိုင်နိုင်သော smallest size class ကို select လုပ်သည်။
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Driver ကို manage လုပ်ထားသော receive pool သည် backend မှ ပထမအကြိမ် borrow တွင် create လုပ်ပြီး，ထိုနောက် cache လုပ်သည်။ creation failure outcome များကို cache မလုပ်။
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Options သည် contract ၏ `SockCfg` ကို wrap လုပ်သော copyable builder ဖြစ်သည်။
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` သည် linear handle ဖြစ်သည် - adopt လုပ်ပါက ၎င်းကို consume လုပ်ပြီး current core တွင် register လုပ်သောကြောင့်，same descriptor ကို
  // twice adopt လုပ်နိုင်မည်မဟုတ်။
  let sock = unbound.adopt(core.driver())?;
  println!("adopted socket: {sock:?}");
  Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
  parse_demo()?;
  core_demo()?;
  Ok(())
}
```

## Design အခြေခံ

Standard library ၏ `ToSocketAddrs` သည် text ကို domain name resolution သို့ hand off လုပ်ပြီး，allocation ဖစ်နိုင်，block ဖစ်နိုင်，နှင့် numeric parsing နှင့် name resolution ကို path တစ်ခုတည်းတွင် bind လုပ်ထားသည်။ `hio_net` သည် numeric address များကိုသာ handle လုပ်သည် - text ကို in-place ဖင့် `SocketAddr::parse` သို့ hand off လုပ်ပြီး，domain name string များကို upper-layer `hio_dns` သို့ pass လုပ်သည်။ `ToSockAddr` သည် trait ဖင့် text၊ `SocketAddr`၊ address+port tuple များနှင့် array များကို unify လုပ်သည် - protocol code သည် caller က ဘာပေးသည်ကို သိရန် မလိုတော့။ `SingleAddrIter` သည် single result ကို iterator form တွင် return လုပ်နိုင်အောင် ပေးဝေပြီး，box သို့မဟုတ် `Vec` allocation မလုပ်တော့။

Buffer pool ရွေးချယ်မှုသည် connection သည် managed receive ကို တကယ်သုံးမလား မသုံးဘဲ ပေါ်မူတည်သည်။ သာမန် socket များသာ send/receive လုပ်သော program များအတွက် driver pool မလိုအပ်ဘဲ၊ protocol အနည်းငယ်သာ parse လုပ်သော program များအတွက် ထက်မံသော arena လည်း မလိုအပ်ပါ။ `OnceCell` နှစ်ခုသည် ဖွင့်တင်ချိန်ကို ပထမဆုံး borrow သို့ မြှောက်ထားပြီး၊ `NetBufPool::new` ကိုယ်တိုင်တွင် heap allocation မဖြစ်ဘဲ၊ `NetCore::new` သည် shared handle အတွက် `Rc` တစ်ခုတည်းသာ allocation လုပ်သည်။ `driver_pool` ၏ မအောင်မြင်ရလဒ်ကို slot တွင် မသိမ်းဘဲ၊ transient error တစ်ကြိမ်ကြောင့် pool ကို စွဲခံနေရခြင်း မဖြစ်အောင် သဘောတရားထားသည်။ Driver pool သည် backend မှ fixed block count အလိုက် allocation လုပ်ပြီး၊ local pool သည် size class အလိုက် arena ကို mapping လုပ်ကာ၊ ၎င်းတို့၏ ရည်ရွယ်ချက် မတူညီသဖြင့် တစ်ခုကို ဘယ်တစ်ခုမှ မတဆုပ်ပါ။

Arena သည် traffic burst အခါတွင် ပြန့်ထွက်ပြီး၊ burst ပြီးနောက် idle block များသည် mapping page များကို နောက်ထပ်ပိတ်ဆို့ထားသည်။ Core တစ်ခုတိုင်းတွင် executor ၏ reclaim tick များ ရှိပြီး၊ pool သည် `ReclaimHook` အဖြစ် မိတ်ဆက်ရုံသာ လိုအပ်ဘဲ၊ ကိုယ်ပိုင် timer သို့မဟုတ် background thread မလိုအပ်။ စက္ကန့်တစ်ခု၏ granularity သည် idle memory ကို reclaim လုပ်ရန် အပေါ်လွတ်ပြီး၊ reclaim ကိုယ်တိုင်ကို ဖိအားကြီးမားစေခြင်း မဖြစ်ပါ။ Reclaim သည် pool မဟုတ်ဘဲ executor တွင် ချိတ်ဆက်ထားသည် - idle သတ်မှတ်မှုတွင် unified clock source ရှိပြီး၊ pool ကိုယ်တိုင်တွင် timer မသိမ်းဘဲ၊ ထင်ရှားသော loop တစ်ခုထဲတွင် ရှိနေသည်ဟု ယူဆရန် မလိုပါ။

Socket descriptor သည် registration တစ်ကြိမ်တည်းသာ လုပ်နိုင်ပြီး၊ `Unbound` သည် consumption-based `adopt` ဖြင့် ဤ constraint ကို type system တွင် ထည့်သွင်းထားသည် - handle ကို value အဖြင့် move လုပ်ပြီး၊ adopt ပြီးနောက် မူရင်း value သည် ပျောက်ကွယ်သည်။ Pool state သည် core တစ်ခုတည်းအတွက် ရှိပြီး၊ `NetBufPool` ၏ `!Send + !Sync` သည် thread ကျော် sharing ကို compile error အဖြစ် ပြောင်းလဲပေးသည်။ Cross-core တွင် `Unbound` ကိုသာ move လုပ်ပြီး၊ ၎င်းတွင် သိမ်းဆည်းထားသော raw handle သည် `Send` ဖြစ်သည်။ ထို့ကြောင့် atomic counter သို့မဟုတ် lock မလိုအပ်ဘဲ၊ တိတိကျကျဖြစ်မှုကို ownership ဖြင့် ချိန်ညှိသည်၊ synchronization primitive မဟုတ်ပါ။

## Performance Benchmark Details

${ ./bench/detail.md }
