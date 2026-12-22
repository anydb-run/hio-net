[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Capa de sòcol de domini Unix de hio. Sobre la interfície de camí de `UdsDriver` de [hio_trait](https://docs.rs/hio_trait), proporciona fluxos connectats, escoltors i meitats de lectura i escriptura, recollint en un bucle d'esdeveniments d'un sol core la comunicació dins del mateix ordinador com l'IPC local o el SSH Agent.

La interfície només reconeix `Path`; no exposa tipus de descriptor, estructures d'adreça ni constants de plataforma. Les capacitats de nivell baix es deleguen íntegrament al conductor: el crate no conté ni una línia de compilació condicional de plataforma ni depèn de TCP, UDP, DNS, fitxers ni paquets síncrons.

Los mànecs es gestionen per propietat: `connect`, `accept` i `accept_unbound` lliuren mànecs registrats o encara no registrats, `close().await` espera que el controlador completi el tancament i retorna un error, i la desconstructió allibera el mànec de forma síncrona sense cap assignació al fil que fa la crida mitjançant `sock_drop`. Les dues meitats que es separen comparteixen el mateix guardià; la connexió només es tanca quan la darrera meitat es destrueix, per la qual cosa no cal cap comptador atòmic ni punci.

## Característiques principals

- Enllaç de camí i camins obsolets: `UnixListener::bind` i `bind_with_backlog` només passen el camí a `UdsDriver::uds_bind`. Si una entrada obsoleta és recuperable, ho decideix el conductor; aquest paquet mai no elimina fitxers a cegues, per la qual cosa no es sobreescriu un sòcol en escolta ni un fitxer aliè.
- Dos bucles d'acceptació: `accept_unbound` retorna un handle pendent de registre que el cridant pot prendre al current core o entregar primer a una política de col·locació; `accept` el pren directament al current core; `serve` processa les connexions de manera serial in situ; `serve_concurrent` deriva una tasca al current core per a cada connexió, de manera que un processador lent no retindrà el bucle d'acceptació.
- Divisió per prèstec i per propietat: `split` empresta `ReadHalf` i `WriteHalf` sense cap allocació ni increment de comptador de referències; `into_split` entrega dues meitats de propietat que cadascuna manté un guardà compartit, de manera que la lectura i l'escriptura poden avançar alhora en dues tasques i el handle es tanca quan es destrueix l'última meitat. `OwnedReadHalf::reunite` torna a fusionar les dues meitats d'un mateix flux en un `UnixStream`; una combinació entre fluxos diferents retorna un `ReuniteError` que conté les dues meitats.
- Passada de handle opcional: quan el conductor implementa `UdsHandlePassDriver`, `send_with_handle` i `recv_with_handle` envien i reben descriptors nadius de manera atòmica en un únic missatge, cosa que permet entregar fitxers o sòcols ja oberts a un altre procés del mateix ordinador.

## Estructura del mòdul

- `src/lib.rs`: declaració del mòdul i reexportació a la arrel del crate.
- `src/error.rs`: ramificacions de fallada de `UdsError` (`Net`, `Io`, `Closed`) i la conversió cap a `std::io::Error`.
- `src/stream.rs`: `UnixStream`, connexions i assumpció, tancament, transferència de mànecs i alliberament síncron del mànec en destruir-lo.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` i els dos bucles d'acceptació.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, guardà intern compartit i `ReuniteError`.
- `examples/uds_agent.rs`: demostració de peticions i respostes d'un SSH Agent simulat amb frames prefixats per longitud.

## Exemple d'ús

L'exemple complet i executable següent correspon a `examples/uds_agent.rs`; s'executa sobre un backend de memòria determinista i es comporta de manera idèntica a totes les plataformes:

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

## Context de disseny

Un flux local no té adreça de xarxa, només un camí. Un cop l'adreça s'unifica en `Path`, el cridant no necessita conèixer el tipus de descriptor, l'encodificació de `sockaddr_un` ni les constants de plataforma; l'enllaç, l'escolta, l'acceptació i la connexió queden íntegrament a càrrec de `UdsDriver`, de manera que el crate no conté cap compilació condicional de plataforma.

La semàntica dels camins obsolets es delega al conductor, perquè només ell coneix les causes de fallada d'enllaç pròpies de la plataforma. macOS i Linux poden fer una connexió de sondeig per distingir «ningú escolta» de «el fitxer encara s'utilitza», mentre que les regles d'`AF_UNIX` de Windows són diferents; si `hio_uds` fes `remove_file` per si mateix, podria esborrar un camí en activitat o un fitxer aliè.

El tancament és lineal. Un `close().await` explícit espera que el controlador completi i retorna un error; la desconstructió mitjançant `sock_drop` allibera el mànec de forma síncrona sense cap assignació al fil que fa la crida, no depèn de l'executor i cap de les dues vies no fuga cap descriptor. La separació només es produeix dins d'un sol nucli: les meitats de préstec són només dues referències compartides; les meitats de propietat utilitzen `Rc` per compartir un guardià, i la desconstructió de la darrera meitat allibera el mànec de forma síncrona. Les direccions de lectura i d'escriptura són independents, però la capa de disponibilitat només manté un esperant per a cada direcció, i dues tasques no poden esperar alhora per a la mateixa direcció.
