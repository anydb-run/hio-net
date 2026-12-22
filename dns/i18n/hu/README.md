# hio_dns

A hio DNS-feldolgozó rétege. Egymagú aszinkron futtatókörnyezetben végzi el a doménnév-lekérdzést, a szinkron, blokkolást okozó `getaddrinfo` hívást már nem dobja szálba. A socketek a [hio_net](https://docs.rs/hio_net) csomagból származnak, a fogadó–küldő vezérlő szerződése pedig a [hio_trait](https://docs.rs/hio_trait) csomagtól.

A lekérdezési csomagokat rögzített méretű pile-pufferekbe írjuk, a válaszokat az eredeti csomagon bontjuk le; az eredményeket TTL-alapú gyorsítótárban tároljuk a magon belül, így az azonos nevű párhuzamos lekérdezéseknél csak egyetlen hálózati csomag kerül kibocsátásra. Dual-stack nevek esetén az RFC 8305 szerint párhuzamosan keressük az `A` és `AAAA` címet, majd váltakozó cím-listával versenyző módon állítjuk fel a kapcsolatot.

Alapértelmezés szerint csak UDP-n keresztül működik. A `tcp` feature engedélyezése után hozzáadódik a `resolve_auto`, `connect_happy` és `connect_happy_with`, a levágott válaszok pedig automatikusan TCP-kereséssé alakulnak.

## Teljesítmény-értékelés

${ ./bench.md }

## Főbb tulajdonságok

- Halom nélküli kódozás/dekódolás: az `encode_query` a kérdést 1232 bájtos pillértömbbe írja, EDNS0 OPT rekorddal, amely 1232 bájtos UDP-terhelést jelez; a `decode_reply` a helyén olvassa ki a választ, kihagyva az OPT-ot. A tömörítési mutatók kizárólag szigorúan a korábbi részekre mutatnak; az ugrások száma, célsorhatár és névhossz mind korlátozott. A rosszindulatú ciklikus mutató `PointerLoop` vagy `MalformedPkt` hibát eredményez.
- Kompakt TTL-gyorsítótár: rögzített felső korlátú, kétszeresen láncolt LRU. A szegmenseket az üres lista újrahasznosítja; a korlát elérése után a gyorsítótár nem növekszik tovább. Minden bejegyzés abszolút lejárati időpontot tárol; egy 1 Hz-es takarítóhook törli az elavult bejegyzéseket.
- Folyamatban lévő lekérdezések egyesítése: az azonos `(név, típus)` párhuzamos lekérdezések egy közös `Notify`-t osztanak meg, csak az első hívó lép hálózatra, a többi hívó felébresztés után ugyanazzal az eredménnyel folytatódik. Ha a vezetőt megsemmisítik, egy időtúllépés-eredményt publikál, így a későbbiek sosem függesztődnek meg véglegesen.
- Két csatolt futam: egyszerre lekérdezi az `AAAA` és az `A` rekordokat. Ha az `A` először tér vissza sikeresen, az `AAAA` 50 ms utózkodási időt kap; ha az `AAAA` először tér vissza, az `A` továbbfut, mert ha minden IPv6-kísérlet elbukik, csak IPv4-es lista marad hátralapként. Ha valamelyik család elbukik vagy üres, a másik továbbvár a saját időkorlátjáig, nem adja fel korán pusztán egy család bukása miatt. Kapcsolatfelvételkor IPv6–IPv4 váltakozó sorrendben rendez, 250 ms-intervallal indítva a kísérleteket; ha az egyetlen folyamatban lévő kísérlet elbukik, azonnal elindítja a következő címet, az első sikeres kapcsolat pedig megszünteti az összes elveszett feladatot és visszavonja a socketjeiket.
- UDP és TCP: két útvonal – a normál válaszok UDP-n keresztül mennek, a névszerver-socketek és fogadóbuffer-ek szerverenként kerülnek újrahasznosításra; ha a `tcp` feature bekapcsolva van és a vezérlő implementálja a `TcpDriver`-t, a levágás-jelzővel ellátott válaszok automatikusan két bájtos hossz-előtaggal rendelkező TCP-lextkérdezéssé alakulnak.
- Rendszerkonfiguráció: a `load_system_cfg` Unix alatt az `/etc/resolv.conf`-t és az `/etc/hosts`-t olvassa; Windows alatt a `%SystemRoot%\System32\drivers\etc\hosts`-t, és mindig kiegészíti a `localhost` loopback-címét. Hiányzó fájlok esetén a `127.0.0.1:53`-ra és üres hostlistára esik vissza, szandéllyal és Miri-környezettel azonos viselkedést biztosítva.

## Fájl-elrendezés

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` és a tömörítő mutatók ellenőrzése.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` és `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU-szegmenses táblázat és folyamatban lévő lekérdezések egyesítése.
- `src/resolver/`: a `Resolver` a hostlistáért, a cache-ért, az UDP-lextkérdezésekért és a TCP-es fallbackért felel; a `mod.rs` a közös állapotot és az egyetlen lekérdzésbeli belépési pontot tartalmazza, a `future.rs` a kész vagy függőben lévő visszatérési típust, az `udp.rs` és a `tcp.rs` pedig a két továbbító útvonalat.
- `src/eyeball.rs`: címek váltakozó sorrendbe rendezése, dual-stack bontási verseny és kapcsolattestilítási verseny.
- `examples/dns_resolve.rs`: teljes demó a bontás, a cím-váltakoztatás és a verseny bemutatására.

## Használat és interfész

Az alábbi teljes, futtatható példa a `examples/dns_resolve.rs`-hez tartozik:

```rust
//! Egy két csatolt doménnev lefordítása és az eredményzett címek futamindítása.
//!
//! A program determinisztikus memória-vezérlőre fut: egy feladat játssza a névszerver szerepét, a feldolgozó szimulált
//! hálózaton keresztül küld és fogad valódi datagramokat, a futtató pedig a szimulált ót haladja előre. Ezért
//! a kinyomtatott címek sorrendje minden platformon azonos.
//!
//! Ha bekapcsolva a `--features tcp`, a példa a [`hio_dns::connect_happy`] segítségével
//! le is fordítja és kapcsolatot is létesít: először TCP-vel újból kéri a levágott UDP-választ, majd ugyanazt a kapcsolatfelvételi futamot alkalmazza.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  rc::Rc,
  time::Duration,
};

