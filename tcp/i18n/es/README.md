[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

La capa TCP de hio. Sobre la base de sockets de [hio_net](https://docs.rs/hio_net), proporciona constructores de sockets lineales, listeners, streams conectados y mitades divididas, integrando enlace, conexión, recepción y envío en un bucle de eventos monocore.

La interfaz está diseñada en torno a la propiedad: los métodos de configuración consumen y devuelven el constructor, `bind`, `listen` y `connect` transfieren el descriptor por valor, y las dos mitades resultantes comparten el mismo descriptor y cierran la conexión cuando se destruye la última mitad. Un mismo socket no puede registrarse dos veces, y no se necesitan contadores atómicos ni cerraduras entre las mitades.

El cierre sigue dos vías: el `close().await` explícito espera a que el driver complete la operación y devuelve el error de cierre; la destrucción libera el descriptor de forma síncrona y sin asignaciones en el hilo principal mediante `sock_drop`, sin bloquear el event loop.

## Características principales

- Reutilización de binding tipo perforación: `TcpSock` configura las opciones de reutilización con `set_reuse_addr` y `set_reuse_port`; `bind` abre y enlaza la dirección local; `connect` establece la conexión directamente sobre el descriptor ya enlazado, manteniendo el puerto local invariante antes y después. Sin enlazado previo, `connect` abre un descriptor nuevo por cada dirección candidata en secuencia: el intento fallido se libera síncronamente antes de probar la siguiente; `connect_with` hace que la primera carga salga junto con el apretón de manos y devuelve el buffer en todas las rutas de fallo.
- Escucha bimodal: `TcpListener::bind_reused` activa la reutilización de dirección y puerto a la vez, permitiendo que varios cores se enlacen a la misma dirección mientras el kernel reparte las nuevas conexiones entre sus respectivas colas; `TcpListener::bind` solo activa la reutilización de dirección, para que un servidor reiniciado recupere su puerto original directamente. `accept_unbound` devuelve un descriptor no registrado, `accept` lo asume en el core local, `serve` lo procesa en serie en el mismo lugar, y `serve_concurrent` deriva una tarea local por conexión. Con la característica `mesh` habilitada, `serve_dispatch` entrega el descriptor no enlazado a `SockCorePort`, y la política de colocación lo envía al core de trabajo con menor carga.
- Stream compacto y recepción gestionada: `TcpStream` no retiene búfer del kernel cuando está inactivo; el descriptor, el conductor y el propietario del pool compartidos, y una ventana de recepción opcional caben en un estado de menos de 128 bytes. `recv_managed` toma prestado un bloque del pool del conductor, `AsyncReadManaged::fill_buf` y `consume` leen directamente sobre ese bloque, y la ventana se devuelve en cuanto se agota.
- Escritura cero-copia bajo demanda: `AsyncWriteRent::write` siempre recorre la ruta de envío estándar; `write_zc` elige explícitamente cero-copia y, cuando la carga alcanza `SEND_ZC_THRESHOLD` (4096 bytes), la delega al envío cero-copia del driver; las cargas menores siguen copiándose al kernel, evitando el sobrecoste de registro y callbacks de completación para tramas pequeñas.
- Dúplex completo con mitades dobles y cero atómico: `split` presta `ReadHalf` y `WriteHalf` sin asignación ni incremento de contador de referencia; `into_split` entrega dos mitades de propiedad, cada una con un guardián compartido, de modo que lectura y escritura pueden transcurrir en paralelo y el descriptor se cierra cuando se destruye la última mitad. `OwnedReadHalf::reunite` reconvierte las dos mitades del mismo stream en un `TcpStream`, arrastrando la ventana de recepción aún no consumida; un emparejado entre streams distintos devuelve un `ReuniteError` con las dos mitades.

## Control por características

| Característica | Estado      | Función                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Compilación por defecto | Sin características | Enlace local, conexión, escucha, división y envío/recepción, sin depender de [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | No predeterminada | Añade `TcpListener::serve_dispatch` y `TcpError::Mesh`; introduce la dependencia de [hio_mesh](https://docs.rs/hio_mesh) |

## Estructura de módulos

- `src/lib.rs`: declaración de módulos y reexportación desde la raíz del crate.
- `src/error.rs`: ramas de fallo de `TcpError` — `Net`, `Io`, `Closed`, `ManagedPending` y `Mesh` — y la conversión a `std::io::Error`.
- `src/sock.rs`: constructor de `TcpSock` y flujos de enlace y conexión.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` y los tres bucles de aceptación.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, ventana de recepción gestionada y envío adaptativo.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, guardián interno compartido y `ReuniteError`.
- `examples/tcp_echo.rs`: demostración completa de escucha reutilizada, enlace tipo perforado, eco de mitades divididas y lectura gestionada.

## Ejemplo de uso

El siguiente ejemplo completo y ejecutable corresponde a `examples/tcp_echo.rs`:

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

## Contexto de diseño

Un descriptor solo puede registrarse una vez; esta restricción determina la forma de la interfaz. El `bind` de `TcpSock` consume y devuelve a sí mismo; intentar enlazar un valor ya enlazado produce `InvalidInput`. `listen` y `connect` toman el descriptor por valor, de modo que el llamador no puede seguir usándolo tras la transferencia. Los tres pasos necesarios para el perforado se solidifican en: opciones de reutilización, enlace a la dirección local y conexión al extremo remoto.

Cuando los listeners se enlazan a la misma dirección, el kernel se encarga de distribuir las nuevas conexiones entre las distintas colas; la repartición intercore no implica ninguna transferencia de datos. `accept_unbound` devuelve un descriptor no registrado, de modo que la política de colocación puede ver la dirección de destino antes de que cualquier core lo asuma; `serve_dispatch` entrega el descriptor directamente al core de trabajo, ahorrando el viaje de registrar primero en el core receptor y luego migrar.

Los streams posponen los buffers del kernel hasta que son realmente necesarios. La recepción gestionada usa bloques del pool para una lectura por ventana y los devuelve al agotarse, de modo que las conexiones inactivas no ocupan bloques; la lectura estándar continúa tomando prestado el buffer del llamador. El envío cero-copia requiere registrar memoria y esperar la completación, cuyo coste fijo no compensa en cargas pequeñas; por eso `write_zc` alterna entre cero-copia y copia según `SEND_ZC_THRESHOLD`, mientras que `AsyncWriteRent::write` no participa de esa alternancia y siempre recorre el envío estándar.

La división solo ocurre dentro de un solo core. La mitad por préstamo no mantiene un contador de referencias; la mitad de propiedad comparte una guardia mediante `Rc`, y la destrucción de la última mitad libera el recurso de forma síncrona. Las direcciones de lectura y escritura son independientes entre sí, pero la capa de readiness solo retiene un único esperante por dirección: dos tareas no pueden esperar simultáneamente en la misma dirección. La guardia libera el descriptor de forma síncrona en el hilo de invocación a través de `sock_drop`, sin asignar tareas, sin depender de un executor y sin fugas.
