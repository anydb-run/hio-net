[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Warstwa TCP w hio. Na bazie gniazd z [hio_net](https://docs.rs/hio_net) oferuje liniowy konstruor gniazd, nasłuchiwacz, podłączone strumienie oraz rozczepione połowy, sprowadzając operacje bind, connect, odczyt i zapis do jednordzeniowej pętli zdarzeń.

Interfejs zaprojektowano według wzorca własności: metody konfiguracyjne konsumują i zwracają konstruor; `bind`, `listen`, `connect` przekazują uchwyt przez wartość; rozczepione dwie połowy współdzielą ten sam deskryptor i zamykają połączenie przy zniszczeniu ostatniej połowy. To samo gniazdo nie jest więc rejestrowane dwukrotnie, a między połowami nie są potrzebne liczniki atomowe ani blokada.

Zamknięcie ma dwie ścieżki: jawne `close().await` czeka na ukończenie sterownika i zwraca błąd zamknięcia, a destrukcja przez `sock_drop` synchronicznie uwalnia deskryptor na głównym wątku, bez żadnych alokacji, nie blokując pętli zdarzeń.

## Kluczowe cechy

- Pierścieniowy binding z reużywaniem: `TcpSock` ustawia opcje reużywania za pomocą `set_reuse_addr` i `set_reuse_port`, `bind` otwiera i wiąże adres lokalny, `connect` łączy się bezpośrednio na już powiązanym deskryptorze – port lokalny pozostaje niezmienny przed i po połączeniu. W przypadku braku powiązania `connect` otwiera kolejne deskryptory, po jednym dla każdego adresu kandydującego; nieudana próba jest najpierw synchronicznie uwalniana, zanim podjęta zostanie kolejna. `connect_with` wysyła pierwszy obciążnik wraz z uściskiem i zwraca bufor na wszystkich ścieżkach niepowodzenia.
- Nasłuchiwanie w podwójnym trybie: `TcpListener::bind_reused` włącza jednocześnie reużywanie adresu i portu, dzięki czemu wiele rdzeni może wiązać ten sam adres, a jądro rozprowadza nowe połączenia do poszczególnych kolejk; `TcpListener::bind` włącza jedynie reużywanie adresu, co pozwala np. serwerowi po restarcie bezpośrednio odzyskać oryginalny port. `accept_unbound` zwraca jeszcze niezarejestrowany uchwyt; `accept` przejmuje go na bieżącym rdzeniu; `serve` przetwarza go serialnie w miejscu; `serve_concurrent` wyprowadza na bieżącym rdzeniu zadanie dla każdego połączenia. Po włączeniu cechy `mesh` metoda `serve_dispatch` przekazuje nienawiązany uchwyt do `SockCorePort`, a strategia rozmieszczania kieruje go na rdzeń roboczy z najmniejszym obciążeniem.
- Kompaktowy strumień i zarządzane przyjmowanie: `TcpStream` w stanie bezczynnym nie trzyma bufora jądra — uchwyt, współdzielony sterownik, właściciel puli oraz opcjonalne okno odbioru mieszczą się w stanie mniejszym niż 128 bajtów. `recv_managed` wypożycza blok z puli sterownika; `AsyncReadManaged::fill_buf` i `consume` odczytują bezpośrednio z tego bloku, a okno oddaje go natychmiast po wyczerpaniu.
- Zapis zero-copy na żądanie: `AsyncWriteRent::write` zawsze korzysta ze standardowej ścieżki wysyłania; `write_zc` jawno wybiera tryb zero-copy – gdy obciążnik osiągnie `SEND_ZC_THRESHOLD` (4096 bajtów), przekazuje go do wysyłania zero-copy w sterowniku; mniejsze obciążniki nadal są kopiowane do jądra, co pozwala uniknąć kosztu rejestracji pamięci i wywołań zwrotnych zakończenia dla małych ramek.
- Dwupółowa praca dwukierunkowa bez operacji atomowych: `split` pożycza `ReadHalf` i `WriteHalf` bez alokacji i bez zwiększania licznika odwołań; `into_split` oddaje dwie połowy własnościowe, z których każda trzyma własną kopię współdzielonego strażnika — odczyt i zapis mogą zachodzić równolegle, a uchwyt zamyka się przy zniszczeniu ostatniej połowy. `OwnedReadHalf::reunite` scala obie połowy tego samego strumienia z powrotem w `TcpStream`, zabierając niezużyte okno odbioru; parametryzacja między różnymi strumieniami zwraca `ReuniteError` zawierający obie połowy.

## Bramy cech

| Cecha     | Status   | Działanie                                                                                              |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Budowa domyślna | Brak cech | Lokalny bind, connect, nasłuchiwanie, rozczepienie i odczyt/zapis; bez zależności od [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Niedomyślna | Dodaje `TcpListener::serve_dispatch` i `TcpError::Mesh`, wprowadza zależność od [hio_mesh](https://docs.rs/hio_mesh) |

## Struktura modułów

- `src/lib.rs`: deklaracje modułów i ponowne eksportowanie z korzenia crate.
- `src/error.rs`: warianty błędów `TcpError` — `Net`, `Io`, `Closed`, `ManagedPending` i `Mesh` — oraz konwersja do `std::io::Error`.
- `src/sock.rs`: konstruor `TcpSock` oraz przebieg operacji bind i connect.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` oraz trzy warianty pętli accept.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, zarządzane okno odbioru i adaptacyjne wysyłanie.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, wewnętrzny współdzielony strażnik oraz `ReuniteError`.
- `examples/tcp_echo.rs`: kompletna demonstracja reużywalnego nasłuchiwania, wiązania w stylu „przebicia tunelu", echa przez rozczepione połowy oraz zarządzanego odczytu.

## Przykład użycia

Poniższy kompletny, działający przykład odpowiada plikowi `examples/tcp_echo.rs`:

```rust
//! Echo one payload through a reused listener and a split, full-duplex stream.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, io, net::Ipv4Addr, rc::Rc};

use hio_buf::IoBufExt;
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_tcp::{OwnedReadHalf, OwnedWriteHalf, SEND_ZC_THRESHOLD, TcpListener, TcpSock};
use hio_trait::{AsyncReadManaged, AsyncReadRent, DriverCfg, TcpDriver};

/// Sends the whole initialized prefix through the shared write half.
///
/// A send may accept only part of the payload, so the unsent tail is retried as
/// a slice of the returned buffer.
async fn send<D: TcpDriver>(wr: &OwnedWriteHalf<D>, mut buf: Vec<u8>) -> io::Result<Vec<u8>> {
  let mut sent = 0;
  while sent < buf.len() {
    let (res, view) = wr.write_zc(buf.slice(sent..)).await;
    buf = view.into_inner();
    match res? {
      0 => return Err(io::Error::from(io::ErrorKind::WriteZero)),
      cnt => sent += cnt,
    }
  }
  Ok(buf)
}

/// Echoes every received byte back through the shared halves.
async fn echo<D: TcpDriver>(
  mut rd: &OwnedReadHalf<D>,
  wr: &OwnedWriteHalf<D>,
) -> io::Result<usize> {
  let mut total = 0;
  // One buffer is reused across iterations; a receive replaces its prefix.
  let mut buf = vec![0u8; SEND_ZC_THRESHOLD];
  loop {
    let (res, back) = rd.read(buf).await;
    let cnt = res?;
    buf = back;
    if cnt == 0 {
      return Ok(total);
    }
    total += cnt;
    // `write_zc` takes the zero-copy path at or above 4 KiB and copies below.
    buf = send(wr, buf).await?;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Address and port reuse lets several cores bind the same listening address.
  let listener = TcpListener::bind_reused(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let addr = listener.local_addr()?;

  exec.block_on(async move {
    // Reuse flags let the client pick its local port before connecting, so the
    // bound address survives the handshake.
    let bound = TcpSock::new_v4(core.clone())
      .set_reuse_addr(true)
      .set_reuse_port(true)
      .set_nodelay(true)
      .bind((Ipv4Addr::LOCALHOST, 0))?;
    let local = bound.local_addr()?;
    let client = bound.connect(addr).await?;

    let (server, peer) = listener.accept().await?;
    assert_eq!(peer, local);

    // The server halves run on their own task: one direction reads while the
    // other writes.
    let (rd, wr) = server.into_split();
    let echo_task = spawn_local(async move { echo(&rd, &wr).await });

    // The client writes from its own task while this task reads the echoes.
    let (mut crd, cwr) = client.into_split();
    let payload = vec![b'e'; SEND_ZC_THRESHOLD];
    let writer = spawn_local(async move {
      let buf = send(&cwr, payload).await?;
      Ok::<_, io::Error>((cwr, buf))
    });

    // Managed windows read the echo: fill, copy the bytes, then consume them.
    let mut got = Vec::with_capacity(SEND_ZC_THRESHOLD);
    while got.len() < SEND_ZC_THRESHOLD {
      let window = crd.fill_buf().await?;
      if window.is_empty() {
        return Err(io::Error::new(
          io::ErrorKind::UnexpectedEof,
          "echo ended before the payload came back",
        ));
      }
      let cnt = window.len().min(SEND_ZC_THRESHOLD - got.len());
      got.extend_from_slice(&window[..cnt]);
      crd.consume(cnt);
    }

    let (cwr, echoed) = writer.await??;
    assert_eq!(echoed, got);

    // Rejoining the halves restores one stream, which is closed explicitly.
    let stream = crd.reunite(cwr).expect("halves belong to the same stream");
    stream.close().await?;

    let total = echo_task.await??;
    assert_eq!(total, SEND_ZC_THRESHOLD);
    println!("echoed {total} bytes");

    // The same address stays reusable: a second live listener shares `addr`.
    let second = TcpListener::bind_reused(core, addr)?;
    assert_eq!(second.local_addr()?, addr);

    second.close().await?;
    listener.close().await?;
    Ok(())
  })?;
  Ok(())
}
```

## Kontekst projektowy

Deskryptor może być zarejestrowany tylko raz — to ograniczenie kształtuje interfejs. Metoda `bind` w `TcpSock` konsumuje i zwraca samą wartość; powtórne powiązanie już powiązanej wartości daje `InvalidInput`. `listen` i `connect` odbierają uchwyt przez wartość, więc wywołujący nie może go ponownie wykorzystać po przekazaniu. Trzy kroki wymagane do „przebicia tunelu" są zastygłe jako: opcja reużywania, powiązanie adresu lokalnego, połączenie z drugą stroną.

Gdy nasłuchiwanie wiąże ten sam adres, jądro rozdziela nowe połączenia do różnych kolejk, a obciążenie między rdzeniami nie wymaga żadnego kopiowania danych. `accept_unbound` zwraca jeszcze niezarejestrowany uchwyt, więc strategia rozmieszczania może zobaczyć adres docelowy przed przejęciem przez jakikolwiek rdzeń; `serve_dispatch` przekazuje uchwyt bezpośrednio na rdzeń roboczy, eliminując konieczność rejestracji na rdzeniu odbierającym i późniejszej migracji.

Potok opóźnia buforowanie w jądrze do momentu, aż będzie to naprawdę konieczne. Zarządzane odbieranie używa bloków z puli do jednorazowego odczytu – po zużyciu okna blok jest natychmiast zwracany, a bezczynne połączenia nie zajmują bloków; standardowe odczyty nadal pożyczają bufor wywołującego. Wysyłanie zero-copy wymaga rejestracji pamięci i czekania na zakończenie, a stały koszt pada na małe obciążniki, co się nie opłaca. Dlatego `write_zc` przełącza się między zero-copy a kopiowaniem według `SEND_ZC_THRESHOLD`, natomiast `AsyncWriteRent::write` nie bierze w tym przełączaniu udziału i zawsze korzysta ze standardowego wysyłania.

Rozdział zachodzi wyłącznie wewnątrz jednego rdzenia. Pożyczona połowa nie trzyma licznika odwołań; połowa właścicielska współdzieli jedną wartę przez `Rc`, a destrukcja ostatniej połowy synchronicznie ją uwalnia. Kierunki odczytu i zapisu są od siebie niezależne, jednak warstwa gotowości utrzymuje tylko jednego oczekującego na każdy kierunek – dwa zadania nie mogą jednocześnie oczekiwać na ten sam kierunek. Warta przez `sock_drop` synchronicznie uwalnia deskryptor na wątku wywołującym: bez alokacji zadań, bez zależności od wykonawcy i bez wycieków.
