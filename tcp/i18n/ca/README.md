[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

La capa TCP de hio. Sobre la base de socquets de [hio_net](https://docs.rs/hio_net), ofereix un constructor lineal de socquets, un escoltador, fluxos connectats i meitats separades, i integra la vinculació, la connexió, la recepció i l'enviament dins d'un bucle d'esdeveniments d'un sol nucli.

La interfície es dissenya segons la propietat: els mètodes de configuració consumeixen i retornen el constructor, `bind`, `listen` i `connect` passen les manilles per valor, i les dues meitats resultants de la separació comparteixen el mateix descriptor i tanquen la connexió en destruir l'última meitat. Així, el mateix socquet no es registra dues vegades, i entre les meitats no calen comptadors atòmics ni bloquejos.

El tancament té dos camins: `close().await` explícit espera que el controlador acabi i retorna l'error de tancament; el descòstructor allibera el mànec de forma síncrona i sense assignacions mitjançant `sock_drop` al fil principal, sense bloquejar el bucle d'esdeveniments.

## Característiques principals

- Lligada de reutilització amb foradament: `TcpSock` estableix les opcions de reutilització amb `set_reuse_addr` i `set_reuse_port`; `bind` obre i lliga l'adreça local; `connect` connecta directament sobre el mànec ja lligat, de manera que el port local no canvia abans ni després de la connexió. Quan no hi ha lligada prèvia, `connect` obre un mànec nou per a cada adreça candidata; el que falla s'allibera de forma síncrona abans de provar la següent; `connect_with` fa que la primera càrrega surti amb el mapeig de mans i retorna el bufeix en tots els camins d'error.
- Escoltament bimodal: `TcpListener::bind_reused` activa alhora el reús d'adreça i de port, de manera que diversos nuclis poden vincular la mateixa adreça i el nucli del sistema reparteix les connexions noves per les seves respectives cues; `TcpListener::bind` només activa el reús d'adreça, perquè un servidor reiniciat recuperi directament el port original. `accept_unbound` retorna una manilla no registrada, `accept` pren el control en el nucli actual, `serve` processa de manera serial in situ, i `serve_concurrent` deriva una tasca del nucli actual per a cada connexió. Amb el caràcter `mesh` activat, `serve_dispatch` passa la manilla no vinculada a `SockCorePort`, i la política de col·locació l'envia al nucli de treball amb menys càrrega.
- Fluxos compactes i recepció gestionada: `TcpStream` no reté cap búfer del nucli quan està inactiu; la manilla, el propietari compartit del controlador i del pool, i una finestreta de recepció opcional caben en un estat d'uns 128 bytes o menys. `recv_managed` lloga un bloc del pool del controlador, `AsyncReadManaged::fill_buf` i `consume` llegeixen directament sobre aquest bloc, i el bloc es retorna quan la finestreta queda buida.
- Escriptura zero-còpia sota demanda: `AsyncWriteRent::write` sempre segueix el camí normal d'enviament; `write_zc` tria explícitament zero-còpia, i quan la càrrega arriba a `SEND_ZC_THRESHOLD` (4096 bytes) es confia a l'enviament zero-còpia del controlador, mentre que les càrregues més petites es copien al nucli, evitant el cost de registració i callback de completació per a trameses petites.
- Duplex complet amb dues meitats i zero atòmiques: `split` presta `ReadHalf` i `WriteHalf` sense fer cap assignació ni incrementar el comptador de referències; `into_split` entrega dues meitats de propietat que cadascuna reté el vigilant compartit, de manera que la lectura i l'escriptura poden fer-se simultàniament, i la manilla es tanca en destruir l'última meitat. `OwnedReadHalf::reunite` reuneix les dues meitats del mateix flux en un `TcpStream` i enduu la finestreta de recepció no consumida; un emparellament entre fluxos diferents retorna un `ReuniteError` amb les dues meitats.

## Control per caràcters

| Caràcter | Estat  | Funció                                                                                                 |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Construcció per defecte | Sense caràcters | Vinculació, connexió, escoltat, separació i enviament-recepció locals, sense dependència de [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | No per defecte | Afegeix `TcpListener::serve_dispatch` i `TcpError::Mesh`, i introdueix la dependència de [hio_mesh](https://docs.rs/hio_mesh) |

## Estructura del mòdul

- `src/lib.rs`: declaracions del mòdul i reexportació a l'arrel del crate.
- `src/error.rs`: branques d'error de `TcpError`: `Net`, `Io`, `Closed`, `ManagedPending` i `Mesh`, així com la conversió a `std::io::Error`.
- `src/sock.rs`: constructor de `TcpSock` i fluxos de vinculació i connexió.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` i tres bucles d'acceptació.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, finestreta de recepció gestionada i enviament adaptatiu.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, vigilant compartit intern i `ReuniteError`.
- `examples/tcp_echo.rs`: demostració completa amb escoltat de reús, vinculació per a perforació de NAT, eco de meitats separades i lectura gestionada.

## Exemples d'ús

L'exemple complet i executable següent correspon a `examples/tcp_echo.rs`:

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

## Context de disseny

Un descriptor només es pot registrar un cop, i aquesta restricció determina la forma de la interfície. El `bind` de `TcpSock` consumeix i retorna a si mateix; vincular un valor ja vinculat retorna `InvalidInput`; `listen` i `connect` agafen la manilla per valor, i el cridant no pot continuar utilitzant-la després de la transferència. Els tres passos necessaris per a la perforació de NAT queden fixats: opcions de reús, vinculació de l'adreça local, connexió amb el punt extrem.

Quan diversos escoltadors vinculen la mateixa adreça, el nucli del sistema es fa càrrec de distribuir les connexions noves per cues diferents; la distribució entre nuclis no genera cap transferència de dades. `accept_unbound` retorna una manilla no registrada, de manera que la política de col·locació pot veure l'adreça objectiu abans que qualsevol nucli en prengui el control; `serve_dispatch` passa la manilla directament al nucli de treball, evitant el va-i-vén de registrar primer al nucli receptor i després migrar.

El flux endarrerix els bufeixos de nucli fins que realment es fan necessaris. La rebuda gestionada fa servir blocs de la piscina per a una lectura; la finestra els retorna immediatament quan els consumeix, i les connexions inactives no ocupen blocs; les lectures normals continuen prestant els bufeixos del cridant. L'enviament zero-còpia requereix registrar memòria i esperar la completació; el cost fix sobre càrregues petites no compensa, per la qual cosa `write_zc` commuta entre zero-còpia i còpia segons `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` no participa d'aquesta commutació i sempre segueix l'enviament normal.

La partició només es produeix dins d'un sol nucli. La meitat prestada no manté cap comptador de referències; la meitat de propietat comparteix una guarda amb `Rc`, i quan l'última meitat es descostreu, s'allibera de forma síncrona. Els sentits de lectura i escriptura són independents, però la capa de preparació només manté un sol esperant per sentit; dues tasques no poden esperar el mateix sentit simultàniament. La guarda allibera el mànec de forma síncrona al fil que crida mitjançant `sock_drop`, sense assignar tasques, sense dependre d'un executor i sense fugides.
