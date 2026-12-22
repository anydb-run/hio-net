# hio_net

Sylfaen gyffredin sglodyn rhwydwaith hio. Mae'n rhoi'r rhannau a gyfannir gan y cefndrynnwyr cludo ar yr un haen: dehongli ar-letr literau cyfernod, pwlch bufferau a grëir yn bethus ar bob craidd, adeiladwyr opsiynau sglodyn, a llawndro sglodyn ynolig heb eu cymryd arnynt gan unrhyw gerrig eto.

Mae'r rhyngwyneb wedi'i gynllunio o amgylch dolen ddigwyddiadau un craidd. Mae `NetCore<D>` yn dal gyrrwr a phwll byfferi, mae `Unbound<D>` yn cynrychioli soced wedi'i ffurfweddu ond heb ei chofrestru, ac nid yw `ToSockAddr` ond yn dosrannu cyfeiriadau rhifol, heb wneud ymholiadau enwau parth.

## Gwerthusiad perfformiad

${ ./bench.md }

## Prif nodweddion

- Dosrannu cyfeiriadau heb ddyrannu: mae `to_sock_addr` a `first_sock_addr` yn `ToSockAddr` yn dosrannu testun yn `SocketAddr` yn ei le, heb ddatrys enwau parth. Mae `SingleAddrIter` yn cadw'r canlyniad mewn `Option<SocketAddr>` ar y stac, ac mae `size_hint`, `count` ac `ExactSizeIterator::len` i gyd yn cael eu deillio o'r un maes hwn. Mae gweithrediadau ar gyfer `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` a `&T`; mae testun annilys yn dychwelyd `NetError::InvalidAddr`, ac mae ffynhonnell wag yn dychwelyd `NetError::EmptyAddr`.
- Pwll byfferi ddiog: mae `NetBufPool<D>` yn defnyddio dau `OnceCell` i gadw'r pwll a reolir gan y gyrrwr a'r pwll arena lleol ar wahân. Nid yw `NetBufPool::new` a `NetCore::new` ond yn creu slotiau gwag, heb ddyrannu byfferi; nid yw `driver_pool` yn gofyn am y pwll i `NetDriver::buf_pool_new` tan ei alwad gyntaf, ni chaiff methiannau eu storio yn y storfa, ac mae'r alwad nesaf yn ceisio eto; nid yw `local_pool` yn defnyddio `BufPool::with_cfg` i greu'r pwll tan ei alwad gyntaf chwaith. Mae `alloc(size)` yn dewis y `SizeClass` lleiaf a all gynnwys `size`, ac mae `alloc_class(class)` yn cymryd y dosbarth maint a bennir yn uniongyrchol.
- Gell adfer 1 Hz: os yw pwlch lleol eisoes wedi mynd i mewn i `hio_exec::CoreContext` wrth ei grëo, bydd yn cael ei gofrestru fel `ReclaimHook` trwy `hio_exec::try_register_reclaim`, ac yna bydd tick adfer bob eiliad yr gweithgynydd yn galw `on_reclaim` i rhyddhau'r arena gwaed. Mae `is_reclaim_registered` yn adrodd canlyniad y gofrestru; pan nad yw mewn cyd-destun, mae'r pwlch yn aros heb ei gofrestru, felly gellir adeiladu'r pwlch cyn y cylch cychwyn. Mae `trim_idle_rss(now_ns)` yn cwrin yr un broses adfer â llaw pan fo'r pwlch eisoes yn bodoli; ni chreir pwlch heb ei grynodi oherwydd hyn; mae `NetBufPool` yn dadgofrestru'r gell wrth id gael ei dadgynhyrchu.
- Llawndro sglodyn ynolig: mae `Unbound<D>` yn gorchuddio `NetDriver::UnboundSock`, ac yn cael ei symud trwy werth rhwng threidiau; mae `adopt` yn defnyddio'r llawndro ac yn galw `NetDriver::sock_adopt` ar y craidd targed, felly ni ellir cofrestru'r un disgrifiwr ddwywaith. Mae `OwnedSock<D>` yn berchen i'r llawndro cofrestredig, yn cadw'r llawndro mewn `ManuallyDrop`, yn gweithredu'n gyfannol wrth ddadgynhyrchu, ac mae `close` a `into_parts` yn rhoi'r llawndro â gwerth i ad-dolen gaelwedd gorffen y gyrru neu i ofwyn arall. Mae `SockOpt` yn adeiladwr gopïable o `SockCfg`, yn darparu `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` ac `with_v6_only`; mae dau ddull gosod trwch yn ailddefnyddio gweithredu `SockCfg`. Mae `NetCore<D>` yn rhannu'r gyrru a'r pwlch gyda dau `Rc`, ac `clone` yn cynyddu cyfrif cyfeirio yn unig.
- Cypluniad isel a dim cydlynu treidiau: mae'r crate yn unig yn dibynnu ar `hio_trait`, `hio_buf` ac `hio_exec` yn ogystal â `thiserror`, heb ddim dibyniaeth ar `hio_sync`, `hio_dns` na chrate rhwydwaith. Mae `NetBufPool` yn defnyddio `PhantomData<*mut ()>` i gadw `!Send + !Sync`, a `NetCore<D>` yn etifeddu'r un cyfyngiad trwy'r `Rc<NetBufPool<D>>` ynddo; rhwng threidiau, dim ond eiddo `Unbound<D>` sy'n cael ei symud. Mae cyflymder y pwlch wedi'i drefnu gan `Rc`, `Cell` a `RefCell`, heb unrhyw gynhalwyn atomig na chlo.

