# hio_net

មូលដ្ឋានរួមនៃខ្នាតបណ្តាញ hio។ វាដាក់ផ្នែកដែល transport backend ទាំងអស់ប្រើរួមគ្នានៅស្រមុកតែមួយ៖ ការបកស្រាយ address literal នៅតែងកតា, buffer pool ដែល build តាម core ដោយ lazy, socket option builder, និង linear socket handle ដែលមិនទាន់ត្រូវបាន core ណាមួយ adopt ទេ។

Interface ត្រូវបានរៀបចំជុំវិញ single-core event loop។ `NetCore<D>` រក្សា driver មួយ និង buffer pool មួយ, `Unbound<D>` តំណាងឱ្យ socket ដែលបាន configure រួចហើយតែមិនទាន់ register, `ToSockAddr` បកស្រាយតែ numeric addresses ប៉ុណ្ណោះ មិនធ្វើ domain lookup ទេ។

## ការវាយតម្លៃដំណើរការ

${ ./bench.md }

## មុខពិសេសសំខាន់

- ការបកស្រាយ address ដោយ zero-allocation៖ `to_sock_addr` និង `first_sock_addr` នៃ `ToSockAddr` បកស្រាយ text ជា `SocketAddr` ត្រង់កន្លែង មិនធ្វើ domain resolution ទេ។ `SingleAddrIter` រក្សាទុកលទ្ធផលនៅក្នុង `Option<SocketAddr>` លើ stack, `size_hint`, `count` និង `ExactSizeIterator::len` ទាំងអស់បាន derive ពី field នេះតែមួយ។ បាន implement សម្រាប់ `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` និង `&T`។ បើ text មិនត្រឹមត្រូវ ត្រឡប់ `NetError::InvalidAddr`, បើ source ទទេ ត្រឡប់ `NetError::EmptyAddr`។
- Buffer pool ប្រភេទ lazy៖ `NetBufPool<D>` ប្រើ `OnceCell` ពីរ ដើម្បីរក្សាទុក driver-managed pool និង local arena pool រៀងគ្នា។ `NetBufPool::new` និង `NetCore::new` បង្កើតតែ empty slot ប៉ុណ្ណោះ មិន allocate buffer ទេ៖ `driver_pool` ទើបទៅសុំពី `NetDriver::buf_pool_new` នៅពេល first call, បើ fail មិន cache ទេ next call នឹង try ម្តងទៀត៖ `local_pool` ទើបប្រើ `BufPool::with_cfg` ដើម្បី build pool នៅពេល first call។ `alloc(size)` ជ្រើស `SizeClass` តូចបំផុតដែលអាច accommodate `size` បាន, `alloc_class(class)` យក size class ដែលបានបញ្ជាក់ផ្ទាល់។
- 1 Hz reclaim hook៖ ពេល local pool ត្រូវបាន build ប្រសិនបើវាបច្ចុប្បន្នស្ថិតក្នុង `hio_exec::CoreContext` វានឹង register ជា `ReclaimHook` តាមរយៈ `hio_exec::try_register_reclaim` ហើយ reclaim tick ជារៀងរាល់វិនាទីរបស់ executor នឹង call `on_reclaim` ដើម្បី free idle arena។ `is_reclaim_registered` ចេញរបាយការណ៍លទ្ធផល registration; ពេលមិនទាន់ចូល context pool នៅសល់មិន register អាច build pool មុន startup loop បាន។ `trim_idle_rss(now_ns)` manual trigger ដំណើរការ reclaim ដូចគ្នា ពេល pool មានជាស្រឡះ; pool ដែលមិនទាន់ build នឹងមិនត្រូវបាន build ដោយមូលហេតុនេះ; `NetBufPool` unregister hook នៅពេល destruct។
- linear socket handle៖ `Unbound<D>` ដាក់ក្នុង wrapper `NetDriver::UnboundSock`, move cross-thread ដោយ value; `adopt` consume handle ហើយ call `NetDriver::sock_adopt` នៅ target core, ដូច្នេះ same descriptor មិនអាច register ពីរដងទេ។ `OwnedSock<D>` ជា owner នៃ handle ដែល register រួច, រក្សា handle នៅក្នុង `ManuallyDrop`, destruct ពេល release ដោយ sync, `close` និង `into_parts` ដាក់ handle ដោយ value ទៅ completion callback របស់ driver ឬ wrapper ផ្សេង។ `SockOpt` ជា copy-able builder របស់ `SockCfg`, ផ្តល់ `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` និង `with_v6_only`; ក្នុងនោះ batch setter ពីរ use ដំណើរការរបស់ `SockCfg` ផ្ទាល់។ `NetCore<D>` ប្រើ `Rc` ពីរ ដើម្បី share driver និង pool, `clone` គ្រាន់តែ increase reference count។
- low coupling និង thread synchronization មិនមាន៖ crate ខាងក្រៅ `thiserror` គ្រាន់តែ depend លើ `hio_trait`, `hio_buf` និង `hio_exec`, មិន depend លើ `hio_sync`, `hio_dns` ឬ protocol crate ទេ។ `NetBufPool` ប្រើ `PhantomData<*mut ()>` ដើម្បី hold `!Send + !Sync`, `NetCore<D>` រក្សា constraint ដូចគ្នា តាមរយៈ `Rc<NetBufPool<D>>` ក្នុងនោះ; cross-thread គ្រាន់តែ move ownership នៃ `Unbound<D>`។ ក្នុង state នៃ pool ត្រូវបាន organize ដោយ `Rc`, `Cell` និង `RefCell`, មិនមាន atomic instruction ឬ lock ទេ។

