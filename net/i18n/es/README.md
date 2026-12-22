# hio_net

El cimiento común del stack de red de hio. Coloca en la misma capa las partes que comparten los distintos backends de transporte: la resolución in situ de literales de dirección, los pools de búferes creados de forma perezosa por núcleo, el constructor de opciones de socket y los manejadores lineales de socket aún no adoptados por ningún núcleo.

La interfaz está diseñada en torno a un bucle de eventos de un solo núcleo. `NetCore<D>` mantiene un driver y un pool de búferes; `Unbound<D>` representa un socket configurado pero no registrado; `ToSockAddr` solo resuelve direcciones numéricas y no realiza consultas de nombre de dominio.

## Evaluación de rendimiento

${ ./bench.md }

## Características principales

- Resolución de direcciones sin asignación: `to_sock_addr` y `first_sock_addr` de `ToSockAddr` resuelven el texto in situ a `SocketAddr` sin realizar resolución de nombres de dominio. `SingleAddrIter` almacena el resultado en un `Option<SocketAddr>` sobre la pila; `size_hint`, `count` y `ExactSizeIterator::len` se derivan todos de ese único campo. Se han implementado `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` y `&T`; un texto inválido devuelve `NetError::InvalidAddr`, y una fuente vacía devuelve `NetError::EmptyAddr`.
- Pool de búferes perezoso: `NetBufPool<D>` utiliza dos `OnceCell` para guardar por separado el pool gestionado por el driver y el pool de arena local. `NetBufPool::new` y `NetCore::new` solo crean ranuras vacías, no asignan búferes; `driver_pool` solo solicita al driver vía `NetDriver::buf_pool_new` en su primera llamada, y un fallo no se cachea: la siguiente llamada reintenta; `local_pool` solo crea el pool con `BufPool::with_cfg` en su primera llamada. `alloc(size)` elige la `SizeClass` más pequeña que pueda contener `size`; `alloc_class(class)` toma directamente la clase de tamaño indicada.
- Gancho de recuperación de 1 Hz: si el pool local se crea cuando ya se está dentro de `hio_exec::CoreContext`, se registra como `ReclaimHook` mediante `hio_exec::try_register_reclaim`, y el tick de recuperación por segundo del executor llama a `on_reclaim` para liberar las arenas inactivas. `is_reclaim_registered` informa del resultado del registro; si no se ha entrado en el contexto, el pool permanece sin registrar, lo que permite crear el pool antes del bucle de arranque. `trim_idle_rss(now_ns)` desencadena manualmente el mismo flujo de recuperación cuando el pool ya existe; un pool que no ha sido creado no se creará por esta razón. La destrucción de `NetBufPool` desregistra el gancho.
- Manejadores lineales de socket: `Unbound<D>` envuelve `NetDriver::UnboundSock` y se mueve por valor entre hilos; `adopt` consume el manejador y llama a `NetDriver::sock_adopt` en el núcleo destino, por lo que un mismo descriptor no puede registrarse dos veces. `OwnedSock<D>` es el propietario de un manejador ya registrado, lo guarda en `ManuallyDrop` y lo libera de forma síncrona en la destrucción; `close` y `into_parts` pasan el manejador por valor al callback de finalización del driver o a otro envoltorio. `SockOpt` es un constructor copiable de `SockCfg` que ofrece `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` y `with_v6_only`; dos de sus métodos de configuración en lote reutilizan directamente la implementación de `SockCfg`. `NetCore<D>` comparte driver y pool mediante dos `Rc`, y `clone` solo incrementa el contador de referencias.
- Bajo acoplamiento y sin sincronización entre hilos: el crate depende únicamente de `hio_trait`, `hio_buf` y `hio_exec` (además de `thiserror`); no depende de `hio_sync`, `hio_dns` ni de los crates de protocolo. `NetBufPool` mantiene `!Send + !Sync` mediante `PhantomData<*mut ()>`, y `NetCore<D>` hereda la misma restricción a través del `Rc<NetBufPool<D>>` que contiene; entre hilos solo se transfiere la propiedad de `Unbound<D>`. El estado interno del pool se organiza con `Rc`, `Cell` y `RefCell`, sin instrucciones atómicas ni locks.

## Disposición de archivos

