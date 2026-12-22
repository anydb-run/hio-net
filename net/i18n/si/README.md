# hio_net

hio ජාල ස්ථාවරයේ පොදු පදනමයි. එය සංක්‍රමණ පසුපසු සියල්ල බෙදන කොටස් එකම මට්ටමේ දමයි: ලිපි ඛන්ඩවල එම තැනම විෂ්ලේෂණය, core අනුව ලෑජි සාදන බෆර් පිච්, සොකට් විකල්ව නිර්මාපකය, සහ තවම කිසිදු core එකක් විසින් පාරිභෝගිත නොකළ රේඛීය සොකට් හැන්ඩල්.

අතුරුමුහුණුව තනි-කෝර් සිද්ධි චක්‍රයක් වටා නිර්මාණය කර ඇත. `NetCore<D>` ධාවකයක් සහ බෆර් පෝලුවක් රඳවා ගනී; `Unbound<D>` වින්‍යාසිත නමුත් ලියවිල්ලට නොගත් සොකට් එකකි; `ToSockAddr` සංඛ්‍යාත්මක ලක්ෂණ පමණක් පරිණාමි කරයි, භූමි නාම විචාර නොකරයි.

## කාර්යසාධන මැනීම

${ ./bench.md }

## ප්‍රධාන ලක්ෂණ

- ශුන්‍ය-වාස්තාවික ලක්ෂණ පරිණාමි කිරීම: `ToSockAddr` හි `to_sock_addr` සහ `first_sock_addr` පෙළය පිහිටා-පරිණාමි කර `SocketAddr` බවට පත් කරයි, භූමි නාම විචාර නොකරයි. `SingleAddrIter` ප්‍රතිඵලය ස්ටැක්-පතන `Option<SocketAddr>` තුළ සුරැකේ; `size_hint`, `count` සහ `ExactSizeIterator::len` මෙම එකම ක්ෂේත්‍රයෙන් ප්‍රවේණිගත වේ. `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` සහ `&T` සඳහා සම්පූර්ණ කර ඇත; අවලංගු පෙළය `NetError::InvalidAddr` ට ප්‍රතිඵල දේ, මූලය හිස් නම් `NetError::EmptyAddr` ට ප්‍රතිඵල දේ.
- දෘඪ බෆර් පෝලුව: `NetBufPool<D>` ධාවක-පාලිත පෝලුව සහ ස්ථානීය arena පෝලුව වෙන්ව දෙකුල `OnceCell` හි සුරැකේ. `NetBufPool::new` සහ `NetCore::new` හිස් කොටස් පමණක් සාදයි, බෆර් වාස්තාවික නොකරයි; `driver_pool` පළමු උරමාවේදී පමණක් `NetDriver::buf_pool_new` හි සේවාවක් ඉල්ලයි, අපාහතය මතකයට නොගෙන ඊළඟ උරමාවේදී නැවත උරමායි; `local_pool` පළමු උරමාවේදී පමණක් `BufPool::with_cfg` මගින් පෝලුවක් සාදයි. `alloc(size)` `size` අඩංගු අඩුම `SizeClass` තෝරා ගනී; `alloc_class(class)` නියමිත වේදිකා වර්ගය කෙළින් ගනී.
- 1 Hz නැවත ලබාගැනීමේ හූකය: පිච් සාදන විට `hio_exec::CoreContext` එකට දැනටමත් ඇතුළත් නම්, `hio_exec::try_register_reclaim` මගින් `ReclaimHook` ලෙස ලියාපිටපත් කරයි, එකසෙකතේ නැවත ලබාගැනීමේ tick එක `on_reclaim` කතර්මාභාස කර නිදාගිය arena නිදහස් කරයි. `is_reclaim_registered` ලියාපිටපත් ප්‍රතිඵලය වාර්තා කරයි; අන්තර්ගතයට ඇතුළත් නොවන විට පිච් දැක්ම ලියාපිටපත් නොකළ තත්ත්වයේ පවතී, ආරම්භ චක්‍රයට පෙර පිච් සාදන්න පුළුවන්. `trim_idle_rss(now_ns)` පිච් දැක්ම පවතී නම් එකම නැවත ලබාගැනීමේ ක්‍රියාවලිය අතින් ආරම්භ කරයි, නිර්මාණය නොවූ පිච් එක එවිට නිර්මාණය නොවේ; `NetBufPool` විකූලවන විට හූකය ලියාපිටපත් ඉවත් කරයි.
- රේඛීය සොකට් හැන්ඩල්: `Unbound<D>` `NetDriver::UnboundSock` ආවරණ කරයි, අගය අනුව ට්‍රේඩ් ඔස්සා චලනය කරයි; `adopt` හැන්ඩල් වාංචනය කරයි සහ ඉලක්ක core එහි `NetDriver::sock_adopt` කතර්මාභාස කරයි, එම නිසා එකම විවරණය දෙවරක් ලියාපිටපත් කළ නොහැක. `OwnedSock<D>` ලියාපිටපත් කර ඇති හැන්ඩල් හි හිමිකරුයි, හැන්ඩල් `ManuallyDrop` තුළ ගබඩා කරයි, විකූලවන විට සමන්වයාන නිදහස් කරයි, `close` සහ `into_parts` හැන්ඩල් අගය අනුව ධාවකයේ සම්පූර්ණ ක්‍රියාවලියේ හෝ වෙනත් ආවරණයකට භාර දෙයි. `SockOpt` `SockCfg` හි පිටපත් කළ හැකි නිර්මාපකයයි, `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` සහ `with_v6_only` ලබා දෙයි; ඒවාගෙන් බැඳුම් සැකසුම් ක්‍රියාවලීන් දෙක `SockCfg` හි ක්‍රියාත්මක කිරීම කෙලින්ම යළි භාවිතා කරයි. `NetCore<D>` ධාවකය සහ පිච් දෙකක් `Rc` මගින් බෙදා ගනී, `clone` ආකෘති ගණන එකම වැඩි කරයි.
- අඩු ආබන්ධනය සහ ට්‍රේඩ් සමන්වයානයක් නැත: crate එක `thiserror` හැරුණු විට `hio_trait`, `hio_buf` සහ `hio_exec` ටම රැඳී පවතී, `hio_sync`, `hio_dns` හෝ ගතිකම් crate වලට රැඳී නොමැත. `NetBufPool` `PhantomData<*mut ()>` භාවිතයෙන් `!Send + !Sync` තබා ගනී, `NetCore<D>` ඒකේ `Rc<NetBufPool<D>>` මගින් එම සීමාව උරා ගනී; ට්‍රේඩ් ඔස්සා `Unbound<D>` හි හිමිකම චලනය කරන්නේ එයයි. පිච් ඇතුළත තත්ත්වය `Rc`, `Cell` සහ `RefCell` මගින් සංවිධානය කර ඇත, පරමාණුක අණ සහ අඩවි නොමැත.

