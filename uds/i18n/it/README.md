[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Il layer Unix Domain Socket di hio. Si posiziona sopra l'interfaccia per percorso di `UdsDriver` di [hio_trait](https://docs.rs/hio_trait) e fornisce stream connessi, listener e metà di lettura/scrittura, riunendo in un event loop a singolo core le comunicazioni in-processo locale come IPC e SSH Agent.

L'interfaccia accetta solo `Path`, senza esporre tipi di descrittore, strutture di indirizzo o costanti di piattaforma; tutte le capacità sottostanti sono delegate al driver. Nel crate non esiste una riga di compilazione condizionale di piattaforma e non si dipendono da pacchetti TCP, UDP, DNS, file o sincronizzazione.

Gli handle sono gestiti per ownership: `connect`, `accept` e `accept_unbound` restituiscono handle già registrati o non ancora registrati; `close().await` attende che il driver completi la chiusura e restituisce un errore; il distruttore, tramite `sock_drop`, rilascia in modo sincrono senza allocazione nel thread chiamante. Le due metà risultanti dalla split condividono la stessa guardia e la connessione viene chiusa solo quando viene distrutta l'ultima metà, per cui non è necessario né un contatore atomico né un lock.

## Caratteristiche principali

- Binding per percorso e percorsi obsoleti: `UnixListener::bind` e `bind_with_backlog` passano solo il percorso a `UdsDriver::uds_bind`. È il driver a stabilire se le voci obsolete siano ripulibili; il pacchetto non elimina mai file alla cieca, quindi non sovrascriverà mai un socket in ascolto né un file estraneo.
- Due cicli di accept: `accept_unbound` restituisce un handle non ancora registrato, che il chiamante può assumere sul core corrente oppure affidare prima a una policy di placement; `accept` assume sul core corrente; `serve` elabora le connessioni in modo seriale in loco; `serve_concurrent` genera un task sul core corrente per ogni connessione, così i handler lenti non bloccano il ciclo di accept.
- Split per borrow e per ownership: `split` presterà `ReadHalf` e `WriteHalf` senza allocare né incrementare il conteggio di riferimenti; `into_split` restituisce due metà ownership che detengono ciascuna una guard condivisa, permettendo lettura e scrittura in parallelo su due task, con la chiusura dell'handle al drop dell'ultima metà. `OwnedReadHalf::reunite` ricomporta le due metà dello stesso stream in un `UnixStream`; l'abbinamento tra stream diversi restituisce un `ReuniteError` contenente entrambe le metà.
- Trasferimento opzionale di handle: quando il driver implementa `UdsHandlePassDriver`, `send_with_handle` e `recv_with_handle` inviano e ricevono in modo atomico descrittori nativi all'interno di un singolo messaggio, utili per passare a un processo sulla stessa macchina un file o un socket già aperti.

## Struttura dei moduli

- `src/lib.rs`: dichiarazioni dei moduli e ri-esportazione a livello radice del crate.
- `src/error.rs`: rami di errore di `UdsError` — `Net`, `Io`, `Closed` — e conversione verso `std::io::Error`.
- `src/stream.rs`: `UnixStream`, connessione e takeover, chiusura, passaggio di handle e rilascio sincrono degli handle nel distruttore.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` e i due cicli di accept.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, guard interna condivisa e `ReuniteError`.
- `examples/uds_agent.rs`: demo di richiesta-risposta di un SSH Agent simulato con frame a lunghezza prefissata.

## Esempio di utilizzo

Il seguente esempio completo ed eseguibile corrisponde a `examples/uds_agent.rs`, gira su un backend in memoria deterministico e si comporta in modo identico su tutte le piattaforme:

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

## Contesto progettuale

Gli stream locali non hanno un indirizzo di rete, solo un percorso. Una volta uniformato l'indirizzo a `Path`, il chiamante non deve conoscere né il tipo di descrittore, né la codifica di `sockaddr_un`, né le costanti di piattaforma; binding, listening, accept e connect sono tutti delegati a `UdsDriver`, motivo per cui nel crate non compaiono compilazioni condizionali di piattaforma.

La semantica dei percorsi obsoleti è delegata al driver, perché solo quest'ultimo conosce le cause di fallimento del binding sulla piattaforma. Su macOS e Linux si può prima effettuare una connessione di探查 per distinguere «nessun ascolto» da «file ancora in uso»; su Windows le regole di `AF_UNIX` sono differenti; se `hio_uds` eseguesse di proprio `remove_file`, rischierebbe di eliminare un percorso in ascolto o un file estraneo.

La chiusura è lineare. L'esplicito `close().await` attende che il driver completi e restituisce un errore; il distruttore, tramite `sock_drop`, rilascia gli handle in modo sincrono senza allocazione nel thread chiamante, senza dipendere dall'esecutore, e nessuna delle due vie provoca perdita di descrittori. La split avviene solo all'interno di un singolo core: la metà in prestito è costituita semplicemente da due riferimenti condivisi; la metà in ownership condivide una guardia tramite `Rc` e il rilascio sincrono avviene quando viene distrutta l'ultima metà. Le direzioni di lettura e scrittura sono indipendenti, ma lo strato di readiness mantiene un solo attendente per ciascuna direzione e due task non possono attendere simultaneamente la stessa direzione.
