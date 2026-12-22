# hio_net

A base común da pila de rede hio. Colóca na mesma capa as partes que os distintos backends de transporte comparten: análise in situ de literais de enderezo, pools de búferes creados de forma perezosa por núcleo, construtor de opcións de socket e manexes lineais de socket aínda non asumidos por ningún núcleo.

A interfase está deseñada arredor dun bucle de eventos de un único núcleo. `NetCore<D>` mantén un driver e un pool de búfers, `Unbound<D>` representa un soquete configurado pero non rexistrado e `ToSockAddr` só analiza enderezos numéricos, sen realizar consultas de nomes de dominio.

## Avaliación de rendemento

${ ./bench.md }

## Características principais

- Análise de enderezos sen asignación: `to_sock_addr` e `first_sock_addr` de `ToSockAddr` analizan o texto in situ para producir `SocketAddr`, sen resolución de nomes de dominio. `SingleAddrIter` garde o resultado nun `Option<SocketAddr>` na pila; `size_hint`, `count` e `ExactSizeIterator::len` dedúcense todos dun único campo. Implementado para `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` e `&T`; texto illícito devolve `NetError::InvalidAddr` e orixe baleira devolve `NetError::EmptyAddr`.
- Pool de búfers con perezosidade: `NetBufPool<D>` emprega dous `OnceCell` para gardar por separado o pool xestionado polo driver e o pool local de arena. `NetBufPool::new` e `NetCore::new` só crean slots baleiros, sen asignar búfers; `driver_pool` só pide a `NetDriver::buf_pool_new` na primeira chamada, sen cachear o fallo, tentando de novo na chamada seguinte; `local_pool` só crea o pool con `BufPool::with_cfg` na primeira chamada. `alloc(size)` escolle a menor `SizeClass` que quepa `size` e `alloc_class(class)` toma directamente a clase de tamaño indicada.
- Gancho de recuperación a 1 Hz: se ao crearse o pool local xa se atopaba dentro dun `hio_exec::CoreContext`, rexístrase como `ReclaimHook` mediante `hio_exec::try_register_reclaim`; o tick de recuperación de cada segundo do executor chama entón a `on_reclaim` para liberar as arenas ociosas. `is_reclaim_registered` informa do resultado do rexistro; cando non se entrou no contexto, o pool queda sen rexistrar, de modo que se pode crear o pool antes do bucle de arranque. `trim_idle_rss(now_ns)` activa manualmente o mesmo fluxo de recuperación cando o pool xa existe; un pool non creado non se creará por iso; ao descompoñer `NetBufPool` desrexístrase o gancho.
- Manexes lineais de socket: `Unbound<D>` envexe `NetDriver::UnboundSock` e móvese por valor entre fíos; `adopt` consoe o manexo e chama a `NetDriver::sock_adopt` no núcleo obxectivo, polo que o mesmo descriptor non pode rexistrarse dúas veces. `OwnedSock<D>` é o propietario dun manexo xa rexistrado, garda o manexo dentro de `ManuallyDrop` e libérase de forma síncrona ao descompoñer; `close` e `into_parts` entregan o manexo por valor á chamada de completamento do driver ou a outro envexo. `SockOpt` é un construtor copiable de `SockCfg` que ofrece `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` e `with_v6_only`; dous dos seus métodos de configuración por lote reutilizan directamente a implementación de `SockCfg`. `NetCore<D>` comparte o driver e o pool mediante dous `Rc`; `clone` só incrementa a contaxe de referencias.
- Baixo acoplamento e sen sincronización de fíos: o crate depende, ademais de `thiserror`, só de `hio_trait`, `hio_buf` e `hio_exec`; non depende de `hio_sync`, `hio_dns` nin de ningunha crate de protocolos. `NetBufPool` usa `PhantomData<*mut ()>` para manter `!Send + !Sync`, e `NetCore<D>` herda a mesma restrición a través do seu `Rc<NetBufPool<D>>`; entre fíos só se move a propiedade de `Unbound<D>`. O estado interno do pool organízase con `Rc`, `Cell` e `RefCell`, sen instrucións atómicas nin candados.

## Disposición de ficheiros

