# hio_net

Wspólny fundament stosu sieciowego hio. Umieszcza w jednej warstwie elementy wspólne dla wszystkich backendów transportowych: bezalokacyjną analizę literałów adresowych, leniwie tworzone per-rdzeń puli buforów, konstruktory opcji gniazd oraz liniowe uchwyty gniazd, których jeszcze nie przejął żaden rdzeń.

Interfejs zaprojektowany jest wokół pętli zdarzeń pojedynczego rdzenia. `NetCore<D>` trzyma jeden sterownik i jedną pulę buforów; `Unbound<D>` oznacza skonfigurowane, ale niezarejestrowane gniazdo; `ToSockAddr` parsuje wyłącznie adresy numeryczne i nie wykonuje zapytań DNS.

## Wyniki testów wydajności

${ ./bench.md }

## Główne cechy

- Parsowanie adresów bez alokacji: `to_sock_addr` i `first_sock_addr` z `ToSockAddr` parsują tekst in-place do `SocketAddr` bez rozwiązywania nazw domen. `SingleAddrIter` przechowuje wynik w przydzielonej na stosie wartości `Option<SocketAddr>`; `size_hint`, `count` oraz `ExactSizeIterator::len` są wywodzone z tego jednego pola. Zaimplementowano dla: `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` oraz `&T`; nieprawidłowy tekst zwraca `NetError::InvalidAddr`, puste źródło zwraca `NetError::EmptyAddr`.
- Leniwa pula buforów: `NetBufPool<D>` używa dwóch `OnceCell` – oddzielnie dla puli zarządzanej przez sterownik i lokalnej puli arena. `NetBufPool::new` oraz `NetCore::new` tworzą jedynie puste sloty, nie alokując buforów; `driver_pool` prosi `NetDriver::buf_pool_new` dopiero przy pierwszym wywołaniu – porażka nie jest buforowana, a następne wywołanie ponawia próbę; `local_pool` tworzy pulę przez `BufPool::with_cfg` dopiero przy pierwszym wywołaniu. `alloc(size)` wybiera najmniejszy `SizeClass` pomieszczający `size`; `alloc_class(class)` pobiera bezpośrednio podaną klasę rozmiaru.
- Hak rekwizycji 1 Hz: jeśli lokalna pula zostanie utworzona, gdy już znajdujemy się w `hio_exec::CoreContext`, zostanie zarejestrowana jako `ReclaimHook` za pomocą `hio_exec::try_register_reclaim`; co-sekundowy tick rekwizycji wykonawcy wywołuje następnie `on_reclaim`, zwalniając wolne areny. `is_reclaim_registered` zgłasza wynik rejestracji; jeśli nie jesteśmy w kontekście, pula pozostaje nierejestrowana — można ją utworzyć przed pętlą startową. `trim_idle_rss(now_ns)` ręcznie wywołuje ten sam proces rekwizycji, gdy pula już istnieje; pula, która nie została utworzona, nie zostanie z tego powodu stworzona. Destruktor `NetBufPool` odrejestruje hak.
- Liniowe uchwyty gniazd: `Unbound<D>` opakowuje `NetDriver::UnboundSock` i jest przenoszony po wartości między wątkami; `adopt` konsumuje uchwyt i wywołuje `NetDriver::sock_adopt` na docelowym rdzeniu, dlatego ten sam deskryptor nie może zostać zarejestrowany dwukrotnie. `OwnedSock<D>` jest właścicielem zarejestrowanego uchwytu — przechowuje go w `ManuallyDrop` i synchronicznie zwalnia w destruktorze, natomiast `close` i `into_parts` przekazują uchwyt po wartości do wywołania zwrotnego ukończenia sterownika lub do innego opakowania. `SockOpt` jest kopiowalnym konstruktorem nad `SockCfg`, udostępniającym `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` oraz `with_v6_only`; z których dwie metody masowego konfigurowania bezpośrednio ponoszą implementację z `SockCfg`. `NetCore<D>` współdzieli sterownik i pulę za pomocą dwóch instancji `Rc`; `clone` jedynie zwiększa licznik odwołań.
- Ograniczona sprzężenie i brak synchronizacji międzywątkowej: crate zależy wyłącznie od `hio_trait`, `hio_buf` i `hio_exec` poza `thiserror`; nie zależy od `hio_sync`, `hio_dns` ani crate'ów protokołowych. `NetBufPool` utrzymuje `!Send + !Sync` za pomocą `PhantomData<*mut ()>`; `NetCore<D>` odziedzicza te same ograniczenia za pośrednictwem zawierającego `Rc<NetBufPool<D>>`. Między wątkami przenoszona jest wyłącznie własność `Unbound<D>`. Stan w puli jest organizowany przez `Rc`, `Cell` i `RefCell` — bez instrukcji atomowych i blokad.

## Układ plików

