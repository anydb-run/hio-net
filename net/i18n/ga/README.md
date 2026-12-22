# hio_net

Bonn coiteann do chruach líonra hio. Cuireann sé na codanna atá comónta ag na cúlchórais iompair go léir i gciseal amháin: parsáil in situ ar litreacha seoltaí, linnte maolán a chruthaítear go leisciúil in aghaidh an chroí, tógálaí roghanna soicéad, agus láimhseálacha soicéad líneacha nach bhfuil glactha chucu ag croí ar bith go fóil.

Tá an idirghéagáil deartha timpeall fhostar fuaicneach aon-chroí. Coinníonn `NetCore<D>` tiomóir amháin agus pobail bhuaillte amháin; ciallaíonn `Unbound<D>` soicéad atá curtha ar fáil ach nach n-aistrítear fós; ní parsáil `ToSockAddr` ach seicead uimhriúla, gan iarratas ar ainm críoch.

## Measúnú feidhmíochta

${ ./bench.md }

## Príomhghnéithe

- Parsáil seicead gan aon dháileacht: parsálann `to_sock_addr` agus `first_sock_addr` ó `ToSockAddr` téacs in-áit chun `SocketAddr`, gan parsáil ainm críoch. Coinníonn `SingleAddrIter` an toradh i `Option<SocketAddr>` ar an gcais; díorthaítear `size_hint`, `count` agus `ExactSizeIterator::len` as an réimse sin amháin. Tá `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` agus `&T` curtha in ábhar; téacs neamhchreimeannach a fhilleann ar `NetError::InvalidAddr`, foinse folamhach a fhilleann ar `NetError::EmptyAddr`.
- Pobail bhuaillte malla: úsáideann `NetBufPool<D>` dhá `OnceCell` chun an phobail bhuaillte tiomóra agus an phobail bhuaillte áitiúil arena a choinneáil ar leith. Ní bhunaíonn `NetBufPool::new` ná `NetCore::new` ach suíomhanna folama, gan aon bhuaill a dháileáil; ní iarrann `driver_pool` ach ar an gcéad ghlaoch ar `NetDriver::buf_pool_new`, mura mheidhteann sé, fanann sé gan a bheith caimhsithe, iarrann an chéad ghlaoch eile arís; ní chruthaíonn `local_pool` ach ar an gcéad ghlaoch pobail le `BufPool::with_cfg`. Roghnaíonn `alloc(size)` an `SizeClass` is lú a nglanfaidh `size`, tógann `alloc_class(class)` an clás mhéid atá sonraithe díreach.
- Crúca athghabhála 1 Hz: má tá sé istigh i `hio_exec::CoreContext` cheana nuair a chruthaítear an linn áitiúil, clárófar í mar `ReclaimHook` trí `hio_exec::try_register_reclaim`. Ansin glaonn tic athghabhála in aghaidh an tsoicind de chuid an fhorghníomhaithe ar `on_reclaim` chun arena díomhaoin a scaoileadh. Tuairiscíonn `is_reclaim_registered` toradh an chlárúcháin; mura bhfuil an comhthéacs iontráilte, fanann an linn gan chlárú, agus is féidir an linn a chruthú sula dtosaítear an lúb. Spreagann `trim_idle_rss(now_ns)` an próiseas athghabhála céanna de láimh nuair atá an linn ann cheana; ní chruthaítear linn dá bharr sin mura bhfuil sí ann cheana. Díchláraítear an crúca nuair a scriostar `NetBufPool`.
- Láimhseálacha soicéad líneacha: cuireann `Unbound<D>` `NetDriver::UnboundSock` i gclúdach, agus aistrítear é idir snáitheanna de réir luacha; ídíonn `adopt` an láimhseáil agus glaonn sé ar `NetDriver::sock_adopt` ar an gcroí sprice, agus mar sin ní féidir an tuairisceoir céanna a chlárú faoi dhó. Is úinéir ar láimhseáil chláraithe é `OwnedSock<D>`; coinníonn sé an láimhseáil i `ManuallyDrop`, scaoiltear go sioncronach í nuair a scriostar é, agus tugann `close` agus `into_parts` an láimhseáil de réir luacha d'aisghlao comhlánaithe an tiománaí nó do chlúdach eile. Is tógálaí inchoipeáilte ar `SockCfg` é `SockOpt`, a sholáthraíonn `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` agus `with_v6_only`; athúsáideann an dá mhodh bulcshocraithe ina measc feidhmiú `SockCfg` go díreach. Roinneann `NetCore<D>` an tiománaí agus an linn le dhá `Rc`; ní mhéadaíonn `clone` ach an comhaireamh tagartha.
- Cúpláil íseal agus gan sioncrónú snáithe: seachas `thiserror`, níl spleáchas ag an crate ach ar `hio_trait`, `hio_buf` agus `hio_exec`, agus níl sé ag brath ar `hio_sync`, `hio_dns` ná ar crate prótacail ar bith. Coinníonn `NetBufPool` `!Send + !Sync` le `PhantomData<*mut ()>`; oidhreann `NetCore<D>` an srian céanna tríd an `Rc<NetBufPool<D>>` atá ann. Idir snáitheanna, ní aistrítear ach úinéireacht `Unbound<D>`. Eagraítear staid inmheánach na linne le `Rc`, `Cell` agus `RefCell`, gan treoracha adamhacha ná glais.

