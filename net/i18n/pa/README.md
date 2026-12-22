# hio_net

hio ਨੈੱਟਵਰਕ ਸਟੈਕ ਦਾ ਸਾਂਝਾ ਫਾਊਂਡੇਸ਼ਨ। ਇਹ ਵੱਖ-ਵੱਖ ਟ੍ਰਾਂਸਪੋਰਟ ਬੈਕਐਂਡਾਂ ਦੁਆਰਾ ਸਾਂਝੇ ਕੀਤੇ ਹਿੱਸਿਆਂ ਨੂੰ ਇੱਕੋ ਲੇਅਰ 'ਤੇ ਰੱਖਦਾ ਹੈ: ਐਡਰੈਸ ਲਿਟਰਲ ਦਾ ਆਨ-ਸਾਈਟ ਪਾਰਸਿੰਗ, ਕੋਰ-ਅਨੁਸਾਰ ਲੇਜ਼ੀ ਬਣਾਏ ਬਫ਼ਰ ਪੂਲ, ਸਾਕੇਟ ਆਪਸ਼ਨ ਬੁਇਲਡਰ, ਅਤੇ ਜੋ linear ਸਾਕੇਟ ਹਾਂਡਲ ਹਾਲੇ ਕਿਸੇ ਕੋਰ ਦੁਆਰਾ ਨਹੀਂ ਲਿਆ ਗਿਆ।

ਇੰਟਰਫ਼ੇਸ ਸਿੰਗਲ-ਕੋਰ ਈਵੈਂਟ ਲੂਪ ਦੇ ਆਲੋਚਿਤ ਹੈ। `NetCore<D>` ਇੱਕ ਡ੍ਰਾਈਵਰ ਤੇ ਇੱਕ ਬਫ਼ਰ ਪੂਲ ਰੱਖਦਾ ਹੈ, `Unbound<D>` ਇੱਕ ਕਾਨਫ਼ਿਗਿਅਰ ਹੋ ਈ ਪਰ ਅਜੇ ਰਜਿਸਟਰ ਨਾ ਹੋਏ ਸੌਕਟ ਦਾ ਨਿਰੂਪਣ ਕਰਦਾ ਹੈ, `ToSockAddr` ਸਿਰਫ਼ ਨੰਬਰਿਕ ਐਡਰੈਸ ਪਾਰਸ ਕਰਦਾ ਹੈ, ਡੋਮੇਨ ਨਾਂ ਦੀ ਖੋਜ ਨਹੀਂ ਕਰਦਾ।

## ਪ੍ਰਭਾਵਸ਼ੀਲਤਾ ਮਿਲਾਨ

${ ./bench.md }

## ਮੁੱਖ ਵਿਸ਼ੇਸ਼ਤਾਵਾਂ