- `src/lib.rs`: declaraciones de módulos, documentación a nivel de crate, restricciones globales de lint y reexportaciones en la raíz del crate.
- `src/error.rs`: ramas de fallo de `NetError`, alias `Result<T>` y conversión a `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` y todas las implementaciones de fuente de dirección.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` y `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` y `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, el genérico `ReuniteError<R, W>` y los macros `forward_half!` y `split_io!`; las mitades prestadas/de propiedad de TCP y UDS y las implementaciones de traits de lectura/escritura se reutilizan a través de ellos.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` y `DEFAULT_BACKLOG`, compartidos por los listeners de TCP y UDS. El bucle serial solo termina ante un fallo de aceptación; un fallo del processor solo afecta a su propia conexión. `serve_with` delega cada fallo del processor en el callback.
- `examples/net_base.rs`: demostración completa de resolución de direcciones, pool de búferes perezoso y sockets no vinculados.

## Uso e interfaz

El siguiente ejemplo completo y ejecutable corresponde a `examples/net_base.rs`:

```rust
//! Resuelve direcciones de socket in situ, presta búferes de pools creados de forma perezosa y adopta sockets lineales sin vincular en un solo núcleo.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Resuelve fuentes de texto y de valor, sin tocar el heap.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Literales de texto resueltos in situ: sin consultas DNS ni cadenas intermedias. IPv4 e IPv6
  // comparten la misma entrada.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // El valor de dirección y el puerto ya existen en memoria; la fuente tipo tupla solo lo envuelve en `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Crea los dos pools en el primer uso y adopta un socket sin vincular.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` envuelve un pool sin inicializar: los dos pools de respaldo aún no existen, así que la construcción del núcleo
  // no asigna ningún almacenamiento de búferes.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // El pool de arenas se crea solo en el primer préstamo local. Dado que en ese momento ya se está dentro del contexto del núcleo, el pool también registra
  // su gancho de recuperación de 1 Hz.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` elige la clase de tamaño mínima capaz de contener el tamaño solicitado.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // El pool de recepción gestionado por el driver es creado por el backend en el primer préstamo y luego se cachea; un resultado de creación fallida no se cachea.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Las opciones son un constructor copiable que envuelve el `SockCfg` del contrato.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` es un manejador lineal: la adopción lo consume y lo registra en el núcleo actual, por lo que un mismo descriptor no puede
  // ser adoptado dos veces.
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

## Contexto de diseño

El `ToSocketAddrs` de la biblioteca estándar delega el texto en la resolución de nombres de dominio, lo cual puede implicar asignación y bloqueo, y mezcla la resolución numérica con la de nombres en un mismo camino. `hio_net` solo asume direcciones numéricas: el texto se resuelve in situ mediante `SocketAddr::parse`, y las cadenas de dominio se delegan en `hio_dns` de la capa superior. `ToSockAddr` unifica mediante un trait las fuentes de texto, `SocketAddr`, tuplas de dirección y puerto y arrays; el código de protocolo no necesita distinguir qué tipo de fuente ha proporcionado el llamador. `SingleAddrIter` permite devolver un único resultado como iterador, sin necesidad de encapsularlo en una caja ni asignar un `Vec`.

La elección del pool de búferes depende de si la conexión realmente usa recepción gestionada. Un programa que solo envía y recibe por sockets comunes no necesita el pool del driver, y un programa que solo hace un poco de análisis de protocolo tampoco necesita arenas grandes. Los dos `OnceCell` retrasan la creación hasta el primer préstamo; `NetBufPool::new` en sí no produce asignaciones en heap, y `NetCore::new` solo asigna un `Rc` para el manejador compartido. El resultado de fallo de `driver_pool` no se escribe en la ranura, evitando que un error transitorio haga que el pool quede permanentemente inutilizable. El pool del driver se asigna por bloques fijos por parte del backend, y el pool local mapea arenas por clase de tamaño; dado que ambos tienen usos distintos, no se disparan mutuamente.

La arena se expande durante picos de tráfico, pero tras el pico los bloques inactivos siguen ocupando páginas mapeadas. Cada núcleo ya tiene un tick de recuperación del executor; el pool solo necesita registrarse como `ReclaimHook`, sin llevar su propio temporizador ni un hilo en segundo plano. Una granularidad de un segundo es suficiente para recuperar memoria inactiva sin que la propia recuperación se convierta en una carga. La recuperación se ancla al executor en lugar de al pool: el criterio de inactividad tiene una fuente de reloj unificada, y el pool no necesita conservar un temporizador ni asumir que está dentro de un bucle en ejecución.

Un descriptor de socket solo puede registrarse una vez; `Unbound` expresa esta restricción en el sistema de tipos mediante un `adopt` de consumo: el manejador se pasa por valor y, tras la adopción, el valor original deja de existir. El estado del pool pertenece a un solo núcleo; el `!Send + !Sync` de `NetBufPool` convierte el compartir entre hilos en un error de compilación. Entre núcleos solo se mueve `Unbound`, cuyo descriptor subyacente es `Send`. Así no hacen falta contadores atómicos ni locks: la corrección está garantizada por la propiedad, no por primitivas de sincronización.

## Detalle de evaluación de rendimiento

${ ./bench/detail.md }