use hio_buf::{LocalBuf, LocalBufMut};
#[cfg(feature = "tcp")]
use hio_dns::connect_happy;
use hio_dns::{
  DnsCfg, EDNS_OPT_LEN, MAX_PKT_LEN, QType, Resolver, interleave_addr_li, race_connect,
};
use hio_exec::Executor;
use hio_mock::{MockDriver, MockSock};
use hio_net::{NetCore, SockOpt};
use hio_trait::{Domain, DriverCfg, IoResult, SockType, TcpDriver, UdpDriver};

/// A példakapcsolat portja.
const PORT: u16 = 8080;
/// A példaszerver minden válaszában visszaküldött TTL.
const TTL: u32 = 60;

/// Egy nem kötött folyam-socket megnyitása és átvétele.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Egy datagram-socket köthetése loopback ideiglenes porton.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Válaszflag-szó konstruálása, opcionálisan a levágás-jelző beállításával.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Visszadobás a `query` kérdésére, egy loopback-című eredménnyel.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // A lekérdzés végén lévő EDNS0 OPT-ot nem dobja vissza a válaszban.
  let question = &query[..query.len() - EDNS_OPT_LEN];
  let mut out = question.to_vec();
  out[2..4].copy_from_slice(&reply_flag(false, 0).to_be_bytes());
  out[6..8].copy_from_slice(&1u16.to_be_bytes());
  out[8..12].fill(0);
  let qtype_off = question.len() - 4;
  let qtype = u16::from_be_bytes([question[qtype_off], question[qtype_off + 1]]);
  out.extend_from_slice(&[0xC0, 0x0C]);
  out.extend_from_slice(&qtype.to_be_bytes());
  out.extend_from_slice(&1u16.to_be_bytes());
  out.extend_from_slice(&TTL.to_be_bytes());
  match ip {
    IpAddr::V4(v4) => {
      out.extend_from_slice(&4u16.to_be_bytes());
      out.extend_from_slice(&v4.octets());
    }
    IpAddr::V6(v6) => {
      out.extend_from_slice(&16u16.to_be_bytes());
      out.extend_from_slice(&v6.octets());
    }
  }
  out
}

