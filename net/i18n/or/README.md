# hio_net

hio ନେଟୱର୍କ ଷ୍ଟାକ୍‌ର ସାଧାରଣ ମୂଳଭୂମି। ଏହା ବିଭିନ୍ନ ଟ୍ରାନ୍ସଫର୍ ବାକେଣ୍ଡ୍‌ର ସାଧାରଣ ଅଂଗଗୁଡ଼ିକୁ ଗୋଟିଏ ସ୍ତରରେ ସଂଗଠିତ କରେ: ଆଡ୍ରେସ୍ ଲିଟରାଲ୍‌ର ଇନ୍-ପ୍ଲେସ୍ ପାର୍ସିଂ, କର୍-ପ୍ରତି ନିଗଳକରୀ ଭାବେ ସୃଷ୍ଟି ହେଉଥିବା ବଫର ପୁଲ୍, ସକେଟ୍ ଅପ୍ସନ୍ ବୁଇଲ୍ଡର, ଏବଂ ଯେକୌଣସି କର୍ ଦ୍ୱାରା ଧାରଣ ନହୋଇଥିବା ରେଖୀୟ ସକେଟ୍ ହ୍ୟାଣ୍ଡଲ୍।

ଅନ୍ତରଘଟକ ଏକ-କୋର ଏଭେଣ୍ଟ ଲୁପ୍ ଚାରିପାଖରେ ଡିଜାଇନ୍ କରାଯାଇଛି। `NetCore<D>` ଏକ ଡ୍ରାଇଭର ଏବଂ ଏକ ବଫର ପୁଲ ପାଳନ କରେ, `Unbound<D>` ବିନିୟୋଜିତ କିନ୍ତୁ ଅପଞ୍ଜୀକୃତ ସୋକେଟ୍‌କୁ ସୂଚାଏ, `ToSockAddr` କେବଳ ସାଂଖ୍ୟିକ ଆଡ୍ରେସ୍ ପାର୍ସ କରେ, ଡୋମେନ୍ ନାମ ଅନୁସନ୍ଧାନ କରେ ନାହିଁ।

## ପ୍ରଦର୍ଶନ ମୂଲ୍ୟାଙ୍କନ

${ ./bench.md }

## ମୂଳ ଲକ୍ଷଣ

