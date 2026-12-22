# hio_net

Baza e përbashkët e stakës rrjese hio. Vendos në të njëjtën shtresë pjesët e përbashkëta të foneve transporti: analiza në vend e literalëve të adresave, pushe buferësh me krijim mjegullues për bërthe, ndërtuesi i opsioneve të skueve dhe duall skueve lineare që s'kanë marrë asnjë bërthe nën administrim.

Ndërfaqja është e projektuar rreth një cikli të ngjarjeve me the të vetëm. `NetCore<D>` mban një driver dhe një pool bufferash, `Unbound<D>` përfaqëson një soket të konfiguruar por jo të regjistruar, `ToSockAddr` shpërbashkon vetëm adresa numerike, pa kryer kërkesa emrash domainesh.

## Vlerësimi i performancës

${ ./bench.md }

## Veçoritë kryesore

- Shpërbashkuesi i adresave me zero-allokim: `to_sock_addr` dhe `first_sock_addr` të `ToSockAddr` e kthejnë tekstin në `SocketAddr` në vend, pa shpërbashkim emrash domainesh. `SingleAddrIter` ruaj rezultatin në një `Option<SocketAddr>` në stack, `size_hint`, `count` dhe `ExactSizeIterator::len` të gjitha nxirren nga ky fushë i vetëm. E implementuar për `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` dhe `&T`; tekst i paligjshëm kthen `NetError::InvalidAddr`, burim bosh kthen `NetError::EmptyAddr`.
- Pool e bufferave me kriim të vonuar: `NetBufPool<D>` përdor dy `OnceCell` për të ruajtur respektivisht pool-in e administruar nga driver-i dhe pool-in lokal të arenavës. `NetBufPool::new` dhe `NetCore::new` vendosin vetëm vende të bosh, nuk alokojnë bufferë; `driver_pool` te thirrja e parë kërkon nga `NetDriver::buf_pool_new`, dështimi nuk ruhet në cache, thirrja tjetër e provon përsëri; `local_pool` te thirrja e parë ndërton pool-in me `BufPool::with_cfg`. `alloc(size)` zgjedh `SizeClass`-in më të vogël që i përshtatet `size`, `alloc_class(class)` merr direkt klasën e madhësisë specifikuar.
- Hook i çlirimit 1 Hz: pushe lokale, në momentin e krijimit, nëse ka hyrë tashmë në `hio_exec::CoreContext`, regjistrohet si `ReclaimHook` përmes `hio_exec::try_register_reclaim`; tiku i çdo sekondë i ekzekutorit më pas thërrel `on_reclaim` për të çliruar arenat e lira. `is_reclaim_registered` raporton rezultatin e regjistrimit; kur s'është në kontekst, pushe mbetet e paregjistruar, prandaj mund të krijohet para cikes së fillimit. `trim_idle_rss(now_ns)` aktivizon rrugën e njëjtë të çlirimit manualisht kur pushe ekziston; pushe që s'është krijuar s'krihet për shkak të këtij thirrjeje. `NetBufPool` e çregjistron hook-un në zbërthim.
- Duall skueve lineare: `Unbound<D>` mbështjell `NetDriver::UnboundSock`, lëvizet si vlerë midis thread-eve; `adopt` e konsumon duall-in dhe thërrel `NetDriver::sock_adopt` te bërtha e objektivit, prandaj i njëjti deskriptor s'mund të regjistrohet dy herë. `OwnedSock<D>` është pronari i duall-it të regjistruar, e ruaj duall-in në `ManuallyDrop`, e çliron sinkronisht në zbërthim; `close` dhe `into_parts` e dorëzojnë duall-in si vlerë te callback-u i përfundimit i driver-it ose te një mbështjellës tjetër. `SockOpt` është ndërtues i kopjueshëm i `SockCfg`, ofron `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` dhe `with_v6_only`; dy nga metodat e setimit në masë përdorin drejtpërdrejt implementimin e `SockCfg`. `NetCore<D>` përdor dy `Rc` për të ndarë driver-in dhe pushe-n, `clone` vetëm rrit numrin e referencave.
- Lidhje e ulët dhe pa sinxhnalizim midis thread-eve: kreu i crate-it, përveç `thiserror`, varret vetëm nga `hio_trait`, `hio_buf` dhe `hio_exec`, jo nga `hio_sync`, `hio_dns` ose crate-et protokollish. `NetBufPool` përdor `PhantomData<*mut ()>` për të ruajtur `!Send + !Sync`, ndërsa `NetCore<D>` trashgon të njëjtat kufizime përmes `Rc<NetBufPool<D>>` brenda tij; midis thread-eve lëvizet vetëm pronësia e `Unbound<D>`. Gjendja brenda pushesë organizohet me `Rc`, `Cell` dhe `RefCell`, pa urdhëra atomike e kyçje.

## Vendosja e skedarëve

