# hio_net

ແຕະເວີກ hio ແມ່ນພື້ນຖານຮ່ວມຂອງ network stack. ມັນນຳສ່ວນທີ່ transport backend ແຕ່ລະຢ່າງໃຊ້ຮ່ວມກັນໄວ້ໃນຊັ້ດດຽວກັນ: ການ parse ແອດເດຣສ literal ໃນບ່ອນ, buffer pool ທີ່ສ້າງແບບ lazy ຕາມ core, ສ່ວນ build socket option, ແລະ linear socket handle ທີ່ຍັງບໍ່ໄດ້ຖືກ core ໃດດຶງຮັບ.

ຕົວເລືອກ interface ຖືກອອກແບບອ້ອມຮອບ event loop ທີ່ມີ core ພຽງເອກະລັກ. `NetCore<D>` ມີ driver ໜຶ່ງ ແລະ buffer pool ໜຶ່ງ, `Unbound<D>` ໝາຍເຖິງ socket ທີ່ໄດ້ຄັດແກ້ໄຂແລ້ວແຕ່ຍັງບໍ່ໄດ້ register, `ToSockAddr` ແກ້ໄຂ numeric address ເທົ່ານັ້ນ, ບໍ່ເຮັດ domain lookup.

## ການວັດແທກປະສິດທິພາບ

${ ./bench.md }

## ຄຸນສົມບັດຫຼັກ