## Drefosiad ffeiliau

- `src/lib.rs`: datganiadau modiwlau, dogfennaeth ar lefel y crate, cyfyngiadau lint cyffredinol ac ail-allforion gwraidd y crate.
- `src/error.rs`: amrywiadau methiant `NetError`, alias `Result<T>` a'r trosiad i `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` a gweithrediadau ar gyfer yr holl ffynonellau cyfeiriadau.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` a `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` a `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, `ReuniteError<R, W>` cyffredinol, a'r ddau ficrof `forward_half!` a `split_io!`; defnyddir hwy i ailddefnyddio rhan ffwyniant/eiddo TCP a UDS a gweithredu trait darllen/cai.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` a `DEFAULT_BACKLOG`, wedi'u rhannu gan glynnyddwr TCP a UDS. Mae'r cylch cyfresi yn gorffen dim ond pan fethir cymryd; mae methiant yr offerynnwr dim ond yn effeithio'r cysylltiad ei hun; mae `serve_with` yn rhoi pob methiant offerynnwr i'r ad-dolen gaelwedd.
- `examples/net_base.rs`: arddangosiad cyflawn o ddosrannu cyfeiriadau, y pwll byfferi ddiog a socedi heb eu rhwymo.

## Defnydd a rhyngwynebau

Mae'r enghraifft gyflawn y gellir ei rhedeg isod yn cyfateb i `examples/net_base.rs`:

```rust
//! Dehongli cyfernod sglodyn ar-letr, gwertho bufferau pwlch a grëir yn bethus, ac ymgymeri sglodyn ynolig heb ei gysylltu ar un craidd.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Dehongli ffynhonnell testun a gwerth, heb gyffwrdd â'r gwynffordd.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Dehongli ar-letr literau testun: dim chwilio DNS, dim gwynffordd ganolradd. Mae literau IPv4 ac IPv6
  // yn rhannu'r un fynegyn.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Mae gwerth cyfernod a phort eisoes yn bodoli mewn cof; mae ffynhonnell deudraed dim ond yn gwrach hynny i `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Cyn cyntaf, crëir dau bwlch, ac mae sglodyn heb ei gysylltu yn cael ei gymeradofyn.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // Mae `NetCore::new` yn gorchuddio pwlch heb ei dechrau: nid yw'r ddau bwlch gefn yn bodoli eto, felly nid yw cynnal y craidd
  // yn gennu stôr buffe.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Mae'r gwiniant lleol cyntaf yn creu pwlch arena. Gan ein bod bellach mewn cyd-destun craidd wedi dod i mewn, bydd y pwlch hefyd yn cofrestru
  // ei gell adfer 1 Hz.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // Mae `alloc` yn dewis y fath maint lleiaf sy'n cynnal y cais maint.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Mae pwlch derbyn a hostir gan y gyrru yn cael ei grëo gan y cefndrynnwr wrth y gwiniant cyntaf, yna'n cael ei glicio; ni chlicir canlyniad methiant crëo.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Mae opsiynau yn adeiladwr gopïable, yn gorchuddio `SockCfg` y contract.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // Mae `Unbound` yn llawndro ynolig: cymryd arnynt yn defnyddio ac yn cofrestru i'r craidd presennol, felly ni ellir cymryd
  // yr un disgrifiwr ddwywaith.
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

