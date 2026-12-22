[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Capa de sockets de dominio Unix de hio. Sobre la interfaz de ruta `UdsDriver` de [hio_trait](https://docs.rs/hio_trait) proporciona flujos conectados, listeners y mitades de lectura/escritura, e integra en un bucle de eventos monocore las comunicaciones dentro de una misma máquina, como IPC local o SSH Agent.

La interfaz solo acepta `Path` y no expone tipos de descriptor, estructuras de direcciones ni constantes de plataforma; todas las capacidades de bajo nivel se delegan al driver, el crate no contiene ni una línea de compilación condicional por plataforma, ni depende de TCP, UDP, DNS, archivos ni paquetes síncronos.

Los handles se gestionan según su propiedad: `connect`, `accept` y `accept_unbound` entregan handles registrados o aún no registrados, `close().await` espera a que el controlador termine de cerrar y devuelve los errores, y la destrucción libera el handle de forma síncrona y sin asignaciones en el hilo llamante mediante `sock_drop`. Las dos mitades resultantes de la división comparten la misma guardia; la conexión solo se cierra cuando se destruye la última mitad, por lo que no hacen falta recuentos atómicos de referencias ni bloqueos.

## Características principales

- Vinculación de rutas y rutas obsoletas: `UnixListener::bind` y `bind_with_backlog` solo pasan la ruta a `UdsDriver::uds_bind`. Es el driver quien determina si una entrada obsoleta puede reciclarse; este paquete nunca elimina archivos a ciegas, por lo que no sobrescribirá un socket en escucha ni archivos ajenos.
- Dos bucles de aceptación: `accept_unbound` devuelve un handle aún no registrado que el llamador puede adoptar en el núcleo actual o dejar a una política de colocación; `accept` lo adopta en el núcleo actual; `serve` procesa las conexiones de forma serial in situ; `serve_concurrent` deriva una tarea del núcleo para cada conexión, de modo que un procesador lento no bloqueará el bucle de aceptación.
- Préstamo y división por propiedad: `split` presta `ReadHalf` y `WriteHalf` sin asignación ni incremento de recuento de referencias; `into_split` entrega dos mitades con propiedad, cada una con su propio guardián compartido, de modo que la lectura y la escritura pueden realizarse simultáneamente en dos tareas; el handle se cierra cuando la última mitad es destruida. `OwnedReadHalf::reunite` vuelve a unir las dos mitades del mismo flujo en un `UnixStream`; un emparejamiento entre flujos distintos devuelve un `ReuniteError` con las dos mitades.
- Pasarela de handles opcional: cuando el driver implementa `UdsHandlePassDriver`, `send_with_handle` y `recv_with_handle` envían y reciben descriptores nativos de forma atómica en un solo mensaje, para transferir archivos o sockets ya abiertos a procesos de la misma máquina.

## Estructura de módulos

- `src/lib.rs`: declaraciones de módulos y reexportación en la raíz del crate.
- `src/error.rs`: ramas de fallo `Net`, `Io`, `Closed` de `UdsError`, y la conversión a `std::io::Error`.
- `src/stream.rs`: `UnixStream`, conexión y toma de control, cierre, transferencia de handles y liberación síncrona del handle durante la destrucción.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` y los dos bucles de aceptación.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, guardián compartido interno y `ReuniteError`.
- `examples/uds_agent.rs`: demostración de solicitud-respuesta de un SSH Agent simulado con marcos de prefijo de longitud.

## Ejemplo de uso

El siguiente ejemplo completo y ejecutable corresponde a `examples/uds_agent.rs`; se ejecuta sobre un backend de memoria determinista y se comporta de forma idéntica en todas las plataformas:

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

## Contexto de diseño

Los flujos locales no tienen dirección de red, solo una ruta. Al unificar la dirección en `Path`, el llamador no necesita conocer el tipo de descriptor, el esquema de codificación de `sockaddr_un` ni las constantes de plataforma; la vinculación, el escucha, la aceptación y la conexión quedan delegados enteramente en `UdsDriver`, por lo que el crate no contiene compilación condicional por plataforma.

La semántica de rutas obsoletas se delega al driver, porque solo él conoce las causas de fallo de vinculación en la plataforma. macOS y Linux pueden usar una conexión de sondeo para distinguir entre «nadie está escuchando» y «el archivo sigue en uso»; las reglas de `AF_UNIX` en Windows difieren; si `hio_uds` ejecutara `remove_file` por su cuenta, podría eliminar una ruta en escucha o un archivo ajeno.

El cierre es lineal. El `close().await` explícito espera a que el controlador termine y devuelve los errores; la destrucción libera el handle de forma síncrona y sin asignaciones en el hilo llamante mediante `sock_drop`, sin depender del ejecutor, y ninguna de las dos rutas filtra descriptores. La división solo tiene lugar dentro de un único núcleo: las mitades prestadas no son más que dos referencias compartidas; las mitades propietarias comparten una guardia mediante `Rc`, y el handle se libera de forma síncrona al destruirse la última mitad. Las direcciones de lectura y escritura son independientes entre sí, pero la capa de disponibilidad solo conserva un waiter por dirección, de modo que dos tareas no pueden esperar simultáneamente en la misma dirección.