## រចនាសម្ព័ន្ធផ្លែក

- `src/lib.rs`៖ module declarations, crate-level documentation, global lint constraints និង re-exports នៅ crate root។
- `src/error.rs`៖ failure variants នៃ `NetError`, `Result<T>` alias និង conversion ទៅ `std::io::Error`។
- `src/addr.rs`៖ `ToSockAddr`, `SingleAddrIter` និង implementations ទាំងអស់នៃ address sources។
- `src/pool.rs`៖ `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` និង `DEFAULT_DRIVER_BUF_LEN`។
- `src/sock.rs`៖ `SockOpt`, `Unbound<D>`, `OwnedSock<D>` និង `NetCore<D>`។
- `src/split.rs`៖ `SockDropGuard<D>`, ទូទៅ `ReuniteError<R, W>`, ជាមួយ macro ពីរ `forward_half!` និង `split_io!`; ពាក់កណ្តាល borrow/ownership របស់ TCP និង UDS ព្រមទាំង read/write trait implementation ត្រូវបាន reuse ដោយពួកវា។
- `src/serve.rs`៖ `Acceptor`, `serve`, `serve_with`, `serve_concurrent` និង `DEFAULT_BACKLOG`, ប្រើរួមគ្នាសម្រាប់ TCP និង UDS listener។ serial loop បញ្ចប់តែពេល accept fail, handler fail ប៉ះពាល់តែ connection របស់វាប៉ុណ្ណោះ; `serve_with` ដាក់ handler fail រាល់ពេលទៅ callback។
- `examples/net_base.rs`៖ demo ពេញលេញអំពី address parsing, lazy buffer pool និង unbound sockets។

## ការប្រើ និង interface

ឧទាហរណ៍ complete runnable ខាងក្រោមឆ្លើយតបនឹង `examples/net_base.rs`៖

```rust
//! បកស្រាយ socket address នៅតែងកតា, borrow buffer pool ដែល build ដោយ lazy, និង adopt linear unbound socket នៅ core តែមួយ។

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// បកស្រាយ text និង value source, មិនប៉ះ heap ទេ។
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // text literal បកស្រាយនៅតែងកតា៖ មិនធ្វើ DNS query, ក៏មិន produce intermediate string ដែរ។ IPv4 និង IPv6
  // literal ប្រើ entry point តែមួយ។
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // address value បូក port រួចមាននៅក្នុង memory, tuple source គ្រាន់តែ wrap វាទៅ `SocketAddr`។
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// ពេល first use បង្កើត pool ពីរ, និង adopt unbound socket មួយ។
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` wrap pool ដែលមិនទាន់ initialize៖ fallback pool ទាំងពីរនៅមិនមាន, ដូច្នេះ constructor របស់ kernel
  // មិន allocate buffer storage ណាមួយទេ។
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // local borrow ដំបូងទើប build arena pool។ ដោយសារពេលនេះស្ថិតក្នុង kernel context ដែលបានចូលរួច, pool នឹង register
  // reclaim hook 1 Hz របស់វា។
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` ជ្រើស size class តូចបំផុតដែលអាច hold ទំហំដែល request បាន។
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // receive pool ដែល driver គ្រប់គ្រង ត្រូវបាន backend build ពេល first borrow, ក្រោយនោះ cache; លទ្ធផល build fail មិនត្រូវបាន cache ទេ។
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // option ជា copy-able builder, wrap `SockCfg` របស់ contract។
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` ជា linear handle៖ adopt នឹង consume វា និង register ទៅ current core, ដូច្នេះ same descriptor មិនអាច
  // adopt ពីរដងទេ។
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