- ଶୂନ-ଏଲୋକେସନ୍ ଆଡ୍ରେସ୍ ପାର୍ସିଂ: `ToSockAddr` ର `to_sock_addr` ଏବଂ `first_sock_addr` ଟେକ୍ଷ୍ଟକୁ ସ୍ଥାନିକ ଭାବରେ `SocketAddr` ରେ ପାର୍ସ କରେ, ଡୋମେନ୍ ନାମ ପ୍ରତିଦୃଷ୍ଟି କରେ ନାହିଁ। `SingleAddrIter` ଫଳାଫଳକୁ ଷ୍ଟାକ୍‌ରେ ଥିବା `Option<SocketAddr>` ରେ ସଂରକ୍ଷଣ କରେ, `size_hint`, `count` ଏବଂ `ExactSizeIterator::len` ଏହି ଏକ ଫିଲ୍ଡରୁ ନିଷ୍କରିତ ହୁଏ। `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` ଏବଂ `&T` ପାଇଁ ଅବସ୍ଥିତ; ଅବ୍ଯବସ୍ଥା ଟେକ୍ଷ୍ଟ ପାଇଁ `NetError::InvalidAddr` ଫିରୟାଏ, ଉତ୍ସ ଖାଲି ହେଲେ `NetError::EmptyAddr` ଫିରୟାଏ।
- ଦୃସ୍ତ ବଫର ପୁଲ: `NetBufPool<D>` ଦୁଇଟି `OnceCell` ବ୍ୟବହାର କରି ଡ୍ରାଇଭର-ସମ୍ପାଦିତ ପୁଲ ଏବଂ ସ୍ଥାନୀୟ àreana ପୁଲକୁ ପୃଥକ ଭାବରେ ସଂରକ୍ଷଣ କରେ। `NetBufPool::new` ଏବଂ `NetCore::new` କେବଳ ଖାଲି ସ୍ଳୋଟ୍ ସୃଷ୍ଟି କରେ, କୌଣସି ବଫର ଏଲୋକେସନ୍ କରେ ନାହିଁ; `driver_pool` ପ୍ରଥମ କଲ୍‌ରେ ହିଁ `NetDriver::buf_pool_new` କୁ ଆବେଦନ କରେ, ବିଫଳ ହେଲେ କେଶ୍‌ କରେ ନାହିଁ, ପରବର୍ତ୍ତୀ କଲ୍‌ରେ ପୁଣି ପ୍ରୟାସ କରେ; `local_pool` ପ୍ରଥମ କଲ୍‌ରେ ହିଁ `BufPool::with_cfg` ଦ୍ୱାରା ପୁଲ ସୃଷ୍ଟି କରେ। `alloc(size)` `size`କୁ ଧାରଣ କରିପାରୁଥିବା ସାନତମ `SizeClass` ଚୟନ କରେ, `alloc_class(class)` ସିଧାସଳଖ ନିର୍ଦ୍ଦିଷ୍ଟ ସାଇଜ୍ କ୍ଲାସ୍ ନିଏ।
- ୧ Hz ପୁନର୍ଲଭ୍ୟ ଡେଗ: ଲୋକାଲ୍ ପୁଲ୍ ସୃଷ୍ଟି ସମୟରେ ଯଦି `hio_exec::CoreContext`-ରେ ପ୍ରବେଶ କରିଥାଏ, ତେବେ `hio_exec::try_register_reclaim` ମାଧ୍ୟମରେ `ReclaimHook` ଭାବେ ନିବେଦିତ ହୁଏ, ଏବଂ ଏକ୍ସେକ୍ୟୁଟରର ପ୍ରତି-ସେକେଣ୍ଡ ପୁନର୍ଲଭ୍ୟ tick ପରେ `on_reclaim` ଡାକି ମୁକ୍ତ arena ଛାଡ଼େ। `is_reclaim_registered` ନିବେଦନ ଫଳାଫଳ ଦର୍ଶାଏ; ସଂସ୍ପର୍ଶରେ ପ୍ରବେଶ କରାଯାଇ ନଥିଲେ ପୁଲ୍ ଅନୁଦାପଣ ରହେ, ଏବଂ ବୁଟ୍ ଲୁପ୍ ପୂର୍ବରୁ ପୁଲ୍ ସୃଷ୍ଟି କରାଯାଇପାରେ। `trim_idle_rss(now_ns)` ଯେଦି ପୁଲ୍ ପୂର୍ବରୁ ସୃଷ୍ଟି ହୋଇଛି, ସେହି ପୁନର୍ଲଭ୍ୟ ପ୍ରକ୍ରିୟାକୁ ପର୍ଯ୍ୟାୟକ୍ରମେ ପ୍ରାରମ୍ଭ କରେ; ଅସୃଷ୍ଟ ପୁଲ୍ ଏହା ଦ୍ୱାରା ସୃଷ୍ଟି ହୁଏ ନାହିଁ; `NetBufPool` ବିଭାଜିତ ହେବାର ସମୟରେ ଡେଗ ଅନୁଦାପଣ ହୁଏ।
- ରେଖୀୟ ସକେଟ୍ ହ୍ୟାଣ୍ଡଲ୍: `Unbound<D>` `NetDriver::UnboundSock`‌କୁ ଆବରଣ କରେ, ମୂଲ୍ୟ-ପ୍ରତି ଥ୍ରେଡ୍-କ୍ରମେ ସ୍ଥାନାନ୍ତର କରେ; `adopt` ହ୍ୟାଣ୍ଡଲ୍‌କୁ ଖପା କରେ ଏବଂ ଟାର୍ଗେଟ୍ କର୍‌ରେ `NetDriver::sock_adopt` ଡାକେ, ତେଣୁ ସମାନ ଦେସ୍କ୍ରିପ୍ଟରକୁ ଦୁଇ ଥର ନିବେଦିତ କରାଯାଇପାରିବ ନାହିଁ। `OwnedSock<D>` ନିବେଦିତ ହ୍ୟାଣ୍ଡଲ୍‌ର ମାଲିକ, ହ୍ୟାଣ୍ଡଲ୍‌କୁ `ManuallyDrop`-ରେ ରଖେ, ବିଭାଜନ ସମୟରେ ପର୍ଯ୍ୟାୟକ୍ରମେ ମୁକ୍ତ କରେ, `close` ଓ `into_parts` ହ୍ୟାଣ୍ଡଲ୍‌କୁ ମୂଲ୍ୟ-ପ୍ରତି ଡ୍ରାଇଭରର ସମ୍ପୂର୍ଣ୍ଣତା କଲବ୍ୟାକ୍ କିମ୍ବା ଅନ୍ୟ ଏକ ଆବରଣକୁ ଦିଏ। `SockOpt` `SockCfg`‌ର କପୀ-ଯୋଗ୍ୟ ବୁଇଲ୍ଡର, ଯାହା `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` ଓ `with_v6_only` ପ୍ରଦାନ କରେ; ଉଭୟ ବ୍ୟାଚ୍ ସେଟ୍‌ଅପ୍ ମେଥଡ୍ `SockCfg`‌ର ଅବପୂଳକରୁ ସିଧାସଳଖ ପ୍ରୟୋଗ କରେ। `NetCore<D>` ଦୁଇଟି `Rc` ଦ୍ୱାରା ଡ୍ରାଇଭର ଓ ପୁଲ୍ ସହଭାଗ କରେ, `clone` କେବଳ ପ୍ରତିକୋଷୀ ଗଣନା ବୃଦ୍ଧି କରେ।
- ନିମ୍ନ କପ୍ଲିଂ ଓ ଥ୍ରେଡ୍-ସିଙ୍କ୍ ନାହିଁ: crate `thiserror`-ର ବ୍ୟତୀତ କେବଳ `hio_trait`, `hio_buf` ଓ `hio_exec` ଉପରେ ନିର୍ଭର କରେ, `hio_sync`, `hio_dns` କିମ୍ବା ପ୍ରୋଟୋକଲ୍ crate ଉପରେ ନାହିଁ। `NetBufPool` `PhantomData<*mut ()>` ଦ୍ୱାରା `!Send + !Sync` ରଖେ, `NetCore<D>` ତାହାର ମଧ୍ୟସ୍ଥ `Rc<NetBufPool<D>>` ଦ୍ୱାରା ସେହି ସଂକେତ୍ ମାନିଥାଏ; ଥ୍ରେଡ୍-କ୍ରମେ କେବଳ `Unbound<D>` ମାଲିକୀର ସ୍ଥାନାନ୍ତର ହୁଏ। ପୁଲ୍-ଭିତ୍ରି ଅବସ୍ଥା `Rc`, `Cell` ଓ `RefCell` ଦ୍ୱାରା ସଂଗଠିତ, କୌଣସି ପରମାଣୁକ ନିର୍ଦ୍ଦେଶ ଓ ଲକ୍ ନାହିଁ।

