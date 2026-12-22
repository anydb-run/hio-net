[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Sloj Unix domenskih soketa u hio-u. Iznad putanjskog interfejsa `UdsDriver` iz [hio_trait](https://docs.rs/hio_trait) pruža uspostavljene tokove, slušalice i polovine za čitanje/pisanje, skupljajući komunikaciju unutar iste mašine — poput lokalne IPC i SSH Agenta — u event petlju sa jednim jezgrom.

Interfejs prepoznaje isključivo `Path`; ne izlaže tipove deskriptora, strukture adresa niti platformske konstante. Sve pozadinske mogućnosti potpuno su poverene driver-u — u crate-u ne postoji nijedna linija platformski uslovnog kompajliranja, niti zavisnost od TCP, UDP, DNS, fajlova ili sinhronih paketa.

Рукла се управљају према власништву: `connect`, `accept` и `accept_unbound` предају регистроване или још нерегистроване руке, `close().await` чека да погон заврши затварање и враћа грешку, а декомпозиција преко `sock_drop` синхрно ослобађање руку без алације на нити позивача. Раздвојена два пола деле исти чувар, па се веза затвара тек када се декомпозицује последњи пол, те није потребан ни атомски бројач ни брло.

## Ključne karakteristike

- Bindovanje putanje i zastarele putanje: `UnixListener::bind` i `bind_with_backlog` samo prebacuju putanju na `UdsDriver::uds_bind`. Driver odlučuje da li je zastarela stavka otklonjiva; ovaj paket nikada ne briše fajlove slepo, pa ne može da prepiše socket koji trenutno sluša niti nepovezan fajl.
- Dve vrste petli za prihvatanje: `accept_unbound` vraća ručku koja još nije registrovana; pozivač može da je preuzme na tekućem jezgru ili prvo da je prebaci na strategiju smeštaja. `accept` preuzima ručku na tekućem jezgru. `serve` obrađuje veze serijski na licu mesta. `serve_concurrent` za svaku vezu izdvaja zadatak na tekućem jezgru, pa spor proceser ne usporava petlju za prihvatanje.
- Pozajmica i podela vlasništva: `split` pozajmljuje `ReadHalf` i `WriteHalf` bez alociranja i bez uvećavanja broja referenci; `into_split` izdaje dve polovine sa vlasništvom, pri čemu svaka drži zajednički čuvar. Čitanje i pisanje mogu se odvijati istovremeno u dva zadatka, a ručka se zatvara kad se razgradi poslednja polovina. `OwnedReadHalf::reunite` spaja dve polovine istog toka nazad u `UnixStream`, a uparivanje između različitih tokova vraća `ReuniteError` koji sadrži obe polovine.
- Opciono predavanje ručki: kad driver implementira `UdsHandlePassDriver`, `send_with_handle` i `recv_with_handle` atomski šalju i primaju native deskriptore u jednoj poruci, čime se otvoreni fajl ili socket predaje procesu na istoj mašini.

## Struktura modula

- `src/lib.rs`: Deklaracije modula i ponovno izvoz sa korena crate-a.
- `src/error.rs`: Grane za neuspeh kod `UdsError` — `Net`, `Io`, `Closed` — i konverzija ka `std::io::Error`.
- `src/stream.rs`: `UnixStream`, веза и преузимање, затварање, пренос руку, као и синхрно ослобађање руку при декомпозицији.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` i dve vrste petli za prihvatanje.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, interni zajednički čuvar i `ReuniteError`.
- `examples/uds_agent.rs`: Demonstracija simuliranog SSH Agenta — traženja i odgovori u okvirima sa dužinom u prefiksu.

## Primer upotrebe

Sledeći kompletni, pokretan primer odgovara `examples/uds_agent.rs`; radi na determinističkom memorijalnom backendu i ponaša se identično na svim platformama:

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

## Kontekst dizajna

Lokalni tok nema mrežnu adresu, već samo jednu putanju. Nakon što se adresa ujednači u `Path`, pozivač ne mora da zna tip deskriptora, način kodiranja `sockaddr_un` niti platformske konstante; bindovanje, slušanje, prihvatanje i uspostavljanje veze u potpunosti leže na `UdsDriver`, pa u crate-u ne postoji platformska uslovna kompilacija.

Semantiku zastarelih putanja driveru ostavljamo jer samo on zna razloge neuspeha bindovanja na datoj platformi. Na macOS-u i Linux-u može se prvo izvršiti probna veza da se razdvoji „niko ne sluša" od „fajl se još koristi"; pravila `AF_UNIX` na Windows-u opet su drugačija. Da `hio_uds` samostalno pozove `remove_file`, mogao bi obrisati putanju koja trenutno sluša ili nepovezan fajl.

Затварање је линеарно. Експлицитни `close().await` чека да погон заврши и враћа грешку; декомпозиција преко `sock_drop` синхрно ослобађање руку без алације на нити позивача, без зависности од извршиоца, и ниједна путања не цури дескрипторе. Раздвајање се дешава само у оквиру једног језгра: позајмљени пол чине само две заједничке референце; пол власништва користи `Rc` за делење једног чувара, и последњи пол синхрно ослобађање при декомпозицији. Смјер читања и смјер писања су независни један од другог, али слој спремног стања чува само једног чекаоца по смеру, и два задатка не могу истовремено да чекају исти смер.
