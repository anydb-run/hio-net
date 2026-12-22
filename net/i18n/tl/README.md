# hio_net

Pangkalahatang batayan ng hio network stack. Itinatag dito ang mga bahaging ginagamit nang sabay ng mga transport backend: ang in-place na pag-parse ng address literals, ang buffer pool na nag-iinstantiate nang lazy bawat core, ang socket option builder, at ang linear na socket handle na hindi pa kinukuha ng alinmang core.

Ang interface ay dinisenyo para sa single-core event loop. Ang `NetCore<D>` ay may driver at isang buffer pool, ang `Unbound<D>` ay isang configured ngunit hindi pa naka-register na socket, at ang `ToSockAddr` ay nag-parse lamang ng numeric address, walang domain name lookup.

## Pagsusuri ng Pagganap

${ ./bench.md }

## Mga Pangunahing Katangian

- Zero-allocation address parsing: Ang `to_sock_addr` at `first_sock_addr` ng `ToSockAddr` ay nag-parse ng text sa in-place upang maging `SocketAddr`, walang domain resolution. Ang `SingleAddrIter` ay nag-i-store ng resulta sa stack sa isang `Option<SocketAddr>`, at ang `size_hint`, `count`, at `ExactSizeIterator::len` ay lahat nagmumula sa isang field na ito. Na-implement ang `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]`, at `&T`; kung invalid ang text ay `NetError::InvalidAddr`, kung walang source ay `NetError::EmptyAddr`.
- Lazy buffer pool: Ang `NetBufPool<D>` ay gumagamit ng dalawang `OnceCell` upang i-save ang driver-managed pool at local arena pool. Ang `NetBufPool::new` at `NetCore::new` ay nagtatag lamang ng empty slots, walang allocation ng buffer; ang `driver_pool` ay una sa unang tawag ay hihingi mula sa `NetDriver::buf_pool_new`, kung mag-fail ay hindi ma-cache, susubukang muli sa susunod na tawag; ang `local_pool` ay una sa unang tawag ay gagawa ng pool gamit ang `BufPool::with_cfg`. Ang `alloc(size)` ay pumipili ng pinakamaliit na `SizeClass` na kayang lumubog sa `size`, ang `alloc_class(class)` ay direkta nang kumuha ng tinukoy na size class.
- 1 Hz na reclaim hook: Kapag ang local pool ay nilikha na loob ng `hio_exec::CoreContext`, ire-rehistro ito bilang `ReclaimHook` gamit ang `hio_exec::try_register_reclaim`, at ang bawat-segundo na reclaim tick ng executor ay tatawag ng `on_reclaim` upang i-release ang idle na arena. Ipinapalo ng `is_reclaim_registered` ang resulta ng pagrehistro; kapag hindi pa nasa loob ng context, mananatili ang pool na hindi rehistrado, kaya maaari pang i-build ang pool bago ang startup loop. Tinutugaw ng `trim_idle_rss(now_ns)` ang parehong reclaim process kung umiiral na ang pool; ang hindi pa nilikhang pool ay hindi maglilikha dahil rito. Tinatanggal ng `NetBufPool` ang hook sa pagka-destruct.
- Linear na socket handle: Ang `Unbound<D>` ay nag-wrapping ng `NetDriver::UnboundSock`, na inilalagay by value sa ibang thread; kinukuha ng `adopt` ang handle at tinatawag ang `NetDriver::sock_adopt` sa target core, kaya hindi maaaring rehistro ang isang descriptor nang dalawang beses. Ang `OwnedSock<D>` ang tagapagmay-ari ng narehistrong handle, iniiwan ito sa `ManuallyDrop`, naka-synchronous ang pag-release sa pagka-destruct; ang `close` at `into_parts` naman ay nagbibigay ng handle by value sa completion callback ng driver o sa ibang wrapper. Ang `SockOpt` ay isang copyable na builder para sa `SockCfg`, nag-aalok ng `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` at `with_v6_only`; ang dalawang batch setting method naman ay direktang gumagamit ng implementasyon ng `SockCfg`. Ginagamit ng `NetCore<D>` ang dalawang `Rc` upang i-share ang driver at pool; ang `clone` ay nagdaragdag lang ng reference count.
- Mababang coupling at walang thread synchronization: Ang crate ay may dependency lamang sa `thiserror` na kasama ang `hio_trait`, `hio_buf` at `hio_exec`; walang dependency sa `hio_sync`, `hio_dns` o anumang protocol crate. Pinapanatili ng `NetBufPool` ang `!Send + !Sync` gamit ang `PhantomData<*mut ()>`; tinuturo ng `NetCore<D>` ang parehong constraint sa pamamagitan ng kanyang `Rc<NetBufPool<D>>`; ang paglipat sa ibang thread ay para lamang sa ownership ng `Unbound<D>`. Ang estado sa loob ng pool ay naka-organisa gamit ang `Rc`, `Cell` at `RefCell`, walang atomic na instruksyon o locks.

## Pagkakaayos ng mga File