## ଫାଇଲ୍ ବିନ୍ୟାସ

- `src/lib.rs`: ମଡ୍ୟୁଲ୍ ଘୋଷଣା, କ୍ରେଟ୍-ସ୍ତର ଦସ୍ତାବେଜ, ସାମଗ୍ରୀକ୍ ଲିଣ୍ଟ ସୀମା ଏବଂ କ୍ରେଟ୍ ମୂଳ ପୁନର୍-ଏକ୍ସପୋର୍ଟ।
- `src/error.rs`: `NetError` ର ବିଫଳ ଶାଖା, `Result<T>` ଅଲିଆସ୍ ଏବଂ `std::io::Error` କୁ ପରିବର୍ତ୍ତନ।
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` ଏବଂ ସମସ୍ତ ଆଡ୍ରେସ୍ ଉତ୍ସ ଅବସ୍ଥିତି।
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` ଏବଂ `DEFAULT_DRIVER_BUF_LEN`।
- `src/sock.rs`-ରେ: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` ଓ `NetCore<D>`।
- `src/split.rs`-ରେ: `SockDropGuard<D>`, ସାର୍ବଜନୀନ `ReuniteError<R, W>`, ଏବଂ `forward_half!`, `split_io!` ଘୋଷଣା; TCP ଓ UDS ଉଦଧାରଣ/ମାଲିକୀ ଅର୍ଦ୍ଧ ଓ ପାଠ/ଲେଖ trait ଅବପୂଳକରୁ ଏହି ମାଧ୍ୟମରେ ପ୍ରୟୋଗ ହୁଏ।
- `src/serve.rs`-ରେ: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` ଓ `DEFAULT_BACKLOG`, TCP ଓ UDS ଲିସେନର ସହଭାଗ। ସରଳ ଲୁପ୍ କେବଳ ଗ୍ରହଣ ବିଫଳତାରେ ସମାପ୍ତ ହୁଏ, ପ୍ରୋସେସର ବିଫଳତା କେବଳ ନିଜ ସେହି ସଂଯୋଗକୁ ପ୍ରଭାବିତ କରେ; `serve_with` ପ୍ରତ୍ୟେକ ପ୍ରୋସେସର ବିଫଳତାକୁ କଲବ୍ୟାକ୍‌କୁ ଦିଏ।
- `examples/net_base.rs`: ଆଡ୍ରେସ୍ ପାର୍ସିଂ, ଦୃସ୍ତ ବଫର ପୁଲ ଏବଂ ଅବିନ୍ଧନ ସୋକେଟ୍‌ର ସମ୍ପୂର୍ଣ୍ଣ ପ୍ରଦର୍ଶନ।

