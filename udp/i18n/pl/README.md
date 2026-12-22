[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Warstwa UDP w hio. Na podstawie gniazd z [hio_net](https://docs.rs/hio_net) oraz kontrakcie sterownika datagramowego z [hio_trait](https://docs.rs/hio_trait) udostępnia przypisywanie puli portów, połączone gniazda, wysyłanie i odbieranie partii po 64 pakiety, strojenie offloadu segmentacji i agregacji oraz nienielinowaną szybką ścieżkę, która podczas intensywnych burstów nie przełącza współwątków.

Stok datagramowy ma dwa tempa. Interfejs asynchroniczny zawiesza zadanie i czeka, aż runtime zgłosi postęp, po czym je wybudza; seria `try_` wykonuje tylko jedno wywołanie systemowe i natychmiast zwraca `None`, gdy gniazdo jest puste. Ten sam zestaw uchwytów udostępnia oba tryby — reaktor może wystrzelić dziesiątki kolejnych `try_`, by opróżnić kolejkę, i dopiero gdy kolejkę naprawdę wyczerpie, przechodzi na asynchroniczne oczekiwanie.

## Kluczowe cechy

- Pula ciągłych portów: `UdpSock::bind_pool` przypisuje kolejne porty według `cnt`. Gdy podano port `P`, wiąże sekwencję `P, P+1, …`; gdy port wynosi 0, najpierw wiąże port tymczasowy, a następnie port wybrany przez jądro służy do ciągłego przypisywania kolejnych slotów — dzięki temu porty w puli pozostają zawsze ciągłe. Gdy porty się wyczerpią lub dowolny slot zawiedzie, wszystkie powiązane gniazda są synchronicznie zwalniane, bez pozostawiania deskryptorów.
- Przejmowanie uchwytów i przebicie: `UdpSock::from_std` przejmuje bezpośrednio przypisane standardowe gniazdo, bez ponownego otwierania deskryptora — port wybrany w fazie przebicia oraz stan runtime'u pozostają nienaruszone; `from_unbound` przejmuje jeszcze niezarejestrowany uchwyt. `connect` ustala domyślną drugą stronę, a `into_connected` zwraca `ConnectedUdp` trzymający ten sam uchwyt; on przechowuje adres drugiej strony, więc kolejne operacje wymiany nie wymagają już podawania adresu.
- Partiowanie jednym wywołaniem systemowym: `UdpSendBatch` przechowuje w parach obciążenie i adres docelowy, z limitem `BATCH_CAP` (64); `UdpRecvBatch` przygotowuje dla każdego slotu bufor do zapisu oraz wpis metadanych. Obie struktury realizują odpowiednio kontrakty własności `UdpBatch` i `UdpBatchMut` — kontener partii może bezpiecznie zwrócić się, nawet gdy runtime wciąż trzyma obciążenie. Zwrócony licznik to liczba pakietów przyjętych przez runtime, może być mniejszy niż długość kolejki; `drain_front` usuwa wysłany prefiks, po czym można kontynuować wysyłkę reszty. Partia z pustą kolejką jest odrzucana przez `EmptyBatch` i nie trafia do sterownika.
- Sloty odbioru z puli: `UdpRecvBatch::from_net_pool` pożycza bloki klasy `SizeClass::K2` (2 KB — jedna klatka Ethernetu z nagłówkami protokołów) z wewnętrznej puli `NetBufPool`. Podczas stabilnych burstów odzyskiwane są wyłącznie bloki puli, bez nowych alokacji. Każdy slot jest zerowany dokładnie raz przy ładowaniu, dzięki czemu `try_recv_batch` może bezpiecznie przekazać całą pojemność bloku runtime'owi.
- Strojenie offloadu: `set_gro` włącza lub wyłącza agregację odbioru, `gso_max_seg` raportuje maksymalne obciążenie pojedynczego segmentu (1 oznacza brak wsparcia), `set_tos_ecn` ustawia bajt klasy ruchu (ToS) z nośnikiem bitów ECN. Platformy, które danego offloadu nie wspierają, akceptują wywołanie i zachowują dotychczasowe działanie — wywołujący nie musi rozpoznawać platformy.
- Nienielinowane opróżnianie: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` zwracają `None` wyłącznie przy `WouldBlock` lub `EAGAIN`; wszelkie inne wyniki (w tym twarde błędy) są opakowane w `Some` — reaktor nie traktuje twardego błędu jako „przejściowego braku danych" i nie ponawia operacji. `send_gso` i `try_send_gso` przy długości segmentu równej 0 odrzucają wywołanie przez `InvalidSegSize` i zwracają bufor; jedno wywołanie `try_send_gso` obsługuje co najwyżej `BATCH_CAP` segmentów, dłuższe buforuje się kontynuacyjnie w oparciu o zwróconą liczbę bajtów.

## Struktura modułów

- `src/lib.rs`: deklaracje modułów i płaskie ponowne eksporty z korzenia crate'u.
- `src/error.rs`: warianty błędów `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` — oraz konwersja do `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` oraz dwa kontrakty własności partyjnej.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, strażnik zamykania oraz wszystkie ścieżki wysyłania i odbierania.
- `examples/udp_batch.rs`: kompletny pokaz wysyłania partii po 64 pakiety, partyjnego opróżniania oraz wysyłki segmentowanej.

## Przykłady użycia

Poniższy kompletny, uruchomialny przykład odpowiada plikowi `examples/udp_batch.rs`:

```rust
//! Moves a burst of datagrams through one batched system call and drains the
//! replies through the non-blocking path.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, net::Ipv4Addr, rc::Rc};

use hio_buf::{PooledBuf, SizeClass};
use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{DriverCfg, IoBufMut};
use hio_udp::{BATCH_CAP, UdpRecvBatch, UdpSendBatch, UdpSock};

/// Datagrams one burst moves.
const PKT_CNT: usize = BATCH_CAP;

/// Payload length of one datagram.
const PKT_LEN: usize = 64;

/// Segment payload size of the coalesced send.
const SEG_LEN: u16 = 256;

/// Bytes the coalesced send carries, spread over several segments.
const GSO_LEN: usize = SEG_LEN as usize * 4;

/// Rents one 2 KB pool block holding `len` bytes of `seq`.
fn payload_block(core: &NetCore<MockDriver>, seq: u8, len: usize) -> PooledBuf {
  let mut buf = core.pool().alloc_class(SizeClass::K2);
  for slot in &mut buf.as_uninit()[..len] {
    slot.write(seq);
  }
  // SAFETY: the loop above initialized exactly the first `len` bytes, which never
  // exceeds the block capacity.
  unsafe { buf.set_len(len) };
  buf
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Both sockets bind an ephemeral loopback port.
  let sender = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let receiver = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let peer = receiver.local_addr()?;

  exec.block_on(async move {
    // One batch queues one datagram per block rented from the core pool, and the
    // whole queue goes out in a single system call.
    let mut batch = UdpSendBatch::new();
    for seq in 0..PKT_CNT {
      batch.push(payload_block(&core, seq as u8, PKT_LEN), peer)?;
    }
    let (res, _batch) = sender.send_batch(batch).await;
    assert_eq!(res?, PKT_CNT);

    // The receiver drains the burst with one batched receive, then reads the
    // metadata of every datagram it published.
    let mut burst = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP);
    let cnt = receiver
      .try_recv_batch(&mut burst)
      .expect("a queued burst never waits")
      .expect("batched receive");
    assert_eq!(cnt, PKT_CNT);
    for idx in 0..cnt {
      let (payload, meta) = burst.pkt(idx).expect("published datagram");
      assert_eq!(payload.len(), meta.len);
      assert_eq!(meta.addr, sender.local_addr()?);
    }

    // A coalesced send splits one buffer into fixed segments, and the receiver
    // reports one metadata entry per datagram the kernel delivered.
    let payload = payload_block(&core, 0xA5, GSO_LEN);
    let (res, _buf) = sender.send_gso(payload, peer, SEG_LEN).await;
    assert_eq!(res?, GSO_LEN);
    let mut got = 0;
    while got < GSO_LEN {
      match receiver.try_recv_batch(&mut burst) {
        Some(Ok(seg_cnt)) => {
          for idx in 0..seg_cnt {
            let (part, _meta) = burst.pkt(idx).expect("published datagram");
            got += part.len();
          }
        }
        Some(Err(err)) => return Err(err.into()),
        None => break,
      }
    }
    assert_eq!(got, GSO_LEN);

    sender.close().await?;
    receiver.close().await?;
    println!("moved {PKT_CNT} datagrams in one batch and drained {got} segmented bytes");
    Ok::<_, Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## Kontekst projektowy

Przepustowość agregacji wielościeżkowej zależy od dwóch rzeczy: ile datagramów da się zabrać przy jednym wybudzeniu oraz ile da się zlecić przy jednym wywołaniu systemowym. Asynchroniczna wymiana pakiet po pakiecie podczas intensywnych burstów płaci koszt wybudzenia maszyny stanowej za każdy pakiet. Interfejs partyjny spakowuje 64 datagramy w jedno wywołanie systemowe; w połączeniu z sprzętową segmentacją (GSO na Linuxie, USO na Windowsie, `sendmsg_x` na macOS) i agregacją odbioru (GRO/URO/`recvmsg_x`) liczba bajtów przenoszonych na jedno wybudzenie rośnie wielokrotnie.

Kontenery partyjne są zaprojektowane pod stały limit. `BATCH_CAP` jest stałą w czasie kompilacji; tablice obu kontenerów nie przekraczają tego limitu, a skala burstu jest ograniczona w jednym miejscu. Partia wysyłki trzyma obciążenia i adresy docelowe w dwóch równoległych tablicach — adres pobiera się po indeksie, bez skoków między strukturami; partia odbioru przydziela każdemu slotowi wpis metadanych, zwracając naraz adres źródłowy, długość obciążenia, długość segmentu offload i bity ECN.

Sloty odbioru pochodzą bezpośrednio z 2-KB klas we wewnętrznej puli. MTU 1500 bajtów z nagłówkami protokołów mieści się dokładnie w jednym bloku; bloki puli są odzyskiwane między burstami, więc w stanie stacjonarnym odbiór nie generuje alokacji z heapu. Slot jest zerowany przy ładowaniu, dzięki czemu cała pojemność bloku to zainicjalizowane bajty — nienielinowy odbiór partyjny może przekazać surowy plik runtime'owi bez odczytu niezainicjalizowanej pamięci.

Nielinowany i asynchroniczny tryb współdzielą ten sam zestaw uchwytów; różnica leży wyłącznie w semantyce. Seria `try_` rygorystycznie przestrzega zasady, że `None` oznacza tylko `WouldBlock`/`EAGAIN` — reaktor spotykający rzeczywisty błąd nie zostaje wprowadzony w błąd i nie ponawia operacji; interfejs asynchroniczny nadal odpowiada za zawieszanie i wybudzanie. Wywołujący może najpierw opróżnić kolejkę, a potem czekać, sprowadzając liczbę wybudzeń do rzędu liczby burstów.

Uchwyty są liniowe. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` i `from_unbound` przekazują jedynego właściciela, a `close` oraz `into_connected` przejmują go przez wartość; destrukcja przez `sock_drop` zwalnia synchronicznie w wątku wywołania bez alokacji, a jawne `close().await` czeka na asynchroniczne zamknięcie sterownika i zwraca błąd — żadna z tych ścieżek nie powoduje wycieku deskryptorów.