- `src/lib.rs`: declaracións de módulos, documentación a nivel de crate, restricións de lint globais e reexportacións na raíz do crate.
- `src/error.rs`: rama de fallo de `NetError`, alias de `Result<T>` e conversión a `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` e todas as implementacións de orixes de enderezo.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` e `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` e `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, o xeral `ReuniteError<R, W>`, e as dúas macros `forward_half!` e `split_io!`; as metades de empréstamo/propiedade de TCP e UDS e as implementacions de traits de lectura e escritura reutilízanse a través delas.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` e `DEFAULT_BACKLOG`, compartidos polos escutores de TCP e UDS. O bucle serial só remata cando falla a aceptación; un fallo do procesador só afecta á súa propia conexión; `serve_with` entrega cada fallo do procesador ao callback.
- `examples/net_base.rs`: demostración completa de análise de enderezos, pool de búfers con perezosidade e soquetes non ligados.

## Uso e interface

O seguinte exemplo completo e executábel corresponde a `examples/net_base.rs`:

```rust
//! Analisa in situ enderezos de socket, emprésta búferes de pools creados de forma perezosa e asume un socket lineal non vinculado nun único núcleo.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Analisa orixes de texto e valores sen tocar o heap.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Literais de texto analísanse in situ: sen consultas DNS nin cadeas intermedias. IPv4 e IPv6
  // comparten a mesma entrada.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Cando o valor de enderezo e porto xa existe en memoria, a orixe de tuplo só o envexe en `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Crea dous pools no primeiro uso e asume un socket non vinculado.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` envexe un pool non inicializado: os dous pools de respalda aínda non existen, polo que a construción do
  // núcleo non asigna ningún almacenamento de búferes.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // O pool de arena créase no primeiro empréstamo local. Como neste momento atópase nun contexto de núcleo xa entrado, o pool tamén rexistra
  // o seu gancho de recuperación a 1 Hz.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` escolle a clase de tamaño mínima que pode conter o tamaño solicitado.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // O pool de recepción xestionado polo driver créase polo backend no primeiro empréstamo e despoides é cacheado; os resultados de fallo de creación non se cachean.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // As opcións son un construtor copiable que envexe o `SockCfg` do contrato.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` é un manexo lineal: asumilo consoo e rexístrao no núcleo actual, polo que o mesmo descriptor non pode
  // asumirse dúas veces.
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

## Contexto de deseño

O `ToSocketAddrs` da biblioteca estándar entrega o texto á resolución de nomes de dominio, pode asignar memoria, pode bloquear, e atrela a análise numérica e a resolución de nomes a un mesmo camiño. `hio_net` só se ocupa de enderezos numéricos: o texto entrégase in situ a `SocketAddr::parse` e as cadeas de nome de dominio déxanse para `hio_dns` no nivel superior. `ToSockAddr` unifica mediante un trait orixes como texto, `SocketAddr`, tuplos de enderezo e porto e arrays, de modo que o código de protocolos non ten que distinguir cal é a orixe que entrega o chamador; `SingleAddrIter` permite devolver un único resultado en forma de iterator sen ter que empaquetalo nin asignar un `Vec`.

A elección do pool de búfers depende de se a conexión realmente usa recepción xestionada. Un programa que só envía e recibe por soquetes ordinarios non precisa un pool do driver, nin un programa que fai pouco de análise de protocolo precisa arenas grandes. Dous `OnceCell` pospoñen a creación ao primeiro préstamo; `NetBufPool::new` en si non xera asignación na pila, e `NetCore::new` só asina un `Rc` para a asa compartida; o resultado de fallo de `driver_pool` non se escribe no slot, evitando que un erro transitorio deixe o pool permanentemente indispoñible. O pool do driver asigna en bloques de tamaño fixo por backend e o pool local mapea arenas por clase de tamaño; ambos teñen usos distintos, polo que non se disparan mutuamente.

A arena exéndese durante picos de tráfico e, rematado o pico, os bloques ociosos seguen ocupando páxinas mapeadas. Cada núcleo xa ten un tick de recollida do executor; o pool só precisa rexistrarse como `ReclaimHook`, sen ter que levar un cronómetro nin un fío de segundo plano; un grao dun segundo chega para recoller memoria ociosa sen facer que a propia recollida sexa unha carga. A recollida está acoplada ao executor e non ao pool: a determinación de ociosidade ten unha fonte de reloxo unificada, o pool non precisa gardar un cronómetro nin asumir que está dentro dun bucle en execución.

Un descritor de soquete só pode rexistrarse unha vez; `Unbound` usa un `adopt` consumtivo para escribir esta restrición no sistema de tipos: a asa pásase por valor e, unha vez adoptada, o valor orixinal deixa de existir. O estado do pool pertence a un único núcleo; o `!Send + !Sync` de `NetBufPool` fai que compartir entre fíos sexa un erro de compilación; entre núcleos só se move `Unbound`, cuxo descritor orixinal é `Send`. Así, sen contadores atómicos nin candos, a corrección garántese pola posesión e non por primitivas de sincronización.

## Detalle da avaliación de rendemento

${ ./bench/detail.md }