## Leagan amach na gcomhad

- `src/lib.rs`: ailtí modúl, doiciméadú ar leibhéal ghráin, sriantacha lint ghinearálta agus ath-eshport ábhar ábhair ghráin.
- `src/error.rs`: gaileanna teip `NetError`, alias `Result<T>` agus tionchar ar `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` agus gach modh foinse seicead.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` agus `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` agus `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, `ReuniteError<R, W>` ginearálta, agus an dá mhacra `forward_half!` agus `split_io!`; athúsáidtear iad ag leathanna iasachta/úinéireachta TCP agus UDS agus ag feidhmiúcháin trait léitheoireachta agus scríofa.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` agus `DEFAULT_BACKLOG`, atá comónta ag éisteoirí TCP agus UDS. Ní chríochnaíonn an lúb sheachrach ach nuair a theipeann ar an nglacadh; ní chuireann teip an láimhseálaí isteach ach ar a nasc féin; tugann `serve_with` gach teip láimhseálaí don aisghlao.
- `examples/net_base.rs`: taispeántáil iomlán ar pharsáil seicead, pobail bhuaillte malla agus soicéid gan cheangal.

## Úsáid agus comhéadain

Taispeántáil iomlán oibríth thíos a fhreagraíonn do `examples/net_base.rs`:

```rust
//! Parsáil seoltaí soicéad in situ, faigh maoláin as linnte a chruthaítear go leisciúil ar iasacht, agus glac soicéad neamhcheangailte líneach chugat ar chroí amháin.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Parsáil foinsí téacs agus luacha gan teagmháil leis an gcarn.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Parsáiltear litreacha téacs in situ: ní dhéantar iarratais DNS, agus ní chruthaítear teaghráin idirmheánacha. IPv4 agus IPv6
  // comhroinneann a litreacha an pointe iontrála céanna.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Tá luach an seolta mar aon leis an port ann cheana sa chuimhne; ní chuireann foinse an túpla ach clúdach `SocketAddr` air.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Cruthaítear dhá linn ar an gcéad úsáid, agus glactar soicéad neamhcheangailte chugat.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // Cuireann `NetCore::new` linn neamhthosaithe i gclúdach: níl ceachtar den dá linn chúltaca ann go fóil, mar sin nuair a
  // thógtar an croí, ní leithdháiltear aon stóras maolánach.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Ní chruthaítear an linn arena ach ag an gcéad iasacht áitiúil. Toisc go bhfuil comhthéacs an chroí iontráilte ag an bpointe seo, cláróidh an linn a
  // crúca athghabhála 1 Hz freisin.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // Roghnaíonn `alloc` an rang méide is lú ar féidir leis méid an iarratais a choinneáil.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Cruthaíonn an cúlchóras an linn ghlactha atá á bainistiú ag an tiománaí ar an gcéad iasacht, agus cuirtear sa taisce í ina dhiaidh sin; ní chuirtear toradh cruthaithe teipthe sa taisce.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Is tógálaí inchoipeáilte é an rogha, a chuireann `SockCfg` an chonartha i gclúdach.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // Is láimhseáil líneach é `Unbound`: ídítear é nuair a ghlactar chugat é agus cláraítear leis an gcroí reatha é, mar sin ní féidir an tuairisceoir céanna a
  // ghlacadh chugat faoi dhó.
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

