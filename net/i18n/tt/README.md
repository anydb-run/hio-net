# hio_net

hio челтәр стегасының уртак нигезе. Ул барлык транспорт тышкы өлешләре өчен уртак булган өлешләрне бер катлауга җыя: адрес литералларын урында ачу, ядролар буенча талап ителгәндә генә тудырыла торган буфер пуллары, socket опцияләре төзүчесе, һәм әле бер ядро да алмаган сызыклы socket ишелеге.

Интерфейсләр бер чәк вакыйка дошкычы тирәсендә төзелгән. `NetCore<D>` бер драйвер һәм бер буфер пулын тотый, `Unbound<D>` көйләнгән, ләкин теркәлмәгән сокетны аңлата, `ToSockAddr` санлы адресларны гына аңлый, домен исеме эзләве ясамый.

## Эффективлык бәяләү

${ ./bench.md }

## Нигези үзенчәлекләр

- Нөлдән бүленмә адрес аңлау: `ToSockAddr`-ның `to_sock_addr` һәм `first_sock_addr` матбугатны урында `SocketAddr` итеп аңлый, домен аңламавы ясамый. `SingleAddrIter` нәтиҗәне стаканның `Option<SocketAddr>` урынында саклый, `size_hint`, `count` һәм `ExactSizeIterator::len` — барысы да бер фält итеп чыгарыла. `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` һәм `&T` өчен ясалган; матбугат дөрес булмаса `NetError::InvalidAddr` кайтыра, чыганак буш булса `NetError::EmptyAddr` кайтыра.
- Әкреннән буфер пулы: `NetBufPool<D>` ике `OnceCell` аша драйвер пулын һәм урынындагы арена пулын аерым саклый. `NetBufPool::new` һәм `NetCore::new` буш урыннар гына ясап, буфер бүленмә ясамый; `driver_pool` беренче чакыруда гына `NetDriver::buf_pool_new` аша сорау бирә, уңай булмаса кэшләми, икенче чакыруда яңадан тырыша; `local_pool` беренче чакыруда гына `BufPool::with_cfg` аша пул ясый. `alloc(size)` `size` тәэмин итә ала торган иң кечкенә `SizeClass` сайлый, `alloc_class(class)` билгеләнгән зурлыкны турыдан-туры ала.
- 1 Hz кире кайту хупы: локаль пул тудырылганда, әгәр ул `hio_exec::CoreContext` эченә алдан кергән булса, `hio_exec::try_register_reclaim` аша `ReclaimHook` итеп теркәлә, үтәргечнең һәр секундтагы кире кайту чеке аннан соң `on_reclaim` чакырып буш арена ирештерә. `is_reclaim_registered` теркәлү нәтиҗәсен хәбәр итә; контекстка кермәгәндә пул теркәлмәс булып кала, старт циклыннан алдыннан пулны тудырырга мөмкин. `trim_idle_rss(now_ns)` пул инде булганда шул ук кире кайту процессын кул белән чакыра, тудырылмаган пул шуның аркасында тудырылмый; `NetBufPool` юкка чыкканда хуп алына.
- Сызыклы socket ишелеге: `Unbound<D>` `NetDriver::UnboundSock` ны каплаган, кыйммәт буенча ядролар аша күчерелә; `adopt` ишелекне ашап, максат ядросында `NetDriver::sock_adopt` чакыра, шуңа күрә бер үк дескриптор ике тапкыр теркәлә алмый. `OwnedSock<D>` теркәлгән ишелекнең хуҗасы, ишелекне `ManuallyDrop` эчендә саклый, юкка чыкканда синхрон ирештерә, `close` һәм `into_parts` исә ишелекне кыйммәт буенча драйвер тәмамлау кире чакыруына яки башка капка тапшыра. `SockOpt` — `SockCfg` нин күчерелә торган төзүчесе, `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` һәм `with_v6_only` бирә; ике партиячә көйләү методы `SockCfg` үтәлешен турыдан-туры кабат куллана. `NetCore<D>` ике `Rc` аша драйвер һәм пулны уртак итә, `clone` бары тик сылтамалар санын арттыра.
- Төшкә бәйлелек ким һәм ядро синхронлашу юк: crate `thiserror` тан тыш бары тик `hio_trait`, `hio_buf` һәм `hio_exec` кә бәйле, `hio_sync`, `hio_dns` яки протокол crate кә бәйле түгел. `NetBufPool` `PhantomData<*mut ()>` аша `!Send + !Sync` итеп саклый, `NetCore<D>` андагы `Rc<NetBufPool<D>>` аша шул ук чикләрне мирада; ядролар аша бары тик `Unbound<D>` иялеклеген күчерәләр. Пул эчендәге халәт `Rc`, `Cell` һәм `RefCell` белән оештырылган, атомар инструкцияләр һәм киләчәкләр юк.

## Файллар тармагы

- `src/lib.rs`: модуль аңлатмалары, crate дәрәҗәсендәге документация, гомуми lint чикләүләре һәм crate тамыр чыгармалары.
- `src/error.rs`: `NetError` үрлелек тармаклары, `Result<T>` псевдонимы һәм `std::io::Error`-га әйләнергә.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` һәм барлык адрес чыганакларының үтәлүе.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` һәм `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` һәм `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, гомуми `ReuniteError<R, W>`, һәм `forward_half!`, `split_io!` ике макро; TCP һәм UDS ның карыз/иялеклек ярым өлешләре һәм укырга/язарга trait үтәлешләре алар аша кабат кулланыла.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` һәм `DEFAULT_BACKLOG`, TCP һәм UDS тыңлаучылар уртак кулланалар. Серияле цикл бары тик кабул уңыссыз булганда тәмамлана, процессор уңыссызлыгы бары тик үз уңайштыруына гына тәэсир итә; `serve_with` һәр процессор уңыссызлыгын кире чакыруга тапшыра.
- `examples/net_base.rs`: адрес аңлау, әкреннән буфер пулы һәм бәйлеми булмаган сокетларның тулы дэмоны.

