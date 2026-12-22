# hio_dns

DNS vrstva riešenia v hio. V jednom jadre asynchrónneho runtime vykonáva dotazy men domén a už nepresúva synchronné blokujúce volania ako `getaddrinfo` do poolu vlákien. Sokety pochádzajú z [hio_net](https://docs.rs/hio_net), zmluvy ovládačov pre odosielanie a príjem z [hio_trait](https://docs.rs/hio_trait).

Dotazové pakety sa zapisujú do pevného zásobníkového buffera; odpoveď sa dešifruje na mieste v pôvodnom pakete. Výsledky riešenia sa kešuju s TTL; súbežné dotazy s rovnakým menom odosielajú len jeden sieťový paket. Dvojsťackové domény sa podľa RFC 8305 riešia paralelne pre typy `A` a `AAAA`, po čom sa striedaný zoznam adries používa pre súťažné ustanovenie spojení.

Štandardne sa používa iba UDP. Po povolení funkcie `tcp` sa pridajú `resolve_auto`, `connect_happy` a `connect_happy_with`; odstrihnuté odpovede sa automaticky menia na TCP dotazy.

## Hodnotenie výkonnosti

${ ./bench.md }

## Kľúčové vlastnosti

- Kódovanie a dekódovanie bez obsadzovania hromady: `encode_query` zapíše otázku do 1232-bajtového zásobníkového poľa a priloží záznam EDNS0 OPT deklarujúci UDP záťaž 1232 bajtov; `decode_reply` prečíta odpoveď na mieste a preskočí OPT. Kompresné ukazovatele povoľujú iba striktne spätné skoky; počet skokov, cieľové hranice a dĺžka mena majú obmedzenia – škodlivé cyklické ukazovatele skončia `PointerLoop` alebo `MalformedPkt`.
- Kompaktný TTL keš: dvojito prepojený LRU s pevným limitom; sloty sa rezykujú z voľného zoznamu, po dosiahnutí limitu keš ďalej nerastie. Každá položka uchováva absolútny čas vyprchania; zberací hák s frekvenciou 1 Hz odstráni expirované položky.
- Zlučovanie bežiacich dotazov: súbežné dotazy s rovnakým `(doménou, typom)` zdieľajú jeden `Notify`; len prvý volajúci prístupuje k sieti, ostatní volajúci po prebudení čítajú rovnaký výsledok. Ak sa líder zruší, zverejní sa aj výsledok časového odmeškania, neskôr prichádzajúci nebudú visieť natrvalo.
- Pretek dvoch sietí: súbežný dotaz `AAAA` aj `A`. Keď `A` uspeje ako prvé, `AAAA` dostane 50 ms na dobehanie; keď `AAAA` uspeje ako prvé, `A` pokračuje v dotazovaní, pretože po zlyhaní všetkých pokusov IPv6 zostáva len zoznam IPv4 ako záloha. Keď jedna rodina adries zlyhá alebo je prázdna, druhá pokračuje až do vlastného časového limitu dotazu – neopúšťa sa vopred pre zlyhanie jednej rodiny. Pri spájaní sa adresy zoradia striedavo IPv6, IPv4, pokusy sa spúšťajú s 250 ms odstupom; zlyhanie jedinej bežiacej snahy okamžite spustí ďalšiu adresu, prvý úspešný prepojenie zruší všetky prehrávajúce úlohy a uvoľní ich sokety.
- Dve cesty – UDP a TCP: bežné odpovede prechádzajú cez UDP, sokety menovacích serverov a vstupné buffere sa podľa servera opätovne používajú; pri zapnutom feature `tcp` a ak ovládač implementuje `TcpDriver`, odpovede so znakom zotrhnania sa automaticky prepnú na TCP dotazy s dvoj-bajtovou dĺžkovou predponou.
- Systémové nastavenie: `load_system_cfg` na Unix číta `/etc/resolv.conf` a `/etc/hosts`; na Windows číta `%SystemRoot%\System32\drivers\etc\hosts` a vždy doplní slučkovú adresu pre `localhost`. Pri chýbajúcich súboroch spadá na `127.0.0.1:53` a prázdnu tabuľku hostov; správanie zostáva konzistentné v sandboxe aj v prostredí Miri.

## Rozloženie súborov

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` a ochrana pred kompresnými ukazovateľmi.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` a `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, tabuľka LRU slotov a zlučovanie bežiacich dotazov.
- `src/resolver/`: `Resolver` zodpovedá za tabuľku hostov, cache, UDP dotazy a zálohu cez TCP; `mod.rs` – zdieľaný stav a jednotný vstupný bod dotazovania, `future.rs` – vrátený typ pre pripravené alebo nerozhodnuté, `udp.rs` a `tcp.rs` – dve prenosové cesty.
- `src/eyeball.rs`: striedanie adries, súťažné riešenie dvoch stackov a súťažné ustanovenie spojení.
- `examples/dns_resolve.rs`: kompletná demonštrácia riešenia, striedania adries a súťaže.

## Použitie a rozhranie

Nasledujúci kompletný spustiteľný príklad zodpovedá `examples/dns_resolve.rs`:

```rust
//! Rozrieši dvoj-sietový doménový názov a spustí pretek nad získanými adresami.
//!
//! Program beží na deterministickom pamäťovom backendi: jedna úloha hrá menovací server, riešiteľ cez simulovanú
//! sieti odosiela a prijíma skutočné datagramy, výkonník posúva simulačné hodiny. Tým je poradie tlačených adries na ľubovoľnej
//! platforme vždy konzistentné.
//!
//! Po zapnutí `--features tcp` ukážka navyše cez [`hio_dns::connect_happy`] rozrieši
//! a spája: najprv cez TCP skúsi znova zotrhané UDP odpovede, potom použije rovnaký pretek pre spájanie.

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

/// Port pre ukážkové prepojenie.
const PORT: u16 = 8080;
/// TTL každej odpovede vrátenej ukážkovým serverom.
const TTL: u32 = 60;

/// Otvorí a prevzme nepripojenú stream socket.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Pripojí datagramovú socket na slučkový dočasný port.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Vytvorí flagové slovo odpovede, voliteľne nastaví znak zotrhnania.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Zopakuje otázku z `query` a priloží jednu slučkovú adresu ako odpoveď.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT na konci dotazu sa do odpovede nezopakuje.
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

/// Odpovie na `A` s `127.0.0.1`, na `AAAA` s `::1`, kým sa slučka neodhodí.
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

## Rozhranie riešenia

`Resolver::resolve` berie hodnotu v poradí: tabuľka hostov, TTL cache, zlučovanie bežiacich, UDP dotaz – a vráti zoznam adries `AddrList` (`SmallVec<[IpAddr; 4]>`, bežné 1–4 adresy neobsadzujú hromadu) pre požadovaný typ. Doménové názvy sa uniformne prevedú na malé písmená a odstráni sa koncová bodka; IP literál sa vráti tak, aký je.

`Resolver::resolve_one` je synchronná jednodrasová sonda tej istej tabuľky hostov: ak je názov už normalizovaný a položka mapuje práve jednu adresu požadovanej rodiny, vráti priamo `IpAddr` bez vytvorenia future – vhodná pre volajúce strany, ktoré vedia, že potrebujú len jednu adresu; v ostatných prípadoch vráti `None` a ďalej pokračuje `resolve` hľadaním v cache a na sieti.

Vráti `ResolveFuture`: zásah v tabuľke hostov s jednou adresou preskočí normalizáciu mena, uloží iba jednu adresu a pri prvom opytovaní ju zloží a vráti – hľadanie a toto zloženie sa vložia do volajúceho kódu; zásah v cache alebo v ostatných položkách tabuľky hostov tiež pri prvom opytovaní vráti výsledok priamo; len skutočné spustenie dotazu vynajme balenie a prenos, a sieťový stavový stroj je zabalený ako trait object, takže budúci typ už neniesie jeho konkrétne typové parametre.

`Resolver::resolve_auto` je dostupný pri zapnutom feature `tcp`. Najprv prejde touto istou UDP cestou, po prijatí znaku zotrhnania automaticky prejde na TCP dotaz a celý výsledok zapíše do tej istej cache; odpovede, ktoré jadro oříza na vlastný buffera pretože datagram bol príliš dlhý a preto nemajú znak zotrhnania ale nie je možné ich dekódovať, tiež prejdú na TCP.

`connect_happy` taktiež rieši dvojsťackové adresy cez `Resolver::resolve_auto`, preto zkrátená UDP odpoveď najprv doplní cez TCP a až potom vstupuje do súťažného ustanovenia spojení.

`connect_happy_with` je všeobecná forma toho istého procesu: okrem riešiteľa, domény a portu tiež prijíma `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, volajúca strana rozhoduje, ako sa nadviaže spojenie, víťaz sa vráta spolu so svojou adresou. `connect_happy` je len zabudovaný `dial`, ktorý pomocou `NetCore` otvorí a prevzme TCP prúd.

`Resolver<D, C = SystemClock>` – hodiny sa dajú nahradiť. `Resolver::new` používa systémové hodiny a predvolanú vyrovnávaciu pamäť; `Resolver::with_cache` prijíma `Rc<DnsCache<C>>` s vlastnými hodinami, čo uľahčuje testovanie alebo zdieľanie existujúcich výsledkov; `core`, `cfg` a `cache` požičiavajú sieťové jadro, konfiguráciu a vyrovnávaciu pamäť.

## Rozhranie kódovania a dekódovania

`QType` vyjadruje `A`, `AAAA` alebo `TXT`. `encode_query` do 1232-bajtového poľa volajúceho zapíše rekurzívny dotaz s EDNS0 OPT a vráti dĺžku; `decode_reply` overí transakčné číslo, odpovedný bit a kompresné ukazovatele, extrahuje znak zotrhnania, minimálne TTL a adresové záznamy. `decode_txt_li` dekóduje záznamy TXT v tom istom datagrami.

## Rozhranie nastavení

`DnsCfg` uchováva zoznam názvových serverov, tabuľku hostiteľov, jednotlivý časový limit a počet opakovaní skúšok. Výchozí časový limit je 2 sekundy, dve kolá opakovaní. `with_host_map` akceptuje akúkoľvek hodnotu prevoditeľnú na `AddrList`; výsledky `HashMap<String, Vec<IpAddr>>` aj `parse_host_file` možno priamo previesť.

`parse_resolv_conf` a `parse_host_file` sú čisto textové parsovacie funkcie, ktoré nepristupujú k súborovému systému. `load_system_cfg` načíta platformové súbory a vyplní nastavenia; pri neexistujúcom súbore zachová loopback server a prázdnu tabuľku hostiteľov.

## Rozhranie keša

`DnsCache<C = SystemClock>` ukladá zoznamy adries s kľúčom `QueryKey`. `new` používa systémové hodiny, `with_clock` prijíma vlastné hodiny; obidva, keď sa už nachádzajú v jadrovej kontexte, volajú `enable_reclaim` a registrujú 1 Hz hook na uvoľňovanie. Hook drží slabú referenciu cez `hio_exec::WeakReclaim`, nepredlžuje životnosť vyrovnávacej pamäte a pri `Drop` sa odhlásí. `insert` zapisuje s sekundovým TTL, `get` číta a osvieži poradie LRU, `evict_expired` okamžite vyčistí expirované položky; `now_ns`, `len` a `is_empty` slúžia na monitorovanie.

## Rozhranie súťaže

`interleave_addr_li` vytvorí cieľový zoznam adries striedaním IPv6 a IPv4.

`race_resolve` paralelne vyhľadáva adresy oboch rodín. Ak `A` prichádza ako prvá, `AAAA` dostane 50 ms na dobehanie; ak `AAAA` prichádza ako prvá, `A` pokračuje v behu a zoznam záloh pre IPv4 sa zachováva. Po zapnutí funkcie `tcp` je k dispozícii aj `race_resolve_auto`, ktorá pri skrátení UDP odpovede automaticky prepne na TCP dotaz.

`race_connect` spúšťa pokusy o spojenie po jednom v danom intervale; po vrátení prvého úspešného výsledku zruší zvyšné úlohy.

`connect_happy_with` je dostupný po povolení funkcie `tcp`; spája riešenie, striedanie adries a závod pri nadväzovaní spojenia do jediného volania, volajúca strana poskytuje `dial`, vráti sa víťazné spojenie spolu s adresou protistrany. `connect_happy` je jeho zabudovaná TCP verzia, ktorá priamo vráti `D::Sock`.

## Podrobnosti hodnotenia výkonnosti

${ ./bench/detail.md }