- ਜ਼ੀਰੋ-ਏਲਾਕੇਸ਼ਨ ਐਡਰੈਸ ਪਾਰਸਿੰਗ: `ToSockAddr` ਦਾ `to_sock_addr` ਤੇ `first_sock_addr` ਟੈਕਸਟ ਨੂੰ in-place `SocketAddr` 'ਚ ਪਾਰਸ ਕਰਦੇ ਹਨ, ਡੋਮੇਨ ਪਾਰਸਿੰਗ ਨਹੀਂ ਕਰਦੇ। `SingleAddrIter` ਨਤੀਜੇ ਨੂੰ ਸਟੈਕ 'ਤੇ `Option<SocketAddr>` 'ਚ ਸੰਭਾਲਦਾ ਹੈ, `size_hint`, `count` ਤੇ `ExactSizeIterator::len` ਸਭ ਇਸੇ ਇੱਕ ਫ਼ੀਲਡ ਤੋਂ ਔਖਦੇ ਹਨ। `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` ਤੇ `&T` ਲਈ ਮੁਲਾਅਦੇ ਹਨ; ਜੇ ਟੈਕਸਟ ਅਨਿਯਮਿਤ ਹੈ ਤਾਂ `NetError::InvalidAddr` ਮੌਜੂਦਾ ਹੈ, ਸਰੋਤ ਖ਼ਾਲੀ ਹੋਣ 'ਤੇ `NetError::EmptyAddr` ਮੌਜੂਦਾ ਹੈ।
- Lazy ਬਫ਼ਰ ਪੂਲ: `NetBufPool<D>` ਦੋ `OnceCell` ਵੱਲੋਂ ਕ੍ਰਮਵਾਰ ਡ੍ਰਾਈਵਰ-ਮੈਨੇਜਡ ਪੂਲ ਤੇ ਲੋਕਲ ਏਰੀਨਾ ਪੂਲ ਸੰਭਾਲਦਾ ਹੈ। `NetBufPool::new` ਤੇ `NetCore::new` ਸਿਰਫ਼ ਖ਼ਾਲੀ ਸਲੌਟ ਬਣਾਉਂਦੇ ਹਨ, ਕੋਈ ਬਫ਼ਰ ਏਲਾਕੇਟ ਨਹੀਂ ਕੀਤਾ ਜਾਂਦਾ; `driver_pool` ਪਹਿਲੀ ਕਾਲ 'ਤੇ ਹੀ `NetDriver::buf_pool_new` ਤੋਂ ਮੰਗਦਾ ਹੈ, ਵਿਫ਼ਲ ਹੋਣ 'ਤੇ ਕੈਸ਼ ਨਹੀਂ ਕੀਤਾ ਜਾਂਦਾ, ਅਗਲੀ ਕਾਲ 'ਤੇ ਫਿਰ ਕੋਸ਼ਿਸ਼ ਕੀਤੀ ਜਾਂਦੀ ਹੈ; `local_pool` ਪਹਿਲੀ ਕਾਲ 'ਤੇ ਹੀ `BufPool::with_cfg` ਨਾਲ ਪੂਲ ਬਣਾਉਂਦਾ ਹੈ। `alloc(size)` ਜੋ ਵੱਡਾ `SizeClass` ਚੁਣਦਾ ਹੈ ਜੋ `size` ਨੂੰ ਸਮੇਟ ਸਕੇ, `alloc_class(class)` ਸਿੱਧਾ ਮੰਜ਼ੂਰ ਸਾਈਜ਼ ਕਲਾਸ ਲੈਂਦਾ ਹੈ।
- 1 Hz ਰੀਕਲੇਮ ਹੂਕ: ਲੋਕਲ ਪੂਲ ਦੇ ਸ੍ਰੋਤ 'ਤੇ ਬਣਾਉਣ ਵੇਲੇ ਜੇ ਪਹਿਲਾਂ ਹੀ `hio_exec::CoreContext` ਵਿੱਚ ਹੋਵੇ, ਤਾਂ ਇਹ `hio_exec::try_register_reclaim` ਰਾਹੀਂ `ReclaimHook` ਵਜੋਂ ਦਾਜ਼ਤ ਕੀਤਾ ਜਾਂਦਾ ਹੈ, ਏਕਸੀਊਟਰ ਦਾ ਪ੍ਰਤੀ-ਸੈਕਿੰਡ ਰੀਕਲੇਮ tick ਫਿਰ `on_reclaim` ਕੱਲੇ ਕਿਹਾ ਹਾਲੇ ਖਾਲੀ arena ਛੱਡਦਾ ਹੈ। `is_reclaim_registered` ਦਾਜ਼ਤ ਨਤੀਜਾ ਦੱਸਦਾ ਹੈ; ਕੋਂਟੈਕਸਟ ਵਿੱਚ ਨਾ ਹੋਣ 'ਤੇ ਪੂਲ ਅਣ-ਦਾਜ਼ਤ ਰਹਿੰਦਾ ਹੈ, ਸ਼ੁਰੂਆਤੀ ਲੂਪ ਤੋਂ ਪਹਿਲਾਂ ਪੂਲ ਬਣਾਉਣਾ ਸੰਭਵ ਹੈ। `trim_idle_rss(now_ns)` ਪੂਲ ਮੌਜੂਦ ਹੋਣ 'ਤੇ ਇਸੇ ਰੀਕਲੇਮ ਪ੍ਰਕਿਰਿਆ ਨੂੰ ਮੈਨੂਅਲੀ ਚਲਾਉਂਦਾ ਹੈ, ਜੋ ਪੂਲ ਹਾਲੇ ਬਣਾਇਾ ਨਾ ਗਿਆ ਹੋਵੇ ਉਹ ਇਸ ਕਾਰਨ ਨਹੀਂ ਬਣਾਇਾ ਜਾਂਦਾ; `NetBufPool` ਦੀ drop 'ਤੇ ਹੂਕ ਅਣ-ਦਾਜ਼ਤ ਕੀਤਾ ਜਾਂਦਾ ਹੈ।
- Linear ਸਾਕੇਟ ਹਾਂਡਲ: `Unbound<D>` `NetDriver::UnboundSock` ਨੂੰ wrap ਕਰਦਾ ਹੈ, ਮੁੱਲ 'ਤੇ ਥ੍ਰੈਡਾਂ ਵਿਚਕਾਰ move ਕੀਤਾ ਜਾਂਦਾ ਹੈ; `adopt` ਹਾਂਡਲ ਨੂੰ consume ਕਰਦਾ ਹੈ ਅਤੇ ਤਰਜੀਹੀ ਕੋਰ 'ਤੇ `NetDriver::sock_adopt` ਕੱਲੇ ਕਿਹਾ ਹੈ, ਇਸ ਕਰਕੇ ਇੱਕੋ ਦਿਸਕ੍ਰਿਪਟਰ ਦੋ ਵਾਰ register ਨਹੀਂ ਕੀਤਾ ਜਾ ਸਕਦਾ। `OwnedSock<D>` registered ਹਾਂਡਲ ਦਾ ਮਾਲਿਕ ਹੈ, ਹਾਂਡਲ ਨੂੰ `ManuallyDrop` ਵਿੱਚ ਸੰਭਾਲਦਾ ਹੈ, drop 'ਤੇ sync ਵਿੱਚ ਛੱਡਦਾ ਹੈ, `close` ਅਤੇ `into_parts` ਹਾਂਡਲ ਨੂੰ ਮੁੱਲ 'ਤੇ driver ਦੇ completion callback ਜਾਂ ਕਿਸੇ ਹੋਰ wrapper ਨੂੰ ਸੌਂਪਦੇ ਹਨ। `SockOpt` `SockCfg` ਦਾ Copy ਕਰਨਯੋਗ builder ਹੈ, `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` ਅਤੇ `with_v6_only` ਪ੍ਰਦਾਨ ਕਰਦਾ ਹੈ; ਇਸ ਵਿੱਚ ਦੋ batch settings methods ਸਿੱਧੇ `SockCfg` ਦੀ ਤਹਿੀਜ ਦੁਬਾਰਾ ਵਰਤਦੇ ਹਨ। `NetCore<D>` ਦੋ `Rc` ਰਾਹੀਂ driver ਅਤੇ pool ਸਾਂਝੇ ਕਰਦਾ ਹੈ, `clone` ਸਿਰਫ਼ reference count ਵਧਾਉਂਦਾ ਹੈ।
- ਕਮ ਕਪਲਿੰਗ ਅਤੇ ਥ੍ਰੈਡ ਸਿੰਕ੍ਰੋਨਾਈਜ਼ੇਸ਼ਨ ਤੋਂ ਮੁਕਤ: crate ਵਿੱਚ `thiserror` ਤੋਂ ਇਲਾਵਾ ਸਿਰਫ਼ `hio_trait`, `hio_buf` ਅਤੇ `hio_exec` 'ਤੇ ਨਿਰਭਰਤਾ ਹੈ, `hio_sync`, `hio_dns` ਜਾਂ ਕਿਸੇ protocol crate 'ਤੇ ਨਹੀਂ। `NetBufPool` `PhantomData<*mut ()>` ਰਾਹੀਂ `!Send + !Sync` ਰੱਖਦਾ ਹੈ, `NetCore<D>` ਉਸ ਵਿੱਚ `Rc<NetBufPool<D>>` ਰਾਹੀਂ ਇਸੇ constraint ਵਿਰਸਾ ਲੈਂਦਾ ਹੈ; ਥ੍ਰੈਡਾਂ ਵਿਚਕਾਰ ਸਿਰਫ਼ `Unbound<D>` ਦੀ ਮਲਕੀਅਤ move ਕੀਤੀ ਜਾਂਦੀ ਹੈ। Pool ਦੇ ਅੰਦਰੂਨੀ state `Rc`, `Cell` ਅਤੇ `RefCell` ਰਾਹੀਂ organize ਕੀਤਾ ਜਾਂਦਾ ਹੈ, ਕੋਈ atomic instructions ਜਾਂ locks ਨਹੀਂ।

