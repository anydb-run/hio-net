# hio_net

hio võrgustiku ühine alus. See paigutab erinevate edastusmoodulite vaheliste ühiste komponentide samale tasemele: aadressiliteralide kohapealne tõlgendus, tuuma kaupa laisalt loodavad pufrimanikud, pesa võimaluste ehitaja ning veel ühegi tuuma poolt üle võtmata lineaarsed pesa käsijad.

Liides on ühttuuma sündmustsükli ümber projekteeritud. `NetCore<D>` hoiab üht juhi ja üht puhverit, `Unbound<D>` tähistab seadistatud, kuid registreerimata soketit, `ToSockAddr` lahendab ainult numbrilisi aadresse ega tee määramenimede päringuid.

## Jõudlustest

${ ./bench.md }

## Põhiomadused

- Nulleraldusega aadressilahendamine: `ToSockAddr` funktsioonid `to_sock_addr` ja `first_sock_addr` lahendavad teksti paigal paigal `SocketAddr`i, ilma määramenimede lahendamata. `SingleAddrIter` salvestab tulemuse stakil asuva `Option<SocketAddr>` sees, `size_hint`, `count` ja `ExactSizeIterator::len` tuletatakse kõik ühest selle väljast. Rakendatud tüüpide kohta: `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` ja `&T`; vigane tekst tagastab `NetError::InvalidAddr`, tühi allikas tagastab `NetError::EmptyAddr`.
- Lühhiline puhveripood: `NetBufPool<D>` kasutab kahte `OnceCell`i, et salvestada juhi haldatud pood ja lokaalne areenipood. `NetBufPool::new` ja `NetCore::new` loovad ainult tühjad pesad, ei eralda puhvreid; `driver_pool` palub `NetDriver::buf_pool_new`-ilt esimesel kutserul, ebaedu korral tulemust cache't ei salvesta, järgmine kuts üritab uuesti; `local_pool` loob poe `BufPool::with_cfg` abil esimesel kutserul. `alloc(size)` valib `size` mahutavate väikseima `SizeClass`i, `alloc_class(class)` võtab otse antud suurusklassi.
- 1 Hz tagasivõtu hakk: kohalik manik registreeritakse `ReclaimHook`iks läbi `hio_exec::try_register_reclaim`, kui loomisel juba viibib `hio_exec::CoreContext`-is; teostaja iga-sekundi tagasivõtu sündmus kutseb siis `on_reclaim`, mis vabastab seisva arena. `is_reclaim_registered` teavib registreerimise tulemust; ilma kontekstita jääb manik registreerimata, seega saab maniku luua enne käivitustsüklit. `trim_idle_rss(now_ns)` käivitab käsitsi sama tagasivõtu protsessi, kui manik juba olemas on; loomata manikut sellest ei luua; `NetBufPool` destruktooris de-reistreeritakse hakk.
- Lineaarsed pesa käsijad: `Unbound<D>` pakib `NetDriver::UnboundSock`-i ja liigutatakse väärtusena lõikude vahel; `adopt` tarbib käsija ja kutsub sihthärmas `NetDriver::sock_adopt`, seega sama deskriptorit ei saa registreerida kaks korda. `OwnedSock<D>` on registreeritud käsija omanik, hoob käsija `ManuallyDrop`-is ja destruktooris vabastatakse sünkroonselt; `close` ja `into_parts` annavad käsija väärtusena edasi draiveri lõpetamise tagasisündmusele või teisele pakkijale. `SockOpt` on `SockCfg` kopeeritav ehitaja, pakub `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` ja `with_v6_only`; kaks massseadme meetodit kasutavad otse `SockCfg` teostust. `NetCore<D>` jagab kaks `Rc` abil draiverit ja manikut; `clone` lihtsalt suurendab viidete loendit.
- Madal seotus ja lõikuvaba sünkroonimine: crate sõltub peale `thiserror`-i ainult `hio_trait`, `hio_buf` ja `hio_exec`-st, mitte `hio_sync`, `hio_dns` ega protokollkrate'ist. `NetBufPool` hoiab `PhantomData<*mut ()>` abil `!Send + !Sync` omadust; `NetCore<D>` pärib sama piiranguga selle sees oleva `Rc<NetBufPool<D>>` kaudu; lõikude vahel liigutatakse ainult `Unbound<D>` omandust. Maniku siseolek on organiseeritud `Rc`, `Cell` ja `RefCell` abil; aatomseid juhiseid ega lukke ei kasutata.

## Failide paigutus

- `src/lib.rs`: moodulide deklaratsioonid, kraadi-tasandi dokumentatsioon, globaalsed lint piirangud ja kraadi juure uueksport.
- `src/error.rs`: `NetError` ebaõnnestumise variandid, `Result<T>` alias ja teisendus `std::io::Error`iks.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` ja kõik aadressiallikate rakendused.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` ja `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` ja `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, üldine `ReuniteError<R, W>` ning kaks makrot: `forward_half!` ja `split_io!`; TCP ja UDS laenu-/omaniku poolte ja lugemis-/kirjutamistraitide teostused taaskasutavad neid.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` ja `DEFAULT_BACKLOG`, jagatud TCP ja UDS kuulajate vahel. Seerialne tsükkel lõpetab ainult siis, kui aktsepteerimine ebaõnnestub; käitleja ebaõnnestumine mõjutab ainult oma ühendust; `serve_with` annab iga käitleja ebaõnnestuse edasi tagasisündmusele.
- `examples/net_base.rs`: täielik demonstratsioon aadressilahendamisest, lühhilistest puhveripoodidest ja sidumata soketidest.

