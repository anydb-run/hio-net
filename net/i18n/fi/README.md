# hio_net

hio-verkostakan yhteinen perusta. Se sijoittaa siirtotakaat jaetut osat samaan kerrokseen: osoiteliteralien paikallinen tulkitseminen, ydintä kohti hidasluotettavat puskuripoolit, sokettivaihtoehtojen rakentaja sekä lineaariset soketinkäsitteet, joita ei ole vielä kukaan ydin ottanut haltuunsa.

Rajapinta on suunniteltu yksiydiken tapahtulosulun ympärille. `NetCore<D>` sisältää yhden ohjaimen ja yhden buferipoolin, `Unbound<D>` edustaa konfiguroitua mutta rekisteröimätöntä sokettia, ja `ToSockAddr` tulkitsee vain numeeriset osoitteet, ei tee domainin hakuja.

## Suorituskykytestaus

${ ./bench.md }

## Ydinominaisuudet

- Zero-allocation-osoitetulkinta: `ToSockAddr`n `to_sock_addr` ja `first_sock_addr` tulkitsevat tekstin paikallisesti `SocketAddr`:iksi ilman domainin ratkaisemista. `SingleAddrIter` säilyttää tuloksen stackilla `Option<SocketAddr>`-muuttujana, ja `size_hint`, `count` sekä `ExactSizeIterator::len` johdetaan samasta kentästä. Toteutettu tyypeille `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` ja `&T`; virheellinen teksti palauttaa `NetError::InvalidAddr`, tyhjä lähde palauttaa `NetError::EmptyAddr`.
- Viivehdytetty buferipooli: `NetBufPool<D>` käyttää kahta `OnceCell`:ia, joihin tallennetaan ohjaimen hallitsema pooli ja paikallinen areena. `NetBufPool::new` ja `NetCore::new` luovat vain tyhjät paikat ilman buferien varausta; `driver_pool` pyytää `NetDriver::buf_pool_new`:ltä vasta ensimmäisellä kutsulla, ja virhettä ei tallenneta – seuraava kutsu yrittää uudelleen; `local_pool` rakentaa poolin `BufPool::with_cfg`:llä vasta ensimmäisellä kutsulla. `alloc(size)` valitsee pienimmän `SizeClass`:n, joka mahtaa `size`:n, ja `alloc_class(class)` noutaa suoraan määrätyn kokoluokan.
- 1 Hz -palautushuukku: paikallinen pooli rekisteröidään luodessaan `ReclaimHook`:iksi, jos se on jo `hio_exec::CoreContext`:issa, käyttäen `hio_exec::try_register_reclaim`-metodia. Ajurin sekunnittainen palautustick kutsuu sitten `on_reclaim`-metodia vapauttaakseen tyhjät arenat. `is_reclaim_registered` raportoi rekisteröinnin tuloksen; jos pooli ei ole kontekstin sisällä, se pidetään rekisteröimättömänä, jolloin pooli voidaan luoda ennen käynnistyslooppia. `trim_idle_rss(now_ns)` käynnistää saman palautusprosessin manuaalisesti, jos pooli on olemassa; luomatonta poolia ei synny tämän myötä. `NetBufPool`:n tuhotessa huukku puretaan.
- Lineaariset soketinkäsitteet: `Unbound<D>` käärii `NetDriver::UnboundSock`-rakenteen ja siirtyy arvena lankojen välillä; `adopt` kuluttaa käsitteen ja kutsuu `NetDriver::sock_adopt`-metodia kohdeydissä, jolloin sama deskriptori ei voi rekisteröidä kahdesti. `OwnedSock<D>` on rekisteröidyn käsitteen omistaja; se säilyttää käsitteen `ManuallyDrop`-rakenteessa ja vapauttaa sen synkronisesti tuhotessaan. `close` ja `into_parts` luovuttavat käsitteen arvena ajurin täydennyskutsuvastaukselle tai toiselle kääreelle. `SockOpt` on `SockCfg`:n kopioitavissa oleva rakentaja, joka tarjoaa `with_reuse_addr`-, `with_reuse_port`-, `with_reuse_addr_port`-, `with_nodelay`-, `with_snd_buf`-, `with_rcv_buf`-, `with_buf_size`- ja `with_v6_only`-metodit; kahdella massasetintä metoida käytetään suoraan `SockCfg`:n toteutusta. `NetCore<D>` jakaa ajurin ja poolin kahden `Rc`:n kautta, ja `clone` vain kasvattaa viitatenluettelua.
- Heikko riippuvuus ja ilman lankasykronointia: crate riippuu `thiserror`:n lisäksi vain `hio_trait`:sta, `hio_buf`:sta ja `hio_exec`:stä, ei `hio_sync`:stä, `hio_dns`:stä eikä protokollacrateista. `NetBufPool` käyttää `PhantomData<*mut ()>`-rakennetta ylläpitääkseen `!Send + !Sync`-ominaisuuden, ja `NetCore<D>` perii saman rajoituksen sen `Rc<NetBufPool<D>>`:n kautta; lankojen välillä siirretään vain `Unbound<D>`:n omistajuus. Poolin sisäinen tila on organisoitu `Rc`:n, `Cell`:in ja `RefCell`:in avulla, ilman atomisia käskelyitä tai lukkoja.