## ගොනු සැලසුම

- `src/lib.rs`: මොඩියුල ප්‍රකාශ, crate මට්ටම් ලේඛන, සමස්ත lint සීමා සහ crate මූලයේ නැවත-නිකුත් කිරීම්.
- `src/error.rs`: `NetError` හි අපාහත විභාග, `Result<T>` විකල්විත සහ `std::io::Error` වෙත පරිවර්තනය.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` සහ ලක්ෂණ මූල සියල්ලේ ක්‍රියාකාරිත්ව.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` සහ `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` සහ `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, සාමාන්‍ය `ReuniteError<R, W>`, සහ `forward_half!`, `split_io!` මැක්‍රෝ දෙක; TCP සහ UDS හි භාර/හිමිකම් අඩු කොටස් සහ ලියවීම/පායනය trait ක්‍රියාත්මක කිරීම් ඒවා මගින් බෙදා ගනී.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` සහ `DEFAULT_BACKLOG`, TCP සහ UDS ශ්‍රවයින් සොබා ගනී. ෂෙරියාල් චක්‍රය භාර නිලක්ෂණයක් විලැක්ෂ්වන විටම අවසන් වේ, ක්‍රියාකාරී නිලක්ෂණයන් එම සම්බන්ධතාවයටම බලපෑමක් ඇති කරයි; `serve_with` සෑම ක්‍රියාකාරී නිලක්ෂණයක්ම ප්‍රතික්‍රියකයකට භාර දෙයි.
- `examples/net_base.rs`: ලක්ෂණ පරිණාමි කිරීම, දෘඪ බෆර් පෝලුව සහ අබන්ධිත සොකට් සඳහා සම්පූර්ණ ඔත්තේ.

