# hio_net

hio நெட்வேர்க் ஸ்டேக்கின் பொது அடித்தளம். இது பல்வேறு பரிமாற்றப் பின்னணிகள் பகிரப்படும் பகுதிகளை ஒரே அடுக்கில் வைக்கிறது: முகவரி எழுத்துருக்களின் இடையேயே விடையாக்கம், கோர் அடிப்படையில் தாமதமாக உருவாக்கப்படும் குவிப்புத் தொகுதிகள், சாக்மெட் விருப்பங்கள் உருவாக்குநர், மற்றும் இன்னும் எந்த கோராலும் பணிக்கப்படாத நேரியல் சாக்மெட் கைப்பிரிவி.

இடையூறு (interface) ஒற்றை அணுக்கூறு நிகழ்வு வளையத்தின் (single-core event loop) சூழலில் வடிவமைக்கப்பட்டுள்ளது. `NetCore<D>` ஒரு இயக்கியையும் (driver) ஒரு பூப்பர் தொகுப்பையும் கொண்டுள்ளது; `Unbound<D>` உள்ளமைக்கப்பட்ட ஆனால் பதிவறியற்ற சாக்கெட்டை குறிக்கிறது; `ToSockAddr` எண் முகவரிகளை மட்டுமே விவரலி செய்கிறது, பெயரஞ்சி தேடலை (domain lookup) செய்யదు.

## செயல்திறன் மதிப்பீடு

${ ./bench.md }

## முக்கிய அம்சங்கள்

- நீர்ப்பிரித முகவரி விவரலி: `ToSockAddr`-ன் `to_sock_addr` மற்றும் `first_sock_addr` உரையை இடத்திலேயே `SocketAddr` ஆக மாற்றுகின்றன; பெயரஞ்சி விவரலி செய்யப்படுவதில்லை. `SingleAddrIter` முடிவை ஸ்டேக்கில் உள்ள `Option<SocketAddr>`-இல் சேமிக்கிறது; `size_hint`, `count` மற்றும் `ExactSizeIterator::len` ஆகியவை இந்த ஒரே புலத்திலிருந்து (field) பெறப்படுகின்றன. `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` மற்றும் `&T` ஆகியவற்றுக்கு உருவாக்கப்பட்டுள்ளது; தவறான உரைக்கு `NetError::InvalidAddr` திருப்பப்படும்; மூலம் காலியானால் `NetError::EmptyAddr` திருப்பப்படும்.
- தாமத பூப்பர் தொகுப்பு: `NetBufPool<D>` இரண்டு `OnceCell` மூலம் இயக்கி-மேலாண்மை தொகுப்பையும் (driver-managed pool) உள்ளூர் அரீனா தொகுப்பையும் (local arena pool) தனித்தனியாக சேமிக்கிறது. `NetBufPool::new` மற்றும் `NetCore::new` காலி ஸ்ளாட்‌களை (slots) மட்டுமே உருவாக்குகின்றன; பூப்பர் ஒதுக்கப்படுவதில்லை. `driver_pool` முதல் அழைப்பில் `NetDriver::buf_pool_new`-இல் இருந்து வேண்டுகொள்கிறது; தோல்வி சேமிக்கப்படுவதில்லை, அடுத்த அழைப்பில் மீண்டும் முயற்சிக்கிறது. `local_pool` முதல் அழைப்பில் `BufPool::with_cfg` மூலம் தொகுப்பை உருவாக்குகிறது. `alloc(size)` `size`-ஐ அடையாளம் காணக்கூடிய மிகச்சிறிய `SizeClass`-ஐ தேர்ந்தெடுக்கிறது; `alloc_class(class)` நேரடியாக குறிப்பிட்ட அளவு வகுப்பை எடுக்கிறது.
- 1 Hz மீட்டல் விரிசல்: உள்ளூர் தொகுதி உருவாக்கப்படும்போது ஏற்கனவே `hio_exec::CoreContext`-ல் நுழைந்திருந்தால், `hio_exec::try_register_reclaim` மூலம் `ReclaimHook` ஆக பதிவு செய்யப்படும்; நோக்குபவரின் நொடிக்கு ஒரு மீட்டல் tick பின்னர் `on_reclaim` ஐ அழைத்து இடுக்கியான arena ஐ விடுவிக்கும். `is_reclaim_registered` பதிவு முடிவை அறிவிக்கிறது; கான்டெக்ஸ்டில் இல்லையேல் தொகுதி பதிவு செய்யப்படாமல் இருக்கும், தொடக்க சுழற்சிக்கு முன் தொகுதியை உருவாக்க முடியும். `trim_idle_rss(now_ns)` தொகுதி ஏற்கனவே இருந்தால் அதே மீட்டல் செயல்முறையை கைமுறையாகத் தூண்டும்; உருவாக்கப்படாத தொகுதியால் உருவாக்கப்படாது; `NetBufPool` அழிவதில் விரிசல் நீக்கப்படும்.
- நேரியல் சாக்மெட் கைப்பிரிவி: `Unbound<D>` என்பது `NetDriver::UnboundSock` ஐ முடக்குகிறது, மதிப்பால் திரட்டுக்கடிகளில் நகர்த்தப்படும்; `adopt` கைப்பிரிவியை சேசிக்கிபும் மற்றும் இலக்கு கோரில் `NetDriver::sock_adopt` ஐ அழைக்கிறது, அதனால் ஒரே விவரம் இருமுறை பதிவு செய்ய முடியாது. `OwnedSock<D>` பதிவு செய்த கைப்பிரிவிக்கு சொந்தமானது, கைப்பிரிவியை `ManuallyDrop`-ல் சேமிக்கிறது, அழிவதில் சமநேர விடுவிப்பு, `close` மற்றும் `into_parts` மதிப்பால் கைப்பிரிவியை டிரைவர் முடிவு callback க்கு அல்லது வேறு ஒரு முடைவுக்கு தரம். `SockOpt` என்பது `SockCfg`-ன் நகலிடக்கூடிய உருவாக்குநர், `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` மற்றும் `with_v6_only` ஐ வழங்குகிறது; இவற்றில் இரண்டு தொகுப்பு அமைப்பு முறைகள் `SockCfg`-ன் செயல்முறையை நேரடியாகப் பயன்படுத்துகின்றன. `NetCore<D>` இரண்டு `Rc` மூலம் டிரைவர் மற்றும் தொகுதியை பகிரக்கிறது, `clone` குறிப்போட்ட எண்ணிக்கையை மட்டுமே அதிகரிக்கிறது.
- குறைந்த இணைப்பு, ஸ்ரெட் ஒத்திசைவு இல்லை: crate-ல் `thiserror`-க்கு தவிர `hio_trait`, `hio_buf`, `hio_exec` மட்டுமே உள்ளது; `hio_sync`, `hio_dns` அல்லது நெறி crate-களுக்கு ஆதாரமில்லை. `NetBufPool` `PhantomData<*mut ()>` மூலம் `!Send + !Sync` ஐ பராமரிக்கிறது; `NetCore<D>` அதன் `Rc<NetBufPool<D>>` வழியாக அதே வரம்பைப் பின்பற்றுகிறது; ஸ்ரெட் இடையே `Unbound<D>` உரிமையே நகர்த்தப்படுகிறது. தொகுதி உள்நிலை `Rc`, `Cell`, `RefCell` மூலம் அமைக்கப்பட்டுள்ளது; அணுக் கட்டளைகளும் பூண்டுகளும் இல்லை.