## Tiedostorakenne

- `src/lib.rs`: modulien julistukset, crate-tason dokumentaatio, globaalit lint-rajoitukset ja crate-juurien uudelleenviennit.
- `src/error.rs`: `NetError`:n virhehaarat, `Result<T>`-alias ja muunnos `std::io::Error`:iin.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` ja kaikki osoitelähteiden toteutukset.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` ja `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` ja `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, yleinen `ReuniteError<R, W>` sekä `forward_half!`- ja `split_io!`-makrot; TCP:n ja UDS:n lainatut ja omistavat puolet sekä luku- ja kirjoitustraitin toteutukset käyttää niitä uudelleen.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` ja `DEFAULT_BACKLOG`, joita TCP:n ja UDS:n kuuntelijat käyttävät yhdessä. Sarjamoodin looppi päättyy vain kun vastaanotus epäonnistuu; prosessorin epäonnistuminen vaikuttaa ainoastaan omaan yhteyteensä; `serve_with` luovuttaa jokaisen prosessorin epäonnistumisen kutsuvastaukselle.
- `examples/net_base.rs`: osoitetulkinta, viivehdytetty buferipooli ja sitoutumattomat soketit – täydellinen demo.

## Käyttö ja rajapinnat

Seuraava täydellinen ajettava esimerkki vastaa tiedostoa `examples/net_base.rs`:

```rust
//! Paikallinen tulkitseminen sokettiosoitteille, viivästetyksi luotujen poolien puskurien lainaaminen ja lineaarisen sidottoman soketin haltuunottaminen yksittäisessä ytimessä.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Tulkitaan teksti- ja arvolähteitä ilman muistin varauksia.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Tekstiliteralien paikallinen tulkitseminen: ei DNS-hakua eikä väliaikaisia merkkijonoja. IPv4 ja IPv6
  // -literalit käyttävät samaa tuloa.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Osoitearvo ja portti ovat jo muistissa; tuple-lähde käärii vain sen `SocketAddr`-rakenteeksi.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Luo kaksi poolia ensikäytöllä ja ottaa sidottoman soketin haltuun.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` käärii alustamattoman poolin: molemmat varapoolit ovat vielä luomatta, joten ydinrakenteen
  // luonti ei varaa yhtään puskurimukannusta.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Ensimmäinen paikallinen lainaus luo arenapoolin. Koska ollaan jo ydinkontekstin sisällä, pooli rekisteröi
  // myös 1 Hz -palautushuukkunsa.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` valitsee pienimmän kokoluokan, joka mahtuu pyytämälle kokolle.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Ajurin hoitama vastaanotuspooli luodaan takan kutsuvastauksessa ensikäytöllä ja cachea sen jälkeen; luontavirhettä ei cachea.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Vaihtoehdot ovat kopioitavissa oleva rakentaja, joka käärii sopimuksen `SockCfg`:n.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` on lineaarinen käsite: ottaminen haltuun kuluttaa sen ja rekisteröi sen nykyiseen ytimeen, jolloin sama
  // deskriptori ei voi olla haltuunotettu kahdesti.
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