## ផ្ទៃខាងក្រោមនៃការរចនា

standard library របស់ Rust `ToSocketAddrs` ដាក់ text ទៅ domain resolution, អាច allocate, អាច block, ហើយ bind numeric parsing និង name resolution នៅ path តែមួយ។ `hio_net` ទទួល duty តែ numeric address៖ text បកស្រាយនៅតែងកតា ដោយ `SocketAddr::parse`, domain name string ទុកឱ្យ `hio_dns` កម្រិតខាងលើ។ `ToSockAddr` ប្រើ trait ដើម្បី unify text, `SocketAddr`, address បូក port tuple និង array source, protocol code មិនចាំបាច់ distinguish ថា caller ឱ្យមកជាមុខទម្រង់ណា; `SingleAddrIter` អនុវត្តឱ្យ single result ក៏ត្រឡប់ជា iterator form ដែរ, ដោយមិនចាំបាច់ box ឬ allocate `Vec`។

ការជ្រើសរើស buffer pool អាស្រ័យលើថា connection ពិតជាប្រើ managed receiving ដែរឬទេ។ កម្មវិធីដែលគ្រាន់តែ send/receive តាមរយៈ regular sockets មិនចាំបាច់មាន driver pool, កម្មវិធីដែលធ្វើតែ protocol parsing តិចតួច ក៏មិនចាំបាច់មាន arena ធំៗទេ។ `OnceCell` ពីរ defer ពេលវេលា creation ទៅ first borrow, `NetBufPool::new` ខ្លួនវាមិន produce heap allocation ទេ, `NetCore::new` allocate `Rc` មួយ ដើម្បី shared handle ប៉ុណ្ណោះ។ Failure results នៃ `driver_pool` មិនត្រូវបាន write ចូល slot ទេ ដើម្បីជៀសវាង transient error មួយធ្វើឱ្យ pool មិនអាចប្រើបានពេលអស់។ Driver pool ត្រូវបាន allocate ដោយ backend តាម fixed number of blocks, local pool ត្រូវបាន map arena តាម size classes, ពីរយ៉ាងមាន purpose ខុសគ្នា ដូច្នេះមិន trigger គ្នាទេ។

Arena ធ្វើការ expand នៅពេល traffic burst, បន្ទាប់ពី burst បញ្ចប់ idle blocks នៅតែ occupy mapped pages។ រាល់ core មាន executor reclaim tick រួចហើយ, pool គ្រាន់តែ register ជា `ReclaimHook`, មិនចាំបាច់មាន timer ផ្ទាល់ ឬ background thread។ កម្រិតវិនាទីមួយ គ្រប់គ្រាន់សម្រាប់ reclaim idle memory ហើយមិនធ្វើឱ្យ reclaim ខ្លួនវាក្លាយជា burden ទេ។ Reclaim ត្រូវបាន attach នៅ executor មិនមែននៅ pool៖ idle detection មាន unified clock source, pool ខ្លួនវាមិនចាំបាច់ hold timer ទេ ក៏មិនចាំបាច់ assume ថាខ្លួននៅក្នុង running loop ណាមួយទេ។

Socket descriptor អាច register បានតែម្តង, `Unbound` ប្រើ consuming-style `adopt` ដើម្បី encode constraint នេះចូលក្នុង type system៖ handle ត្រូវបាន pass តាម value, បន្ទាប់ពី adopt មិនមាន original value ទេ។ Pool state គឺ exclusive ទៅ single core, `!Send + !Sync` នៃ `NetBufPool` ធ្វើឱ្យ cross-thread sharing ក្លាយជា compile-time error។ រវាង cores គ្រាន់តែ move `Unbound`, raw handle ដែលវា hold គឺ `Send`។ ដូច្នេះមិនចាំបាច់មាន atomic counters ឬ locks, correctness ត្រូវបាន guarantee ដោយ ownership មិនមែនដោយ synchronization primitives។

## លម្អិតការវាយតម្លៃដំណើរការ

${ ./bench/detail.md }
