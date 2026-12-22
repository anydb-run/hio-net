# hio_net

The common foundation of the hio network stack. It places the parts shared across all transport backends at the same layer: in-place parsing of address literals, per-core lazily created buffer pools, socket option builders, and linear socket handles not yet adopted by any core.

The interfaces are designed around a single-core event loop. `NetCore<D>` holds a driver and a buffer pool; `Unbound<D>` represents a configured but unregistered socket; `ToSockAddr` parses numeric addresses only without performing DNS lookups.

`std` is enabled by default and used solely for converting between `NetError` and `std::io::Error`; when disabled, the crate builds under `no_std + alloc`. The `ext` feature is forwarded by the upper-level facade to unlock extended socket options.

## Performance Evaluation

${ ./bench.md }

## Core Features

- Zero-allocation address parsing: `to_sock_addr` and `first_sock_addr` on `ToSockAddr` parse text in place into `SocketAddr` without DNS resolution. `SingleAddrIter` stores its result in a stack-allocated `Option<SocketAddr>`; `size_hint`, `count`, and `ExactSizeIterator::len` are all derived from that single field. Implementations cover `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]`, and `&T`. Malformed text returns `NetError::InvalidAddr`; an empty source returns `NetError::EmptyAddr`.
- Lazy buffer pools: `NetBufPool<D>` uses two `OnceCell`s to hold the driver-managed pool and the local arena pool respectively. `NetBufPool::new` and `NetCore::new` only set up empty slots without allocating any buffers; `driver_pool` calls `NetDriver::buf_pool_new` on first use, does not cache failures, and retries on the next call; `local_pool` creates the pool via `BufPool::with_cfg` on first use. `alloc(size)` picks the smallest `SizeClass` that can hold `size`; `alloc_class(class)` fetches the specified size class directly.
- 1 Hz reclaim hook: if the local pool is created while already inside a `hio_exec::CoreContext`, it wraps itself with `hio_exec::WeakReclaim` and registers as a `ReclaimHook`; the executor's per-second reclaim tick then invokes `on_reclaim` to release idle arena. The weak reference does not extend the pool's lifetime, and the hook becomes inert once the pool is dropped. `is_reclaim_registered` reports the registration result; a caller that creates the pool before entering the context may call the idempotent `register_reclaim` after entering to register retroactively—this call will not create a pool. `trim_idle_rss(now_ns)` manually triggers the same reclaim flow only when the pool already exists; a pool that was never created will not be created as a result. `NetBufPool` deregisters the hook on drop.
- Linear socket handle: `Unbound<D>` wraps `NetDriver::UnboundSock` and moves it across threads by value; `adopt` consumes the handle and calls `NetDriver::sock_adopt` on the target core, so the same descriptor cannot be registered twice. `OwnedSock<D>` is the owner of a registered handle, storing it in `ManuallyDrop` and releasing it synchronously on drop. `close` and `into_parts` instead hand the handle by value to the driver's completion callback or another wrapper. The options contract is `hio_trait::SockCfg`, whose copyable builder methods `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size`, `with_v6_only`, and `with_dont_frag` are all defined in the trait crate. `NetCore<D>` shares the driver and pool via two `Rc` instances, and `clone` only bumps the reference count.
- Shared split stream: `BorrowedHalf<D>` borrows the `NetCore` and the registered handle—no allocation, no change to reference counts. `OwnedHalf<D>` holds one `Rc` of a `SockDropGuard<D>`; when the last half is released, the handle is closed. `SockDropGuard` provides `split_pair`, `reunite_pair`, and `release`; `OwnedHalf::reunite` returns both halves as-is when the pairing fails. `ReuniteError<R, W>` retains both halves, and `Reunited<D>` yields the `core` and the `sock`. TCP and UDS define their respective read/write halves on top of this.
- Option and offload forwarding: `BorrowedHalf`, `OwnedHalf`, and `SockDropGuard` all implement `AsDriverSock` and `AsKtlsFd`, forwarding `ktls_supported`, `ktls_raw_fd`, and `install_ktls` to the registered handle so that upper-layer kTLS offload need not be aware of the split layout.
- Low coupling and no thread synchronization: Except for `thiserror`, the crate depends only on `hio_trait`, `hio_buf`, and `hio_exec`, and does not depend on `hio_sync`, `hio_dns`, or protocol/idle batch watch crates. `NetBufPool` uses `PhantomData<*mut ()>` to maintain `!Send + !Sync`, and `NetCore<D>` inherits the same constraints through its `Rc<NetBufPool<D>>`; ownership of `Unbound<D>` is the only thing moved across threads. The pool's internal state is organized using `Rc`, `Cell`, and `RefCell`, with no atomic operations or locks; `hio_tcp::idle` batches handle teardown solely by decomposing this layer's `NetCore` and `OwnedSock`.

