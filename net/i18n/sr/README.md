# hio_net

Заједнички основни слој hio мрежног стета. Ставља дељене делове свих транспортних бекендова у исти слој: парсирање адресних литерала у месту, по језгору лено креирани басени буфера, градивка опција сокета, као и линеарни рукаци сокета које ниједно језгро још није преузело.

Interfejs je projektovan oko jednojezgrenog događajnog petlje. `NetCore<D>` drži drajver i bazen buffera, `Unbound<D>` predstavlja soket koji je konfigurisan ali nije registrovan, a `ToSockAddr` rešava samo numeričke adrese, bez pretrage domena.

## Процена учинка

${ ./bench.md }

## Ključne karakteristike

- Alokacija nulte adrese: `to_sock_addr` i `first_sock_addr` od `ToSockAddr` rešavaju tekst u mestu u `SocketAddr`, bez rešavanja domena. `SingleAddrIter` čuva rezultat u `Option<SocketAddr>` na steku, a `size_hint`, `count` i `ExactSizeIterator::len` se izvode iz tog jednog polja. Implementirani su `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` i `&T`; nevalidni tekst vraća `NetError::InvalidAddr`, a prazno polazno vraća `NetError::EmptyAddr`.
- Pasivni bazen buffera: `NetBufPool<D>` koristi dva `OnceCell` da odvojeno čuva bazen kojim upravlja drajver i lokalni arena bazen. `NetBufPool::new` i `NetCore::new` samo stvaraju prazne priključke, ne alociraju buffere; `driver_pool` zatražuje od `NetDriver::buf_pool_new` tek na prvom pozivu, a na neuspeh ne čuva rezultat i pokušava ponovo na sledećem pozivu; `local_pool` gradi bazen tek na prvom pozivu pomoću `BufPool::with_cfg`. `alloc(size)` bira najmanju `SizeClass` koja može da primi `size`, a `alloc_class(class)` direktno uzima zadati ključ veličine.
- 1 Hz хук за повлачење: када се локални басен креира, ако је већ унутар `hio_exec::CoreContext`, региструје се као `ReclaimHook` преко `hio_exec::try_register_reclaim`; секундни тик за повлачење извршиоца затим позива `on_reclaim` ради ослобађања неактивних арена. `is_reclaim_registered` пријавља резултат регистрације; када нисмо у контексту, басен остаје нерегистрисан, па се басен може створити пре лансирачког циклуса. `trim_idle_rss(now_ns)` ручно покреће исти ток повлачења када басен већ постоји; басени који нису створени неће бити створени тиме; деструктор `NetBufPool` опозива хук.
- Линеарни рукаци сокета: `Unbound<D>` омотава `NetDriver::UnboundSock`, помера се по вредности преко нити; `adopt` конзумира рукац и на циљном језгру позива `NetDriver::sock_adopt`, те исти дескриптор не може бити регистрован двапут. `OwnedSock<D>` је власник регистрованог ручка, чува рукац у `ManuallyDrop`, синхронки ослобађа при деструкцији; `close` и `into_parts` предају рукац по вредности callback-у за завршетак драйвера или другом омотачу. `SockOpt` је Copy градивка за `SockCfg`, пружа `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` и `with_v6_only`; два метода за групно постављање директно користе имплементацију `SockCfg`. `NetCore<D>` дели драйвер и басен кроз два `Rc`; `clone` само увећава бројач референци.
- Ниска спрегнутост и без синхронизације нити: крејта, осим `thiserror`, зависи искључиво од `hio_trait`, `hio_buf` и `hio_exec`; не зависи од `hio_sync`, `hio_dns` нити од крејта протокола. `NetBufPool` користи `PhantomData<*mut ()>` да задржи `!Send + !Sync`; `NetCore<D>` наслеђује исто ограничење преко уградног `Rc<NetBufPool<D>>`; преко нити се помера искључиво власништво над `Unbound<D>`. Стање у басену организовано је кроз `Rc`, `Cell` и `RefCell`; нема ни атомских инструкција, ни локова.

## Распоред фајлова

