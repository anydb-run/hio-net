# hio_net

La base comune dello stack di rete hio. Raggruppa in un unico livello le parti condivise dai vari backend di trasporto: parsing in-place dei literal di indirizzo, pool di buffer istanziati pigramente per core, builder per le opzioni socket e handle di socket lineari non ancora adottati da alcun core.

L'interfaccia è progettata attorno a un event loop a singolo core. `NetCore<D>` detiene un driver e un pool di buffer, `Unbound<D>` rappresenta un socket configurato ma non ancora registrato, e `ToSockAddr` analizza solo indirizzi numerici, senza ricerche di nomi di dominio.

## Benchmark delle prestazioni

${ ./bench.md }

## Caratteristiche principali

- Analisi di indirizzi a zero allocazioni: `to_sock_addr` e `first_sock_addr` di `ToSockAddr` analizzano il testo in loco come `SocketAddr`, senza risoluzione dei nomi di dominio. `SingleAddrIter` conserva il risultato in un `Option<SocketAddr>` sulla pila; `size_hint`, `count` e `ExactSizeIterator::len` sono tutti derivati da questo unico campo. Sono implementati per `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` e `&T`; testo non valido restituisce `NetError::InvalidAddr`, origine vuota restituisce `NetError::EmptyAddr`.
- Pool di buffer pigri: `NetBufPool<D>` usa due `OnceCell` per conservare rispettivamente il pool gestito dal driver e il pool arena locale. `NetBufPool::new` e `NetCore::new` creano solo slot vuoti, senza allocare buffer; `driver_pool` alla prima chiamata chiede a `NetDriver::buf_pool_new`, e in caso di fallimento non fa caching: alla chiamata successiva riprova. `local_pool` alla prima chiamata crea il pool con `BufPool::with_cfg`. `alloc(size)` seleziona la `SizeClass` più piccola in grado di contenere `size`; `alloc_class(class)` prende direttamente la classe di dimensioni specificata.
- Hook di reclaim a 1 Hz: se al momento della creazione il pool locale è già all'interno di `hio_exec::CoreContext`, viene registrato come `ReclaimHook` tramite `hio_exec::try_register_reclaim`; il tick periodico dell'esecutore chiama quindi `on_reclaim` per rilasciare le arena inattive. `is_reclaim_registered` riporta l'esito della registrazione; se non si è all'interno del contesto, il pool resta non registrato e può essere creato prima del loop di avvio. `trim_idle_rss(now_ns)` innesca manualmente lo stesso flusso di reclaim solo se il pool esiste già; un pool non creato non viene istanziato a causa di questa chiamata; `NetBufPool` deregistra l'hook in fase di distruzione.
- Handle di socket lineari: `Unbound<D>` incapsula `NetDriver::UnboundSock` e viene spostato per valore tra thread; `adopt` consuma l'handle e chiama `NetDriver::sock_adopt` sul core di destinazione, impedendo così che lo stesso descrittore venga registrato due volte. `OwnedSock<D>` è il proprietario di un handle registrato: conserva l'handle in un `ManuallyDrop` e lo rilascia in modo sincrono in fase di distruzione; `close` e `into_parts` passano l'handle per valore al callback di completamento del driver o a un altro wrapper. `SockOpt` è un builder replicabile per `SockCfg`, con `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` e `with_v6_only`; due dei metodi di impostazione in batch riusano direttamente l'implementazione di `SockCfg`. `NetCore<D>` condivide driver e pool tramite due `Rc`; `clone` incrementa solo il conteggio di riferimento.
- Accoppiamento debole e assenza di sincronizzazione tra thread: la crate dipende, oltre a `thiserror`, solo da `hio_trait`, `hio_buf` e `hio_exec`; non dipende da `hio_sync`, `hio_dns` né dalle crate di protocollo. `NetBufPool` usa `PhantomData<*mut ()>` per mantenere `!Send + !Sync`; `NetCore<D>` eredita la stessa restrizione tramite il proprio `Rc<NetBufPool<D>>`; tra thread si sposta solo la proprietà di `Unbound<D>`. Lo stato interno al pool è gestito con `Rc`, `Cell` e `RefCell`, senza istruzioni atomiche né lock.

## Layout dei file