## Cefndir y dyluniad

Mae `ToSocketAddrs` y llyfrgell safonol yn rhoi testun i ddatrys enw parth, gallai gennu, gallai blocio, ac mae'n cysylltu dehongli gwerthoedd a datrys enwau ar yr un llwybr. Mae `hio_net` yn canolbwyntio ar gyfernodau gwerthoedd yn unig: mae testun yn cael ei roi i `SocketAddr::parse` ar-letr, ac mae noderau testun enw parth yn cael eu gadael i'r haen uwch `hio_dns`. Mae `ToSockAddr` yn unffurfio trwy trait ffynonellau testun, `SocketAddr`, deudraed cyfernod a phort ac araeau; nid oes angen i god rhwydwaith wahaniaethu pa ffynhonnell a roddwyd gan yr alwr; mae `SingleAddrIter` yn caniatáu i ganlyniad unigael cael ei ddychwelyd ar ffurf iterater, heb orfod cais neu gennu `Vec`.

Mae dewis pwll byfferi yn dibynnu a yw'r cysylltiad mewn gwirionedd yn defnyddio derbyn a reolir. Nid oes angen pwll gyrrwr ar raglenni sydd ond yn anfon ac yn derbyn trwy socedi cyffredin, ac nid oes angen arenâu mawr ar raglenni sydd ond yn gwneud ychydig o ddosrannu protocol. Mae'r ddau `OnceCell` yn gohirio'r creu tan y benthyg cyntaf, nid yw `NetBufPool::new` ei hun yn dyrannu ar y pentwr, ac nid yw `NetCore::new` ond yn dyrannu un `Rc` ar gyfer y handlenni a rennir; nid yw canlyniad methiant `driver_pool` yn cael ei ysgrifennu i'r slot, gan atal un gwall dros dro rhag gwneud y pwll yn annefnyddiadwy am byth. Mae'r ôl-ben yn dyrannu'r pwll gyrrwr mewn nifer sefydlog o flociau, ac mae'r pwll lleol yn mapio arenâu yn ôl dosbarthiadau maint; mae ganddynt wahanol ddibenion, felly nid yw'r naill yn sbarduno'r llall.

Mae arena yn ehangu yn ystod ymchwydd traffig, ac ar ôl i'r ymchwydd ddod i ben mae blociau segur yn dal i feddiannu tudalennau wedi'u mapio. Mae gan bob craidd eisoes dic adennill y gweithredydd, felly nid oes ond angen i'r pwll gofrestru fel `ReclaimHook`, heb fod angen ei amserydd neu ei edefyn cefndir ei hun; mae manylder un eiliad yn ddigon i adennill cof segur, heb wneud yr adennill ei hun yn faich. Mae adennill ynghlwm wrth y gweithredydd yn hytrach na'r pwll: mae penderfyniadau segur yn defnyddio un ffynhonnell cloc gyffredin, ac nid oes angen i'r pwll ei hun ddal amserydd, na thybio ei fod mewn rhyw ddolen sy'n rhedeg.

Ni ellir cofrestru disgrifydd soced ond unwaith, ac mae `Unbound` yn defnyddio `adopt` sy'n cymryd meddiant i ymgorffori'r cyfyngiad hwn yn y system fathau: mae'r handlen yn cael ei phasio yn ôl gwerth, ac ar ôl ei mabwysiadu nid yw'r gwerth gwreiddiol yn bodoli bellach. Mae cyflwr y pwll yn perthyn i un craidd, ac mae `!Send + !Sync` ar `NetBufPool` yn troi rhannu rhwng edafedd yn wall crynhoad; dim ond `Unbound` sy'n symud rhwng creadau, ac mae'r handlen amrwd y mae'n ei dal yn `Send`. Felly nid oes angen cyfrifon atomig na chloeon, ac mae cywirdeb yn cael ei warantu gan berchnogaeth yn hytrach nag elfennau sylfaenol cydamseru.

## Manwl gyfrif gwerthusiad perfformiad

${ ./bench/detail.md }
