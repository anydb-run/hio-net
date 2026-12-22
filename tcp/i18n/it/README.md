[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Il livello TCP di hio. Si poggia sulla base socket di [hio_net](https://docs.rs/hio_net) e offre un costruttore di socket lineare, un listener, un flusso connesso e le due metà scisse, raccogliendo bind, connect, ricezione e invio in un singolo ciclo di eventi single-core.

L'interfaccia è progettata attorno al concetto di ownership: i metodi di configurazione consumano e restituiscono il costruttore, `bind`, `listen` e `connect` passano il handle per valore, le due metà scisse condividono lo stesso descrittore e chiudono la connessione quando l'ultima metà viene distrutta. In questo modo lo stesso socket non viene mai registrato due volte e tra le metà non sono necessari contatori atomici né lock.

La chiusura segue due tracce: l'esplicito `close().await` attende il completamento del driver e restituisce l'errore di chiusura; il destructore, tramite `sock_drop`, rilascia in modo sincrono il handle sul thread principale con zero allocazioni, senza bloccare il loop di eventi.

## Caratteristiche principali

- Riutilizzo del binding tramite hole-punching: `TcpSock` imposta le opzioni di riutilizzo con `set_reuse_addr` e `set_reuse_port`; `bind` apre e associa l'indirizzo locale, `connect` stabilisce la connessione direttamente sul handle già associato, così la porta locale non varia prima né dopo la connessione. In assenza di binding, `connect` apre un handle nuovo per ciascun indirizzo candidato, rilasciando in modo sincrono quello fallito prima di tentare il successivo; `connect_with` fa partire il primo payload insieme alla handshake e restituisce il buffer su tutti i percorsi di fallimento.
- Listener a doppia modalità: `TcpListener::bind_reused` abilita simultaneamente il riutilizzo di indirizzo e porta, permettendo a più core di associarsi allo stesso indirizzo mentre il kernel distribuisce le nuove connessioni alle rispettive code; `TcpListener::bind` abilita solo il riutilizzo dell'indirizzo, utile per un server in restart che deve recuperare direttamente la porta originale. `accept_unbound` restituisce un handle non ancora registrato, `accept` lo prende in carico sul core corrente, `serve` elabora in modo seriale in loco e `serve_concurrent` deriva un task sul core corrente per ogni connessione. Abilitando la feature `mesh`, `serve_dispatch` passa l'handle non registrato a `SockCorePort`, che lo instrada al core di lavoro con carico inferiore secondo la policy di posizionamento.
- Flusso compatto e ricezione managed: `TcpStream` in stato inattivo non detiene buffer del kernel; handle, driver condiviso e owner della pool, oltre a una finestra di ricezione opzionale, occupano uno stato di meno di 128 byte. `recv_managed` affitta un blocco dalla pool del driver; `AsyncReadManaged::fill_buf` e `consume` leggono direttamente su quel blocco, e la finestra viene restituita appena svuota.
- Scrittura zero-copy on-demand: `AsyncWriteRent::write` percorre sempre il percorso di invio standard; `write_zc` seleziona esplicitamente lo zero-copy, delegando al driver l'invio zero-copy quando il payload raggiunge `SEND_ZC_THRESHOLD` (4096 byte); i payload più piccoli vengono comunque copiati nel kernel, evitando l'overhead di registrazione e callback di completamento per frame di piccole dimensioni.
- Full-duplex a zero atomici: `split` prestatà `ReadHalf` e `WriteHalf` senza allocazione né incremento del reference counting; `into_split` cede le due metà ownership con guardi condivisi, permettendo lettura e scrittura simultanee, e il handle viene chiuso quando l'ultima metà viene distrutta. `OwnedReadHalf::reunite` ricompone le due metà dello stesso flusso in un `TcpStream`, recuperando anche la finestra di ricezione non ancora consumata; l'abbinamento tra flussi diversi restituisce un `ReuniteError` contenente entrambe le metà.

## Gate delle feature

| Feature     | Stato   | Funzione                                                                                              |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Build predefinita | Nessuna feature | Bind locale, connessione, listener, split e I/O, senza dipendenze da [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Non predefinita | Aggiunge `TcpListener::serve_dispatch` e `TcpError::Mesh`, introduce la dipendenza da [hio_mesh](https://docs.rs/hio_mesh) |

## Struttura dei moduli

- `src/lib.rs`: dichiarazioni dei moduli e ri-esportazioni dalla radice del crate.
- `src/error.rs`: rami di errore di `TcpError` — `Net`, `Io`, `Closed`, `ManagedPending` e `Mesh` — e conversioni verso `std::io::Error`.
- `src/sock.rs`: costruttore `TcpSock` e flussi di bind e connect.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` e i tre cicli di accept.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, finestra di ricezione managed e invio adattivo.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, guard condiviso interno e `ReuniteError`.
- `examples/tcp_echo.rs`: dimostrazione completa di listener riutilizzabile, bind con hole-punching, echo sulle metà scisse e lettura managed.

## Esempi di utilizzo

Il seguente esempio completo ed eseguibile corrisponde a `examples/tcp_echo.rs`:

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

## Contesto di progettazione

Un descrittore può essere registrato una sola volta; questo vincolo determina la forma dell'interfaccia. Il `bind` di `TcpSock` consuma e restituisce sé stesso: associare di nuovo un valore già associato restituisce `InvalidInput`; `listen` e `connect` prendono il handle per valore, impedendo al chiamante di riusarlo dopo il trasferimento. I tre passaggi necessari per l'hole-punching sono fissati come: impostare le opzioni di riutilizzo, associare l'indirizzo locale, connettere al peer.

Quando il listener associa lo stesso indirizzo, il kernel si occupa di distribuire le nuove connessioni in code distinte: il bilanciamento cross-core non produce alcun trasferimento dati. `accept_unbound` restituisce un handle non ancora registrato, permettendo alla policy di posizionamento di riconoscere l'indirizzo di destinazione prima che qualsiasi core lo prenda in carico; `serve_dispatch` passa il handle direttamente al core di lavoro, eliminando il round-trip di registrazione sul core ricevente e successiva migrazione.

Lo stream ritarda l'uso dei buffer di kernel fino a quando non sono realmente necessari. La ricezione gestita usa blocchi di pool per una singola lettura: una volta consumata la finestra, il blocco viene subito restituito; le connessioni inattive non occupano blocchi. La lettura standard continua a riusare il buffer del chiamante. Lo zero-copy richiede registrazione della memoria e attesa del completamento: l'overhead fisso non è conveniente per payload piccoli, quindi `write_zc` alterna tra zero-copy e copia in base a `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` non partecipa a tale commutazione e percorre sempre l'invio standard.

La divisione avviene solo all'interno di un singolo core. La metà in prestito non detiene un conteggio di riferimenti; la metà di proprietà condivide un guard con `Rc`, e il destructore dell'ultima metà lo rilascia in modo sincrono. Le direzioni di lettura e scrittura sono indipendenti, ma il layer di readiness mantiene un solo waiter per direzione: due task non possono attendere simultaneamente la stessa direzione. Il guard, tramite `sock_drop`, rilascia il handle in modo sincrono sul thread chiamante, senza allocare task, senza dipendere da un executor, senza possibilità di perdita.