## Cúlra dearthaithe

Tugann `ToSocketAddrs` sa leabharlann chaighdeánach an téacs do réiteach ainmneacha fearainn; féadfaidh sé leithdháileadh a dhéanamh nó bac a chur, agus ceanglaíonn sé parsáil uimhriúil agus réiteach ainmneacha ar an gconair chéanna. Ní láimhseálann `hio_net` ach seoltaí uimhriúla: tugtar an téacs in situ do `SocketAddr::parse`, agus fágtar teaghráin ainmneacha fearainn ag `hio_dns` sa chiseal uachtarach. Úsáideann `ToSockAddr` trait chun foinsí mar théacs, `SocketAddr`, túplaí seolta agus port, agus eagair a chomhchaighdeánú, ionas nach gá do chód prótacail idirdhealú a dhéanamh maidir le cé acu ceann a thugann an glaonnaí; ligeann `SingleAddrIter` toradh aonair a chur ar ais mar atrialltóir freisin, gan é a bhosca ná `Vec` a leithdháileadh.

Braitheann rogha na bpobal bhuaillte ar an bhfactóir an bhfuil fáil ghabháil tiomóra ann i ndáiríre. Ní gá pobail thiompóir do chláir a n-úsáideann soicéad ginearálta amháin; ní gá mór-arena do chláir a dhéanann páirceadh prótacail beag amháin. Déanann dhá `OnceCell` an chúrsaíocht a phostú go dtí an chéad tagairt, ní dhéanann `NetBufPool::new` aon dháileacht ar an gcruach, ní dhéanann `NetCore::new` ach aon `Rc` do na lámhíní comhroinnte; ní scríobhtar toradh teip `driver_pool` ar an suíomh, chun go mbeadh earráid sheáchama ar an bpobail go buan. Dáilítear an pobail thiompóra ag an gcúlscáth le slábhraí seasta, cuingeann an pobail áitiúil le mór-arena de réir clas mhéid, tá cur chuige éagsaí acu mar sin ní chuireann aon cheann i gcrích an ceann eile.

Leathnaíonn an arena le buairt saothair, agus tar éis na mbuaire a bheith thart fanann bloic saora ina mbíonn na leighis máipithe ann. Tá tick ghlanaigh gach soicind ag gach croí cheana, ní gá don phobail ach a bheith cláraithe mar `ReclaimHook`, gan aon amadáin nó líníne cúil; tá an graon soicind go leor chun cuimhne saor a ghlanadh gan a bheith ina chostas ar an nglanach féin. Tá an glanach ceangailte ar an gcurtacha seachas ar an bpobail: tá foinn uimhreacha amháin ag an gcinnteoireacht saoire, ní gá don phobail amháin amadáin a choinneáil, ná glacadh leis go bhfuil sí i mbíogán ag rith.

Ní féidir le gairimh soicéad a chlárú ach aon uair, scríobhann `Unbound` an srianta sin isteach sa chóras cineálacha le `adopt` a mhaistíonn: aistrítear an lámhín ar luach, agus ní bhíonn an luach bunaidh ann aon uair eile tar éis an ghlacadh. Baineann staid na bpobal le croí amháin; déanann `!Send + !Sync` `NetBufPool` earráid chomhdhéanta nuair a roinntear é tras-líníne; aistrítear `Unbound` amháin tras-chroí, agus tá an gairimh bunaidh atá aige `Send`. Mar sin ní gá aon chuntas adamhach ná glúin, cinntear ceartacht trí seasmhacht seachas trí phrionsabail sioncronaithe.

## Sonraí an mheasúnaithe feidhmíochta

${ ./bench/detail.md }