## Suunnittelutausta

Standardikirjaston `ToSocketAddrs` luovuttaa tekstin domainin ratkaisulle, joka voi varata muistia ja blockata, ja sitoo numeerisen ja nimellisen ratkaisun samaan reittiin. `hio_net` hoitaa vain numeeriset osoitteet: teksti tulkitetaan paikallisesti `SocketAddr::parse`-metodilla, ja domainmerkkijonot jätetään ylemmän kerroksen `hio_dns`:lle. `ToSockAddr`-traitti yhdistää teksti-, `SocketAddr`-, osoite- ja porttin tuple- sekä taululähteet siten, että protokollakoodi ei tarvitse erottaa, millaisen lähteen kutsuja on antanut; `SingleAddrIter` mahdollistaa yhden tuloksen palauttamisen iteratorina ilman boxingia tai `Vec`:in varauksia.

Buferipoolin valinta riippuu siitä, käyttääkö yhteys todellisesti ohjaimen hallitsematonta vastaanottoa. Ohjelmat, jotka lähettävät ja vastaanottavat vain tavallisilla soketeilla, eivät tarvitse ohjaimen poolia, eikä ohjelmat, jotka tekevät vain vähän protokollianalyysiä, tarvitse suuria areenoja. Kaksi `OnceCell`:ia viiväyttää luonteen ensimmäiseen lainaan asti; `NetBufPool::new` ei itsessään varaa heap-muistia, ja `NetCore::new` varaa vain yhden `Rc`:n jaetulle käsitteelle; `driver_pool`:n virhettä ei kirjoiteta paikkaan, jotta yksittäinen tilapäinen virhe ei tekisi poolia pysyvästi käytettämättömäksi. Ohjaimen pooli jaetaan backendin kiinteiden paloien avulla, ja paikallinen pooli karttaa areenoita kokoluokan mukaan – niiden käyttötarkoitus poikkeavat, joten eivät ne toisiansa käynnistä.

Areena kasvaa liikennehuipussa, ja huipun jälkeen vapaat palat vievät edelleen karttaussivuja. Jokaisella ydinki on suorittimen palautustick, ja poolin tarvitsee vain rekisteröityä `ReclaimHook`:ina – omaa ajastinta taikka taustalankaa ei tarvita; sekunnin resoluutio riittää vapauttamaan vapaata muistia ilman, että palautus itsessään muuttuisi rasittavaksi. Palautus on kiinnitetty suorittimeen, ei pooliin: vapaaksi määrittämisessä on yhtenäinen kello, ja pooli ei tarvitse pitää ajastinta eikään olettaa olevansa jossain toimivassa silmukassa.

Soketin deskriptori voi rekisteröidä vain kerran, ja `Unbound` kirjoittaa tämän rajoituksen tyypijärjestelmään kuluttavalla `adopt`:illa: käsite siirretään arvoittain, ja omistuksen jälkeen alkuperäinen arvo ei enää ole olemassa. Poolin tila kuuluu yhdelle ydinki, ja `NetBufPool`:n `!Send + !Sync` tekee lankojen välisestä jakamisesta käännösvirheen; ydinten välillä siirretään vain `Unbound`, jonka alkuperäinen käsite on `Send`. Näin atomilaskureita tai lukkoja ei tarvita – oikeellisuus taataan omistuksella, ei synkronointialgoritmeilla.

## Suorituskykytestauksen yksityiskohdat

${ ./bench/detail.md }
