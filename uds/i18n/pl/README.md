[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Warstwa gniazd domenowych Unix w hio. Stanowi nadbudowę interfejsu ścieżek `UdsDriver` z [hio_trait](https://docs.rs/hio_trait), dostarczając połączone strumienie, nasłuchiwacze oraz połowy odczytu i zapisu i sprowadzając komunikację wewnątrz jednej maszyny — taki jak lokalny IPC czy SSH Agent — do pętli zdarzeń pojedynczego rdzenia.

Interfejs rozpoznaje wyłącznie `Path` — nie ujawnia typów deskryptorów, struktur adresów ani stałych platformowych; wszystkie funkcje niższego poziomu są delegowane do sterownika, w kryście nie ma ani jednego wiersza warunkowego kompilowania zależnego od platformy, a pakiet nie zależy od TCP, UDP, DNS, plików ani pakietów synchronizacyjnych.

Uchyty zarządzane są według własności: `connect`, `accept` i `accept_unbound` wydają uchyty zarejestrowane lub jeszcze niezarejestrowane, `close().await` oczekuje, aż sterownik zakończy zamykanie, i zwraca błąd, a niszczenie zwalnia uchwyt synchronicznie w wątku wywołującym przez `sock_drop` bez alokacji. Dwie połówki powstałe w wyniku rozdzielenia współdzielą ten sam strażnik, a połączenie zamykane jest dopiero przy niszczeniu ostatniej połówki, dlatego nie jest potrzebny atomowy licznik ani blokada.

## Kluczowe cechy

- Wiązanie ścieżek i nieaktualne ścieżki: `UnixListener::bind` oraz `bind_with_backlog` przekazują wyłącznie ścieżkę do `UdsDriver::uds_bind`. O tym, czy nieaktualny wpis można odzyskać, decyduje sterownik; ten pakiet nigdy nie usuwa plików bezrefleksyjnie, więc nie nadpisze gniazda w nasłuchu ani niezwiązanego pliku.
- Dwa pętle akceptacji: `accept_unbound` zwraca niezarejestrowany descriptor, a wywołujący może go przejąć w bieżącym rdzeniu lub najpierw przekazać strategii rozmieszczania; `accept` przejmuje w bieżącym rdzeniu; `serve` obsługuje połączenia sekwencyjnie w miejscu; `serve_concurrent` tworzy w bieżącym rdzeniu zadanie dla każdego połączenia, więc powolny obsługujący nie spowalnia pętli akceptacji.
- Rozdzielanie przez pożyczkę i własność: `split` pożycza `ReadHalf` i `WriteHalf` — bez alokacji, bez zwiększania licznika odwołań; `into_split` zwraca dwie połowy własnościowe, z których każda trzyma wspólną straż; odczyt i zapis mogą przebiegać jednocześnie w dwóch zadaniach, a descriptor zamyka się przy destrukcji ostatniej połowy. `OwnedReadHalf::reunite` scala dwie połowy tego samego strumienia z powrotem w `UnixStream`; sparowanie strumieni różnych zwraca `ReuniteError` zawierający obie połowy.
- Opcjonalne przekazywanie deskryptorów: gdy sterownik implementuje `UdsHandlePassDriver`, `send_with_handle` i `recv_with_handle` atomowo wysyłają i odbierają natywne deskryptory w jednej wiadomości, umożliwiając przekazanie otwartego pliku lub gniazda procesom na tej samej maszynie.

## Struktura modułów

- `src/lib.rs`: deklaracje modułów i ponowne eksporty z korzenia kryścia.
- `src/error.rs`: gałęzie błędów `UdsError` — `Net`, `Io`, `Closed` — oraz konwersja do `std::io::Error`.
- `src/stream.rs`: `UnixStream`, połączenie i przejęcie, zamykanie, przekazywanie uchwytów oraz synchroniczne zwalnianie uchwytu przy niszczeniu.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` oraz dwa pętle akceptacji.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, wewnętrzna wspólna straż oraz `ReuniteError`.
- `examples/uds_agent.rs`: demonstracja żądań i odpowiedzi symulowanego SSH Agent z klatkami z przedrostkiem długości.

## Przykłady użycia

Poniższy kompletny, wykonywalny przykład odpowiada plikowi `examples/uds_agent.rs`; działa na deterministycznym backendzie w pamięci i zachowuje się identycznie na wszystkich platformach:

```rust
//! Simulated SSH agent request and response over a Unix domain socket.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform. Every message is a `u32` big-endian length followed by
//! that many payload bytes, the framing a real agent uses.

use std::{error::Error, io, path::Path, rc::Rc};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{AsyncReadRent, AsyncWriteRent, DriverCfg};
use hio_uds::{UnixListener, UnixStream};

/// Length of the big-endian frame prefix.
const HEAD_LEN: usize = 4;

/// Payload of one simulated `SSH_AGENTC_SIGN_REQUEST`.
const REQUEST: &[u8] = b"sign this payload";

/// Local path of the simulated agent socket.
const AGENT_PATH: &str = "/tmp/hio_uds_agent_demo.sock";

/// Writes one length-prefixed frame.
async fn write_frame<S: AsyncWriteRent>(sink: &mut S, payload: &[u8]) -> io::Result<()> {
  let len = u32::try_from(payload.len()).expect("frame length fits u32");
  let mut framed = Vec::with_capacity(HEAD_LEN + payload.len());
  framed.extend_from_slice(&len.to_be_bytes());
  framed.extend_from_slice(payload);
  let (res, _buf) = sink.write_all(framed).await;
  res
}

/// Reads one length-prefixed frame.
async fn read_frame<S: AsyncReadRent>(src: &mut S) -> io::Result<Vec<u8>> {
  let (res, head) = src.read_exact(vec![0u8; HEAD_LEN]).await;
  res?;
  let len = usize::try_from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]))
    .expect("frame length fits usize");
  let (res, body) = src.read_exact(vec![0u8; len]).await;
  res?;
  Ok(body)
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // The path is bound once; the driver decides whether a stale entry may be
  // reclaimed, so a live agent is never replaced.
  let listener = UnixListener::bind(core.clone(), Path::new(AGENT_PATH))?;

  exec.block_on(async move {
    // The agent accepts one connection, answers the request and closes.
    let agent_task = spawn_local(async move {
      let mut agent = listener.accept().await?;
      let request = read_frame(&mut agent).await?;
      let mut response = vec![0x0e];
      response.extend_from_slice(&[0x42; 256]);
      write_frame(&mut agent, &response).await?;
      Ok::<_, io::Error>(request)
    });

    // The client connects and splits, so one direction writes while the other
    // reads the reply through the shared half.
    let client = UnixStream::connect(core, Path::new(AGENT_PATH)).await?;
    let (rd, wr) = client.into_split();
    let mut out = &wr;
    write_frame(&mut out, REQUEST).await?;
    let mut src = &rd;
    let response = read_frame(&mut src).await?;

    let request = agent_task.await??;
    assert_eq!(request, REQUEST);
    assert_eq!(response.len(), 257);
    println!("agent answered {} bytes", response.len());
    Ok::<(), io::Error>(())
  })?;
  Ok(())
}
```

## Tło projektowe

Lokalne strumienie nie mają adresu sieciowego — tylko jedną ścieżkę. Po ujednoliceniu adresu do `Path` wywołujący nie musi znać typu deskryptora, sposobu kodowania `sockaddr_un` ani stałych platformowych; wiązanie, nasłuchiwanie, akceptacja i nawiązywanie połączenia są w całości powierzone `UdsDriver`, dlatego w kryście nie ma warunkowego kompilowania zależnego od platformy.

Semantykę nieaktualnych ścieżek powierza się sterownikowi, bo tylko on zna przyczyny niepowodzenia wiązania na danej platformie. Na macOS i Linux można najpierw użyć połączania sondzącego, aby odróżnić „nikt nie nasłuchuje" od „plik wciąż jest w użyciu"; reguły `AF_UNIX` na Windows różnią się; gdyby `hio_uds` samo wywoływało `remove_file`, mogłoby usunąć ścieżkę w nasłuchu lub niezwiązany plik.

Zamykanie jest liniowe. Jawne `close().await` oczekuje, aż sterownik zakończy działanie, i zwraca błąd; niszczenie zwalnia uchwyt synchronicznie w wątku wywołującym przez `sock_drop` bez alokacji, nie zależy od wykonawcy, a żadna z dwóch ścieżek nie powoduje wycieku deskryptora. Rozdzielanie odbywa się wyłącznie w obrębie jednego rdzenia: pożyczona połówka to po prostu dwa odwołania współdzielone, a połówka własnościowa współdzieli jeden strażnik za pomocą `Rc`, przy czym synchroniczne zwolnienie następuje przy niszczeniu ostatniej połówki. Kierunki czytania i zapisu są od siebie niezależne, jednak warstwa gotowości utrzymuje po jednym oczekującym na kierunek, a dwa zadania nie mogą jednocześnie czekać na ten sam kierunek.