## File layout

- `src/lib.rs`: module declarations, crate-level documentation, global lint constraints, and crate-root re-exports.
- `src/error.rs`: the failure variants of `NetError`, the `Result<T>` alias, and the conversion to `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter`, and all address-source implementations.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP`, and `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `Unbound<D>`, `OwnedSock<D>`, and `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, `BorrowedHalf<D>`, `OwnedHalf<D>`, `Reunited<D>`, and the generic `ReuniteError<R, W>`, as well as the `stream_halves!` macro (generates four halves at once along with their `reunite` and trait forwarding), `forward_half!`, `read_half_impl!`, `read_vec_half_impl!`, `write_half_impl!`, and `write_vec_half_impl!`.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent`, and `DEFAULT_BACKLOG`, shared by TCP and UDS listeners. The serial loop terminates only when accepting fails; a handler failure affects only its own connection, and `serve_with` passes each handler failure to the callback.
- `examples/net_base.rs`: a complete walkthrough of address parsing, lazy buffer pools, and unbound sockets.

## Usage and interfaces

The following fully runnable example corresponds to `examples/net_base.rs`:

```rust
//! Resolves socket addresses in place, borrows lazily created pool buffers, and adopts linear unbound sockets on a single core.

#![expect(
  clippy::disallowed_macros,
  reason = "the example prints its result to stdout"
)]
use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockCfg, SockType};

/// Resolves text and value sources without touching the heap.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Text literals are parsed in place: no DNS queries are performed and no intermediate strings are created. IPv4 and IPv6
  // literals share the same entry point.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // The address value and port already exist in memory; the tuple source merely wraps them in a `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Creates the two pools on first use and adopts an unbound socket.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` wraps an uninitialized pool: neither backing pool exists yet, so constructing the core
  // does not allocate any buffer storage.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // The arena pool is created only on the first local borrow. Because this occurs within an entered core context, the pool also registers
  // its 1 Hz reclamation hook.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // The local pool selects the smallest size class that can accommodate the request size.
  let sized = core
    .pool()
    .local_pool()
    .alloc_for(3000)
    .expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // The driver-managed receive pool is created by the backend on first borrow and cached thereafter; failed creation results are not cached.
  let pool = core.driver_pool()?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP.get()));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN.get() as usize);
  assert!(core.pool().is_driver_init());

  // The options follow the contract's `SockCfg` builder.
  let cfg = SockCfg::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &cfg)?;

  // `Unbound` is a linear handle: adopting it consumes the handle and registers it with the current core, so the same descriptor cannot be
  // adopted twice.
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

## Design Rationale

The standard library's `ToSocketAddrs` hands text to DNS resolution, which may allocate and may block, and it binds numeric parsing and name resolution to the same code path. `hio_net` handles only numeric addresses: text is passed in place to `SocketAddr::parse`, while domain-name strings are left to the higher-level `hio_dns`. `ToSockAddr` unifies text, `SocketAddr`, address-and-port tuples, arrays, and other sources behind a single trait, so protocol code need not care which form the caller supplied; `SingleAddrIter` lets a single result be returned as an iterator without boxing or allocating a `Vec`.

Whether a buffer pool is needed depends on whether a connection actually uses managed receiving. Programs that only send and receive over plain sockets need no driver pool; programs doing a little protocol parsing need no large arena either. The two `OnceCell`s defer creation to the first borrow: `NetBufPool::new` itself performs no heap allocation, and `NetCore::new` allocates only one `Rc` for the shared handle. A failed `driver_pool` result is not written into the slot, so a transient error cannot render the pool permanently unavailable. The driver pool is allocated by the backend as a fixed number of blocks; the local pool maps arenas by size class. Their purposes differ, so one never triggers the other.

Arenas grow during traffic bursts but the idle blocks still hold their mapped pages after the burst ends. Each core already has the executor's reclaim tick, so the pool only needs to register as a `ReclaimHook` — no built-in timer or background thread required. A one-second granularity is enough to reclaim idle memory without reclaim becoming a burden in itself. Reclaim is attached to the executor rather than the pool: idle detection has a unified clock source, the pool does not need to hold a timer, and it does not need to assume it sits inside a running loop.

A socket descriptor can only be registered once; `Unbound` encodes this constraint into the type system through its consuming `adopt`: the handle is passed by value and ceases to exist after adoption. Pool state belongs to a single core, so `NetBufPool`'s `!Send + !Sync` turns cross-thread sharing into a compile-time error; across cores only `Unbound` is moved, and the raw handle it carries is `Send`. No atomic counters or locks are needed — correctness is guaranteed by ownership rather than synchronization primitives.

## Performance Evaluation Details

${ ./bench/detail.md }