- `src/lib.rs`: deklaracije modula, dokumentacije na nivou crate-a, globalna ograničenja lint-a i ponovni izvoz na koren crate-a.
- `src/error.rs`: grane neuspeha `NetError`, alias `Result<T>` i konverzija u `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` i sve implementacije polaznih adresa.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` i `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` и `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, општи `ReuniteError<R, W>`, као и два макра `forward_half!` и `split_io!`; позајмљиве/власничке половине и траити за читање/писање за TCP и UDS ре користе се кроз њих.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` и `DEFAULT_BACKLOG`, заједнички за TCP и UDS лиснере. Серијални циклус се завршава искључиво када пријем не успе, неуспех процесора утиче само на своју везу; `serve_with` сваки неуспех процесора предаје callback-у.
- `examples/net_base.rs`: potpuno prikazivanje rešavanja adresa, pasivnog bazena buffera i nevezanog soketa.

## Коришћење и интерфејс

Sledeći potpuno izvodljiv primer odgovara `examples/net_base.rs`:

```rust
//! Парсира адресе сокета у месту, позајмљује лено креирани басенске буфере и преузима линеарни необвезан сокет на једном језгру.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Парсира текстуалне и вредносне изворе, без додира са хипом.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Текстуални литерали се парсирају у месту: не ради се DNS упита, нити се стварају интермедијарни стрингови. IPv4 и IPv6
  // литерали деле исти улаз.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Адресна вредност уз порт већ постоји у меморији; tuple извор једноставно је омотава у `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// При првом коришћењу креира два басена и преузима необвезан сокет.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` омотава неиницијализован басен: ниједан резервни басен још не постоји, па конструкција језгра
  // не алокује никакво складиште за буфере.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Арена басен се креира тек при првом локалном позајмљивању. Пошто смо тада у већ уђеном контексту језгра, басен ће регистровати
  // свој 1 Hz хук за повлачење.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` бира најмањи разред величина који може сместити тражени обим.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Басен за пријем који води драйвер креира бекенд при првом позајмљивању; након тога се кешира. Неуспех креирања не кешира се.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Опције су Copy градивка, омотава контрактну `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` је линеарни рукац: преузимање га конзумира и региструје на тренутном језгру, па исти дескриптор не може бити
  // преузет двапут.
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

## Pozadina projektovanja

Стандардни `ToSocketAddrs` предаје текст резолвирању домена, може алоковати, може блокирати, и везује нумеричко парсирање са парсирањем имена на истој путањи. `hio_net` преузима само нумеричке адресе: текст се парсира на месту кроз `SocketAddr::parse`, док се доменски стрингови остављају горњем слоју `hio_dns`. `ToSockAddr` кроз траит уједињава текст, `SocketAddr`, tuple од адресе и порта, као и низове и сличне изворе; код протокола не мора да раздваја који извор је позивар проследио; `SingleAddrIter` омогућава да се један резултат врати као итератор, без паковања у box или алокације `Vec`-а.

Izbor bazena buffera zavisi od toga da li veza zaista koristi upravljani prijem. Programi koji samo šalju i primaju preko običnih soketa ne trebaju bazen drajvera, a programi koji obavljaju samo malo rešavanja protokola ne trebaju ni velike arene. Dva `OnceCell` pomeraju vreme kreiranja na prvo uzimanje, `NetBufPool::new` sam po sebi ne stvara alociranje na heap-u, a `NetCore::new` alocira samo jedan `Rc` za zajednički handle; neuspešni rezultat `driver_pool` ne upisuje se u priključak, što sprečava da jedan prolazni neuspeh trajno učini bazen neupotrebljivim. Bazen drajvera alocira pozadina po fiksnom broju bloka, a lokalni bazen mapira arenu prema ključu veličine; namene su različite, pa se ne pokreću međusobno.

Arena se širi tokom naleta saobraćaja, a posle naleta neiskorišćeni blokovi još uvek zauzimaju mapirane stranice. Svako jezgro već ima obnavljajući tick izvršavača, pa bazen treba samo da se registruje kao `ReclaimHook`, bez sopstvenog timer-a ili pozadinske niti; granula od jedne sekunde je dovoljna da se povrati neiskorišćena memorija, a da sama obnova ne postane teret. Obnavljanje je vezano za izvršavač, a ne za bazen: za utvrđivanje neiskorišćenosti postoji jedinstven izvor vremena, bazen ne mora da drži timer i ne mora da pretpostavlja da se nalazi u nekoj petlji koja traje.

Deskriptor soketa može da se registruje samo jednom, a `Unbound` koristi `adopt` koji konzumira vrednost da ovo ograničenje zapiše u tip: handle se prenosi po vrednosti, a posle preuzimanja prvobitna vrednost više ne postoji. Status bazena pripada jednom jezgru, a `!Send + !Sync` od `NetBufPool` pretvara deljenje preko niti u grešku tokom compile-a; preko jezgara se prenosi samo `Unbound`, a njegov prvobitni handle je `Send`. Tako nisu potrebni atomski brojači ili brave, a ispravnost se garantuje vlasništvom, a ne primitivima za sinhronizaciju.

## Деталји процене учинка

${ ./bench/detail.md }