## ਫ਼ਾਇਲ ਲੇ-ਆਊਟ

- `src/lib.rs`: ਮੋਡਿਊਲ ਦਿੱਗੜ, crate-ਧਾਰੀ ਡੌਕੂਮੈਂਟੇਸ਼ਨ, ਗਲੋਬਲ ਲਿੰਟ ਸੰਦਰਭ ਤੇ crate-ਰੂਟ ਰੀ-ਐਕਸਪੋਰਟ।
- `src/error.rs`: `NetError` ਦੀਆਂ ਫੇਲ੍ਹ ਬ੍ਰਾਂਚਾਂ, `Result<T>` ਏਲੀਅਸ ਤੇ `std::io::Error` ਵੱਲ ਕਨਵਰਜ਼ਨ।
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` ਤੇ ਸਾਰੀਆਂ ਐਡਰੈਸ ਸਰੋਤ ਮੁਲਾਕਾਤਾਂ।
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` ਤੇ `DEFAULT_DRIVER_BUF_LEN`।
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` ਅਤੇ `NetCore<D>`।
- `src/split.rs`: `SockDropGuard<D>`, ਜੈਨਰਿਕ `ReuniteError<R, W>`, ਅਤੇ `forward_half!`, `split_io!` ਦੋ macros; TCP ਅਤੇ UDS ਦੀ borrow/ownership ਅੱਧ ਅਤੇ read/write trait implementations ਉਹਨਾਂ ਦੁਆਰਾ ਦੁਬਾਰਾ ਵਰਤੀਆਂ ਜਾਂਦੀਆਂ ਹਨ।
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` ਅਤੇ `DEFAULT_BACKLOG`, TCP ਅਤੇ UDS listeners ਸਾਂਝੇ ਕਰਦੇ ਹਨ। serial loop ਸਿਰਫ਼ accept fail ਹੋਣ 'ਤੇ ਖਤਮ ਹੁੰਦਾ ਹੈ, processor fail ਸਿਰਫ਼ ਆਪਣੀ ਉਹੀ connection ਪ੍ਰਭਾਵਿਤ ਕਰਦੀ ਹੈ; `serve_with` ਹਰ processor fail ਨੂੰ callback ਨੂੰ ਸੌਂਪਦਾ ਹੈ।
- `examples/net_base.rs`: ਐਡਰੈਸ ਪਾਰਸਿੰਗ, lazy ਬਫ਼ਰ ਪੂਲ ਤੇ ਅਨਬਾਈਂਡ ਸੌਕਟ ਦਾ ਪੂਰਾ ਡਿਮੋ।