- `src/lib.rs`: Mga module declaration, crate-level docs, global lint constraints, at crate root re-exports.
- `src/error.rs`: Mga failure branch ng `NetError`, `Result<T>` type alias, at conversion pau `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter`, at lahat ng address source implementations.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP`, at `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` at `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, pangkalahatang `ReuniteError<R, W>`, at ang dalawang macro: `forward_half!` at `split_io!`; ang borrowed/owned na kalahati at ang read/write trait implementations para sa TCP at UDS ay inilalagay gamit ang mga ito.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` at `DEFAULT_BACKLOG`, ginagamit nang sabay ng TCP at UDS listeners. Ang serial loop ay nagtatapos lamang kapag nabigo ang acceptance; ang pagkabigo ng processor ay nakaka-apekto lamang sa sariling koneksyon nito; iniiwan ng `serve_with` bawat pagkabigo ng processor sa callback.
- `examples/net_base.rs`: Buong demo ng address parsing, lazy buffer pool, at unbound socket.

## Paggamit at Interface

Ang sumusunod na full runnable example ay tumutugma sa `examples/net_base.rs`:

```rust
//! In-place na pag-parse ng socket address, pag-borrow ng lazily na nilikhang pool buffer, at pagkuha ng linear na unbound socket sa isang core.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Pag-parse ng text at value sources, walang paksa sa heap.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // In-place na pag-parse ng text literals: walang DNS query at walang intermediate string. Ang IPv4 at IPv6
  // literals ay may iisang entry point.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Ang address value at port ay nasa memory na; ang tuple source ay nag-wrapping lang nito bilang `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Sa unang paggamit, nilikha ang dalawang pool at kinuha ang isang unbound socket.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // Ang `NetCore::new` ay nag-wrapping ng isang hindi pa na-init na pool: walang fallback pool pa, kaya ang paghuhubog ng core
  // ay walang binibigyang buffer storage.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Sa unang local na borrow, nilikha ang arena pool. Dahil nasa loob na ng kernel context, rehistrado rin ng pool
  // ang kanyang 1 Hz na reclaim hook.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // Ang `alloc` ay kumukuha ng pinakamaliit na size class na makakainay ng hiniling na laki.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Ang driver-managed na receive pool ay nililikha ng backend sa unang borrow, at nakaka-cache pagkatapos; hindi naka-cache ang resulta ng pagkabigo sa paglikha.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Ang options ay copyable na builder na nag-wrapping ng contract na `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // Ang `Unbound` ay linear na handle: ang pagkuha ay kumukuha nito at nagrerehistro sa kasalukuyang core, kaya ang isang descriptor ay hindi
  // maaaring kinuhan nang dalawang beses.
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

## Design Background

Ang `ToSocketAddrs` ng standard library ay ipinapasa ang text sa domain name resolution, maaaring mag-allocate at maaaring mag-block, at pinagsasama ang numeric parsing at name resolution sa isang path lamang. Ang `hio_net` ay humahawak lamang ng numeric na address: inilalagay ang text sa `SocketAddr::parse` in-place, at ang domain name string ay pinapasa sa upper-layer na `hio_dns`. Ang `ToSockAddr` ay ginagamit ang trait upang i-unify ang text, `SocketAddr`, address at port tuples, at arrays; hindi kailangan ng protocol code na ilarawan kung anong uri ang ibinigay ng caller. Ang `SingleAddrIter` ay nagpapahusay na maaaring ibalik ang single result bilang iterator, nang walang boxing o allocation ng `Vec`.

Ang pagpili ng buffer pool ay nakadepende sa kung ang connection ay talagang gumagamit ng managed receive. Ang mga program na nag-aalloc lamang ng ordinaryong socket ay hindi kailangan ng driver pool, at ang mga program na nagpapa-lilimit lamang ng protocol parsing ay hindi kailangan ng malaking arena. Ang dalawang `OnceCell` ay humihila ng creation hanggang sa unang borrow, ang `NetBufPool::new` ay hindi nagpapaturot ng heap allocation, ang `NetCore::new` ay nag-aalloc lamang ng isang `Rc` para sa shared handle; ang failure result ng `driver_pool` ay hindi naka-sulat sa slot, upang hindi mag-permanent na unavailable ang pool dahil sa isang transient error. Ang driver pool ay na-alloc ng backend sa fixed block count, ang local pool ay nag-mamap ng size class sa arena, magkaiba ang layunin nila, kaya hindi sila mag-trigger sa bawat isa.

Ang arena ay lumalaki sa traffic burst, pagkatapos ng burst ang idle blocks ay nagsasalo pa rin ng mapped pages. Bawat core ay may reclaim tick ng executor, ang pool ay kailangan lamang magrehistro bilang `ReclaimHook`, hindi kailangan ng sariling timer o background thread; ang one-second granularity ay sapat na para reclaim ng idle memory, at hindi mabubulong ang reclaim na sarili. Ang reclaim ay nakakabit sa executor hindi sa pool: ang idle detection ay may unified clock source, ang pool ay hindi kailangang mag-imbak ng timer, at hindi kailangang mag-assume na nasa loob ng isang running loop.

Ang socket descriptor ay maaaring i-register lamang isang beses, ang `Unbound` ay gumagamit ng consuming `adopt` upang i-encode ang constraint na ito sa type system: ang handle ay napapasa by-value, pagkatapos ng adoption ay hindi na umiiral ang orihinal na value. Ang pool state ay nakauwi sa single core, ang `!Send + !Sync` ng `NetBufPool` ay nagpapatago sa compile-time ng cross-thread sharing; ang cross-core ay i-move lamang ng `Unbound`, ang raw handle na naging-posses nito ay `Send`. Kaya walang atomic counter o locks, ang correctness ay natataguyangan ng ownership hindi ng synchronization primitives.

## Detalye ng Pagsusuri ng Pagganap

${ ./bench/detail.md }