- ການແກ້ໄຂ address ໂດຍບໍ່ໃຊ້ allocation: `to_sock_addr` ແລະ `first_sock_addr` ຂອງ `ToSockAddr` ແກ້ໄຂ text ໃນສະຫາຍໃຫ້ເປັນ `SocketAddr`, ບໍ່ເຮັດການແກ້ໄຂ domain name. `SingleAddrIter` ບັນທຶກຜົນໃນ `Option<SocketAddr>` ທີ່ຢູ່ເທິງ stack, `size_hint`, `count` ແລະ `ExactSizeIterator::len` ທັງໝົດອອກມາຈາກ field ເອກະລັກໜຶ່ງນີ້. ໄດ້ implement ສຳລັບ `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` ແລະ `&T`; ຖ້າ text ບໍ່ຖືກຕ້ອງ ກັ້ນ `NetError::InvalidAddr`, ຖ້າ source ເປັນເປົ່າ ກັ້ນ `NetError::EmptyAddr`.
- Lazy buffer pool: `NetBufPool<D>` ໃຊ້ `OnceCell` ລະຫັດ ເພື່ອບັນທຶກ driver-managed pool ແລະ local arena pool ແຍກກັນ. `NetBufPool::new` ແລະ `NetCore::new` ສ້າງແຕ່ slot ເປັນ null ເທົ່ານັ້ນ, ບໍ່ allocate buffer; `driver_pool` ສະຫາຍທີ່ເອີ້ນຄັ້ງທຳອິດຈຶ່ງ request ຈາກ `NetDriver::buf_pool_new`, ຖ້າ fail ບໍ່ cache, ຄັ້ງຖີ້ມຊຶ່ງ retry ໃໝ່; `local_pool` ສະຫາຍທີ່ເອີ້ນຄັ້ງທຳອິດຈຶ່ງໃຊ້ `BufPool::with_cfg` ສ້າງ pool. `alloc(size)` ເລືອກ `SizeClass` ນ້ອຍສຸດທີ່ຮອງ `size` ໄດ້, `alloc_class(class)` ເອົາ size class ທີ່ລະບຽບໄວ້ໂດຍກົງ.
- 1 Hz reclaim hook: ພູງ buffer ເທືອນໃນບ່ອນ ເວລາສ້າງ ຖ້າເຂົ້າ `hio_exec::CoreContext` ແລ້ວ, ຈະ register ເປັນ `ReclaimHook` ຜ່ານ `hio_exec::try_register_reclaim`, reclaim tick ຕາມວິນາທີຂອງ executor ຈະໂຈດ `on_reclaim` ເພື່ອ release ໂຄງໂພງ arena ທີ່ຫຼອດໜ່ວຍ. `is_reclaim_registered` ຂໍ້ມູນຜົນການ register; ເວລາບໍ່ເຂົ້າ context, ພູງ buffer ຈະຍັງບໍ່ໄດ້ register, ສາມາດສ້າງພູງ buffer ກ່ອນ start loop ໄດ້. `trim_idle_rss(now_ns)` ອາດ trigger ໂຄງການ reclaim ດຽວກັນແບບມື ເວລາພູງ buffer ມີຢູ່ແລ້ວ; ພູງ buffer ທີ່ຍັງບໍ່ໄດ້ສ້າງ ຈະບໍ່ໄດ້ຖືກສ້າງເນື່ອງຈາກນີ້; `NetBufPool` ກ່ອນ drop ຈະ unregister hook.
- ກະບົດ linear socket: `Unbound<D>` ເອົາ `NetDriver::UnboundSock` ໄວ້, move ຜ່ານ thread ໂດຍ value; `adopt` ຊ່ອນ handle ແລະ ໂຈດ `NetDriver::sock_adopt` ທີ່ target core, ດັ່ງນັ້ນ same descriptor ບໍ່ສາມາດ register ໄດ້ສອງຊ້ຳ. `OwnedSock<D>` ແມ່ນ owner ຂອງ registered handle, ດຶງ handle ໃນ `ManuallyDrop`, ເວລາ drop ຈະ release ແບບ sync, `close` ແລະ `into_parts` ຈະ move handle ຕາມ value ໄປໃຫ້ completion callback ຂອງ driver ຫຼື wrapper ເອກະຜານ. `SockOpt` ແມ່ນ copyable builder ຂອງ `SockCfg`, ມີ `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` ແລະ `with_v6_only`; ໃນນີ້ batch setter ສອງໜ່ວຍ ໃຊ້ reuse ການ implement ຂອງ `SockCfg`. `NetCore<D>` ໃຊ້ `Rc` ສອງໜ່ວຍ share driver ແລະ pool, `clone` ກໍພັດທະ reference count ເທົ່ານັ້ນ.
- ຄວາມມີຂ້າງຕໍ່ຕ່າງກັນຕ່ຳ ແລະ ບໍ່ມີ thread sync: crate ນອກຈາກ `thiserror` ທີ່ຄາຍ ສ່ວນເກີນຄາຍແຕ່ `hio_trait`, `hio_buf` ແລະ `hio_exec`, ບໍ່ຄາຍ `hio_sync`, `hio_dns` ຫຼື protocol crate. `NetBufPool` ໃຊ້ `PhantomData<*mut ()>` ເພື່ອຮັກສາ `!Send + !Sync`, `NetCore<D>` ຜ່ານ `Rc<NetBufPool<D>>` ທີ່ຢູ່ໃນນັ້ນ ໄດ້ຮັບ constraint ດຽວກັນ; ຜ່ານ thread ມີແຕ່ move ownership ຂອງ `Unbound<D>`. ສະຖານະພາບໃນ pool ຖືກຈັບການດ້ວຍ `Rc`, `Cell` ແລະ `RefCell`, ບໍ່ມີ atomic instruction ຫຼື lock.

## ໂຄງສ້າງໄຟລ໌