## ਵਰਤੋਂ ਅਤੇ interface

ਹੇਠਾਂ ਦਿੱਤੀ ਪੂਰੀ ਚੱਲਦੀ ਉਦਾਹਰਣ `examples/net_base.rs` ਨਾਲ ਸਾਂਝੀ ਹੈ:

```rust
//! ਸਾਕੇਟ ਐਡਰੈਸ ਆਨ-ਸਾਈਟ ਪਾਰਸ ਕਰੋ, ਲੇਜ਼ੀ ਬਣਾਏ pool buffer ਵਰਤੋ, ਅਤੇ ਇੱਕੋ ਕੋਰ 'ਤੇ linear unbound ਸਾਕੇਟ adopt ਕਰੋ।

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// ਟੈਕਸਟ ਅਤੇ value sources parse ਕਰੋ, heap ਨਾਲ ਸੰਪਰਕ ਨਾ ਕਰੋ।
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // ਟੈਕਸਟ literals ਆਨ-ਸਾਈਟ ਪਾਰਸ: DNS query ਨਹੀਂ, ਨਾ ਕੋਈ ਆਰੰਭਿਕ string। IPv4 ਅਤੇ IPv6
  // literals ਇੱਕੋ ਏਂਟਰੀ ਪੁਆਇੰਟ ਕੱਲੇ ਕਿਹਾ।
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // ਐਡਰੈਸ value + port ਪਹਿਲਾਂ ਹੀ ਮੈਮੋਰੀ ਵਿੱਚ ਮੌਜੂਦ ਹੈ, tuple source ਸਿਰਫ਼ ਉਸਨੂੰ `SocketAddr` ਵਿੱਚ wrap ਕਰਦਾ ਹੈ।
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// ਪਹਿਲੀ ਵਾਰ ਵਰਤੋਂ 'ਤੇ ਦੋ pools ਬਣਾਏ ਜਾਂਦੇ ਹਨ ਅਤੇ unbound ਸਾਕੇਟ adopt ਕੀਤਾ ਜਾਂਦਾ ਹੈ।
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` un-initialized pool ਨੂੰ wrap ਕਰਦਾ ਹੈ: ਦੋੋ fallback pools ਹਾਲੇ ਮੌਜੂਦ ਨਹੀਂ, ਇਸ ਕਰਕੇ core construct
  // ਕੋਈ buffer storage allocate ਨਹੀਂ ਕਰਦੀ।
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // ਪਹਿਲੀ local borrow 'ਤੇ arena pool ਬਣਾਇਾ ਜਾਂਦਾ ਹੈ। ਕਿਉਂਕਿ ਇਹ already entered core context ਵਿੱਚ ਹੈ, pool ਆਪਣਾ
  // 1 Hz reclaim hook register ਕਰਦਾ ਹੈ।
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` request size 'ਤੇ ਸਮਰੱਥ ਘੱਟੋ-ਘੱਟ size class ਚੁਣਦਾ ਹੈ।
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Driver-managed receive pool backend ਪਹਿਲੀ borrow 'ਤੇ ਬਣਾਉਂਦਾ ਹੈ, ਫਿਰ cache ਕਰਦਾ ਹੈ; creation fail ਦਾ ਨਤੀਜਾ cache ਨਹੀਂ ਕੀਤਾ ਜਾਂਦਾ।
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Options Copy ਕਰਨਯੋਗ builder ਹੈ, contract ਦੇ `SockCfg` ਨੂੰ wrap ਕਰਦਾ ਹੈ।
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` linear handle ਹੈ: adopt ਉਸਨੂੰ consume ਕਰਦਾ ਅਤੇ current core 'ਤੇ register ਕਰਦਾ ਹੈ, ਇਸ ਕਰਕੇ ਇੱਕੋ descriptor
  // ਦੋ ਵਾਰ adopt ਨਹੀਂ ਕੀਤਾ ਜਾ ਸਕਦਾ।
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