## ବ୍ୟବହାର ଓ ଇଣ୍ଟରଫେସ

ନିମ୍ନଲିଖିତ ସମ୍ପୂର୍ଣ୍ଣ ଚାଲୁଥିବା ଉଦାହରଣଟି `examples/net_base.rs` ସହ ଅନୁରୂପ:

```rust
//! ଆଡ୍ରେସ୍‌କୁ ଇନ୍-ପ୍ଲେସ୍ ପାର୍ସ୍ କରେ, ନିଗଳକରୀ ଭାବେ ସୃଷ୍ଟି ହୋଇଥିବା ପୁଲ୍ ବଫରକୁ ଉଦଧାରଣ କରେ, ଏବଂ ଗୋଟିଏ କର୍‌ରେ ରେଖୀୟ ଅବନ୍ଧିତ ସକେଟ୍‌କୁ ଧାରଣ କରେ।

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// ଟେକ୍ସଟ୍ ଓ ମୂଲ୍ୟ ଉତ୍ସକୁ ପାର୍ସ୍ କରେ, ହିପ୍ ସଂସ୍ପର୍ଶ ନ କରି।
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // ଟେକ୍ସଟ୍ ଲିଟରାଲ୍‌ର ଇନ୍-ପ୍ଲେସ୍ ପାର୍ସିଂ: DNS ଖୋଜ ନ କରେ, ମଧ୍ୟବୃତ୍ତ ଶବ୍ଦମାଳା ତିଆରି କରେ ନାହିଁ। IPv4 ଓ IPv6
  // ଲିଟରାଲ୍ ଗୋଟିଏ ଇନପୁଟ୍ ମାହାଦତ୍ୟ ବାହାରେ।
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // ଆଡ୍ରେସ୍ ମୂଲ୍ୟ ଓ ପୋର୍ଟ ପୂର୍ବରୁ ମେମୋରୀରେ ଅଛି, ଟ୍ୱୁପଲ୍ ଉତ୍ସ କେବଳ ଏହାକୁ `SocketAddr` ଭାବେ ଆବରଣ କରେ।
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// ପ୍ରଥମ ବ୍ୟବହାରରେ ଦୁଇଟି ପୁଲ୍ ସୃଷ୍ଟି କରେ ଏବଂ ଏକ ଅବନ୍ଧିତ ସକେଟ୍‌କୁ ଧାରଣ କରେ।
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` ଏକ ଅପ୍ରାଥମିକ ପୁଲ୍‌କୁ ଆବରଣ କରେ: ଦୁଇଟି ବ୍ୟାକଅପ୍ ପୁଲ୍ ଅବିତ୍ତି, ତେଣୁ କର୍ଣ୍ଣେଲ୍ ସୃଷ୍ଟି
  // କୌଣସି ବଫର୍ ସ୍ଥାନାନ୍ତର ନ କରେ।
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // ପ୍ରଥମ ଲୋକାଲ୍ ଉଦଧାରଣରେ arena ପୁଲ୍ ସୃଷ୍ଟି ହୁଏ। ଏହି ସମୟରେ ପୂର୍ବରୁ ପ୍ରବେଶ କରିଥିବା କର୍ଣ୍ଣେଲ୍ ସଂସ୍ପର୍ଶରେ ଥିବାରୁ, ପୁଲ୍ ନିଜକୁ
  // ୧ Hz ପୁନର୍ଲଭ୍ୟ ଡେଗ ଭାବେ ନିବେଦିତ କରେ।
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` ଅନୁରୋଧ ଆକାର ଧାରଣ କରିପାରୁଥିବା ସର୍ବନିମ୍ନ ଆକାର ପ୍ରକାର ଚୟନ କରେ।
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // ଡ୍ରାଇଭର ଦ୍ୱାରା ପ୍ରାପ୍ତ ପ୍ରାପ୍ତ ପୁଲ୍‌କୁ ବାକେଣ୍ଡ୍ ପ୍ରଥମ ଉଦଧାରଣରେ ସୃଷ୍ଟି କରେ, ପରେ କ୍ୟାଶ୍ କରେ; ସୃଷ୍ଟି ବିଫଳତାର ଫଳାଫଳ କ୍ୟାଶ୍ ହୁଏ ନାହିଁ।
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // ଅପ୍ସନ୍ ଏକ କପୀ-ଯୋଗ୍ୟ ବୁଇଲ୍ଡର, ଚୁକ୍ତି `SockCfg`‌କୁ ଆବରଣ କରେ।
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` ଏକ ରେଖୀୟ ହ୍ୟାଣ୍ଡଲ୍: ଧାରଣ ହେଲେ ଏହା ଖପା ଏବଂ ଉତ୍ତରୀ କର୍‌ରେ ନିବେଦିତ ହୁଏ, ତେଣୁ ସମାନ ଦେସ୍କ୍ରିପ୍ଟରକୁ
  // ଦୁଇ ଥର ଧାରଣ କରାଯାଇପାରିବ ନାହିଁ।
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

