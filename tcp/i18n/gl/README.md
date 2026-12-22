[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

A capa TCP de hio. Inspirada na base de sockets de [hio_net](https://docs.rs/hio_net), ofrece un construtor de sockets lineal, ouvinte, fluxos conectados e metades partilladas, concentrando a vinculación, a conexión, a recepción e a transmisión nun ciclo de eventos de núcleo único.

A interface está deseñada ao redor da propiedade: os métodos de configuración consomen e retornan o construtor, `bind`, `listen` e `connect` transmiten os manexos por valor, as dúas metades resultantes da división comparten o mesmo descriptor e pechan a conexión cando se destrúe a última metade. Así, o mesmo socket non se rexistra dúas veces, e entre as metades non se precisa un contador atómico nin un bloqueo.

O peche ten dúas vías: a chamada explícita `close().await` agarda a que o conductor finalice e devolve o erro de peche; a destrución, en cambio, libera a manexa mediante `sock_drop`, no fío principal, de forma síncrona e sen asignacións, sen bloquear o bucle de eventos.

## Características principais

- Ligamento de reutilización por furado: `TcpSock` usa `set_reuse_addr` e `set_reuse_port` para establecer as opcións de reutilización; `bind` abre e liga o enderezo local; `connect` establece a conexión directamente sobre a manexa xa ligada, mantendo o porto local inalterado antes e despois da conexión. Cando non está ligada, `connect` abre novas manexas un a un segundo os enderezos candidatos; a que fallou librase de forma síncrona antes de probar o seguinte; `connect_with` fai que a primeira carga se lle leve á aperta de mans e devolve o búfer en todos os camiños de fallo.
- Escoitado en dous modos: `TcpListener::bind_reused` activa simultaneamente a reutilización de endereço e de porta, de modo que varios núcleos poden vincular o mesmo endereço, e o kernel reparte as novas conexións nas súas respectivas colas; `TcpListener::bind` activa só a reutilización de endereço, para que un servidor reiniciado recupere directamente a porta orixinal. `accept_unbound` retorna o manexo non rexistrado, `accept` asume o control no núcleo local, `serve` traballa de forma seriada no lugar, e `serve_concurrent` deriva unha tarefa do núcleo local para cada conexión. Coa característica `mesh` activada, `serve_dispatch` entrega o manexo non vinculado a `SockCorePort`, que a estratexia de colocación envía ao núcleo de traballo con carga máis lixeira.
- Fluxo compacto e recepción xestionada: `TcpStream` non mantén un búfer do kernel en estado ocioso; o manexo, o controlador e o propietario da piscina compartillados, así como unha xanela de recepción opcional, caben nun estado de menos de 128 bytes. `recv_managed` aluga un bloque da piscina do controlador, `AsyncReadManaged::fill_buf` e `consume` leen directamente sobre ese bloque, e devólvese unha vez que a xanela queda baleira.
- Escritura con copia cero baixo demanda: `AsyncWriteRent::write` segue sempre o camiño de envío normal; `write_zc` escolle explícitamente a copia cero, e cando a carga alcanza `SEND_ZC_THRESHOLD` (4096 bytes) pásaa ao envío con copia cero do conductor; as cargas máis pequenas seguen a copiarse ao núcleo, evitando así a sobrecarga do rexistro e as chamadas de finalización para marcos pequenos.
- Duplex completo de dúas metades sen atómicos: `split` presta `ReadHalf` e `WriteHalf`, sen asignar nin incrementar o rexistro de referencias; `into_split` entrega dúas metades con propiedade, cada unha cun garda compartillado, de modo que a lectura e a escritura poden levarse a cabo simultaneamente, e o manexo pecha ao destruírse a última metade. `OwnedReadHalf::reunite` reúne as dúas metades do mesmo fluxo de volta en `TcpStream` e leva consigo a xanela de recepción non consumida; o emparellamento entre fluxos retorna `ReuniteError` con dúas metades.

## Control de características

| Característica     | Estado   | Función                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Compilación predeterminada | Sen características | Vinculación, conexión, escoitado, división e recepción/transmisión locais, sen depender de [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Non predeterminada | Engade `TcpListener::serve_dispatch` e `TcpError::Mesh`, e introduce a dependencia de [hio_mesh](https://docs.rs/hio_mesh) |

## Estrutura de módulos

- `src/lib.rs`: Declaración dos módulos e reexportación na raíz do crate.
- `src/error.rs`: as ramas de fallo `Net`, `Io`, `Closed`, `ManagedPending` e `Mesh` de `TcpError`, así como a conversión a `std::io::Error`.
- `src/sock.rs`: construtor de `TcpSock` e os procesos de vinculación e conexión.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` e os tres bucles de aceptación.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, a xanela de recepción xestionada e a transmisión adaptativa.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, o garda compartillado interno e `ReuniteError`.
- `examples/tcp_echo.rs`: demostración completa de escoitado con reutilización, vinculación con reutilización de furado, eco das metades partilladas e lectura xestionada.

## Exemplos de uso

O exemplo completo executable seguinte corresponde a `examples/tcp_echo.rs`:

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

## Contexto de deseño

Un descriptor só pode rexistrarse unha vez, e esta restrición determina a forma da interface. O `bind` de `TcpSock` consome e retorna a si mesmo; se se víncula de novo un valor xa vinculado, resulta `InvalidInput`; `listen` e `connect` toman os manexos por valor, de modo que o chamador non pode seguir utilizándoos tras a entrega. Os tres pasos necesarios para o furado quedan fixados como opcións de reutilización, vinculación do endereço local e conexión ao par.

Cando os ouvintes vinculan o mesmo endereço, o kernel se encarga de repartir as novas conexións nas colas distintas, e a división entre núcleos non implica ningún desprazamento de datos. `accept_unbound` retorna o manexo non rexistrado, de modo que a estratexia de colocación pode ver o endereço de destino antes que calquera núcleo asuma o control; `serve_dispatch` entrega o manexo directamente ao núcleo de traballo, evitando o percorrido de rexistrar primeiro no núcleo de recepción e despois migrar.

O fluxo adía os búfers do núcleo ata cando son realmente necesarios. A recepción xestionada usa bloques do pool para acoller unha lectura; a xanela devólvese en canto se consome, de modo que as conexións ociosas non ocupan bloques; a lectura normal segue a tomar prestado o búfer do chamador. O envío con copia cero require rexistrar memoria e agardar a finalización, e a sobrecarga fixa sobre cargas pequenas non compensa; por iso `write_zc` conmuta entre copia cero e copia segundo `SEND_ZC_THRESHOLD`, mentres que `AsyncWriteRent::write` non participa nesa conmutación e segue sempre o envío normal.

A partición só ocorre dentro dun único núcleo. A metade en préstamo non mantén contaxe de referencias; a metade de propiedade comparte unha garda mediante `Rc`, e cando a última metade se destrúe, a garda librase de forma síncrona. As direccións de lectura e escritura son independentes, pero a capa de preparación só retén un agardante por dirección; dúas tarefas non poden agardar simultaneamente pola mesma dirección. A garda libera a manexa de forma síncrona no fío chamador mediante `sock_drop`, sen asignar tarefas, sen depender dun executor e sen fugas.
