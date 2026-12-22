[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Unix domenski sloj socketa za hio. Iznad sučelja putanje `UdsDriver` iz [hio_trait](https://docs.rs/hio_trait) pruža spojene tokove, slušatelje i polovice za čitanje/pisanje, te lokalnu IPC, SSH Agent i sličnu komunikaciju unutar istog uređaja svrstava u event loop s jednim jezgrom.

Sučelje prepoznaje samo `Path`, ne otkriva tip opisnika, strukturu adrese niti platformske konstante; sve pozadinske mogućnosti delegiraju se na drajver, unutar cratea nema niti jednog reda platformsko-uvjetne kompilacije, niti ovisnosti o TCP, UDP, DNS, datotekama ili sinkronim paketima.

Ručkama se upravlja prema vlasništvu: `connect`, `accept` i `accept_unbound` predaju registrirane ili još neregistrirane ručke, `close().await` čeka da upravljački program dovrši zatvaranje i vraća pogrešku, a destruktor putem `sock_drop` sinkrono oslobađa ručku u niti pozivatelja, bez alokacija. Dvije polovice nastale razdvajanjem dijele istog čuvara; veza se zatvara tek kada se uništi posljednja polovica, pa nema potrebe za atomskim brojanjem ni zaključavanjem.

## Ključne značajke

- Vezanje putanje i zastarjele putanje: `UnixListener::bind` i `bind_with_backlog` putanju samo predaju `UdsDriver::uds_bind`. Je li zastarjela stavka oporavljiva, procjenjuje drajver; ovaj paket nikada ne briše datoteke na slijepo, pa ne prekriva niti aktivno slušajući niti nepovezuju se datoteku.
- Dvije vrste primaćih petlji: `accept_unbound` vraća neregistriranu ručku, pozivatelj je može preuzeti na ovom jezgri ili predate strategiji smještanja; `accept` preuzima na ovom jezgri; `serve` serialno obrađuje veze na licu mjesta; `serve_concurrent` za svaku vezu odvaja jednu zadaću na ovom jezgri, pa sporiji procesori ne zadržavaju primaću petlju.
- Posuđivanje i razdvajanje vlasništva: `split` posuđuje `ReadHalf` i `WriteHalf` bez alociranja i bez povećavanja brojača referenci; `into_split` predaje dvije polovice s vlastitim zajedničkim gardom, čitanje i pisanje mogu se istovremeno odvijati u dvije zadaće, a ručka se zatvara kad se destruira zadnja polovica. `OwnedReadHalf::reunite` spaja dvije polovice istog toka natrag u `UnixStream`, pariranje između različitih tokova vraća `ReuniteError` s dvije polovice.
- Opcionalno predavanje ručaka: kada drajver implementira `UdsHandlePassDriver`, `send_with_handle` i `recv_with_handle` u jednoj poruci atomska predaju i prime nativni opisnik, što služi za predavanje otvorene datoteke ili socketa procesu na istom uređaju.

## Struktura modula

- `src/lib.rs`: deklaracije modula i re-izvođenje s vrha cratea.
- `src/error.rs`: grane neuspjeha `UdsError` — `Net`, `Io`, `Closed`, te konverzija u `std::io::Error`.
- `src/stream.rs`: `UnixStream`, povezivanje i preuzimanje, zatvaranje, prosljeđivanje ručaka te sinkrono oslobađanje ručke prilikom uništavanja.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` i dvije vrste primaćih petlji.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, interni zajednički gardi i `ReuniteError`.
- `examples/uds_agent.rs`: simulirani SSH Agent demo s zahtjevom i odgovorom s okvirema s prefiksom duljine.

## Primjeri upotrebe

Sljedeći je potpuno pokretan primjer odgovarajući `examples/uds_agent.rs`, pokreće se na determinističkom memorijskom pozadinskog sloja, s istom ponašanja na svim platformama:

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

## Pozadina dizajna

Lokalni tokovi nemaju mrežnu adresu, samo putanju. Nakon ujednačavanja adrese u `Path`, pozivatelj ne mora znati tip opisnika, kodiranje `sockaddr_un` niti platformske konstante; vezanje, slušanje, primanje i spajanje sve leži na `UdsDriver`, pa unutar cratea nema platformsko-uvjetne kompilacije.

Semantika zastarjelih putanja prepustena je drajveru jer samo drajver zna razloge neuspjeha vezanja na ovoj platformi. macOS i Linux mogu jednim isprobavnim spajanjem razlučiti "nema tko sluša" i "datoteka je još u upotrebi", a pravila Windowsa za `AF_UNIX` su drugačija; da je `hio_uds` sam uklonio datoteku, mogao bi obrisati putanju u tijeku slušanja ili nepovezuju se datoteku.

Zatvaranje je linearno. Eksplicitni `close().await` čeka da upravljački program dovrši postupak i vraća pogrešku; destruktor putem `sock_drop` sinkrono oslobađa ručku u niti pozivatelja, bez alokacija i bez oslanjanja na izvršitelj, pa niti jednom od te dvije putanje ne cure deskriptori. Razdvajanje se događa samo unutar jedne jezgre: posuđene polovice samo su dvije dijeljene reference, a vlasničke polovice pomoću `Rc` dijele jednog čuvara, pri čemu se oslobađanje sinkrono događa kada se uništi posljednja polovica. Smjerovi čitanja i pisanja međusobno su neovisni, ali sloj spremnosti za svaki smjer zadržava samo jednog čekača, pa dva zadatka ne mogu istodobno čekati spremnost u istom smjeru.
