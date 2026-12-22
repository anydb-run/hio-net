# hio_dns

Warstwa rozwiązywania DNS w hio. Wykonuje zapytania o nazwy w asynchronicznym runtime o pojedynczym rdzeniu, nie przenosi synchronicznych blokujących wywołań takich jak `getaddrinfo` do puli wątków. Gniazda pochodzą z [hio_net](https://docs.rs/hio_net), kontrakt sterownika wysyłania i odbierania pochodzi z [hio_trait](https://docs.rs/hio_trait).

Pakiet zapytania jest zapisywany do stałego bufora stosu, odpowiedź parsowana jest bezpośrednio na oryginalnym pakiecie; wyniki parsowania są buforowane w jądrze według TTL, a równoległe zapytania o tę samą nazwę wysyłają tylko jeden pakiet sieciowy. Domeny dual-stack są rozwiązywane równoległą metodą `A` i `AAAA` zgodnie z RFC 8305, a następnie nawiązywanie połączenia odbywa się wyścigiem z przemienną listą adresów.

Domyślnie używany jest wyłącznie protokół UDP. Po włączeniu funkcji `tcp` dodawane są `resolve_auto`, `connect_happy` i `connect_happy_with`, a obcięta odpowiedź powoduje automatyczne przełączenie na zapytanie TCP.

## Testy wydajności

${ ./bench.md }

## Kluczowe cechy

- Kodowanie i dekodowanie bez sterty: `encode_query` zapisuje pytanie do tablicy na stoku o rozmiarze 1232 bajty, z rekordem EDNS0 OPT deklarującym obciążenie UDP o 1232 bajty; `decode_reply` odczytuje odpowiedź in-place i pomija OPT. Wskaźniki kompresji dopuszczają wyłącznie skoki ściśle wstecz; liczba skoków, granice docelowe i długość nazwy mają limity; złośliwe pętle wskaźników skutkują `PointerLoop` lub `MalformedPkt`.
- Kompaktowa pamięć podręczna TTL: dwulinkowa LRU o stałej granicy, sloty ponownie wykorzystywane z listy wolnych, po osiągnięciu limitu pamięć nie rośnie. Każdy wpis zapisuje bezwzględną godzinę wygaśnięcia, hook odzyskiwania 1 Hz usuwa przeterminowane wpisy.
- Łączenie zapytań w toku: równoległe zapytania o ten sam `(nazwa, typ)` współdzielą jeden `Notify`, tylko pierwszy wywołujący dostęp do sieci, pozostali po przebudzeniu odczytują ten sam wynik. Gdy lider zostanie anulowany, również opublikowany zostaje wynik timeoutu, późniejsi wywołujący nie zawieszają się na stałe.
- Wyścig dwu-stack: równoległe zapytania `AAAA` i `A`. Gdy `A` uda się pierwsze, `AAAA` otrzymuje 50 ms na doścignienie; gdy `AAAA` uda się pierwsze, `A` kontynuuje zapytanie, ponieważ po niepowodzeniu wszystkich prób IPv6 pozostaje wyłącznie lista IPv4 jako fallback. Gdy jedna rodzina zawiedzie lub będzie pusta, druga kontynuuje do własnego timeoutu zapytania – nie rezygnuje wcześniej z powodu niepowodzenia jednej rodziny. Przy nawiązywaniu połączenia adresy są sortowane naprzemiennie: IPv6, IPv4, z odstępem 250 ms między próbami; gdy jedyna aktywna próba się nie powiedzie, natychmiast uruchamiany jest następny adres; pierwsze udane połączenie anuluje wszystkie przegrane zadania i odzyskuje ich gniazda.
- Dwie ścieżki: UDP i TCP. Zwykłe odpowiedzi przechodzą przez UDP, gniazda serwerów nazw i bufora odbioru są wielokrotnie wykorzystywane na serwer; gdy włączono feature `tcp` i sterownik implementuje `TcpDriver`, odpowiedzi z flagą ucięcia automatycznie przełączają się na zapytanie TCP z dwubajtowym prefiksem długości.
- Konfiguracja systemowa: `load_system_cfg` na Unix czyta `/etc/resolv.conf` i `/etc/hosts`; na Windows czyta `%SystemRoot%\System32\drivers\etc\hosts` i zawsze dołącza adres pętli dla `localhost`. Gdy pliki nie istnieją, stosuje fallback na `127.0.0.1:53` i pustą tabelę hostów; zachowanie w środowisku sandbox i Miri pozostaje spójne.

## Układ plików

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` i ochrona przed wskaźnikami kompresyjnymi.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` i `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, tablica slotów LRU i łączenie zapytań w toku.
- `src/resolver/`: `Resolver` – obsługuje tabelę hostów, cache, zapytania UDP i fallback TCP; `mod.rs` – wspólny stan i pojedynczy punkt wejścia zapytania, `future.rs` – typ zwracany gotowy lub oczekujący, `udp.rs` i `tcp.rs` – odpowiednio dwie ścieżki transportowe.
- `src/eyeball.rs`: przestawianie adresów, wyścig rozwiązywania dual-stack i wyścig nawiązywania połączenia.
- `examples/dns_resolve.rs`: kompletna demonstracja rozwiązywania, przestawiania adresów i wyścigu.

## Użycie i interfejs

Poniższy kompletny przykład do wykonania odpowiada `examples/dns_resolve.rs`:

```rust
//! Rozwiązuje dwu-stackową nazwę domeny i startuje wyścig otrzymanych adresów.
//!
//! Program działa na deterministycznym backendzie pamięciowym: jedno zadanie odgrywa rolę serwera nazw, resolver przez symulowaną
//! sieć wymienia prawdziwe datagramy, executor przesuwa zegar symulacji. Zatem kolejność wydrukowanych adresów jest
//! spójna na każdej platformie.
//!
//! Po włączeniu `--features tcp`, przykład dodatkowo przez [`hio_dns::connect_happy`] rozwiązuje
//! i nawiązuje połączenie: najpierw ponawia uciętą odpowiedź UDP przez TCP, a następnie stosuje ten sam wyścig połączenia.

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

/// Port przykładowego połączenia.
const PORT: u16 = 8080;
/// TTL każdej odpowiedzi zwracanej przez przykładowy serwer.
const TTL: u32 = 60;

/// Otwiera i przejmuje niewiązane gniazdo strumieniowe.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Wiąże gniazdo datagramowe na tymczasowym porcie pętli.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Konstrukuje słowo flag odpowiedzi, opcjonalnie ustawia flagę ucięcia.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Echo zapytania `query`, z odpowiedzią zawierającą adres pętli.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT na końcu zapytania nie jest zwracane w odpowiedzi.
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

/// Odpowiada na `A` z `127.0.0.1`, na `AAAA` z `::1`, dopóki pętla nie zostanie odrzucona.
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

## Interfejs rozwiązywania

`Resolver::resolve` pobiera wartość zgodnie z kolejnością: tabela hostów, cache TTL, scalanie w toku, zapytanie UDP; zwraca listę adresów `AddrList` (`SmallVec<[IpAddr; 4]>`) dla typu zapytania – zwykłe jedno do czterech adresów nie wymagają sterty. Nazwa domeny jest konsekwentnie konwertowana na małe litery i pozbawiana końcowej kropki; literał IP zwraca siebie samego.

`Resolver::resolve_one` to synchroniczny probe pojedynczego adresu dla tej samej tabeli hostów: gdy nazwa jest znormalizowana, a wpis mapuje tylko jeden adres rodziny zapytania, zwraca bezpośrednio `IpAddr` bez konstruowania future – odpowiednie dla wywołań, w których wiadomo, że potrzeba tylko jednego adresu; w pozostałych przypadkach zwraca `None`, a `resolve` kontynuuje przeszukiwanie cache i sieci.

Zwraca `ResolveFuture`: trafienie w tabelę hostów dla pojedynczego adresu pomija normalizację nazwy – zapisuje tylko pojedynczy adres i składa go przy pierwszym poll; zarówno przeszukiwanie tabeli jak i to skompletowanie są inline'owane do wywołującego; trafienia w cache lub pozostałe wpisy tabeli hostów również zwracają wynik bezpośrednio przy pierwszym poll; koszt oboxowania i transferu ponoszony jest dopiero przy faktycznym rozpoczęciu zapytania, a stan sieciowy jest opakowany jako trait object, dzięki czemu typ future nie niesie już jego konkretnego parametru typowego.

`Resolver::resolve_auto` jest dostępny po włączeniu feature `tcp`. Najpierw przechodzi przez tę samą ścieżkę UDP; po otrzymaniu flagi ucięcia automatycznie przełącza się na zapytanie TCP i zapisuje kompletny wynik do tego samego cache; odpowiedzi, w których jądro uciągnęło nadmierny datagram do własnego bufora i w związku z tym nie zawiera flagi ucięcia, ale które nie mogą zostać zdekodowane, również przechodzą przez TCP.

`connect_happy` również rozwiązuje adresy dual-stack przez `Resolver::resolve_auto`, dlatego obcięte odpowiedzi UDP najpierw uzupełniają się przez TCP, a następnie wchodzą w wyścig nawiązywania połączenia.

`connect_happy_with` jest ogólną formą tego samego procesu: oprócz resolvera, domeny i portu przyjmuje `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`; sposób nawiązania połączenia określa wywołujący, a zwycięskie połączenie jest zwracane wraz z jego adresem. `connect_happy` korzysta jedynie z wbudowanego `dial`, który używa `NetCore` do otwarcia i przejęcia strumienia TCP.

Zegar w `Resolver<D, C = SystemClock>` można zastąpić. `Resolver::new` używa zegara systemowego i domyślnej pamięci podręcznej; `Resolver::with_cache` przyjmuje `Rc<DnsCache<C>>` z niestandardowym zegarem, co ułatwia testowanie lub współdzielenie istniejących wyników; `core`, `cfg` i `cache` odpowiednio pożyczają rdzeń sieciowy, konfigurację i pamięć podręczną.

## Interfejs kodowania i dekodowania

`QType` oznacza `A`, `AAAA` lub `TXT`. `encode_query` zapisuje do tablicy 1232 bajty wywołującego jedno rekurencyjne zapytanie z EDNS0 OPT i zwraca długość; `decode_reply` zwalidowuje numer transakcji, bit odpowiedzi i wskaźniki kompresji, wyciąga flagę ucięcia, minimalny TTL i rekordy adresowe. `decode_txt_li` parsuje rekordy TXT z tej samej ramki.

## Interfejs konfiguracji

`DnsCfg` przechowuje listę serwerów nazw, tablicę hostów, limit czasu pojedynczego zapytania oraz liczbę rund ponowień. Domyślny limit czasu to 2 sekundy, ponowienia w dwóch rundach. `with_host_map` akceptuje dowolną wartość, którą można przekonwertować na `AddrList` — zarówno `HashMap<String, Vec<IpAddr>>`, jak i wynik `parse_host_file` można przekazać bezpośrednio.

`parse_resolv_conf` i `parse_host_file` to funkcje parsowania czystego tekstu, nie dostępują do systemu plików. `load_system_cfg` odczytuje pliki platformy i wypełnia konfigurację; gdy pliki nie istnieją, zachowuje serwer pętli i pustą tabelę hostów.

## Interfejs pamięci podręcznej

`DnsCache<C = SystemClock>` przechowuje listy adresów, używając `QueryKey` jako klucza. `new` używa zegara systemowego, a `with_clock` przyjmuje zegar niestandardowy; obie metody, gdy kontekst rdzenia jest już aktywny, wywołują `enable_reclaim`, aby zarejestrować hook odzyskiwania uruchamiany z częstotliwością 1 Hz. Hook za pośrednictwem `hio_exec::WeakReclaim` przechowuje słabą referencję, nie wydłuża czasu życia pamięci podręcznej i jest wyrejestrowywany w `Drop`. `insert` zapisuje wpisy z TTL wyrażonym w sekundach, `get` odczytuje je i odświeża kolejność LRU, a `evict_expired` natychmiast usuwa wygasłe wpisy; `now_ns`, `len` i `is_empty` służą do obserwowania stanu.

## Interfejs wyścigu

`interleave_addr_li` generuje listę adresów docelowych naprzemiennie IPv6, IPv4.

`race_resolve` równolegle rozstrzyga dwie rodziny adresów. Gdy `A` dotrze pierwsze, `AAAA` otrzymuje 50 ms czasu na dogonienie; gdy `AAAA` dotrze pierwsze, `A` jest kontynuowane, zachowując listę zapasową IPv4. Po włączeniu funkcji `tcp` dostępny jest również `race_resolve_auto`, który w przypadku obcięcia pakietów UDP automatycznie przełącza się na zapytania TCP.

`race_connect` uruchamia próby połączenia kolejno w zadanej interwacji, po otrzymaniu pierwszego udanego wyniku anuluje pozostałe zadania.

`connect_happy_with` jest dostępne po włączeniu funkcji `tcp` i łączy rozpoznawanie nazw, przeplatanie adresów oraz wyścig nawiązywania połączeń w jedno wywołanie. Wywołujący dostarcza `dial`, a funkcja zwraca zwycięskie połączenie i adres drugiej strony. `connect_happy` jest jej wbudowaną wersją TCP i bezpośrednio zwraca `D::Sock`.

## Szczegółowe wyniki testów wydajności

${ ./bench/detail.md }