## ଡିଜାଇନ୍ ପୃଷ୍ଠଭୂମି

ସାଧାରଣ ଲାଇବ୍ରେରୀର `ToSocketAddrs` ଟେକ୍ସଟ୍‌କୁ ଡୋମେନ୍ ନାମ ପାର୍ସିଂକୁ ଦିଏ, ଯାହା ସ୍ଥାନାନ୍ତର କରିପାରେ, ଅବରୋଧ କରିପାରେ, ଏବଂ ସଂଖ୍ୟାତ୍ମକ ପାର୍ସିଂ ଓ ନାମ ପାର୍ସିଂକୁ ଗୋଟିଏ ପଥରେ ବାନ୍ଧି ରଖେ। `hio_net` କେବଳ ସଂଖ୍ୟାତ୍ମକ ଆଡ୍ରେସ୍‌ ଦାୟିତ୍ୱ ନେଏ: ଟେକ୍ସଟ୍‌କୁ ଇନ୍-ପ୍ଲେସ୍ ଭାବେ `SocketAddr::parse`-କୁ ଦିଏ, ଡୋମେନ୍ ନାମ ଶବ୍ଦମାଳାକୁ ଉତ୍ତରସ୍ଥ `hio_dns`-କୁ ଛାଡ଼ିଦିଏ। `ToSockAddr` trait ମାଧ୍ୟମରେ ଟେକ୍ସଟ୍, `SocketAddr`, ଆଡ୍ରେସ୍-ପୋର୍ଟ ଟ୍ୱୁପଲ୍ ଓ ଏକକ ଭାରାଦି ଉତ୍ସଗୁଡ଼ିକୁ ଏକୀକୃତ କରେ, ପ୍ରୋଟୋକଲ୍ କୋଡ୍‌କୁ ଡାକିବା ପାର୍ଶ୍ୱ ଦିଏ କେଉଁଟି ତାହା ଧ୍ୟାନ ଦେବାକୁ ପଡ଼େ ନାହିଁ; `SingleAddrIter` ଗୋଟିଏ ଫଳାଫଳକୁ ମଧ୍ୟ ଇଟେରେଟର ଆକୃତିରେ ଫେରାଇବାକୁ ଦିଏ, ବକ୍ସିଂ କିମ୍ବା `Vec` ସ୍ଥାନାନ୍ତର ନ କରି।