## භාවිතය සහ අතුරුමුහුණුව

පහත සම්පූර්ණ චලනය-කළ-හැකි උදාහරණය `examples/net_base.rs` ට අනුරූපයි:

```rust
//! සොකට් ලිපි එම තැනම විෂ්ලේෂණය, භාරයෙන් ලෑජි සාදන පිච් බෆර්, සහ එක් core එකක් මත රේඛීය අසම්බන්ධ සොකට් පාරිභෝගිතය.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// ඛන්ඩ සහ අගය ප්‍රභව විෂ්ලේෂණය කිරීම, heap ස්පර්ශ නොකර.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // ඛන්ඩ ඛන්ඩ එම තැනම විෂ්ලේෂණය: DNS සෝදිසි නැත, මැද ඛන්ඩ නැත. IPv4 සහ IPv6
  // ඛන්ඩ එකම ඇතුළුපොත බෙදා ගනී.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // ලිපි අගය සහ වරාය මතකයේ දැනටමත් ඇත, ට්‍රපල් ප්‍රභවය එය `SocketAddr` ලෙස ආවරණ කරයි.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// පළමු භාවිතයේදී පිච් දෙකක් සාදා, අසම්බන්ධ සොකට් එකක් පාරිභෝගිත කරයි.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` අඛණ්ඩ පිච් ආවරණ කරයි: පසුපසු පිච් දෙකකම තවම නොමැත, එබැවින් න්‍යෂ්ටිය
  // ඉඩ ගබඩාවක් න්‍යාය නොකරයි.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // පළමු තෘන භාර ගැනීම arena පිච් සාදයි. දැනට ඇතුළත් න්‍යෂ්ටි අන්තර්ගතයේ ඇති නිසා, පිච් තවද
  // එහි 1 Hz නැවත ලබාගැනීමේ හූකය ලියාපිටපත් කරයි.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` ඉල්ලන ආකෘතිය සමඟ ගැලපෙන කුඩාම ආකෘති පන්තිය තෝරා ගනී.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // ධාවකය පවත්වන ලබාගැනීමේ පිච් පසුපසු ප්‍රථම භාරයේදී සාදා, ඉන්පසු cache කරයි; නිලක්ෂණ න්‍යාය ප්‍රතිඵල cache නොකරයි.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // විකල්ව පිටපත් කළ හැකි නිර්මාපකයන්, ගිවිදේ `SockCfg` ආවරණ කරයි.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` රේඛීය හැන්ඩල්ය: පාරිභෝගිතය එය වාංචනය කර වත්මන් core එකට ලියාපිටපත් කරයි, එබැවින් එකම විවරණය
  // දෙවරක් පාරිභෝගිත විය නොහැක.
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

## නිර්මාණ පසුබිම

ප්‍රමාණික ස්තූපයේ `ToSocketAddrs` ඛන්ඩ ප්‍රතිරූප විෂ්ලේෂණයට භාර දෙයි, න්‍යාය විය හැක, බ්ලොක් විය හැක, සහ සංඛ්‍යාත්මක විෂ්ලේෂණය සහ නාම විෂ්ලේෂණය එකම මාර්ගයක බැඳේ. `hio_net` සංඛ්‍යාත්මක ලිපිවලටම යුතුයි: ඛන්ඩ එම තැනම `SocketAddr::parse` ට භාර දෙයි, ප්‍රතිරූප ඛන්ඩ වාන ඉහළ මට්ටමේ `hio_dns` ට භාර දෙයි. `ToSockAddr` trait එකකින් ඛන්ඩ, `SocketAddr`, ලිපි සහ වරාය ට්‍රපල්, සහ අඛණ්ඩ සහාය වැනි ප්‍රභවයන් එකඳ කරයි; ගතිකම් කෝඩ් එකට කතර්මාභාසකරු ලබා දුන්ගේ කුමක්ද යන්න වෙන් කර හඳුනා ගැනීම අවශ්‍ය නොවේ; `SingleAddrIter` එකම ප්‍රතිඵලයකට ඉතරණ ශ්‍රූපයෙන් ආපසු ලබා දීමට ඉඩ දෙයි, boxing හෝ `Vec` න්‍යාය අවශ්‍ය නොවේ.

