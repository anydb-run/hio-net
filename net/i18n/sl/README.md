# hio_net

Skupna podlaga omrežnega sklada hio. Dele, ki jih imajo skupni vsi prenosni vretenci, združuje v isti plasti: neposredno razčlanjanje doslovcev naslovov, lazno po jedrih ustvarjena skladišča ponovnih, graditelj možnosti vtičnic ter linearna roka vtičnice, ki je še ni prevzel noben jedro.

Vzorci so oblikovani okoli zanke dogodkov za eno jedro. `NetCore<D>` nosi en pogonski program in eno skupino medpomnilnika, `Unbound<D>` predstavlja konfiguriran, a še neregistriran soket, `ToSockAddr` razčlani samo številčne naslove, brez iskanja imen domen.

## Ocena zmogljivosti

${ ./bench.md }

## Ključne lastnosti

- Razčlanjanje naslovov brez dodelitve: `to_sock_addr` in `first_sock_addr` v `ToSockAddr` lokalno razčlanita besedilo v `SocketAddr`, brez razreševanja imen domen. `SingleAddrIter` shranji rezultat v `Option<SocketAddr>` na steblu; `size_hint`, `count` in `ExactSizeIterator::len` so vsi izpeljani iz tega enega polja. Implementirano za `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` in `&T`; neveljavno besedilo vrne `NetError::InvalidAddr`, prazen vir vrne `NetError::EmptyAddr`.
- Lenoba skupina medpomnilnika: `NetBufPool<D>` z dvema `OnceCell`-oma ločeno hrani pogonsko upravljan skupino in lokalno arena skupino. `NetBufPool::new` in `NetCore::new` ustvarita samo prazna mesta, brez dodelitve medpomnilnika; `driver_pool` ob prvem klicu zahteva od `NetDriver::buf_pool_new`, napake ne shrani, ob naslednjem klicu poskusi znova; `local_pool` ob prvem klicu ustvari skupino z `BufPool::with_cfg`. `alloc(size)` izbere najmanjši `SizeClass`, ki prilega `size`, `alloc_class(class)` pa neposredno vzame določeni velikostni razred.
- Kljukica za predajo 1 Hz: lokalno skladišče ponovnih se ob ustvarjanju, če je že vstopilo v `hio_exec::CoreContext`, s pomočjo `hio_exec::try_register_reclaim` registrira kot `ReclaimHook`; vsakosekundna predajna kljukica izvajalca nato pokliče `on_reclaim` za sproščanje prostih aren. `is_reclaim_registered` poroča o rezultatu registracije; če v kontekst še ni bilo vstopljeno, skladišče ostane neregistrirano, zato ga je mogoče zgraditi pred zagonom zanke. `trim_idle_rss(now_ns)` ročno sproži isti postopek predaje, če skladišče že obstaja; skladišča, ki še niso bila ustvarjena, se zaradi tega ne ustvarijo; ob uničenju `NetBufPool` se kljukica odjavi.
- Linearna roka vtičnice: `Unbound<D>` ovije `NetDriver::UnboundSock` in se po vrednosti premika med niti; `adopt` porabi roko in na ciljnem jedru pokliče `NetDriver::sock_adopt`, zato se isti deskriptor ne more dvakrat registrirati. `OwnedSock<D>` je lastnik registrirane roke; roko hrani v `ManuallyDrop` in jo ob uničenju sinhrono sprostí. `close` in `into_parts` pa po vrednosti roko prepustita zaključni kljukici gonila ali drugemu ovoju. `SockOpt` je Copy graditelj za `SockCfg`, ki ponuja `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` in `with_v6_only`; dve metodi za kolektivno nastavljanje neposredno ponovita uporabo implementacije `SockCfg`. `NetCore<D>` z dvema `Rc` skrepava gonilo in skladišče; `clone` samo poveča števec referenc.
- Nizka sklenjenost in brez sinhronizacije niti: paket crate razen `thiserror` odvisen samo od `hio_trait`, `hio_buf` in `hio_exec`; ni odvisnosti od `hio_sync`, `hio_dns` ali protokolskih paketov. `NetBufPool` s `PhantomData<*mut ()>` ohranja `!Send + !Sync`; `NetCore<D>` prek vsebovanega `Rc<NetBufPool<D>>` deduje enako omejitev; med niti se premika samo lastništvo `Unbound<D>`. Stanje v skladišču je urejeno s `Rc`, `Cell` in `RefCell` — brez atomskih ukazov in zaklepov.

## Razporeditev datotek