## கோப்பு அமைப்பு

- `src/lib.rs`: தொகுப்பு விடுதல் (module declarations), crate-நிலை ஆவணப்படுத்தல், பரபொருள் lint கட்டுப்பாடுகள் மற்றும் crate அடி மீ-வழங்கல் (re-exports).
- `src/error.rs`: `NetError` தோல்வி கிளைகள் (branches), `Result<T>` பெயர் அலிஸ் (alias) மற்றும் `std::io::Error`-க்கான மாற்றம்.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` மற்றும் அனைத்து முகவரி மூல உருவாக்குதல்களும் (implementations).
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` மற்றும் `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` மற்றும் `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, பொது `ReuniteError<R, W>`, மற்றும் `forward_half!`, `split_io!` இரண்டு மகங்கள்; TCP மற்றும் UDS லோன்/உரிமை பகுதிகள் மற்றும் படி/எழுது trait செயல்முறைகள் இவற்றால் பகிரப்படுகின்றன.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` மற்றும் `DEFAULT_BACKLOG`, TCP மற்றும் UDS கேட்பாளர்கள் பகிரக்கின்றனர். தொடர் சுழற்சி ஏற்பதில் தோல்வி மட்டுமே முடிவடையும், கையாளர் தோல்வி தனது சொந்த சேர்க்கைக்கு மட்டுமே தாக்கம் செலுத்தும்; `serve_with` ஒவ்வொரு கையாளர் தோல்வியையும் callback-க்கு தரம்.
- `examples/net_base.rs`: முகவரி விவரலி, தாமத பூப்பர் தொகுப்பு மற்றும் பதிவறியாத்த சாக்கெட் முழுமையான விளக்கமும் (demonstration).