/// Az `A`-ra `127.0.0.1`-t, az `AAAA`-ra `::1`-t válaszol, amíg a ciklust meg nem semmisítik.
async fn serve(driver: Rc<MockDriver>, sock: MockSock) {
  loop {
    let (res, buf) = driver
      .udp_recv_from(&sock, LocalBufMut::with_cap(MAX_PKT_LEN))
      .await;
    let Ok((n, src)) = res else {
      continue;
    };
    let query = &buf.as_slice()[..n];
    let qtype_off = query.len() - 4 - EDNS_OPT_LEN;
    let qtype = u16::from_be_bytes([query[qtype_off], query[qtype_off + 1]]);
    let ip = if qtype == QType::Aaaa.code() {
      IpAddr::V6(Ipv6Addr::LOCALHOST)
    } else {
      IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let pkt = reply_pkt(query, ip);
    let _ = driver
      .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
      .await;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let (server, nameserver) = bind_udp(&core)?;
  let _server_task = exec.spawn(serve(Rc::clone(&driver), server));

  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(1);
  let resolver = Resolver::new(core.clone(), cfg);

  let listener = open_stream(&core)?;
  core
    .driver()
    .tcp_bind(&listener, SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)))?;
  core.driver().tcp_listen(&listener, 16)?;

  exec.block_on(async {
    let v4_li = resolver.resolve("example.com", QType::A).await?;
    let v6_li = resolver.resolve("example.com", QType::Aaaa).await?;
    println!("A    {v4_li:?}");
    println!("AAAA {v6_li:?}");

    let addr_li = interleave_addr_li(&v6_li, &v4_li, PORT);
    println!("race {addr_li:?}");
    let dial_core = core.clone();
    let sock = race_connect(addr_li, Duration::from_millis(250), move |addr| {
      let core = dial_core.clone();
      async move {
        let unbound =
          core.open_unbound(Domain::from_addr(addr), SockType::Stream, &SockOpt::new())?;
        let sock = unbound.adopt(core.driver())?;
        core.driver().tcp_connect(&sock, addr).await?;
        Ok(sock)
      }
    })
    .await?;
    println!("connected {:?}", core.driver().tcp_peer_addr(&sock)?);
    drop(sock);

    #[cfg(feature = "tcp")]
    {
      let (sock, peer) = connect_happy(&resolver, "example.com", PORT).await?;
      println!("happy {peer:?}");
      drop(sock);
    }
    Ok::<(), Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## Bontási interfész

A `Resolver::resolve` a hostlista, TTL-cache, folyamatban lévő egyesítés és UDP-lextkérdezés sorrendjében keres, és a kért típus címek listáját, az `AddrList`-et adja vissza (`SmallVec<[IpAddr; 4]>`, egy-négy cím esetén nem foglal halomot). A doménnevet egységesen kisbetűsre alakítja és elveti a végpontot; IP-literálisoknál maga a címet adja vissza.

A `Resolver::resolve_one` ugyanannak a hostlistának szinkron, egyetlen címre vonatkozó nyomószerszáma: ha a név már normalizált, és a tétel csupán egy kért címcsalád-címet társít, közvetlenül `IpAddr`-t ad vissza, future-ot nem konstruál – ideális olyan hívók számára, amelyek előre tudják, hogy egy címre van szükségük; egyébként `None`-t ad vissza, és a `resolve` folytatja a cache- és hálózati lekérdezést.

A `ResolveFuture`-t adja vissza: az egyetlen címet tartalmazó hostlista találatánál kihagyja a név normalizálását, csupán egy címet tárol, és az első poll hívásakor állít össze eredményt – a listaletol és az összeállítás mind a hívóba inline-olódik. A cache vagy a többi hostlista találat az első poll hívásakor közvetlenül adja az eredményt. Csak a valódi lekérdzés indítása hordalamozás- és továbbítási költséget, a hálózati állapotgép pedig trait object-ként kerül hordalamozásra, így a future típusa már nem hordalagolja a konkrét típusparaméterét.

A `Resolver::resolve_auto` a `tcp` feature bekapcsolása esetén elérhető. Először ugyanazt az UDP-útvonalat követi; levágás-jelző beérkezése után automatikusan TCP-lextkérdezésre vált, és a teljes eredményt ugyanabba a cache-be írja. A mag által a saját bufferére vágott, levágás-jelző nélküli, de nem dekódolható válaszok szintén TCP-útra térnek.

A `connect_happy` szintén a `Resolver::resolve_auto`-n keresztül bontja a dual-stack címeket, így a vágott UDP-válasz először TCP-n keresztül teljesedik ki, majd belép a kapcsolatfelvételi versenybe.

`connect_happy_with` ugyanannak a folyamatnak az általános formája: a resolver, a tartománynév és a port mellett még egy `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`-t is fogad el, amelyet a hívó dönt el, hogyan állítson fel kapcsolatot; a győztest címével együtt adják vissza. A `connect_happy` nem más, mint a `NetCore`-vel megnyitott és átvett TCP-áram beépített `dial`-ja.

`Resolver<D, C = SystemClock>` órája cserélhető. A `Resolver::new` a rendszerekőt és az alapértelmezett gyorsítótárat használja; a `Resolver::with_cache` egy testreszabott órájú `Rc<DnsCache<C>>`-t fogad el, ami kényelmes teszteléshez vagy meglévő eredmények megosztásához; a `core`, `cfg` és `cache` sorrendben a hálózatmagot, a konfigurációt és a gyorsítótárat kölcsönzi.

## Kódoló-bontó interfész

A `QType` az `A`, `AAAA` vagy `TXT` típusokat jelöli. Az `encode_query` a hívó 1232 bájtos tömbjébe ír egy EDNS0 OPT-ot tartalmazó rekurzív lekérdzést, és a hosszát adja vissza; a `decode_reply` ellenőrzi az üzlet-azonosítót, a válaszbitet és a tömörítési mutatókat, kinyeri a levágás-jelzőt, a minimális TTL-t és a címrekorodokat. A `decode_txt_li` ugyanazon csomag TXT-rekordjait dekódolja.

## Konfigurációs interfész

A `DnsCfg` a névszerző szerverek listáját, a host-táblát, az egyedi időkorlátot és az újrapróbálási körök számát tárolja. Az alapértelmezett időkorlát 2 másodperc, az újrapróbálási körök száma 2. A `with_host_map` bármilyen értéket elfogad, amely `AddrList`-re alakítható; a `HashMap<String, Vec<IpAddr>>` és a `parse_host_file` eredménye közvetlenül átadható.

A `parse_resolv_conf` és a `parse_host_file` tisztán szöveges elemző függvények, nem férnek hozzá a fájlrendszerhez. A `load_system_cfg` a platform fájloit olvassa be és feltölti a konfigurációt; hiányzó fájlok esetén a loopback-szerver és üres hostlista marad.

## Gyorsítótáras interfész

`DnsCache<C = SystemClock>` a `QueryKey` kulcs alapján tárol cím-listákat. A `new` a rendszerekőt használja, a `with_clock` testreszabott órát fogad el; mindkettő, ha már a magkontextusban vagyunk, meghívja az `enable_reclaim`-t, hogy 1 Hz-es visszaszerzési horogot regisztráljon. A horog az `hio_exec::WeakReclaim` révén gyenge referenciát tart, nem nyújtja meg a gyorsítótár élettartamát, a `Drop`-nél leregisztrál. Az `insert` másodperces TTL-al ír, a `get` elolvas és frissíti az LRU sorrendet, az `evict_expired` azonnal eltávolítja a lejárt bejegyzéseket; a `now_ns`, `len` és `is_empty` megfigyelésre szolgálnak.

## Verseny interfész

Az `interleave_addr_li` IPv6 és IPv4 váltakozó sorrendben generálja a célcím-listát.

A `race_resolve` párhuzamosan oldja meg a két címcsaládot. Ha az `A` válasz előbb érkezik, az `AAAA`-nak 50 milliszekundumos utolérési időt ad; ha az `AAAA` válasz előbb érkezik, az `A` tovább fut, és megőrzi az IPv4 tartaléklistát. A `tcp` funkció engedélyezése esetén a `race_resolve_auto` is elérhető, amely UDP-csonka válasz esetén automatikusan TCP-keresésre vált.

A `race_connect` megadott időközönként indít kapcsolatpróbákat; az első sikeres eredmény visszatérésekor megsemmisíti a többi feladatot.

`connect_happy_with` a `tcp` feature engedélyezése esetén elérhető, a feloldást, a címek szalagozását és a kapcsolatteremtési versenyet egyetlen hívásba sűríti; a `dial`-t a hívó adja meg, a győztes kapcsolatot pedig a társ címével együtt adják vissza. A `connect_happy` a beépített TCP változata, ami közvetlenül `D::Sock`-et ad vissza.

## Teljesítmény-értékelés részletei

${ ./bench/detail.md }