ବଫର ପୁଲ ଚୟନ ସଂଯୋଗୀ ସବୁ ବସ୍ତବରେ ହସ୍ତକୃତ ଅଭିଲମ୍ବନ ବ୍ୟବହାର କରୁଛି କି ନାହିଁ ସହ ନିର୍ଭର କରେ। କେବଳ ସାଧାରଣ ସୋକେଟ୍ ଦ୍ୱାରା ଅଭିଲମ୍ବନ-ପ୍ରସ୍ତାର କରୁଥିବା ପ୍ରୋଗ୍ରାମ୍‌କୁ ଡ୍ରାଇଭର ପୁଲ ଆବଶ୍ୟକ ନାହିଁ, କିଛି ପ୍ରୋଟୋକୋଲ୍ ପାର୍ସିଂ କରୁଥିବା ପ୍ରୋଗ୍ରାମ୍‌କୁ ମଧ୍ୟ ବଡ଼ àreana ଆବଶ୍ୟକ ନାହିଁ। ଦୁଇଟି `OnceCell` ସୃଷ୍ଟି ସମୟକୁ ପ୍ରଥମ ବୋଓର୍ଯୁ ପର୍ଯ୍ୟନ୍ତ ପଛକୁ ଠେଲାଏ, `NetBufPool::new` ନିଜେ କୌଣସି ହିପ୍ ଏଲୋକେସନ୍ କରେ ନାହିଁ, `NetCore::new` କେବଳ ସାଧାରଣ ହାଣ୍ଡଲ୍ ପାଇଁ ଏକ `Rc` ଏଲୋକେସନ୍ କରେ; `driver_pool` ର ବିଫଳ ଫଳାଫଳ ସ୍ଳୋଟ୍‌ରେ ଲେଖାଯାଏ ନାହିଁ, ଯେପର୍ଯ୍ୟନ୍ତ ଏକଥରୀୟ ତ୍ରୁଟି ପୁଲକୁ ସ୍ଥାୟୀ ଭାବରେ ଅସମ୍ଭବ କରିବ ନାହିଁ। ଡ୍ରାଇଭର ପୁଲ ବ୍ୟାକ୍‌ଏଣ୍ଡ୍ ଦ୍ୱାରା ନିର୍ଦ୍ଦିଷ୍ଟ ବ୍ଲକ୍ ସଂଖ୍ୟା ଅନୁସାରେ ଏଲୋକେସ୍ ହୁଏ, ସ୍ଥାନୀୟ ପୁଲ ସାଇଜ୍ କ୍ଲାସ୍ ଅନୁସାରେ àreana ମ୍ୟାପ୍ କରେ, ଦୁହିଁର ବ୍ୟବହାର ଭିନ୍ନ, ତେଣୁ ପରସ୍ପରକୁ ପ୍ରରୋଧ କରେ ନାହିଁ।

