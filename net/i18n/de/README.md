# hio_net

Das gemeinsame Fundament des hio-Netzwerkstapels. Es fasst die von allen Transport-Backends geteilten Komponenten auf einer Ebene zusammen: In-Place-Parsing von Adressliterals, pro Kern lazy initialisierte Pufferpools, ein Socket-Options-Builder sowie lineare Socket-Handles, die noch von keinem Kern übernommen wurden.

Die Schnittstellen sind für Ereignisschleifen mit jeweils einem Kern ausgelegt. `NetCore<D>` hält einen Treiber und einen Pufferpool, `Unbound<D>` steht für einen konfigurierten, aber noch nicht registrierten Socket, und `ToSockAddr` analysiert ausschließlich numerische Adressen, ohne DNS-Abfragen durchzuführen.

## Leistungsbewertung

${ ./bench.md }

## Kernmerkmale

- Adressanalyse ohne Allokationen: `to_sock_addr` und `first_sock_addr` von `ToSockAddr` wandeln Text direkt in einen `SocketAddr` um, ohne Namensauflösung. `SingleAddrIter` speichert das Ergebnis in einem `Option<SocketAddr>` auf dem Stack; `size_hint`, `count` und `ExactSizeIterator::len` werden sämtlich aus diesem einen Feld abgeleitet. Implementiert für `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` und `&T`; ungültiger Text führt zu `NetError::InvalidAddr`, eine leere Quelle zu `NetError::EmptyAddr`.
- Träge Pufferpools: `NetBufPool<D>` verwendet zwei `OnceCell`, um den treiberverwalteten Pool und den lokalen Arena-Pool getrennt zu speichern. `NetBufPool::new` und `NetCore::new` legen lediglich leere Speicherplätze an und allozieren keine Puffer; erst der erste Aufruf von `driver_pool` fordert den Pool über `NetDriver::buf_pool_new` an. Ein Fehlschlag wird nicht zwischengespeichert, sodass der nächste Aufruf es erneut versucht. `local_pool` erstellt den Pool erst beim ersten Aufruf mit `BufPool::with_cfg`. `alloc(size)` wählt die kleinste `SizeClass`, die `size` aufnehmen kann; `alloc_class(class)` verwendet direkt die angegebene Größenklasse.
- 1-Hz-Reclaim-Hook: Wird der lokale Pool erstellt, während bereits in einem `hio_exec::CoreContext` befunden wird, so wird er über `hio_exec::try_register_reclaim` als `ReclaimHook` registriert. Der Reclaim-Tick des Executors pro Sekunde ruft anschließend `on_reclaim` auf, um inaktive Arenas freizugeben. `is_reclaim_registered` meldet das Ergebnis der Registrierung; außerhalb des Kontexts bleibt der Pool unregistriert, sodass er vor dem Startloop erzeugt werden kann. `trim_idle_rss(now_ns)` löst denselben Reclaim-Ablauf manuell aus, sofern der Pool bereits existiert; ein nicht erstellter Pool wird dadurch nicht erzeugt. Bei der Destruktion von `NetBufPool` wird der Hook abgemeldet.
- Lineare Socket-Handles: `Unbound<D>` kapselt `NetDriver::UnboundSock` und wird per Value zwischen Threads bewegt. `adopt` konsumiert den Handle und ruft auf dem Zielkern `NetDriver::sock_adopt` auf; derselbe Descriptor kann daher nicht zweimal registriert werden. `OwnedSock<D>` ist der Eigentümer eines registrierten Handles, der den Handle in einem `ManuallyDrop` hält und bei der Destruktion synchron freigibt; `close` und `into_parts` übergeben den Handle per Value an die Abschluss-Callback des Drivers oder an eine andere Kapselung. `SockOpt` ist ein kopierbarer Builder für `SockCfg` und bietet `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` sowie `with_v6_only`; zwei der Batch-Set-Methoden wiederverwenden die Implementierung von `SockCfg` direkt. `NetCore<D>` teilt Driver und Pool über zwei `Rc`-Instanzen, `clone` erhöht lediglich die Referenzzählung.
- Geringe Kopplung und keine Thread-Synchronisation: Das Crate hängt außer von `thiserror` nur von `hio_trait`, `hio_buf` und `hio_exec` ab – nicht von `hio_sync`, `hio_dns` oder Protokoll-Crates. `NetBufPool` bleibt über `PhantomData<*mut ()>` als `!Send + !Sync`; `NetCore<D>` erbt dieselbe Einschränkung über den enthaltenen `Rc<NetBufPool<D>>`. Zwischen Threads wird ausschließlich die Ownership von `Unbound<D>` bewegt. Der Poolinterne Zustand wird über `Rc`, `Cell` und `RefCell` organisiert – ohne atomare Instruktionen und Locks.

## Dateiaufbau

