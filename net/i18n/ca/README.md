# hio_net

Fonament comú del moc de xarxes hio. Col·loca en la mateixa capa la part compartida pels diferents backends de transport: resolució in situ de literals d'adreça, piscines de búfers creades sota demanda per nucli, constructors d'opcions de socket i manipuladors lineals de socket no assumits encara per cap nucli.

La interfície està dissenyada al voltant d'un bucle d'esdeveniments de nucli únic. `NetCore<D>` manté un driver i un pool de memòria bufer; `Unbound<D>` representa un socket configurat però no registrat; `ToSockAddr` només analitza adreces numèriques, sense consultes de domini.

## Avaluació de rendiment

${ ./bench.md }

## Característiques principals

- Anàlisi d'adreces sense allocations: `to_sock_addr` i `first_sock_addr` de `ToSockAddr` analitzen el text in situ com a `SocketAddr`, sense resolució de noms de domini. `SingleAddrIter` emmagatzema el resultat en un `Option<SocketAddr>` a la pila; `size_hint`, `count` i `ExactSizeIterator::len` es deriven d'aquest sol camp. S'implementa per a `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` i `&T`; un text no vàlid retorna `NetError::InvalidAddr` i una font buida retorna `NetError::EmptyAddr`.
- Pool de memòria bufer pereu: `NetBufPool<D>` utilitza dos `OnceCell` per emmagatzemar respectivament el pool administrat pel driver i el pool local d'arena. `NetBufPool::new` i `NetCore::new` només creen llocs buits sense assignar memòria bufer; `driver_pool` només sol·licita a `NetDriver::buf_pool_new` en la primera cridada, un error no es memoritza i la cridada següent torna a intentar-ho; `local_pool` només crea el pool amb `BufPool::with_cfg` en la primera cridada. `alloc(size)` tria el `SizeClass` mínim que pot contenir `size`; `alloc_class(class)` agafa directament la classe de mida indicada.
- Ganxo de recollida de 1 Hz: si la piscina local ja s'ha entrat a `hio_exec::CoreContext` en el moment de la creació, es registra com a `ReclaimHook` mitjançant `hio_exec::try_register_reclaim`, i el tic de recollida segon a segon de l'executor crida posteriorment `on_reclaim` per alliberar les àrenes inactives. `is_reclaim_registered` informa del resultat del registre; quan no s'ha entrat al context, la piscina roman no registrada, i es pot crear la piscina abans del bucle d'inici. `trim_idle_rss(now_ns)` dispara manualment el mateix flux de recollida quan la piscina ja existeix; una piscina no creada no serà creada a conseqüència d'això; `NetBufPool` desregistra el ganxo en destruir-se.
- Manipuladors lineals de socket: `Unbound<D>` encapsula `NetDriver::UnboundSock` i es mou per valor entre fils; `adopt` consumeix el manipulador i crida `NetDriver::sock_adopt` al nucli objectiu, de manera que el mateix descriptor no es pot registrar dues vegades. `OwnedSock<D>` és el propietari d'un manipulador registrat, conserva el manipulador en un `ManuallyDrop`, el allibera de forma síncrona en destruir-se, mentre que `close` i `into_parts` cedeixen el manipulador per valor al callback de completament del controlador o a un altre encapsulament. `SockOpt` és un constructor còpia de `SockCfg`, que proporciona `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` i `with_v6_only`; dos dels mètodes de configuració per lots reutilitzen directament la implementació de `SockCfg`. `NetCore<D>` comparteix el controlador i la piscina mitjançant dos `Rc`, i `clone` només incrementa el comptador de referències.
- Baix acoblament i sense sincronització entre fils: el crate depèn només de `hio_trait`, `hio_buf` i `hio_exec`, a part de `thiserror`, no de `hio_sync`, `hio_dns` ni cap crate de protocol. `NetBufPool` utilitza `PhantomData<*mut ()>` per mantenir-se `!Send + !Sync`, i `NetCore<D>` hereta la mateixa restricció a través del `Rc<NetBufPool<D>>` que conté; entre fils només es transfeïx la propietat de `Unbound<D>`. L'estat de la piscina està organitzat amb `Rc`, `Cell` i `RefCell`, sense instruccions atòmiques ni bloquejos.

## Disposició dels fitxers