- `src/lib.rs`: module declarations, crate-level documentation, global lint constraints ແລະ crate root re-exports.
- `src/error.rs`: ເສັ້ນ fail ຂອງ `NetError`, ຫົວຂໍ້ `Result<T>` ແລະ conversion ໄປ `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` ແລະ ການ implement ທັງໝົດຂອງ address sources.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` ແລະ `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` ແລະ `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, ສ່ວນ generic `ReuniteError<R, W>`, ແລະ macro ສອງໜ່ວຍ `forward_half!`, `split_io!`; borrow/ownership half ຂອງ TCP ແລະ UDS ລວມ read/write trait implement ແມ່ນ reuse ຈາກມາ.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` ແລະ `DEFAULT_BACKLOG`, TCP ແລະ UDS listener ໃຊ້ຮ່ວມກັນ. serial loop ຈົບແຕ່ເວລາ accept ບໍ່ທຳຄວາມສຳເຊັ່ນ, processor ບໍ່ທຳຄວາມສຳເຊັ່ນ ອົງຕິດແຕ່ connection ຂອງມັນເອງ; `serve_with` ຊ່ອນ processor ບໍ່ທຳຄວາມສຳເຊັ່ນແຕ່ລະເທື່ອໃຫ້ callback.
- `examples/net_base.rs`: ການ demo ທັງໝົດຂອງ address parsing, lazy buffer pool ແລະ unbound sockets.

## ການໃຊ້ ແລະ interface

ຕົວຢ່າງ full runnable ທີ່ຕອບພັນກັບ `examples/net_base.rs`:

```rust
//! Parse socket address ໃນບ່ອນ, ໃຊ້ buffer ຈາກ pool ທີ່ lazy-create, ແລະ ຕັດຕອນ linear unbound socket ທີ່ single core ໜຶ່ງ.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Parse text ແລະ value source, ບໍ່ຕັດຮອຍ heap.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Text literal ຖືກ parse ໃນບ່ອນ: ບໍ່ເຮັດ DNS query, ບໍ່ສ້າງ intermediate string. IPv4 ແລະ IPv6
  // literal ໃຊ້ same entry point.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Address value ແລະ port ມີຢູ່ໃນ memory ແລ້ວ, tuple source ອ່ານພຽງແຕ່ wrap ເປັນ `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// ສ້າງ pool ສອງໜ່ວຍ ເວລາໃຊ້ຄັ້ງທຳອິດ, ແລະ ຕັດຕອນ unbound socket ໜຶ່ງ.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` ຕຳແໜ່ງ pool ທີ່ບໍ່ໄດ້ init: fallback pool ສອງໜ່ວຍຍັງບໍ່ມີ, ດັ່ງນັ້ນ construct core
  // ບໍ່ allocate buffer storage ແດ່ໃດ.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // ຄັ້ງທຳອິດ borrow local ຈະສ້າງ arena pool. ເນື່ອງຈາກເວລານີ້ຢູ່ໃນ core context ທີ່ເຂົ້າແລ້ວ, pool ຈະ
  // register 1 Hz reclaim hook ຂອງມັນ.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` ເລືອກ size class ທີ່ນ້ອຍສຸດທີ່ຮອງ request size ໄດ້.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Driver-managed receive pool ຖືກ backend ສ້າງ ເວລາ borrow ຄັ້ງທຳອິດ, ຫຼັກນີ້ cache; ຜົນການສ້າງບໍ່ທຳຄວາມສຳເຊັ່ນ ຈະບໍ່ໄດ້ cache.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Option ແມ່ນ copyable builder, ຕຳແໜ່ງ contract ຂອງ `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` ແມ່ນ linear handle: ຕັດຕອນ ຈະ consume ມັນ ແລະ register ລົງ core ທີ່ມີປັດຈຸບັນ, ດັ່ງນັ້ນ same descriptor ບໍ່ສາມາດ
  // ຕັດຕອນໄດ້ສອງຊ້ຳ.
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

## ສັ້ງເກີດການອອກແບບ

`ToSocketAddrs` ຂອງ standard library ຊ່ອນ text ໄປໃຫ້ domain resolution, ອາດ allocate, ອາດ block, ແລະ ນຳ numerical parsing ແລະ name resolution ກຳແກ້ວໃນ same path. `hio_net` ສະໜາມ numerical address ເທົ່ານັ້ນ: text ໃນບ່ອນ ຊ່ອນໃຫ້ `SocketAddr::parse`, domain name string ຊອກໃຫ້ `hio_dns` ທີ່ຢູ່ຊັ້ດເທິງ. `ToSockAddr` ໃຊ້ trait ນຳ text, `SocketAddr`, address ແລະ port tuple ແລະ array ກຳລັບເປັນດຽວກັນ, protocol code ບໍ່ຈຳເປັນຕ່າງແຍກ caller ໃຫ້ແນ່ໃດ; `SingleAddrIter` ໃຫ້ single result ກໍສາມາດຟັງກະທັນຜ່ານ iterator form, ທີ່ບໍ່ຈຳເປັນ box ຫຼື allocate `Vec`.