- `src/lib.rs`: deklaracje modułów, dokumentacja poziomu crate, globalne ograniczenia lint oraz ponowne eksporty na korzeniu crate.
- `src/error.rs`: warianty porażki `NetError`, alias `Result<T>` oraz konwersja do `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` oraz wszystkie implementacje źródeł adresów.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` oraz `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` i `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, ogólny `ReuniteError<R, W>` oraz dwa makra: `forward_half!` i `split_io!`; połówki pożyczkowe i własnościowe oraz implementacje traitów odczytu i zapisu dla TCP i UDS są przez nie współdzielone.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` i `DEFAULT_BACKLOG`, współdzielone przez listenery TCP i UDS. Pętla sekwencyjna kończy się wyłącznie przy niepowodzeniu przyjęcia połączenia; błąd handlera wpływa jedynie na jego własne połączenie; `serve_with` przekazuje każdy błąd handlera do wywołania zwrotnego.
- `examples/net_base.rs`: kompletna demonstracja parsowania adresów, leniwych pul buforów i niezarejestrowanych gniazd.

## Użycie i interfejs

Następujący w pełni uruchamialny przykład odpowiada `examples/net_base.rs`:

```rust
//! Bezalokacyjna analiza adresu gniazda, pożyczanie buforów z leniwie tworzonych puli oraz przejęcie liniowego nieprzypisanego gniazda na pojedynczym rdzeniu.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Analiza źródeł tekstowych i wartościowych bez odwołań do stogu.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Bezalokacyjna analiza literałów tekstowych: brak zapytań DNS i brak tworzenia pośrednich łańcuchów. IPv4 i IPv6
  // współdzielą ten sam punkt wejścia.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Wartość adresu wraz z portem istnieje już w pamięci; źródło krotkowe jedynie opakowuje ją w `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Przy pierwszym użyciu tworzy dwie pula i przejmuje nieprzypisane gniazdo.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` opakowuje nie zainicjalizowaną pulę: żadna z dwóch pul zapasowych jeszcze nie istnieje, więc konstrukcja jądra
  // nie przydziela żadnego magazynu buforów.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Pula arena jest tworzona dopiero przy pierwszej pożyczce lokalnej. Ponieważ znajdujemy się w kontekście jądra, pula zarejestruje
  // swój hak rekwizycji 1 Hz.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` wybiera najmniejszą klasę rozmiaru pomieszczającą żądany rozmiar.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Pula odbiorcza zarządzana przez sterownik jest tworzona przez backend przy pierwszej pożyczce, a następnie buforowana; niepowodzenie tworzenia nie jest buforowane.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Opcje to kopiowalny konstruktor opakowujący kontraktowy `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` to uchwyt liniowy: przejęcie go konsumuje i rejestruje na bieżącym rdzeniu, dlatego ten sam deskryptor nie może być
  // przejęty drugi raz.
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

## Kontekst projektowy

Standardowy `ToSocketAddrs` przekazuje tekst do rozwiązania nazw domen, co może wymagać alokacji i blokowania, oraz wiąże analizę wartości liczbowych i nazw w jednej ścieżce. `hio_net` obsługuje wyłącznie adresy liczbowe: tekst jest bezalokacyjnie przekazywany do `SocketAddr::parse`, a łańcuchy nazw domen zostawia górnowarstwowej `hio_dns`. `ToSockAddr` za pomocą traitu ujednolica źródła: tekst, `SocketAddr`, krotki (adres, port), tablice i inne — kod protokołowy nie musi rozróżniać, jaki typ przekazał wywołujący; `SingleAddrIter` pozwala zwrócić pojedynczy wynik w formie iteratora bez pudełkowania ani alokacji `Vec`.

Wybór puli buforów zależy od tego, czy połączenie faktycznie korzysta z zarządzanego odbierania. Programy pracujące wyłącznie na zwykłych gniazdach nie potrzebują puli sterownika; programy wykonujące tylko niewielkie ilości parsowania protokołu nie potrzebują dużych aren. Dwa `OnceCell` zwlekają z tworzeniem do pierwszego wypożyczenia; samo `NetBufPool::new` nie generuje alokacji na stercie, a `NetCore::new` alokuje jedynie jedno `Rc` dla wspólnego deskryptora. Porażka `driver_pool` nie jest zapisywana do slotu, co zapobiega trwałemu zablokowaniu puli przez jednorazowy błąd przejściowy. Pula sterownika jest alokowana przez backend w stałej liczbie bloków, a pula lokalna mapuje areny według klas rozmiaru – obie służą innym celom, więc nie wyzwalają się wzajemnie.

Areny rosną w trakcie piku ruchu; po zakończeniu piku wolne bloki nadal zajmują zmappowane strony. Każdy rdzeń ma już tick odzyskiwania wykonawcy, więc pula musi jedynie zarejestrować się jako `ReclaimHook` – nie potrzebuje własnego timera ani wątku w tle. Rozdzielczość sekundy jest wystarczająca, by odzyskać wolną pamięć, nie czyniąc samego odzyskiwania obciążeniem. Odzyskowanie jest przypięte do wykonawcy, nie do puli: determinowanie stanu wolnego ma znormalizowane źródło zegara, a sama pula nie musi przechowywać timera ani zakładać, że znajduje się wewnątrz działającej pętli.

Deskryptor gniazda może zostać zarejestrowany tylko raz. `Unbound` zakoduje to ograniczenie w systemie typów przez konsumentowy `adopt`: deskryptor jest przekazywany by value, a po przejęciu oryginał przestaje istnieć. Stan puli należy do pojedynczego rdzenia; `!Send + !Sync` na `NetBufPool` czyni współdzielenie między wątkami błędem kompilacji. Między rdzeniami przenoszony jest wyłącznie `Unbound`, a jego podstawowy deskryptor jest `Send`. Dzięki temu nie są potrzebne atomowe liczniki ani blokada – poprawność gwarantuje własność, a nie prymitywy synchronizacji.

## Szczegóły testów wydajności

${ ./bench/detail.md }