- `src/lib.rs`: Moduldeklarationen, Dokumentation auf Crate-Ebene, globale Lint-Vorgaben und Re-Exports im Crate-Stamm.
- `src/error.rs`: Fehlervarianten von `NetError`, der Alias `Result<T>` und die Umwandlung in `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` und sämtliche Implementierungen für Adressquellen.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` und `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` und `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, der generische `ReuniteError<R, W>` sowie die Makros `forward_half!` und `split_io!`; die Borrow-/Ownership-Hälften und Read-/Write-Trait-Implementierungen für TCP und UDS werden über sie wiederverwendet.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` und `DEFAULT_BACKLOG`, gemeinsam für TCP- und UDS-Listener. Die serielle Schleife bricht nur bei einem Accept-Fehler ab, ein Handler-Fehler betrifft ausschließlich die eigene Verbindung. `serve_with` übergibt jeden Handler-Fehler an die Callback.
- `examples/net_base.rs`: Vollständige Demonstration der Adressanalyse, trägen Pufferpools und ungebundenen Sockets.

## Verwendung und Schnittstelle

Das folgende vollständige, ausführbare Beispiel entspricht `examples/net_base.rs`:

```rust
//! Socket-Adressen in Place parsen, Puffer aus dem lazy initialisierten Pool leihen und einen linearen, ungebundenen Socket auf einem einzelnen Kern übernehmen.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Text- und Wertquellen parsen, ohne den Heap anzurühren.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // In-Place-Parsing von Textliterals: Keine DNS-Abfrage, keine Zwischenstrings. IPv4 und IPv6
  // Literals teilen sich denselben Einpunkt.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Adresswert plus Port existieren bereits im Speicher; eine Tuple-Quelle kapselt sie lediglich in `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Erzeugt bei Erstverwendung zwei Pools und übernimmt einen ungebundenen Socket.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` kapselt einen uninitialisierten Pool: Beide Fallback-Pools existieren noch nicht, daher alloziiert die Konstruktion des Kernels
  // keinen Puffer-Speicher.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Der Arena-Pool wird erst bei der ersten lokalen Ausleihe erstellt. Da sich der Code zu diesem Zeitpunkt bereits im Kernel-Kontext befindet, registriert der Pool zusätzlich
  // seinen 1-Hz-Reclaim-Hook.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` wählt die kleinste Size-Klasse, die die angeforderte Größe aufnehmen kann.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Der von der Driver verwaltete Receive-Pool wird vom Backend bei der ersten Ausleihe erstellt und danach gecacht; ein Fehlschlag der Erstellung wird nicht gecacht.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Optionen sind ein kopierbarer Builder, der den vertragsgemäßen `SockCfg` kapselt.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` ist ein linearer Handle: Die Übernahme konsumiert ihn und registriert ihn auf dem aktuellen Kern, daher kann derselbe Descriptor nicht
  // zweimal übernommen werden.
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

## Hintergrund des Designs

Die `ToSocketAddrs` der Standardbibliothek übergibt Text an die Domain-Namensauflösung, kann allozieren und blockieren und koppelt dabei numerische an Namensauflösung auf demselben Pfad. `hio_net` übernimmt ausschließlich numerische Adressen: Text wird in Place an `SocketAddr::parse` übergeben, Domain-Strings bleiben der oberen Ebene in `hio_dns` vorbehalten. `ToSockAddr` vereinheitlicht per Trait Quellen wie Text, `SocketAddr`, Adress-Port-Tuples und Arrays; Protokollcode muss nicht unterscheiden, welche Art der Aufrufer übergeben hat. `SingleAddrIter` ermöglicht es, ein einzelnes Ergebnis ebenfalls als Iterator zurückzugeben, ohne Boxing oder eine `Vec`-Allozierung.

Die Wahl des Pufferpools hängt davon ab, ob Verbindungen tatsächlich verwalteten Empfang nutzen. Programme, die lediglich über gewöhnliche Sockets senden und empfangen, benötigen keinen Treiberpool; Programme mit nur geringem Protokoll-Parsing benötigen auch keine großen Arenas. Zwei `OnceCell` verschieben die Erstellung bis zur ersten Entleihung. `NetBufPool::new` verursacht selbst keine Heap-Allokationen, und `NetCore::new` alloziert lediglich ein `Rc` für das gemeinsam genutzte Handle. Ein Fehlschlag von `driver_pool` wird nicht in den Speicherplatz geschrieben, damit ein vorübergehender Fehler den Pool nicht dauerhaft unbrauchbar macht. Der Treiberpool wird vom Backend mit einer festen Anzahl von Blöcken alloziert, während der lokale Pool Arenas nach Größenklassen abbildet. Da sie unterschiedlichen Zwecken dienen, führt die Verwendung des einen nicht zur Erstellung des anderen.

Arenas wachsen bei Lastspitzen; nach deren Ende belegen freie Blöcke weiterhin eingeblendete Seiten. Da jeder Kern bereits über den Rückgewinnungs-Tick des Executors verfügt, muss sich der Pool lediglich als `ReclaimHook` registrieren und benötigt weder einen eigenen Timer noch einen Hintergrundthread. Eine Granularität von einer Sekunde reicht aus, um freien Speicher zurückzugewinnen, ohne dass die Rückgewinnung selbst zur Belastung wird. Die Rückgewinnung ist an den Executor statt an den Pool gebunden: Die Erkennung von Leerlauf greift auf eine einheitliche Zeitquelle zu, und der Pool selbst muss weder einen Timer besitzen noch annehmen, dass er sich in einer laufenden Schleife befindet.

Ein Socket-Deskriptor darf nur einmal registriert werden. `Unbound` verankert diese Einschränkung mit dem konsumierenden `adopt` im Typsystem: Das Handle wird als Wert übergeben und existiert nach der Übernahme nicht mehr. Der Poolzustand gehört zu einem einzelnen Kern; `!Send + !Sync` bei `NetBufPool` macht die gemeinsame Nutzung über Thread-Grenzen hinweg zu einem Kompilierfehler. Zwischen Kernen wird ausschließlich `Unbound` verschoben, dessen rohes Handle `Send` ist. So sind weder atomare Zähler noch Sperren erforderlich; die Korrektheit wird durch Ownership statt durch Synchronisationsprimitive gewährleistet.

## Details der Leistungsbewertung

${ ./bench/detail.md }