- `src/lib.rs`: declaracions de mòduls, documentació a nivell de crate, restriccions globals de lint i reexportacions des de l'arrel de la crate.
- `src/error.rs`: branques d'error de `NetError`, àlies de `Result<T>` i conversió a `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` i totes les implementacions de fonts d'adreça.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` i `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` i `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, el genèric `ReuniteError<R, W>`, i els dos macros `forward_half!` i `split_io!`; les meitats de prèstec i propietat per a TCP i UDS, així com les implementacions de les traits de lectura/escriptura, les reutilitzen.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` i `DEFAULT_BACKLOG`, compartits pels receptors TCP i UDS. El bucle serial només finalitza quan falla l'acceptació; el falliment del gestor només afecta la seva pròpia connexió; `serve_with` passa cada fallada del gestor al callback.
- `examples/net_base.rs`: demostració completa de l'anàlisi d'adreces, del pool de memòria bufer pereu i dels sockets no lligats.

## Ús i interfície

L'exemple següent, completament executable, correspon a `examples/net_base.rs`:

```rust
//! Resolució in situ d'adreces de socket, préstec de búfers de la piscina creada sota demanda, i presa de possessió d'un socket lineal no lligat en un sol nucli.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Resolució d'origens de text i valor, sense tocar la pila.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Resolució in situ de literals de text: sense consultes DNS ni cadenes intermèdies. IPv4 i IPv6
  // literals comparteixen la mateixa entrada.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // El valor de l'adreça amb el port ja existeix a la memòria; l'origen de tuples només l'encapsula en `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Crea dues piscines al primer ús i assumeix un socket no lligat.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` encapsula una piscina no inicialitzada: cap de les dues piscines de reserva
  // encara no existeix, de manera que la construcció del nucli no assigna cap emmagatzematge de búfers.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // El primer préstec local crea la piscina d'àrenes. Com que en aquest moment ja s'ha entrat
  // al context del nucli, la piscina també registra el seu ganxo de recollida de 1 Hz.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` tria la classe de mida mínima que pot contenir la mida sol·licitada.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // La piscina de rebuda gestionada pel controlador és creada pel backend al primer préstec i després s'emmagatzema en memòria cau; el resultat d'un falliment de creació no es memoritza.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Les opcions són un constructor còpia, que encapsula el `SockCfg` del contracte.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` és un manipulador lineal: la presa de possessió el consumeix i el registra al nucli actual, per la qual cosa
  // el mateix descriptor no es pot assumir dues vegades.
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

## Contexte de disseny

El `ToSocketAddrs` de la biblioteca estàndard passa el text a la resolució de noms de domini, pot assignar, pot bloquejar, i lliga l'anàlisi numèrica amb la resolució de noms en el mateix camí. `hio_net` només gestiona adreces numèriques: el text es passa in situ a `SocketAddr::parse`, i les cadenes de nom de domini queden a càrrec de `hio_dns` a la capa superior. `ToSockAddr` utilitza una trait per unificar textos, `SocketAddr`, tuples d'adreça i port, matrius i altres orígens, de manera que el codi de protocol no ha de distingir quin tipus de font ha donat el crident; `SingleAddrIter` permet que un sol resultat també es pugui retornar en forma d'iterator, sense necessitat d'empaquetar-lo en caixa ni d'assignar un `Vec`.

La elecció del pool de memòria bufer depèn de si la connexió realment utilitza recepció administrada. Un programa que només emet i rep per sockets normals no necessita el pool del driver, i un programa que fa poca anàlisi de protocol tampoc necessita blocs d'arena grans. Dos `OnceCell` aplacen el moment de creació fins al primer préstec; `NetBufPool::new` no genera cap assignació a la pila, i `NetCore::new` només assigna un `Rc` pel manto compartit; el resultat d'un error de `driver_pool` no s'escriu al lloc, per evitar que un error transitori faci que el pool sigui permanentment no disponible. El pool del driver s'assigna pel backend en blocs fixos, i el pool local mapea arenas per classe de mida; tenen usos diferents, per tant no es desencadenen mutuament.

L'arena s'expandeix en picos de trànsit, i quan el pic acaba els blocs inactius continuen ocupant pàgines mapejades. Cada nucli ja té el tick de recuperació de l'executor, i el pool només necessita registrar-se com a `ReclaimHook`, sense haver de portar un temporitzador ni un fil en segon pla; una granularitat d'un segon és prou per recuperar memòria inactiva sense que la pròpia recuperació sigui una càrrega. La recuperació penja de l'executor i no del pool: la detecció d'inactivitat té una font de rellotge unificada, el pool no necessita mantenir un temporitzador ni suposar que està dins d'un bucle en execució.

Un descripteur de socket només es pot registrar una vegada; `Unbound` incorpora aquesta restricció al sistema de tipus mitjançant `adopt` de consum: el manto es passa per valor i, un cop adoptat, el valor original ja no existeix. L'estat del pool pertany a un sol nucli; `!Send + !Sync` de `NetBufPool` converteix el compartir entre fils en un error de compilació; entre nuclis només es mou `Unbound`, i el manto original que conté és `Send`. Així no calen comptadors atòmics ni locks; la correcció està garantida per la titularitat, no per primitives de sincronització.

## Detall de l'avaluació de rendiment

${ ./bench/detail.md }