## பயன்பாடு மற்றும் இடைமுகம்

மீதமுள்ள முழுமையான ஓடக்கூடிய எடுத்துகாட்டு `examples/net_base.rs`-க்கு இணைகிறது:

```rust
//! இடையேயே சாக்மெட் முகவரியை விடையாக்கம், தாமதமாக உருவாக்கப்பட்ட தொகுதி குவிப்பைக் குறிப்பிடு, ஒரே கோரில் நேரியல் பிணைக்கப்படாத சாக்மெட்டை பணிக்கு ஏற்றுக்கொள்.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// வெளியீடு மற்றும் மதிப்பு ஆதாரங்களை விடையாக்கம், ஹீப்பைத் தட்டுப்படுத்தாது.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // உரை எழுத்துருக்கள் இடையேயே விடையாக்கம்: DNS கேட்கலை செய்யாது, இடைநிலை சரங்களை உருவாக்காது. IPv4 மற்றும் IPv6
  // எழுத்துருக்கள் ஒரே நுழைவாயிலைப் பகிரக்கின்றன.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // முகவரி மதிப்பு மற்றும் துறைகடவு ஏற்கனவே நினைவகத்தில் உள்ளது, பட்டியல் ஆதாரம் இதை `SocketAddr` ஆக மட்டுமே முடக்குகிறது.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// முதல் பயன்பாட்டில் இரண்டு தொகுதிகளை உருவாக்கு, பிணைக்கப்படாத சாக்மெட் ஒன்றை பணிக்கு ஏற்றுக்கொள்.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` ஒரு தொடக்கப்படாத தொகுதியை முடக்குகிறது: இரு பின்னணி தொகுதிகளும் இன்னும் இல்லை, எனவே கோர் உருவாக்கம்
  // எந்த குவிப்பு சேமிப்பையும் ஒதுக்குவதில்லை.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // முதல் உள்ளூர் குறிப்பு arena தொகுதியை உருவாக்குகிறது. இப்போது நுழைந்த கோர் கான்டெக்ஸ்டில் இருப்பதால், தொகுதி அதன்
  // 1 Hz மீட்டல் விரிசலை பதிவு செய்யும்.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` கோரிய அளவை பொதிவு செய்யும் மிகச்சிறந்த அளவு வகையைத் தேர்ந்தெடுக்கிறது.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // டிரைவர் நிர்வகிக்கப்படும் ஏற்பு தொகுதி பின்னணி முதல் குறிப்பில் உருவாக்கப்பட்டு, பின்னர் கேஷ் செய்யப்படுகிறது; உருவாக்கத் தோல்விகளின் முடிவுகள் கேஷ் செய்யப்படாது.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // விருப்பங்கள் நகலிடக்கூடிய உருவாக்குநர், ஒப்பந்தத்தின் `SockCfg` ஐ முடக்குகிறது.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` நேரியல் கைப்பிரிவி: பணிக்கு ஏற்றுக்கொள்ளல் இதை சேசிக்கிபும் மற்றும் தற்போதைய கோரில் பதிவு செய்யும், எனவே ஒரே விவரம் இருமுறை
  // பணிக்கு ஏற்றுக்கொள்ள முடியாது.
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

## வடிவமைப்பு பின்னணி

ஸ்மார்ட் நூலகத்தின் `ToSocketAddrs` உரையை பெயர் விடையாக்கத்திற்கு தரம், ஒதுக்கல் இருக்கலாம், தடுக்கலாம், மற்றும் எண் விடையாக்கத்தையும் பெயர் விடையாக்கத்தையும் ஒரே பாதையில் பிணைக்கிறது. `hio_net` எண் முகவரிகளை மட்டுமே தாங்குகிறது: உரை இடையேயே `SocketAddr::parse` க்கு தரப்படும், பெயர் சரங்கள் மேலடுக்கிலுள்ள `hio_dns`-க்கு விடப்படுகின்றன. `ToSockAddr` trait மூலம் உரை, `SocketAddr`, முகவரி மற்றும் துறைகடவு பட்டியல்களும் எண்களும் உள்ளடங்கிய ஆதாரங்களை ஒன்றிணைக்கிறது, ஸ்மார்ட் குறியீடு அழைப்பாளர் எந்த வகையைத் தந்தனர் என்பதை வேறுபடுத்த வேண்டியிருக்காது; `SingleAddrIter` ஒரே முடிவும் iterator வடிவில் திருப்பப்படலாம், பெட்டி அல்லது `Vec` ஒதுக்கல் தேவையில்லாமல்.