## ਡਿਜ਼ਾਈਨ ਪਿਛੋਕੜ

Standard library ਦੇ `ToSocketAddrs` ਟੈਕਸਟ ਨੂੰ domain name resolution ਨੂੰ ਸੌਂਪਦਾ ਹੈ, allocate ਕਰ ਸਕਦਾ ਹੈ, block ਕਰ ਸਕਦਾ ਹੈ, ਅਤੇ numeric parsing ਨਾਲ name parsing ਨੂੰ ਇੱਕੋ path 'ਤੇ ਜੋੜਦਾ ਹੈ। `hio_net` ਸਿਰਫ਼ numeric ਐਡਰੈਸ ਹੀ handle ਕਰਦਾ ਹੈ: ਟੈਕਸਟ ਆਨ-ਸਾਈਟ `SocketAddr::parse` ਨੂੰ ਸੌਂਪੀ ਜਾਂਦੀ ਹੈ, domain name strings ਉਪਰਲੇ layer ਦੇ `hio_dns` ਲਈ ਛੱਡੇ ਜਾਂਦੇ ਹਨ। `ToSockAddr` trait ਰਾਹੀਂ ਟੈਕਸਟ, `SocketAddr`, ਐਡਰੈਸ ਅਤੇ port tuples, ਅਤੇ arrays ਵਰਗੇ sources ਨੂੰ unified ਕਰਦਾ ਹੈ, protocol code ਨੂੰ ਕੋਲਰ ਨੇ ਕਿਹਾ type ਦਿੱਤਾ ਉਹ ਫ਼ਰਕ ਕਰਨ ਦੀ ਲੋੜ ਨਹੀਂ; `SingleAddrIter` ਇੱਕੋ result ਨੂੰ iterator form ਵਿੱਚ ਵਾਪਸ ਕਰਨਾ ਸੰਭਵ ਬਣਾਉਂਦਾ ਹੈ, box ਕਰਨ ਜਾਂ `Vec` allocate ਕਰਨ ਤੋਂ ਬਿਨਾਂ।

