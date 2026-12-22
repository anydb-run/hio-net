# hio_dns

DNS vrstva pro vyhledávání v hio. V jedn Jadrovém asynchronním běhovém prostředí dokončuje doménové dotazy a synchronní blokující volání jako `getaddrinfo` už se neposílá do poolu vláken. Sokety pocházejí z [hio_net](https://docs.rs/hio_net), smlouva řidiče pro příjem a odesílání pochází z [hio_trait](https://docs.rs/hio_trait).

Dotazová zpráva se zapisuje do pevného zásobníkového pole, odpověď se parsová přímo na původní zprávě. Výsledky parsování se ukládají do cache podle TTL v jádru runtime; souběžné dotazy se stejným názvem odešlou jen jedinou síťovou zprávou. Dvoustavové domény se podle RFC 8305 řeší paralelně pro `A` i `AAAA`, poté se připojení spouští závodem se střídavým seznamem adres.

Ve výchozím stavu se používá pouze UDP. Po zapnutí vlastnosti `tcp` se přidávají `resolve_auto`, `connect_happy` a `connect_happy_with`; zkrácené odpovědi se automaticky přepínají na TCP dotazy.

## Benchmark výkonu

${ ./bench.md }

## Hlavní vlastnosti

- Kódování a dekódování bez spřahování na kóště: `encode_query` zapíše dotaz do 1232bajtového zásobníkového pole a přidá EDNS0 OPT záznam hlásící 1232bajtovou UDP zátěž; `decode_reply` na místě přečte odpověď a OPT přeskakuje. Kompresované ukazatele umožňují pouze striktně zpětné skoky – počet skoků, cílové hranice i délky názvů mají horní limity, záměrné cyklické ukazatele vrátí `PointerLoop` nebo `MalformedPkt`.
- Kompaktní TTL cache: dvousměrný LRU s pevným limitem, sloty se recyklují z volného seznamu, po dosažení limitu cache dále neroste. Každý záznam obsahuje absolutní čas vypršení, úklidný hák s frekvencí 1 Hz odstraní expirované záznamy.
- Slučování dotazů v letu: souběžné dotazy se stejným `(doména, typ)` sdílejí jeden objekt `Notify`; pouze první volající přistupuje k síti, zbývající volající po probuzení přečtou tentýž výsledek. Když je lídr zrušen, zveřejní se i výsledek s timeoutem – později přicházející volající nezbudou navěky zavěšení.
- Dvousložitkový závod: souběžně se dotazuje `AAAA` i `A`. Uspěje-li `A` dříve, `AAAA` získá 50 ms na dohání; uspěje-li `AAAA` dříve, `A` pokračuje v dotazu, protože po selhání všech IPv6 pokusů zbyvá jen IPv4 seznam pro zpáteční cestu. Selže-li nebo je-li prázdná jedna rodina, druhá rodina čeká do vypršení vlastního časového limitu dotazu a nezruší se předčasně kvůli selhání jedné rodiny. Při navazování spojení se adresy řadí střídavě IPv6, IPv4 a pokusy se spouštějí s intervalem 250 ms; selže-li jediný probíhající pokus, okamžitě se spustí další adresa a první úspěšné spojení zruší všechny prohrané úlohy i zrekvíruje jejich sokety.
- Dvě cesty – UDP a TCP: běžné odpovědi jdou přes UDP, sokety nameserverů i přijímací buffery se znovu využívají podle serveru; pokud je zapnutá vlastnost `tcp` a řidič implementuje `TcpDriver`, odpovědi s příznakem oříznutí se automaticky přepnou na TCP dotaz s dvoubytevnou délkovou předponou.
- Systémové nastavení: `load_system_cfg` na Unixu čte `/etc/resolv.conf` i `/etc/hosts`; na Windowsu čte `%SystemRoot%\System32\drivers\etc\hosts` a vždy doplní smyčkovou adresu pro `localhost`. Při chybějícím souboru se vrátí na `127.0.0.1:53` a prázdnou tabulku hostů; chování v písčici i v Miri zůstává konzistentní.

## Rozložení souborů

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` a ochrana proti komprimovaným ukazatelům.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` a `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, tabulka LRU slotů a sluchování dotazů v letu.
- `src/resolver/`: `Resolver` – zodpovídá za tabulku hostů, cache, UDP dotazy i TCP zpáteční cestu; `mod.rs` sdílený stav a jediný vstupní bod pro dotaz, `future.rs` vrácený typ pro připravenou nebo nedorušenou hodnotu, `udp.rs` a `tcp.rs` jsou respektive dvěma trasami přenosu.
- `src/eyeball.rs`: střídání adres, dvoustavový závod resolutingu a závod připojení.
- `examples/dns_resolve.rs`: kompletní ukázka resolutingu, střídání adres a závodů.

## Použití a rozhraní

Níže uvedený kompletně spustitelný příklad odpovídá `examples/dns_resolve.rs`:

```rust
//! Vyhledá dvousložitkovou doménu a spustí závod o získané adresy.
//!
//! Program běží na deterministickém paměťovém backendu: jedna úloha hraje roli nameserveru, resolver přes simulovanou
//! síť odesílá i přijímá skutečné datagramy, executor posouvá simulovaný čas. Pořadí vypsaných adres je tedy na všech
//! platformách totožné.
//!
//! Po zapnutí `--features tcp` ukázka navíc pomocí [`hio_dns::connect_happy`] vyznačí
//! a naváže spojení: nejdřív přes TCP zopakuje oříznutou UDP odpověď, pak použije stejný závod při navazování spojení.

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

/// Port ukázkového spojení.
const PORT: u16 = 8080;
/// TTL každé odpovědi vrácené ukázkovým serverem.
const TTL: u32 = 60;

/// Otevře a převezme nezavázaný streamový soket.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Zaváže datagramový soket na smyčkový dočasný port.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Sestaví slovo příznaků odpovědi, volitelně nastaví příznak oříznutí.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Zrcadlí dotaz `query` s jedním smyčkovým adresním záznamem.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT na konci dotazu se do odpovědi nezrcadlí.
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

/// Pro `A` odpovídá `127.0.0.1`, pro `AAAA` odpovídá `::1`, dokud není smyčka zahozena.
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

## Rozhraní resolutingu

`Resolver::resolve` bere hodnoty v pořadí tabulka hostů, TTL cache, slučování probíhajících, UDP dotaz a vrací seznam adres `AddrList` (`SmallVec<[IpAddr; 4]>`) požadovaného typu (běžných jedno až čtyř adres se nepoužívá kóšť). Doménové názvy se uniformně převedou na malá písmena a odeberou se koncové tečky; IP literály se vrací beze změny.

`Resolver::resolve_one` je synchronní sonda jedné adresy pro stejnou tabulku hostů: pokud je název již normalizovaný a položka mapuje jen jednu adresu požadované rodiny, vrací přímo `IpAddr` bez konstrukce future – vhodné pro volající, kteří vědí, že potřebují jen jednu adresu; jinak vrací `None` a `resolve` pokračuje vyhledáváním v cache i na síti.

Vrací `ResolveFuture`: při shodu v tabulce hostů s jednou adresou se přeskočí normalizace názvu, uloží se pouze jedna adresa a při prvním pollu se sestaví a vrátí – dotaz do tabulky i toto sestavení se inlinují do volajícího; shoda v cache nebo v zbylých položkách tabulky hostů dává výsledek rovnou při prvním pollu; pouze při skutečném spuštění dotazu vzniknou náklady na zabalení i přenos, síťový stroj se stavů se balí jako trait object a budoucí typ už nenese jeho konkrétní typový parametr.

`Resolver::resolve_auto` je dostupné při zapnuté vlastnosti `tcp`. Nejdřív jde stejnou UDP cestou, po přijetí příznaku oříznutí automaticky přepne na TCP dotaz a kompletní výsledek zapíše do téže cache; odpovědi, které jádro ořezá na vlastní buffery a přestože nemají příznak oříznutí nelze rozluštit, taktéž přepne na TCP.

`connect_happy` stejně přes `Resolver::resolve_auto` řeší dvoustavové adresy, proto zkrácenou UDP odpověď nejdřív doplní TCP cestou a teprve pak vstoupí do závodů připojení.

`connect_happy_with` je obecná forma stejného toku: kromě rozlučovače, domény a portu přijímá i `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, kde volající určuje způsob navázání spojení; vítěz se vrací spolu se svou adresou. `connect_happy` je vestavěný `dial`, který pomocí `NetCore` otevře a převezme TCP proud.

Hodiny v `Resolver<D, C = SystemClock>` lze nahradit. `Resolver::new` používá systémové hodiny a výchozí cache; `Resolver::with_cache` přijímá `Rc<DnsCache<C>>` s vlastními hodinami, což usnadňuje testování nebo sdílení stávajících výsledků; `core`, `cfg` a `cache` obsahují odkazy na síťové jádro, konfiguraci a cache.

## Rozhraní kódu a dekódu

`QType` vyjadřuje `A`, `AAAA` nebo `TXT`. `encode_query` do 1232bajtového pole volajícího zapíše rekursivní dotaz s EDNS0 OPT a vrátí délku; `decode_reply` ověří transakční číslo, příznak odpovědi a kompresované ukazatele, extrahuje příznak oříznutí, minimální TTL a adresní záznamy. `decode_txt_li` parsuje TXT záznamy ve stejném datagramu.

## Konfigurační rozhraní

`DnsCfg` ukládá seznam serverů pro rozlišení jmen, tabulku hostů, časový limit pro jednotlivý pokus a počet kol opakování. Výchozí časový limit je 2 sekundy, opakování ve dvou kolech. `with_host_map` přijímá jakoukoli hodnotu převoditelnou na `AddrList`; výsledky `HashMap<String, Vec<IpAddr>>` i `parse_host_file` lze předat přímo.

`parse_resolv_conf` a `parse_host_file` jsou čistě textové parsovací funkce, nepřistupují k souborovému systému. `load_system_cfg` načte platformové soubory a vyplní konfiguraci; neexistující soubory ponechají smyčkový server a prázdnou tabulku hostů.

## Cache rozhraní

`DnsCache<C = SystemClock>` ukládá seznamy adres podle klíče `QueryKey`. `new` používá systémové hodiny, `with_clock` přijímá vlastní hodiny; obě volají `enable_reclaim` a registrují uvolňovací hák s frekvencí 1 Hz při vstupu do kontextu jádra. Háček drží slabý odkaz přes `hio_exec::WeakReclaim`, neprodlužuje životnost cache a při `Drop` se odregistruje. `insert` zapisuje s TTL v sekundách, `get` načte a obnoví pořadí LRU, `evict_expired` okamžitě uklidí expirované položky; `now_ns`, `len` a `is_empty` slouží k monitorování.

## Rozhraní závodů

`interleave_addr_li` střídavě IPv6, IPv4 generuje cílový seznam adres.

`race_resolve` rovnoběžně provádí rozlišení adres obou rodin. Když `A` dorazí dříve, `AAAA` získá 50 milisekund na dohání; když `AAAA` dorazí dříve, `A` pokračuje v běhu a zachovává záložní seznam IPv4. Po zapnutí funkce `tcp` je k dispozici i `race_resolve_auto`, který při zkrácení UDP automaticky přepíná na dotaz TCP.

`race_connect` postupně spouští pokusy o připojení daným intervalem; po návratu prvního úspěšného výsledku se zruší zbývající úkoly.

`connect_happy_with` je dostupné při zapnuté vlastnosti `tcp`, kombinuje resoluci, prokládání adres a soutěž o spojení do jediného volání; `dial` poskytuje volající, vráceno je vítězné spojení s adresou protějšku. `connect_happy` je jeho vestavěná TCP verze, která přímo vrací `D::Sock`.

## Detaily benchmarku výkonu

${ ./bench/detail.md }