ການເລືອກ buffer pool ຂຶ້ນກັບວ່າ connection ໃຊ້ managed receive ຈິງໆຫຼືບໍ່. ໂປຣແກຼມທີ່ສົ່ງ-ຮັບ socket ປົກກະຕິພຽງແຕ່ບໍ່ຕ້ອງການ driver pool, ອະປະກອນທີ່ເຮັດ protocol parsing ໜ້ອຍໆກໍ່ບໍ່ຕ້ອງການ arena ແບ່ງໃຫຍ່. `OnceCell` ລະຫັດ ນຳການສ້າງໄປປີ້ຍໃຫ້ຄັ້ງທີ່ borrow ຄັ້ງທຳອິດ, `NetBufPool::new` ເອງບໍ່ເກີດ heap allocation, `NetCore::new` ອາລ໌ໂຄດ `Rc` ພຽງແຕ່ໜຶ່ງສຳລັບ shared handle; ຜົນ fail ຂອງ `driver_pool` ບໍ່ໄປໃສ່ slot, ເພື່ອຫຼີກລ່ຽງ transient error ເອກະລັກໜຶ່ງເຮັດໃຫ້ pool ບໍ່ໃຊ້ໄດ້ຕະຫຼອດດຽວ. Driver pool ແບ່ງ allocation ເປັນ fixed blocks ໂດຍ backend, local pool ຕັ້ງ mapping arena ຕາມ size class, ທັງສອງມີ purpose ບໍ່ຄືກັນ ດັ່ງນັ້ນບໍ່ trigger ໃຫ້ກັນ.

Arena ເຕີບໃຫຍ່ເມື່ອ traffic burst, ຫຼັງ burst ສິ້ນສຸດ idle blocks ຍັງຄາດຢູ່ໃນ mapped pages. ແຕ່ລະ core ມີ reclaim tick ຂອງ executor ຢູ່ແລ້ວ, pool ເພີ່ມພຽງ register ເປັນ `ReclaimHook`, ບໍ່ຕ້ອງມີ timer ຫຼື background thread; ຄວາມລະອຽດເທື່ອວິນາທີພຽງພໍທີ່ຈະ reclaim ຄວາມໄວ້, ແລະ ບໍ່ໄດ້ເຮັດໃຫ້ reclaim ເອງເປັນໜັກໜ່ວງ. Reclaim ເຊື່ອມກັບ executor ບໍ່ແມ່ນ pool: idle detection ມີ clock source ເປັນເອກະລັກ, pool ເອງບໍ່ຕ້ອງເກັບ timer, ແລະ ບໍ່ຕ້ອງ assume ວ່າຕົນຢູ່ໃນ loop ທີ່ກຳລັງ run.

Socket descriptor ສາມາດ register ໄດ້ພຽງຄັ້ງດຽວ, `Unbound` ໃຊ້ consumption-style `adopt` ເພື່ອຂຽນ constraint ນີ້ເຂົ້າໄປໃນ type system: handle ຖືກ pass ດ້ວຍ value, ຫຼັງ adopt ໜ້າຕົ້ນບໍ່ມີອີກ. Pool state ເປັນຂອງ core ເອກະລັກ, `!Send + !Sync` ຂອງ `NetBufPool` ເຮັດໃຫ້ cross-thread sharing ເປັນ compile error; ຕ່າງ core move ເຊັ່ນ `Unbound` ເທົ່ານັ້ນ, raw handle ທີ່ມັນມີແມ່ນ `Send`. ດັ່ງນັ້ນບໍ່ຕ້ອງ atomic counter ຫຼື lock, ຄວາມຖືກຕ້ອງຖືກກຳກັບໂດຍ ownership ບໍ່ແມ່ນ synchronization primitives.

## ລາຍລຸດການວັດແທກປະສິດທິພາບ

${ ./bench/detail.md }