- `src/lib.rs`: dichiarazioni dei moduli, documentazione a livello di crate, vincoli lint globali e re-export dalla radice della crate.
- `src/error.rs`: rami di errore di `NetError`, alias `Result<T>` e conversione in `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` e tutte le implementazioni di origine degli indirizzi.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` e `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` e `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, il generico `ReuniteError<R, W>`, nonché le macro `forward_half!` e `split_io!`; le implementazioni dei trait per lettura/scrittura e le metà borrow/ownership per TCP e UDS le riusano.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` e `DEFAULT_BACKLOG`, condivisi dagli ascoltatori TCP e UDS. Il loop seriale termina solo in caso di fallimento dell'accept; un fallimento del handler interessa soltanto la propria connessione; `serve_with` passa ogni fallimento del handler al callback.
- `examples/net_base.rs`: dimostrazione completa di analisi di indirizzi, pool di buffer pigri e socket non vincolati.

## Uso e interfaccia

Il seguente esempio completo ed eseguibile corrisponde a `examples/net_base.rs`:

```rust
//! Parsed in-place degli indirizzi socket, buffer di pool istanziati pigramente per valore e adozione di socket lineari non ancora vincolati su un singolo core.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Parsa di fonti testuali e di valore, senza toccare l'heap.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Parsed in-place dei literal testuali: nessuna query DNS e nessuna stringa intermedia. IPv4 e IPv6
  // literal condividono la stessa entry point.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Indirizzi e porta esistono già in memoria; la fonte tuple li incapsula solo in `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Alla prima istanza crea due pool e adotta un socket non ancora vincolato.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` incapsula un pool non inizializzato: entrambi i pool di fallback non esistono ancora, quindi la costruzione del core
  // non alloca alcun storage per buffer.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Solo il primo borrow locale crea il pool arena. Essendo già all'interno del contesto del core, il pool registra inoltre
  // il proprio hook di reclaim a 1 Hz.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` seleziona la classe di dimensione minima in grado di contenere la dimensione richiesta.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Il pool di ricezione in custodia al driver viene creato dal backend al primo borrow e successivamente messo in cache; l'esito di un fallimento di creazione non viene messo in cache.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Le opzioni sono un builder replicabile che incapsula `SockCfg` del contratto.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` è un handle lineare: l'adozione lo consuma e lo registra sul core corrente, pertanto lo stesso descrittore non può
  // essere adottato due volte.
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

## Contesto progettuale

`ToSocketAddrs` della stdlib passa il testo alla risoluzione del nome a dominio, con possibile allocazione e blocco, e vincola il parsing numerico e quello per nome allo stesso percorso. `hio_net` si occupa solo degli indirizzi numerici: il testo viene passato in-place a `SocketAddr::parse`, mentre le stringa di dominio sono delegate a `hio_dns` a livello superiore. `ToSockAddr` unifica tramite trait le fonti testuali, `SocketAddr`, tuple indirizzo+porta e array; il codice di protocollo non deve distinguere quale fonte abbia fornito il chiamante. `SingleAddrIter` consente di restituire un singolo risultato come iteratore, senza boxing né allocazione di `Vec`.

La scelta del pool di buffer dipende da se le connessioni utilizzano realmente la ricezione gestita. Un programma che invia e riceve solo tramite socket ordinarie non ha bisogno del pool del driver; un programma che esegue solo poche analisi di protocollo non ha bisogno di grandi arena. I due `OnceCell` rinviano il momento di creazione al primo utilizzo; `NetBufPool::new` di per sé non genera allocazioni in heap, e `NetCore::new` alloca un `Rc` solo per l'handle condiviso. Il risultato di fallimento di `driver_pool` non viene scritto nello slot, per evitare che un errore transitorio renda il pool permanentemente inaccessibile. Il pool del driver è allocato dal backend con un numero fisso di blocchi, il pool locale mappa arena per classe di dimensioni; avendo scopi diversi, non si attivano a vicenda.

Le arena si espandono durante i picchi di traffico e, dopo la fine del picco, i blocchi liberi continuano a occupare pagine mappate. Ogni core ha già il tick di reclaim dell'esecutore; il pool deve solo registrarsi come `ReclaimHook`, senza portare un timer o un thread di background. Una granularità di un secondo è sufficiente a reclamare memoria libera senza che il reclaim stesso diventi un carico. Il reclaim è agganciato all'esecutore, non al pool: la valutazione della libertà ha una fonte orologio unica, il pool non deve detenerne uno proprio né assumere di trovarsi in un loop in esecuzione.

Un descrittore di socket può essere registrato solo una volta; `Unbound` usa `adopt` consumativo per codificare questo vincolo nel sistema di tipi: l'handle viene passato per valore e, dopo la presa in carico, il valore originale non esiste più. Lo stato del pool appartiene a un singolo core; `!Send + !Sync` di `NetBufPool` trasforma la condivisione tra thread in un errore di compilazione. Tra core si sposta solo `Unbound`, il cui handle grezzo è `Send`. In questo modo non servono contatori atomici né lock: la correttezza è garantita dalla proprietà e non da primitive di sincronizzazione.

## Dettaglio dei benchmark

${ ./bench/detail.md }
