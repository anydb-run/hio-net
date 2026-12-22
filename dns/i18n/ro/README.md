# hio_dns

Stratul de rezolvare DNS din hio. Efectuează interogări de nume de gazdă într-un runtime asincron monocore, fără a mai trimite apeluri sincrone blochante precum `getaddrinfo` într-un thread pool. Soclele provin din [hio_net](https://docs.rs/hio_net), iar contractul pentru driverele de trimiteri/primire provine din [hio_trait](https://docs.rs/hio_trait).

Mesajele de interogare sunt scrise într-un buffer de stivă fix, iar răspunsurile sunt analizate direct pe mesajul original; rezultatele de analiză sunt stocate în memoria cache internă a nucleului în funcție de TTL, iar interogările concurente cu același nume trimit doar un singur mesaj de rețea. Domeniile dual-stack sunt rezolvate în paralel pentru `A` și `AAAA` conform RFC 8305, iar conectarea se face prin cursă cu liste de adrese intercalate.

Implicit se folosește doar UDP. După activarea caracteristicii `tcp` se adaugă `resolve_auto`, `connect_happy` și `connect_happy_with`; răspunsurile trunchiate sunt comutate automat către interogări TCP.

## Evaluarea performanței

${ ./bench.md }

## Puncte cheie

- Codare/decodare fără alocare pe heap: `encode_query` scrie întrebarea într-un vector stivă de 1232 de octeți, cu o înregistrare EDNS0 OPT care declară o sarcină UDP de 1232 de octeți; `decode_reply` citește răspunsul pe loc și ocolește înregistrările OPT. Indicatorii de compresie permit doar salturi strict înapoi, iar numărul de salturi, limitele țintei și lungimea numelui au cote maxime; indicatorii de buclă malițioși vor primi `PointerLoop` sau `MalformedPkt`.
- Cache compact pe TTL: LRU dubl-lansat cu limită fixă; sloturile sunt reutilizate din lista de golire, iar după atingerea limitelor cache-ul nu mai crește. Fiecare intrare înregistrează momentul absolut de expirare; un cârlig de recuperare la 1 Hz elimină intrările expirate.
- Unificarea interogărilor în așteptare: interogările concurente cu același `(nume, tip)` împărtășesc un singur `Notify`; doar primul apelant accesează rețeaua, iar ceilalți citesc același rezultat după trezire. Când liderul este anulat, se publică și un rezultat de expirare; interogările ulterioare nu rămân blocate la infinit.
- Concurență dual-stack: interogări simultane pentru `AAAA` și `A`. Când `A` reușește prima, `AAAA` primește 50 de milisecunde de timp de recuperare; când `AAAA` reușește prima, `A` continuă interogarea, deoarece după eșecul tuturor încercărilor IPv6 singura listă de rezervă este cea IPv4. Dacă o familie eșuează sau esteGoală, cealaltă familie așteaptă până la expirarea propriei interogări, fără a renunța prematur din cauza unui singur eșec de familie. La stabilirea conexiunii, adresele sunt ordonate alternativ IPv6, IPv4, cu încercări lansate la intervale de 250 de milisecunde; dacă singura încercare în curs eșuează, adresa următoare este lansată imediat, iar prima conexiune reușită anulează toate task-urile în pierdere și eliberează soclele acestora.
- Două căi de transport: UDP și TCP. Răspunsurile obișnuite merg pe UDP, soclurile serverelor de nume și bufferul de primire fiind reutilizate per server; când traseul `tcp` este activat și driverul implementează `TcpDriver`, răspunsurile cu flag de trunchiere sunt convertite automat în interogări TCP cu prefix de lungime de doi octeți.
- Configurația sistemului: `load_system_cfg` citește `/etc/resolv.conf` și `/etc/hosts` pe Unix; pe Windows citește `%SystemRoot%\System32\drivers\etc\hosts` și completează întotdeauna adresa de loopback pentru `localhost`. În lipsa fișierelor, se revine la `127.0.0.1:53` și la o listă de gazde goală, comportamentul fiind consistent în medii sandbox și Miri.

## Structura fișierelor

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` și protecția indicatorilor de compresare.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` și `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, tabelul de sloturi LRU și unificarea interogărilor în așteptare.
- `src/resolver/`: `Resolver` – responsabil pentru lista de gazde, memoria cache, interogările UDP și fallback-ul TCP; `mod.rs` – starea partajată și punctul de intrare unic pentru interogări, `future.rs` – tipul de returnare pentru rezultat gata sau pendinte, `udp.rs` și `tcp.rs` – cele două căi de transport, respectiv.
- `src/eyeball.rs`: intercalarea adreselor, cursa de rezolvare dual-stack și cursa de conectare.
- `examples/dns_resolve.rs`: demonstrație completă a rezolvării, intercalării adreselor și a cursei.

## Utilizare și interfață

Următorul exemplu complet și rullabil corespunde fișierului `examples/dns_resolve.rs`:

```rust
//! Rezolvă un nume de gazdă dual-stack și lansează o concurență pe adresele obținute.
//!
//! Programul rulează pe un backend de memorie determinist: o task joacă rolul serverului de nume, iar resolverul, prin rețeaua
//! simulată, trimite/primește datagrame reale, executorul avansând ceasul simulat. Astfel, ordinea adreselor afișate este identică pe orice
//! platformă.
//!
//! Cu `--features tcp` activat, exemplul mai rezolvă și conectează prin [`hio_dns::connect_happy`]:
//! mai întâi reia pe TCP răspunsurile UDP trunchiate, apoi aplică aceeași concurență de conectare.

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

/// Portul conexiunii de exemplu.
const PORT: u16 = 8080;
/// TTL-ul fiecărui răspuns returnat de serverul de exemplu.
const TTL: u32 = 60;

/// Deschide și preia un soclu de flux neasumat.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Leagă un soclu de datagramă pe un port temporar de loopback.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Construiește cuvântul de flags al răspunsului, cu flag de trunchiere opțional.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Retransmite întrebarea din `query`, completată cu un răspuns de adresă de loopback.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT de la finalul interogării nu este retrimis în răspuns.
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

/// Răspunde la `A` cu `127.0.0.1` și la `AAAA` cu `::1`, până când bucla este eliberată.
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

## Interfața de rezolvare

`Resolver::resolve` preia valorile în ordinea: lista de gazde, memoria cache TTL, fuziunea cererilor în curs, interogare UDP, și returnează lista de adrese de tipul solicitat `AddrList` (`SmallVec<[IpAddr; 4]>`, una până la patru adrese obișnuite nu ocupă heap). Numele de domeniu sunt normalizate la minuscule, iar punctul final este eliminat; literalurile IP sunt returnate direct.

`Resolver::resolve_one` este o sondă sincronă de adresă unică pe aceeași listă de gazde: când numele este deja normalizat și intrarea corespunde unei singure adrese din familia solicitată, se returnează direct un `IpAddr`, fără a construi un future – potrivit pentru apelanții care știu că le trebuie o singură adresă; în celelalte cazuri se returnează `None`, iar `resolve` continuă cu memoria cache și rețeaua.

Returnează `ResolveFuture`: la o potrivire din lista de gazde cu o singură adresă, normalizarea numelui este omită, se păstrează doar adresa unică și este asamblată la primul poll, căutarea și asamblarea fiind inline în apelant; potrivirea din cache sau din restul listei de gazde returnează de asemenea rezultatul direct la primul poll; doar interogarea efectivă suportă costul de boxing și al transportului, iar mașina de stări a rețelei este boxată ca trait object, astfel încât tipul futur nu mai poartă parametrul de tip concret.

`Resolver::resolve_auto` este disponibil cu traseul `tcp` activat. Parcurge mai întâi aceeași cale UDP, iar la primirea flag-ului de trunchiere comută automat la interogare TCP, scriind rezultatul complet în aceeași memorie cache; răspunsurile care nu au flag de trunchiere dar nu pot fi parsate pentru că nucleul a trunchiat datagramele excesiv la bufferul propriu sunt, de asemenea, direcționate pe TCP.

`connect_happy` rezolvă de asemenea adresele dual-stack prin `Resolver::resolve_auto`, astfel încât un răspuns UDP trunchiat va fi completat prin TCP înainte de a intra în cursa de conectare.

`connect_happy_with` este forma generică a aceluiași flux: în plus față de rezolvatorul de nume, domeniul și portul, primește și `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, lăsând apelantului să decidă modul de stabilire a conexiunii; câștigătorul este returnat împreună cu adresa sa. `connect_happy` este doar `dial`-ul integrat care deschide și preia fluxul TCP prin `NetCore`.

Ceasul lui `Resolver<D, C = SystemClock>` poate fi înlocuit. `Resolver::new` folosește ceasul sistem și memoria cache implicită; `Resolver::with_cache` acceptă un `Rc<DnsCache<C>>` cu ceas personalizat, util pentru testare sau pentru partajarea rezultatelor existente; `core`, `cfg` și `cache` împrumută respectiv nucleul de rețea, configurația și memoria cache.

## Interfața de codare-decodificare

`QType` reprezintă `A`, `AAAA` sau `TXT`. `encode_query` scrie o interogare recursivă cu EDNS0 OPT în vectorul de 1232 de octeți al apelantului și returnează lungimea; `decode_reply` validează numărul de tranzacție, bitul de răspuns și indicatorii de compresie, extrage flag-ul de trunchiere, TTL-ul minim și înregistrările de adresă. `decode_txt_li` parsează înregistrările TXT din același datagram.

## Interfața de configurare

`DnsCfg` stochează lista serverelor de nume, tabelul gazdalelor, timpul maxim de așteptare unic și numărul de runde de repetare. Timpul implicit de așteptare este de 2 secunde, cu două runde de repetare. `with_host_map` acceptă orice valoare care poate fi convertită în `AddrList`; atât `HashMap<String, Vec<IpAddr>>`, cât și rezultatul lui `parse_host_file` pot fi transmise direct.

`parse_resolv_conf` și `parse_host_file` sunt funcții de analiză pur textuală, care nu accesează sistemul de fișiere. `load_system_cfg` citește fișierele platformei și completează configurația; în absența fișierelor, se păstrează serverul de loopback și tabela de gazde goală.

## Interfața de memorare

`DnsCache<C = SystemClock>` stochează liste de adrese cu chei de tip `QueryKey`. `new` folosește ceasul sistem, iar `with_clock` acceptă un ceas personalizat; ambele apelează `enable_reclaim` pentru a înregistra un hook de reclaimare la 1 Hz atunci când se află deja într-un context de nucleu. Hook-ul deține o referință slabă prin `hio_exec::WeakReclaim`, nu prelungește durata de viață a memoriei cache și este deregistrat la `Drop`. `insert` scrie cu un TTL la nivel de secunde, `get` citește și actualizează ordinea LRU, `evict_expired` curăță imediat intrările expirate; `now_ns`, `len` și `is_empty` servesc la monitorizare.

## Interfața de cursă

`interleave_addr_li` generează lista de adrese-țintă în alternanța IPv6, IPv4.

`race_resolve` rezolvă în paralel cele două familii de adrese. Când `A` ajunge prima, `AAAA` primește 50 de milisecunde de timp de recuperare; când `AAAA` ajunge prima, `A` continuă să ruleze, păstrând lista de rezervă IPv4. După activarea caracteristicii `tcp`, este disponibil și `race_resolve_auto`, care revine automat la interogări TCP în caz de trunchiere UDP.

`race_connect` lansează încercările de conectare una câte una, la intervalele date; după ce primul rezultat reușit este returnat, se anulează restul task-urilor.

`connect_happy_with` este disponibil la activarea caracteristicii `tcp`, combinând rezolvarea, intercalarea adreselor și concurarea conexiunilor într-o singură apelare; apelantului i se furnizează `dial`, iar rezultatul este conexiunea câștigătoare împreună cu adresa partenerului. `connect_happy` este versiunea TCP integrată a acesteia, returnând direct `D::Sock`.

## Detaliile evaluării performanței

${ ./bench/detail.md }