බෆර් පෝලුව තෝරා ගැනීම සම්බන්ධය සැබවින්ම පාලිත ලැබුම් භාවිතා කරයි ද යන්න මත රඳා පවතී. සාමාන්‍ය සොකට් පමණක් යවන/ලැබෙන ව්‍යාපෘතීන්ට ධාවක පෝලුවක් අවශ්‍ය නොවේ; අඩු ප්‍රතිපත්ති විශ්ලේෂණය පමණක් කරන ව්‍යාපෘතීන්ට විශාල arena කිහිපයක් අවශ්‍ය නොවේ. දෙකුල `OnceCell` වලින් සාදා ගැනීමේ කාලය පළමු භාවිතාවට විලාසී කරයි; `NetBufPool::new` ටිකක් හිස් වාස්තාවික කිරීමක් නිපදවේ, `NetCore::new` බෙදා ගැනුම් අතින් සඳහා `Rc` එකක් පමණක් වාස්තාවික කරයි. `driver_pool` හි අපාහත ප්‍රතිඵලය කොටසට ලියන නොවේ; තත්පර-තාව අපාහතයක් පෝලුව ස්ථිරව අප්‍රමාණය වන බව වළක්වයි. ධාවක පෝලුව පසුපසු පර්තලයක් මගින් නිශ්චිත ඉතර්ත ගණනකින් වාස්තාවික කරයි; ස්ථානීය පෝලුව වේදිකා වර්ගයෙන් arena ඡේදන කරයි. දෙකේම භාවිතා ආකාරය වෙනස් බැවින් එකිනෙක උරමායි නොකරයි.

arena සංචාර චුම්බිත තුළ ප්‍රසාරණය වේ; චුම්බිතය අවසන් වූ පසු හිස් ඉතර්ත තවමත් මැප්පිත පිටිපිටු ගනී. ඕනෑම කෝර් එකකට ධාවකයාගේ ප්‍රතිසංචයන tick එක දැනටමත් ඇත; පෝලුව `ReclaimHook` ලෙස ලියවිල්ලට ගත යුතු පමණි, ටිකරයක් හෝ පසුපසු-පර්තල තන්තු අවශ්‍ය නොවේ. තත්පරයක ටිකයක් හිස් මතක විමෝචනයට ප්‍රමාණවත්ව, ප්‍රතිසංචයනයම බරක් නොවන සේ සමතුලිතයි. ප්‍රතිසංචයනය ධාවකයාට බැඳී තිබේ, පෝලුවට නොවේ: හිස්-ප්‍රතිමානයට ඒකආකාරී කාල මූලයක් ඇත; පෝලුව ටිකරයක් රඳවා ගත යුතු නොවේ, යම් චලනය-වන චක්‍රයක පවතින බවත් උමතුවේ යුතු නොවේ.

සොකට් විස්තාරකයක් එකවර පමණක් ලියවිල්ලට ගත හැක; `Unbound` භාවිතා-ශ්‍යාමීය `adopt` මගින් මෙම සීමාව වර්ග ඛණ්ඩයට ලියයි: අතින් අගය මගින් මාරු වේ, අත ඉල්ලා ගත් පසු මුල් අගය තවදුරටත් නොපවතී. පෝලුව තත්ත්වය තනි-කෝර් එකට අයි; `NetBufPool` හි `!Send + !Sync` තන්තු-අතර බෙදා-ගැනීම සංස්කරණ අපාහතයක් බවට කරයි. කෝර්-අතර `Unbound` පමණක් මාරු වේ; එය රඳවා ගන්නා මූලික අතින් `Send` ය. එමගින් පරමාණුක ගණන් හෝ බන්ධන අවශ්‍ය නොවී, නිවැරදිතාවය අයිතිය මගින් — සමමුතු මූලධර්ම නොව — සහතික වේ.

## කාර්යසාධන මැනීම් විස්තර

${ ./bench/detail.md }
