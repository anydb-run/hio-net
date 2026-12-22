# hio_net

Zajednički temelj hio mrežnog sloja. Dioni dijelovi svih transportnih pozadinskih modula smješteni su u istom sloju: in-place parsiranje literala adresa, lenjo stvaranje baza bufera po jezgri, graditelj opcija soketa te linearni ručke soketa koje još nije preuzela nijedna jezgra.

Sučelje je osmišljeno oko single-core događajne petlje. `NetCore<D>` drži jedan driver i jedan buffer pool, `Unbound<D>` označava konfigurirani ali nepregistreni socket, a `ToSockAddr` analizira samo numeričke adrese, bez upita domene.

## Procjena performansi

${ ./bench.md }

## Ključne značajke

- Analiza adresa s nulom alocacija: metode `to_sock_addr` i `first_sock_addr` na `ToSockAddr`-u analiziraju tekst na licu mjesta u `SocketAddr`, bez analize domene. `SingleAddrIter` čuva rezultat u `Option<SocketAddr>` na stacku; `size_hint`, `count` i `ExactSizeIterator::len` izvode se iz tog jednog polja. Implementirano za `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` i `&T`; nevažeći tekst vraća `NetError::InvalidAddr`, prazan izvor vraća `NetError::EmptyAddr`.
- Lažni buffer pool: `NetBufPool<D>` koristi dva `OnceCell` polja – jedno za driver-om upravljeni pool, drugo za lokalni arena pool. `NetBufPool::new` i `NetCore::new` stvaraju samo prazna utora, ne alociraju buffere; `driver_pool` poziva `NetDriver::buf_pool_new` tek pri prvom pozivu, ne uspije li, rezultat se ne kešira pa se pri sljedećem pozivu ponovno pokušava; `local_pool` gradi pool putem `BufPool::with_cfg` tek pri prvom pozivu. `alloc(size)` bira najmanji `SizeClass` koji smješta `size`, a `alloc_class(class)` direktno uzima zadanu veličinsku klasu.
- Kukica za opozivanje od 1 Hz: lokalni bazen se, pri stvaranju, ako je već ušao u `hio_exec::CoreContext`, registrira putem `hio_exec::try_register_reclaim` kao `ReclaimHook`, nakon čega svakosekundni tick opozivanja izvršitelja pozove `on_reclaim` i oslobodi slobodni arena. `is_reclaim_registered` prijavljuje rezultat registracije; ako kontekst nije ušao, bazen ostaje neregistriran i može se stvoriti prije pokretne petlje. `trim_idle_rss(now_ns)` ručno pokreće isti proces opozivanja ako bazen već postoji; nestvoreni bazen se time ne stvara; `NetBufPool` poništava kukicu pri destrukciji.
- Linearni ručke soketa: `Unbound<D>` omotaš je za `NetDriver::UnboundSock` i pomiče se po vrijednosti preko nitki; `adopt` potroši ručku i na ciljnoj jezgri pozove `NetDriver::sock_adopt`, pa isti deskriptor ne može biti registriran dvaput. `OwnedSock<D>` vlasnik je registrirane ručke, ručku čuva u `ManuallyDrop` i sinkrono je oslobađa pri destrukciji, dok `close` i `into_parts` po vrijednosti predaju ručku callbacku za završetak pokretača ili drugom omotašu. `SockOpt` kopijabilni je graditelj za `SockCfg` koji pruža `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` i `with_v6_only`; dva njegova metoda za grupno postavljanje izravno ponovno koriste implementaciju `SockCfg`. `NetCore<D>` dijeli pokretač i bazen kroz dva `Rc`, a `clone` samo povećava referentni brojač.
- Niska spregnutost i bez sinkronizacije nitki: crate osim `thiserror` ovisi samo o `hio_trait`, `hio_buf` i `hio_exec`, a ne o `hio_sync`, `hio_dns` niti o protokolarnim crateovima. `NetBufPool` kroz `PhantomData<*mut ()>` zadržava `!Send + !Sync`, `NetCore<D>` preko unutrašnjeg `Rc<NetBufPool<D>>` nasljeđuje isto ograničenje; preko nitki se pomiče samo vlasništvo nad `Unbound<D>`. Stanje u bazenu organizirano je kroz `Rc`, `Cell` i `RefCell`, bez atomskih naredbi i zaključavača.

## Raspored datoteka