ਬਫ਼ਰ ਪੂਲ ਦੀ ਚੋਣ ਇਸ 'ਤੇ ਨਿਰਭਰ ਕਰਦੀ ਹੈ ਕਿ ਕਨੈਕਸ਼ਨ ਅਸਲ 'ਚ ਮੈਨੇਜਡ ਰਿਸੀਵ ਵਰਤਦਾ ਹੈ ਜਾਂ ਨਹੀਂ। ਸਿਰਫ਼ ਆਮ ਸੌਕਟ ਰਾਜ਼ ਕਰਨ ਵਾਲਾ ਪ੍ਰੋਗਰਾਮ ਡ੍ਰਾਈਵਰ ਪੂਲ ਦੀ ਲੋੜ ਨਹੀਂ ਰੱਖਦਾ, ਅਤੇ ਥੋੜ੍ਹਾ ਪ੍ਰੋਟੋਕੋਲ ਪਾਰਸਿੰਗ ਕਰਨ ਵਾਲਾ ਪ੍ਰੋਗਰਾਮ ਵੱਡੇ ਏਰੀਨਾ ਦੀ ਲੋੜ ਨਹੀਂ ਰੱਖਦਾ। ਦੋ `OnceCell` ਨਿਰਮਾਣ ਸਮਾਂ ਪਹਿਲੀ ਬੋਰੋ ਤੱਕ ਟਾਲਦੇ ਹਨ, `NetBufPool::new` ਆਪਣੇ ਆਪ ਯੂਕ ਏਲਾਕੇਸ਼ਨ ਨਹੀਂ ਪੈਦਾ ਕਰਦਾ, `NetCore::new` ਸਿਰਫ਼ ਸਾਂਝੇ ਹੈਂਡਲ ਲਈ ਇੱਕ `Rc` ਏਲਾਕੇਟ ਕਰਦਾ ਹੈ; `driver_pool` ਦਾ ਫੇਲ੍ਹ ਨਤੀਜਾ ਸਲੌਟ 'ਚ ਲਿਖਿਆ ਨਹੀਂ ਜਾਂਦਾ, ਤਾਂ ਕਿ ਇੱਕ ਅਸਥਾਈ ਖ਼ਾਤਾ ਪੂਲ ਨੂੰ ਹਮੇਸ਼ਾ ਆਨਉਪਲਬਧ ਨਾ ਬਣਾ ਦੇਵੇ। ਡ੍ਰਾਈਵਰ ਪੂਲ ਬੈਕਐਂਡ ਵੱਲੋਂ ਨਿਰਧਿਸ਼ਟ ਬਲਾਕ ਗਿਣਤੀ ਅਨੁਸਾਰ ਏਲਾਕੇਟ ਹੁੰਦਾ ਹੈ, ਲੋਕਲ ਪੂਲ ਸਾਈਜ਼-ਕਲਾਸ ਅਨੁਸਾਰ ਏਰੀਨਾ ਮੈਪ ਕਰਦਾ ਹੈ, ਦੋਵੇਂ ਵਿਅਤਕਪਰਹੀ ਹਨ, ਇਸ ਲਈ ਇੱਕ ਦੂਜੇ ਨੂੰ ਟ੍ਰਿਗਰ ਨਹੀਂ ਕਰਦੇ।