## Куллану һәм интерфейсләр

Түбәндәге тулы эшкә китерелә алучы мисал `examples/net_base.rs`-ка туры килә:

```rust
//! Socket адресын урында ачу, инерция белән тудырылган пул буферларын карыз итеп алу, һәм бер ядрода сызыклы бәйләнгән socket ны алу.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Мәгънә текстны һәм кыйммәт чыганакларын ачу, җирлеккә тиргәсми.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Текст литералларын урында ачу: DNS соравы ясамый, уртадагы юл күршен дә тудырмый. IPv4 һәм IPv6
  // литераллары бер үк керү ишеген кулланалар.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Адрес кыйммәте һәм порт мәгънәдә инде тора, түпәк чыганак аны бары тик `SocketAddr` ка каплый.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Беренче кулланганда ике пул тудыра, һәм бер бәйләнгән socket ны ала.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` башлангычлаштырылмаган пулны каплый: ике запас пул да әле юк, шуңа күрә керәш
  // бер буфер саклау өчен дә бүленмә бирми.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Беренче локаль карыз ану гына арена пулын тудыра. Бу вакытта ядро контекстында булганлыктан, пул
  // аның 1 Hz кире кайту хупын теркәя.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` сорав кыйммәтен сыйдырырлык иң кечкенә зурлык классын сайлый.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Драйвер тотоган кабул пулын тышкы өлеш беренче карыз ану вакытында тудыра, аннан соң кешкә саклый; тудыру уңыссыз булса, нәтиҗә кешкә сакланмый.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Опцияләр — күчерелә торган төзүче, килешүнең `SockCfg` ны каплый.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` — сызыклы ишелек: алу аны ашап, хәзерге ядрога теркәя, шуңа күрә бер үк дескриптор
  // ике тапкыр алына алмый.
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

## Дизайн фонлары

Стандарт китәпханәнең `ToSocketAddrs` текстны домен атуга тапшыра, бүленмә бирергә дә, килешүлеп торырга да мөмкин, һәм сан атуны исем ату белән бер юлда бәйли. `hio_net` бары тик сан адресларын гына ала: текст урында `SocketAddr::parse` га тапшырыла, домен юл күрше өске катлаудагы `hio_dns` ка калдырыла. `ToSockAddr` trait аша текстны, `SocketAddr` ны, адрес һәм порт түпәген, әлмәкләр һ.б. чыганакларны берләштерә, протокол коды чакыручы нинди биргәнен аерырга мәҗбүр түгел; `SingleAddrIter` бер нәтиҗәне дә итератор формасында кире кайтару мөмкинлеген бирә, капка яки `Vec` бүленмәсе кирәкмидән.

Буфер пулын сайлау тотынычлар чыннан да идаралы кабул ишләнгәненә бәйле. Адәти сокетлар гына җибәрү-алучы программаларга драйвер пулы киресез, аз гына протокол аңлавы ясаучы программаларга да зур ареналар киресез. Ике `OnceCell` иҗат вакытын беренче буынуга чикли, `NetBufPool::new` үзе җир бүленмә ясамый, `NetCore::new` уртак кулланма өчен бер `Rc` гына бүләнә; `driver_pool` үрлелек нәтиҗәсе урынга язылмый, бер вакытлы хаталык пулны мәңге эшләмәскә әйләнергә иртәрәк булмас өчен. Драйвер пулы арка фиксән блок саны буенча бүләнә, урынындагы пул зурлык класслары буенча аренага тапкырлана, икесе төрле максатлы, шуңа күрә бер-берсен чакырмай.

Арена киләшлек вакытында киңәя, киләшлек тәмамланганнан соң буш блоклар һаман карталарны тутыра. Үз чәгендә дошкычның кире алу тике бар, пул бары тик `ReclaimHook` итеп теркәлүе кирәк, үз сааты яки фоны чәге юк; бер секунд дәрәҗәсе буш җирне кире алырга җитә, һәм кире алу үзе йокы булып ясамый. Кире алу дошкычка, пулга түгел тотыла: бушлыкны аныклау бердәнбер сааттан алына, пул үзе саат тотырга мәҗбүр түгел, һәм үзе кайсы да булса эшләүче дошкычта икәнен фараз итми.

Сокет тасвирламасы бары тик бер тапкыр теркәлә ала, `Unbound` үзлек килгереюче `adopt` аша бу чикләнешне тип системасына яза: кулланма кыйммәт буларак тапшырыла, кабыл ителгәннән соң баштагы кыйммәт аралмый. Пул халәте бер чәккә карый, `NetBufPool`-ның `!Send + !Sync` чәкләр аша уртаклауны төпкәлеш хатасына әйләндерә; чәкләр аша бары тик `Unbound` күчерелә, аның тоткан баштагы кулланмасы `Send`. Шуңа атомлы санагыч яки килләр киресез, дөреслек үзлек бәйләнеше белән, бәйләнеш прымәләре белән тәэмин ителә.

## Эффективлык бәяләве аермалары

${ ./bench/detail.md }