- `src/lib.rs`: izjave modulov, dokumentacija na ravni crate, globalne omejitve lint in ponovni izvoz na korenu crate.
- `src/error.rs`: veji napak `NetError`, sinonim `Result<T>` in pretvorba v `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` in vse implementacije virov naslovov.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` in `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` in `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, splošen `ReuniteError<R, W>` ter dva makrosa `forward_half!` in `split_io!`; polovici izposoje in lastništva ter implementaciji read/write trait-ov za TCP in UDS se s pomočjo teh ponovno uporabljajo.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` in `DEFAULT_BACKLOG`, skupni za poslušalca TCP in UDS. Poslabljana zanka konča samo ob neuspehu sprejema; neuspeh obdelovalca vpliva samo na njegovo lastno povezavo; `serve_with` vsak neuspeh obdelovalca prenese klicni kljukici.
- `examples/net_base.rs`: celoten prikaz razčlanjanja naslovov, lenobe skupine medpomnilnika in nevezanih soketov.

## Uporaba in vmesnik

Naslednji popoln in lahko zagnljiv primer ustreza `examples/net_base.rs`:

```rust
//! Neposredno razčlani naslova vtičnic, izposodi lazno ustvarjena skladiščna ponovna in na posameznem jedru prevzame linearno nevezano vtičnico.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Razčlani virove besedila in vrednosti, ne dotika se naložbe.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Doslovci besedila se razčlani na licu mesta: brez DNS povpraševanja in brez vmesnih nizov. IPv4 in IPv6
  // doslovci skupaj uporabljajo isti vstop.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Vrednost naslova in vrsta že obstajata v pomnilniku; vir trojke jo samo ovije v `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Ob prvi uporabi ustvari dva skladišči in prevzame eno nevezano vtičnico.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` ovije neinitializirano skladišče: oba rezervna skladišča še ne obstajata, zato gradnja jedra
  // ne dodeli nobenega skladišča ponovnih.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Prva lokalna izposoja ustvari areno skladišča. Ker smo v tem trenutku vstopili v jedrski kontekst, skladišče še registrira
  // svojo kljukico za predajo 1 Hz.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` izbere najmanjši velikostni razred, ki vsebuje zahtevano velikost.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Prejemno skladišče, ki ga upravlja gonilo, ga vretenec ustvari ob prvi izposojej; nato se predpomni. Neuspešno ustvarjanje se ne predpomni.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Možnosti so Copy graditelj, ki ovija pogodbeni `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` je linearna roka: prevzem jo porabi in jo registrira na trenutno jedro, zato isti deskriptor ne more biti
  // dvakrat prevzet.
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

## Ozadje oblikovanja

Standardna knjižnica s `ToSocketAddrs` besedilo preda reševanju imen domen, kar lahko dodeli ali zablokira, pri čemer združi numerično razčlanjanje in reševanje imen v eno pot. `hio_net` nosi samo numerične naslove: besedilo se na licu mesta preda `SocketAddr::parse`, nizovi imen domen pa so puščeni zgornji plasti `hio_dns`. `ToSockAddr` s traitom uskladi besedilo, `SocketAddr`, trojke naslova in vrsta ter polja; protokolska koda ne mora razlikovati, katerega virov je klicatelj dal. `SingleAddrIter` omogoča, da se posamezen rezultat vrne kot iterator, brez polirke ali dodelitve `Vec`.

Izbira skupine medpomnilnika je odvisna od tega, ali povezava res uporablja upravljan sprejem. Programi, ki samo pošiljajo in prejmejo prek navadnih soketov, ne potrebujejo pogonske skupine; programi, ki izvajajo le malo razreševanja protokola, ne potrebujejo velikih arene. Dva `OnceCell`-a zamakneta čas ustvarjanja do prvega izposojenja; `NetBufPool::new` samo po sebi ne povzroči dodelitve v kopici, `NetCore::new` pa za skupni ročej dodeli samo en `Rc`; neuspeh `driver_pool` se ne zapiše v mesto, da ena sama prehodna napaka ne bi trajno onemogočila skupino. Pogonsko skupino backend dodeljuje s fiksnim številom blokov, lokalno pa po velikostnih razredih preslika arena – namena sta različna, zato se ne sprožita drug drugega.

Arena se razširi ob preoblikih prometa, po preobliki pa prosti bloki še zamejujejo preslikane strani. Vsako jedro že ima povratni tick izvajalca; skupina medpomnilnika se samo registrira kot `ReclaimHook`, brez lastnega časovnika ali ozadnje niti. Granularnost ene sekunde je dovolj za povrnitev prostega pomnilnika, ne da bi sama povrnitev postala breme. Povrnitev je priključena na izvajalec, ne na skupino: ocena prostosti ima enoviren vir ur, skupina sama ne nosi časovnika in ne predpostavlja, da se nahaja v katerikoli aktivni zanki.

Opisujoči element soketa se lahko registrira samo enkrat; `Unbound` z konsumiranjem prek `adopt` to omejitev vgradi v tipni sistem: ročej se preda po vrednosti, po prevzemu prvotna vrednost ne obstaja več. Stanje skupine medpomnilnika pripada enemu jedru; `!Send + !Sync` pri `NetBufPool` skupno uporabo prek niti naredi napako ob prevajanju. Prek jedra se premika le `Unbound`, njegov osnovni ročej pa je `Send`. S tem ni potrebe po atomskih števcih ali ključavnicah; pravilnost zagotavlja lastništvo, ne sinhronizacijske primitive.

## Podrobnosti ocene zmogljivosti

${ ./bench/detail.md }