- `src/lib.rs`: deklaracije modula, dokumentacija na razini cratea, globalna lint ograničenja i ponovna izvozenja na korijenu cratea.
- `src/error.rs`: grane neuspjeha za `NetError`, alias za `Result<T>` i pretvorba u `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` i sve implementacije izvora adresa.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` i `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` i `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, opći `ReuniteError<R, W>`, te makroi `forward_half!` i `split_io!`; polovine posudbe/vlasništva za TCP i UDS kao i implementacije traitova za čitanje i pisanje ponovno se koriste kroz njih.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` i `DEFAULT_BACKLOG`, zajednički za TCP i UDS slušatelje. Serijalna petlja završava samo pri neuspjelu prihodu, neuspjeh procesora utječe samo na svoju vezu; `serve_with` svaki neuspjeh procesora predaje callbacku.
- `examples/net_base.rs`: kompletna demonstracija analize adresa, lažnog buffer poola i nespojenog socketa.

## Upotreba i sučelje

Sljedeći potpuni pokretan primjer odgovara `examples/net_base.rs`:

```rust
//! In-place parsiranje adresa soketa, posudba lenjo stvorenih baza bufera i preuzimanje linearnog nevezanog soketa na jednoj jezgri.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Parsiranje iz izvora teksta i vrijednosti, bez dodira s rasporedom.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // In-place parsiranje literala teksta: bez DNS upita i bez stvaranja međuskih nizova. IPv4 i IPv6
  // literali dijele isti ulaz.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Vrijednost adresa s portom već postoji u memoriji; izvor koricega ga samo omota kao `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Pri prvom korištenju stvara dva baza i preuzima jedan nevezani soket.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` omata nepokretan bazen: nijedan od dva rezervna baza još ne postoji, pa konstrukcija jezgre
  // ne dodjeljuje ni jednu pohranu bufera.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Prva lokalna posudba stvara arena bazen. Budući da smo tada u već ušloj jezgrinoj kontekstu, bazen registrira
  // svoju kukicu za opozivanje od 1 Hz.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` bira najmanju klasu veličine koja može smjestiti zatraženu veličinu.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Primoprezemani bazen za primanje koji pokretač stvara pri prvoj posudbi, nakon čega ga kešira; rezultat neuspjelog stvaranja se ne kešira.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Opcije su kopijabilni graditelj koji omotava ugovorni `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` je linearna ručka: preuzimanje je potroši i registrira na trenutnoj jezgri, pa isti deskriptor ne može biti
  // preuzet dvaput.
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

## Pozadina dizajna

Standardni `ToSocketAddrs` predaje tekst rješavanju domena, može dodjeljivati, može blokirati i spaja numeričko rješavanje s rješavanjem imena u istom putu. `hio_net` preuzima samo numeričke adrese: tekst se in-place predaje `SocketAddr::parse`, a nizove domena ostavlja se višoj razini `hio_dns`. `ToSockAddr` traitom jedinstveno pokriva tekst, `SocketAddr`, kore adresa i portova te nizove, pa protokolarni kod ne mora razlikovati koji je izvor dao pozivatelj; `SingleAddrIter` omogućuje da se i pojedinačni rezultat vrati kao iterator bez kutijizacije ili dodjele `Vec`.

Odabir buffer poola ovisi o tome koristi li veza zaista upravljeni primanje. Programi koji samo slaju i primate običnim soketima ne trebaju driver pool, a programi koji rade malu količinu protokolne analize ne trebaju ni velike arene. Dva `OnceCell` odgađaju stvaranje do prvog posudbenja; sam `NetBufPool::new` ne stvara alocacije na stogu, a `NetCore::new` alokira jedan `Rc` samo za dijeljenu ručku; neuspješan rezultat `driver_pool` ne upisuje se u utor, izbjegavajući da jednokratna greška trajno onemogući pool. Driver pool backend alokira po fiksnom broju blokova, lokalni pool mapira arene po veličinskim klasama – svrhe se razlikuju, pa se međusobno ne okida.

Arena se širi tijekom prometnih izbijanja, a nakon izbijanja neiskorišteni blokovi i dalje zauzimaju mapirane stranice. Svaka jezgra već ima tick za reclaim izvršavatelja, pa poolu samo treba registrirati kao `ReclaimHook` – nema potrebe za vlastitim tajmerom ni pozadinskom niti. Sekundna zrnovitost dovoljna je za oporavak neiskorištene memorije, a sam proces reclaima ne postaje teret. Reclaim je vezan na izvršavatelj, a ne na pool: odluka o neiskorištenosti ima jedinstveni izvor sata, pa pool sam ne mora držati tajmer niti pretpostavljati da se nalazi u nekoj pokretnoj petlji.

Socket deskriptor može se registrirati samo jednom, pa `Unbound` putem konzumirajućeg `adopt`-a tu ograničenja upisuje u tipovni sustav: ručka se prenosi po vrijednosti, a nakon preuzimanja originalna vrijednost više ne postoji. Stanje poola pripada jednoj jezgri, pa `!Send + !Sync` na `NetBufPool` pretvara dijeljenje izmedu nitiju u grešku kompajleracije; izmedu jezgri premješta se samo `Unbound`, čiji se izvorni deskriptor može slati (`Send`). Time nisu potrebni atomski brojači ni brave – ispravnost jamči vlasništvo, a ne sinkronizacijski primitivei.

## Detalji procjene performansi

${ ./bench/detail.md }