- `src/lib.rs`: deklarimet e modullit, dokumentimi i nivelit të crate-it, kufizimet e lint-it globale dhe rishpërndarja nga rrënjja e crate-it.
- `src/error.rs`: degët e dështimit të `NetError`, alias-i `Result<T>` dhe konvertimi te `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` dhe implementimet e të gjitha burimeve të adresave.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` dhe `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` dhe `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, `ReuniteError<R, W>` e përgjithshme, si dhe makrot `forward_half!` dhe `split_io!`; implementimet e trait-eve të leximit/shkrimit dhe gjysmat e huazimit/pronësisë për TCP dhe UDS përdoren përmes tyre.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` dhe `DEFAULT_BACKLOG`, të përbashkëta nga monitorët TCP dhe UDS. Cikli serial përfundon vetëm kur pranimi dështon; dështimi i procesorit ndikon vetëm lidhjen e vetë; `serve_with` e dorëzon çdo dështim procesori te callback-u.
- `examples/net_base.rs`: demonstrim i plotë i shpërbashkimit të adresave, pool-it të bufferave me kriim të vonuar dhe soketave të pa-lidhura.

## Përdorimi dhe ndërfaqja

Në vijim shembull i plotë i ekzekutueshëm, përkatësisht `examples/net_base.rs`:

```rust
//! Analizon adresa skueve në vend, huazon buferet e pushesë me krijim mjegullues dhe merr nën administrim një skuë lineare të papërlidhur në një bërthe të vetme.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Analizon burimet tekst dhe vlerash, pa prekur stivën.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Literalët tekst analizon në vend: pa kërkim DNS, pa gjenerim vargjesh mes të varur. IPv4 dhe IPv6
  // literalët përdorin të njëjtën hyrje.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Vlera e adresës me port ekziston tashmë në memorie; burimi i tuplëve e mbështjell vetëm në `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Krihon dy pushe në përdorimin e parë dhe merr nën administrim një skuë të papërlidhur.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` mbështjell një pushe të panevitur: të dy pushe zëvendësuese s'ekzistojnë ende, prandaj ndërtimi
  // i bërthensë s'e alokon asnjë ruajtje buferi.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Huazimi lokal i parë e krijon pushe-n arena. Meqë tani ndodhemi në kontekstin e hyrës së bërthensë, pushe
  // regjistron edhe hook-un e saj 1 Hz të çlirimit.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` zgjedh klasën më të vogël të madhësisë që e mbulon madhësinë e kërkuar.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Pushe-pranuesit e menaxhuar nga driver-i krijohen nga foni në momentin e parë të huazimit, pastaj keshëzohen; rezultati i dështimit të krijimit s'keshëzohet.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Opsionet janë ndërtues i kopjueshëm, mbështjellin `SockCfg` të kontratës.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` është duall linear: adoptimi e konsumon dhe e regjistron te bërtha aktuale, prandaj i njëjti
  // deskriptor s'mund të adoptohet dy herë.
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

## Konteksti i dizanit

`ToSocketAddrs` e bibliotekës standarde e dorëzon tekstin te rezolimi i emrave të fushave, mund të alokojë, mund të bllokojë, dhe lidh analizimin numerik me analizimin e emrave në të njëjtën rrugë. `hio_net` trajton vetëm adresa numerike: teksti dorëzohet në vend te `SocketAddr::parse`, vargjet e emrave të fushave lënë te `hio_dns` e shtresës më lartë. `ToSockAddr` përdor një trait për të unifikuar tekstin, `SocketAddr`, tuplat adrese-port dhe vargjet si burime, në mënyrë që kodi protokollit të mos ketë nevojë të dallojë cilin burim i ka dhënë thirrësi; `SingleAddrIter` lejon që një rezultat i vetëm të kthehet gjithashtu si iterues, pa mbulesë ose alokim `Vec`.

Zgjedhja e pool-it të bufferave varet nga to nëse lidhja realisht përdor pranimin e administruar. Programet që vetëm dërgojnë/marrin me sokete të zakonshme nuk kanë nevojë për pool-in e driver-it, programet që bëjnë vetëm pak analizë protokoli nuk kanë nevojë për arena të madhe. Dy `OnceCell` e shtynin momentin e krijimit te çelja e parë, `NetBufPool::new` vetë nuk prodhon alokim në heap, `NetCore::new` alokon vetëm një `Rc` për dorezën e ndarur; rezultat i dështimit të `driver_pool` nuk shkruhet në vend, për të evituar që një gabim i momentit ta bëjë pool-in të përhershëm të përdorshëm. Pool-i i driver-it alokohet nga backend-i me numër fiks blloqesh, pool-i lokal mapon arenat sipas klasave të madhësisë, të dytë kanë qëllime të ndryshme, prandaj nuk aktivizojnë njëri tjetrin.

Arena zgjerohet gjatë shpërleshjeve të trafikut, pas përfundimit të shpërleshjes blloqet e inaktive ende zinin faqet e mapuara. Çdo the ka tashmë tick-in e rikuperimit të ekzekutorit, pool-i vetëm duhet të regjistrohet si `ReclaimHook`, nuk duhet të ketë vetë kohëmatës ose thread sfond; granulariteti i një sekonde mjafton për të rikuperuar memorinë e inaktive, pa e bërë vetë rikuperimin barrë. Rikuperimi varet te ekzekutori dhe jo te pool-i: vendosja e inaktivitetit ka burim të unifikuar të orës, pool-i vetë nuk duhet të mbajë kohëmatës, as të supozojë se ndodhet në një cikël në ekzekutim.

Deskriptori i soketit mund të regjistrohet vetëm një herë, `Unbound` me `adopt` konsumues e shkon këtë kufizim në sistemin e tipeve: doreza lëvizet me vlerë, pas marrjes së përkujdesjes vlera origjinale nuk ekziston më. Gjendja e pool-it i përket the-t të vetëm, `!Send + !Sync` e `NetBufPool` e bën ndarjen midis thread-eve gabim kompilimi; midis the-eve lëvizet vetëm `Unbound`, doreza origjinale që ai mban është `Send`. Kështu nuk kërkohen numërues atomikë apo kyçje, saktësia garantohet nga pronësia dhe jo nga primitivat e sinkronizimit.

## Vlerësimi i detajuar i performancës

${ ./bench/detail.md }
