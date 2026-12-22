[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

A capa de soquetes de dominio Unix de hio. Proporiona fluxos conectados, escoitas e metades de lectura e escritura por encima da interface de trazados de `UdsDriver` en [hio_trait](https://docs.rs/hio_trait), recollendo a IPC local, o SSH Agent e esta clase de comunicación na mesma máquina nun só ciclo de eventos de mononúcleo.

A interface só recoñece `Path`; non expón tipos de descriptor, estruturas de enderezo nin constantes de plataforma. As capacidades subxacentes deleganse por completo no driver, non hai unha liña de compilación condicional de plataforma no crate, nin dependencias de TCP, UDP, DNS, ficheiros ou paquetes síncronos.

As manexas xéstanse por propiedade: `connect`, `accept` e `accept_unbound` entregan manexas rexistradas ou aínda non rexistradas, `close().await` agarda a que o conductor complete o peche e devolve un erro, e a destrución libera a manexa de forma síncrona sen asignacións no fío da chamada mediante `sock_drop`. As dúas metades resultantes da separación comparten a mesma garda e só se pecha a conexión cando se destrúe a última metade, polo que non se necesita ningún contador atómico nin cadea.

## Características principais

- Vinculación de trazados e trazados obsoletos: `UnixListener::bind` e `bind_with_backlog` só lles pasan o trazado a `UdsDriver::uds_bind`. Se unha entrada obsoleta pode recuperarse determínao o driver; este paquete nunca elimina ficheiros a cegas, polo que non sobreescribe un soquete en escoita nin un ficheiro alleo.
- Dous bucles de aceitación: `accept_unbound` devolve un manexo non rexistrado; o chamador pode facerse cargo no núcleo actual ou entregalo primeiro a unha política de colocación; `accept` fázse cargo no núcleo actual; `serve` trata as conexions en serie in situ; `serve_concurrent` xera unha tarefa de mononúcleo por cada conexión, de modo que un procesador lento non trabuca o bucle de aceitación.
- Prestado e escisión de propiedade: `split` presta `ReadHalf` e `WriteHalf`, sen asignación nin aumento da conta de referencias; `into_split` entrega dúas metades de propiedade, cada unha sostén unha garda compartida, a lectura e a escritura poden ser simultáneas en dúas tarefas, e o manexo péchase cando se destrúe a última metade. `OwnedReadHalf::reunite` une as dúas metades do mesmo fluxo nun `UnixStream`; emparellar entre fluxos devolve un `ReuniteError` coas dúas metades.
- Pasaxe opcional de manexos: cando o driver implementa `UdsHandlePassDriver`, `send_with_handle` e `recv_with_handle` envían e reciben de forma atómica descriptores nativos nunha soa mensaxe, para pasar ficheiros ou soquetes xa abertos a procesos da mesma máquina.

## Estrutura de módulos

- `src/lib.rs`: declaracións de módulos e reexportacións da raíz do crate.
- `src/error.rs`: as ramas de fallo de `UdsError` — `Net`, `Io`, `Closed` — e a conversión a `std::io::Error`.
- `src/stream.rs`: `UnixStream`, conexión e toma de control, peche, transferencia de manexas e liberación síncrona das manexas na destrución.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` e os dous bucles de aceitación.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, a garda interna compartida e `ReuniteError`.
- `examples/uds_agent.rs`: demostración simulada de petición-resposta dun Agente SSH con marcos de lonxitude prefijada.

## Exemplo de uso

O seguinte exemplo completamente executable corresponde a `examples/uds_agent.rs`; execútase sobre un backend en memoria determinista, con comportamento idéntico en todas as plataformas:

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

## Contexto deseñístico

Os fluxos locais non teñen enderezo de rede, só un trazado. Ao unificar o enderezo en `Path`, os chamadores non precisan coñecer o tipo de descriptor, a codificación de `sockaddr_un` nin constantes de plataforma; vincular, escoitar, aceptar e conectar caen todos sobre `UdsDriver`, polo que non hai compilación condicional de plataforma no crate.

As semánticas dos trazados obsoletos déxanse ao driver porque só el coñece as razóns de fallo de vinculación desta plataforma. En macOS e Linux pódese usar unha conexión de sondeo para distinguir entre «naisca escucha» e «o ficheiro aínda está en uso»; as regras de `AF_UNIX` en Windows son outras. Se `hio_uds` fose a eliminar o ficheiro por si mesma, podería borral o trazado en escoita ou un ficheiro alleo.

O peche é lineal. Un `close().await` explícito agarda a que o conductor complete e devolve un erro; a destrución libera a manexa de forma síncrona sen asignacións no fío da chamada mediante `sock_drop`, sen depender do executor, e ningún dos dous camiños deixa fugas de descritores. A separación só ocorre dentro dun único núcleo: a metade de préstamo son dúas referencias compartidas; a metade de propiedade usa `Rc` para compartir unha garda e libera a manexa de forma síncrona cando se destrúe a última metade. As direccións de lectura e escritura son independentes entre si, pero a capa de preparación só mantén un agardente por dirección, polo que dúas tarefas non poden agardar simultaneamente pola mesma dirección.