àreana ଟ୍ରାଫିକ୍ ବ୍ରାକ୍ସ ଅବସ୍ଥାରେ ବୃଦ୍ଧି ପାଏ, ବ୍ରାକ୍ସ ଶେଷ ହେଲେ ଖାଲି ବ୍ଲକ୍ ମ୍ୟାପ୍ଡ ପେଜ୍ ଅଧିକାର କରି ରହେ। ପ୍ରତି କୋରେ ଏକ୍ଜେକ୍ୟୁଟରର ପୁନର୍ଗ୍ରହଣ tick ଥାଏ, ପୁଲକୁ କେବଳ `ReclaimHook` ଭାବରେ ପଞ୍ଜୀକରଣ କରିବା ଯଥେଷ୍ଟ, ନିଜେ ଟାଇମର କିମ୍ବା ବ୍ୟାକ୍‌ଗ୍ରାଉଣ୍ଡ ଥ୍ରେଡ୍ ଆବଶ୍ୟକ ନାହିଁ; ଏକ ସେକେଣ୍ଡର ସୂକ୍ଷ୍ମତା ଖାଲି ମେମୋରୀ ପୁନର୍ଗ୍ରହଣ ପାଇଁ ଯଥେଷ୍ଟ, ପୁନର୍ଗ୍ରହଣ ନିଜେ ବୋଧ୍ୟ ଭାର ହୁଏ ନାହିଁ। ପୁନର୍ଗ୍ରହଣ ଏକ୍ଜେକ୍ୟୁଟରରେ ଲାଗିଛି ପୁଲରେ ନୁହେଁ: ଖାଲି ନିର୍ଣ୍ଣୟ ପାଇଁ ଏକମାତ୍ର କ୍ଲକ୍ ଉତ୍ସ ଅଛି, ପୁଲ ନିଜେ ଟାଇମର ଅଧିକାର କରେ ନାହିଁ, ନିଜକୁ କୌଣସି ଚାଲୁଥିବା ଲୁପ୍ ଭିତରେ ଥିବା ଅନୁମାନ ମଧ୍ୟ କରେ ନାହିଁ।

ସୋକେଟ୍ ଡିସ୍କ୍ରିପ୍ଟର କେବଳ ଥିସର ପଞ୍ଜୀକୃତ ହୋଇପାରେ, `Unbound` ଦ୍ୱାରା ସେବନ-ଆଧାରିତ `adopt` ଏହି ସୀମାକୁ ଟାଇପ୍ ସିଷ୍ଟମ୍‌ରେ ଲେଖିଥାଏ: ହାଣ୍ଡଲ୍ ମାନ-ଅନୁସାରେ ପରିବହନ ହୁଏ, ଅଭିଲମ୍ବନ ପରେ ମୂଳ ମାନ ଅଧିକ ଅବସ୍ଥାରେ ନାହିଁ। ପୁଲ ଅବସ୍ଥା ଏକ-କୋରର, `NetBufPool` ର `!Send + !Sync` ଥ୍ରେଡ୍-ମଧ୍ୟରେ ସାଧାରଣକୁ କମ୍ପାଇଲ୍-ଟାଇମ୍ ତ୍ରୁଟିରେ ପରିଣତ କରେ; କୋର-ମଧ୍ୟରେ କେବଳ `Unbound` ସ୍ଥାନାନ୍ତର କରାଯାଏ, ଏହା ଅଧିକାର କରୁଥିବା ମୂଳ ହାଣ୍ଡଲ୍ `Send`। ଏହିପରି ଆଟମିକ୍ କାଉଣ୍ଟ କିମ୍ବା ଲକ୍ ଆବଶ୍ୟକ ନାହିଁ, ସଠିକତା ଅଧିକାର ଦ୍ୱାରା ନୁହେଁ ସମନ୍ୱୟ-ମୂଳକ ଦ୍ୱାରା ଗାରଣ୍ଟି ଦିଆଯାଏ।

## ପ୍ରଦର୍ଶନ ମୂଲ୍ୟାଙ୍କନ ବିସ୍ତୃତ ବିବରଣୀ

${ ./bench/detail.md }