## Kasutamine ja liides

Järgnev täielik töötlev näidis vastab `examples/net_base.rs`-ile:

```rust
//! Kohapealne pesa aadressi tõlgendus, laisalt loodud maniku pufrite laenamine ning ühel tuumal lineaarse seotumata pesa käsija ülevõtmine.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Tõlgendab teksti ja väärtuse allikat ilma kordiga.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Tekstiliteralide kohapealne tõlgendus: ei tehta DNS päringuid ega looda vahestringe. IPv4 ja IPv6
  // literals jagavad sama sissepääsu.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Aadressiväärtus ja port on juba mälus; tupel-allikas pakib selle lihtsalt `SocketAddr`-iks.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Esimesel kasutamisel luuakse kaks manikut ja võetakse üle seotumatu pesa.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` pakib mitteiniitialiseeritud maniku: kaks varumänikat puuduvad veel, seega
  // süntaks ei eralda ühtegi pufrimemori.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Esimene kohalik laen loob arena maniku. Kuna viibitakse juba sisse tulnud tuum kontekstis, registreerib manik
  // oma 1 Hz tagasivõtu haigu.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` valib väikseima suurusklassi, mis mahutab päringu suuruse.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Draiveri hostitatud sisenemismanik loob backend esimesel laenamisel; seejärel cacheeritakse; ebaõnnestumise tulemust ei cacheerita.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Võimalused on kopeeritav ehitaja, mis pakib lepingu `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` on lineaarne käsija: ülevõtmine tarbib seda ja registreerib hetketuumale, seega sama
  // deskriptorit ei saa kaks korda üle võtta.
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

## Disainitaust

Standardraamistiku `ToSocketAddrs` annab teksti domeeninime lahutamisele, võib eraldada ja blokeerida ning seob numbrilise tõlgenduse ja nime lahutamise samale teepeale. `hio_net` kannab ainult numbrilisi aadresse: tekst antakse kohapeal `SocketAddr::parse`-ile, domeeninimestringid jäetakse kõrgemaplaanile `hio_dns`-ile. `ToSockAddr` kasutab traiti, et ühendada teksti, `SocketAddr`, aadressi ja porta tuplit ning massiivide allikad; protokollkood ei pea eristama, millist allikat kutsuja andis; `SingleAddrIter` võimaldab ühte tulemust tagastada iteratoorina ilma kastimise või `Vec` eraldamiseta.

Puhveripoed valik sõltub sellest, kas ühendused tegelikult kasutavad juhitud vastuvõttu. Programmid, mis ainult edastavad ja vastuvõtavad tavalisi soketeid, ei vaja juhi poe, ja programmid, mis teevad ainult kerge protokollilahendust, ei vaja suuri areene. Kaks `OnceCell`-i edastavad loomise esimesele laenule, `NetBufPool::new` ise ei toota kope eraldust, `NetCore::new` eraldab jagatud käepideks ainult ühe `Rc`-i; `driver_pool` ebaedukad tulemused ei kirjuta pesadesse, et üks ajutine viga ei teeks poodi püsivalt kasutamatut. Juhi pood jaotatakse taustendi poolt kindla blokkide arvuga, lokaalne pood kaardistab areene suurusklasside järgi, nende otstarve erineb, seega ei käivita kumbki teist.

Areen kasvab liikluspursete korral, pärast purske lõppu hoiavad kasutamata blokid endiselt kaardistatud lehti. Igal tummal on juba eksekutoori vabastamistiki, pood peab lihtsalt registreerima end `ReclaimHook`iks, ei vaja oma aegurit ega taustalõimit; ühe sekundi graanul on piisav kasutamata mäluvabastamiseks, ilma et vabastamine ise koormaks. Vabastamine ripub eksekutooris, mitte pooles: vabatuse määramine saab ühtse ajakirje allika, pood ise ei hoi aegurit ega eelda, et on käimasolevas tsüklis.

Soketi deskriptorit saab registreerida ainult üks kord, `Unbound` kasutab tarvitavat `adopt`i, et see piirang kirjutada tüübisüsteemi: käepide liigub väärtusena, üle võtmise järel algväärtust enam ei eksista. Poole seisund kuulub ühele tuma, `NetBufPool`-i `!Send + !Sync` teeb lõimete vahelise jagamise kokkupeedevigaks; lõimete vahel liigub ainult `Unbound`, mille toort käepide on `Send`. Siis ei ole vaja aatomarvureid ega lukke, õigsus on garanteeritud omandiga, mitte sünkroonimisprimitiividega.

## Jõudlustesti detailid

${ ./bench/detail.md }