பூப்பர் தொகுப்பு தேர்வு இணைப்பு (connection) உண்மையில் மேலாண்மையான பெறுதலை (managed receiving) பயன்படுத்துகிறதா என்பதை மூலம் சார்ந்தது. சாதாரண சாக்கெட்டுகளை மட்டுமே அனுப்பு/பெறுகிற நிரல் இயக்கிக் தொகுப்பை (driver pool) தேவையில்லை; சிறந்த நெறிமுறை விவரலி மட்டுமே செய்வது பெரிய அரீனாக்களையும் (large arenas) தேவையில்லை. இரண்டு `OnceCell` உருவாக்க நேரத்தை முதல் கடன் (borrow) வரை தாமதிக்கிறது; `NetBufPool::new` தன் மீது ஹீப் ஒதுக்கல் (heap allocation) உருவாக்காது; `NetCore::new` பரபொருள் கைப்படியுக்கு (shared handle) ஒரு `Rc` மட்டுமே ஒதுக்குகிறது; `driver_pool`-ன் தோல்வி முடிவு ஸ்ளாட்-இல் எழுதப்படுவதில்லை, ஒரு க்ஷணிக தோல்வி தொகுப்பை நிரந்தரமாக பயன்படுத்த இயலாமல் ஆக்கும் தடுக்கிறது. இயக்கி தொகுப்பு பின்நிலை (backend) நிலையான அடைவு எண்ணிக்கையால் (fixed chunk count) ஒதுக்குகிறது; உள்ளூர் தொகுப்பு அளவு வகுப்புகளுக்கு (size classes) அரீனாக்களை (arenas) இணைக்கிறது; இரண்டின் பயன்பாடு வேறுபட்டிருப்பதால் ஒன்றுமே மற்றொன்றை அச்செரிக்காது (triggers).

அரீனா போக்கு (traffic) வெடிப்பு (burst) போது விரிவடைகிறது; வெடிப்பு முடிந்த பிறகும் காலி கட்டிகள் (free chunks) வரைவு (mapped) பக்கங்களை (pages) இன்னும் எடுத்து வைக்கின்றன. ஒவ்வொரு அணுக்கூறும் ஏற்கனவே இயக்கியின் மீட்பு டிக் (reclaim tick) கொண்டது; தொகுப்பு `ReclaimHook` ஆக பதிவு செய்யப்பட வேண்டியது மட்டுமே, தனக்கு கால அளவி (timer) அல்லது பின்நிலை ஸ்ரெட் (background thread) தேவையில்லை; ஒரு வினாடி அளவுரு (granularity) காலி நினைவாற்றலை (idle memory) மீட்க போதுமானது, மீட்பு தன் முன்பற்றாக (overhead) மாறாமல் இருக்கும். மீட்பு இயக்கியில் தொகுப்பில் இல்லை அமையும்: காலி அறிவீல் (idle detection) ஒரே மணி (clock source) கொண்டது, தொகுப்பு தன் மீது கால அளவி கொள்ள வேண்டியது இல்லை, அது எந்த செயலில் உள்ள வளையத்தில் (running loop) உள்ளது என்று உணரும் (assumes) தேவையும் இல்லை.

சாக்கெட் விளக்கியை (descriptor) ஒரு முறை மட்டுமே பதிவு செய்யலாம்; `Unbound` உபயோகிக்கும் (consuming) `adopt` மூலம் இந்த கட்டுப்பாட்டை வகை அமைப்பில் (type system) எழுதுகிறது: கைப்பிடி மதிப்பளில் (by value) அனுப்பப்படுகிறது, ஏற்றுதல் (adoption) பிறகும் முந்தைய மதிப்பு மேலும் இல்லை. தொகுப்பு நிலை ஒற்றை அணுக்கூறுக்கு (single-core) சொந்தமானது; `NetBufPool`-ன் `!Send + !Sync` ஸ்ரெட்-கடந்த பரபொருள் (sharing) கட்டமைப்பு பிழையாக (compile error) மாற்றுகிறது; அணுக்கூறுகளுக்கு இடையே `Unbound` மட்டுமே நகர்த்தப்படுகிறது, அதன் கொண்டுள்ள உரை (raw) கைப்பிடி `Send`-இல். இதனால் அணு எண்கள் (atomic counters) அல்லது பூண்டுகள் (locks) தேவையில்லை; சரியானது (correctness) உரிமை (ownership) மூலமே, ஒத்திசைவு (synchronization) அமைப்புகள் மூலமல்ல, உத்தியோகம் (guaranteed).

## செயல்திறன் மதிப்பீடு விவரம்

${ ./bench/detail.md }