ਏਰੀਨਾ ਟ੍ਰੈਫਿਕ ਬਰਸਤ ਦੇ ਦੌਰਾਨ ਵਧਦਾ ਹੈ, ਬਰਸਤ ਖ਼ਤਮ ਹੋਣ ਤੋਂ ਬਾਅਦ ਖ਼ਾਲੀ ਬਲਾਕ ਅਜੇ ਵੀ ਮੈਪ ਹੋਏ ਪੇਜ ਜ਼ੇਰੋਂ ਰੱਖਦੇ ਹਨ। ਹਰ ਕੋਰ 'ਚ ਪਹਿਲਾਂ ਤੋਂ ਈਗਜ਼ੈਕਿਊਟਰ ਦਾ ਰੀਕਲੈਮ tick ਹੈ, ਪੂਲ ਨੂੰ ਸਿਰਫ਼ `ReclaimHook` ਵਜੋਂ ਰਜਿਸਟਰ ਹੋਣਾ ਚਾਹੀਦਾ ਹੈ, ਆਪਣਾ ਆਪਣਾ ਟਾਈਮਰ ਜਾਂ ਬੈਕਗ੍ਰਾਊਂਡ ਥ੍ਰੇਡ ਦੀ ਲੋੜ ਨਹੀਂ; ਇੱਕ ਸੈਕੰਡ ਦਾ ਘੁਰਨਾ ਖ਼ਾਲੀ ਮੈਮੋਰੀ ਰੀਕਲੈਮ ਕਰਨ ਲਈ ਯਾਤਾ ਹੈ, ਤੇ ਰੀਕਲੈਮ ਆਪਣਾ ਆਪ ਬੋਧ ਨਹੀਂ ਬਣਦਾ। ਰੀਕਲੈਮ ਈਗਜ਼ੈਕਿਊਟਰ 'ਤੇ ਲੱਗਦਾ ਹੈ, ਪੂਲ 'ਤੇ ਨਹੀਂ: ਖ਼ਾਲੀ-ਮੈਦਾਨੀ ਨਿਰਣ ਲਈ ਇੱਕੋ ਕਲਾਕ ਸਰੋਤ ਹੈ, ਪੂਲ ਆਪਣੇ ਆਪ ਟਾਈਮਰ ਨਹੀਂ ਰੱਖਦਾ, ਤੇ ਆਪਣੇ ਆਪ ਕੋਈ ਚੱਲਦਾ ਲੂਪ 'ਚ ਹੋਣ ਦਾ ਫ਼ਰਜ਼ ਵੀ ਨਹੀਂ ਰੱਖਦਾ।

ਸੌਕਟ ਡਿਸਕ੍ਰਿਪਟਰ ਸਿਰਫ਼ ਇੱਕ ਵਾਰ ਰਜਿਸਟਰ ਹੋ ਸਕਦਾ ਹੈ, `Unbound` ਖਪਤ-ਧਾਰਿਤ `adopt` ਰਾਹੀਂ ਇਹ ਸੰਦਰਭ ਟਾਈਪ ਸਿਸਟਮ 'ਚ ਲਿਖਦਾ ਹੈ: ਹੈਂਡਲ value-ਧਾਰਿਤ ਹੋਕੇ ਟਰਾਂਸਫ਼ਰ ਹੁੰਦਾ ਹੈ, ਏਡਾਪਟ ਤੋਂ ਬਾਅਦ ਮੂਲ ਮੁੱਲ ਮੌਜੂਦ ਨਹੀਂ ਰਹਿੰਦਾ। ਪੂਲ ਸਟੇਟ ਸਿੰਗਲ-ਕੋਰ ਦਾ ਹੈ, `NetBufPool` ਦਾ `!Send + !Sync` ਕ੍ਰੋ-ਥ੍ਰੇਡ ਸ਼ੇਰਿੰਗ ਨੂੰ ਕੰਪਾਈਲ ਏਰਰ ਬਣਾ ਦਿੰਦਾ ਹੈ; ਕ੍ਰੋ-ਕੋਰ 'ਤੇ ਸਿਰਫ਼ `Unbound` ਮੂਵ ਹੁੰਦਾ ਹੈ, ਜਿਸਦਾ ਮੂਲ ਹੈਂਡਲ `Send` ਹੈ। ਇਸ ਤਰ੍ਹਾਂ ਕੋਈ ਐਟਮਿਕ ਕਾਊਂਟ ਜਾਂ ਲਾਕ ਦੀ ਲੋੜ ਨਹੀਂ, ਸਹੀ ਨਿਯਮ ਮਲਕੀਅਤ ਵੱਲੋਂ ਗਰੰਟੀਦਾ ਹੈ, ਸਿੰਕਰੋਨਾਈਜ਼ੇਸ਼ਨ ਪ੍ਰਿਮਿਟਿਵਾਂ ਵੱਲੋਂ ਨਹੀਂ।

## ਪ੍ਰਭਾਵਸ਼ੀਲਤਾ ਮਿਲਾਨ ਵੇਰਵੇ

${ ./bench/detail.md }
