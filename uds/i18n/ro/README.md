[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Stratul de socluri de domeniu Unix al hio. Construit peste interfața de cale `UdsDriver` din [hio_trait](https://docs.rs/hio_trait), oferă fluxuri conectate, ascultători și jumătăți de citire/scriere, integrând comunicarea locală de pe aceeași mașină (IPC, SSH Agent) într-o buclă de evenimente pe un singur nucleu.

Interfața recunoaște exclusiv `Path`, fără a expune tipuri de descriptori, structuri de adresă sau constante de platformă; toate capacitățile de nivel inferior sunt delegate driverului, nu există nicio linie de compilare condiționată pe platformă în cadrul crate-ului și nu există dependințe pe TCP, UDP, DNS, fișiere sau pachete sincrone.

Manele sunt gestionate pe bază de proprietate: `connect`, `accept` și `accept_unbound` preiau maneje înregistrate sau neînregistrate, `close().await` așteaptă finalizarea închiderii de către driver și returnează o eroare, iar destructorea eliberează sincron, cu alocare zero, în firul apelant, prin `sock_drop`. Cele două jumătăți rezultate din împărțire împărtășesc același gardian, iar conexiunea se închide abia la destructurarea ultimei jumătăți, deci nu este necesară nici o numărare atomică, nici o blocare.

## Caracteristici esențiale

- Asociere pe cale și căi învechite: `UnixListener::bind` și `bind_with_backlog` transmit calea doar către `UdsDriver::uds_bind`. Recuperarea intrărilor învechite este hotărâtă de driver; acest pachet nu elimină niciodată fișiere orb, deci nu suprascrie un soclu aflat în ascultare sau un fișier neconectat.
- Două bucle de acceptare: `accept_unbound` returnează un manej neregistrat, apelatorul poate prelua pe nucleul curent sau îl poate înmâna întâi unei strategii de amplasare; `accept` preia pe nucleul curent; `serve` procesează conexiunile serial pe loc; `serve_concurrent` pornește o sarcină pe nucleul curent pentru fiecare conexiune, astfel un procesator lent nu blochează bucla de acceptare.
- Împrumut și despărțire pe proprietate: `split` împrumută `ReadHalf` și `WriteHalf` fără alocare și fără incrementare a numărului de referințe; `into_split` emite două jumătăți de proprietate, fiecare deținând o gardă partajată, astfel citirea și scrierea pot decurge simultan în două sarcini, iar manaja se închide la distrugerea ultimei jumătăți. `OwnedReadHalf::reunite` reîmbină cele două jumătăți ale aceluiași flux într-un `UnixStream`; împerecherea între fluxuri diferite returnează un `ReuniteError` care conține ambele jumătăți.
- Transfer opțional de manejuri: când driverul implementează `UdsHandlePassDriver`, `send_with_handle` și `recv_with_handle` transmit și primesc atomic descriptori nativi într-o singură mesaje, utilizat pentru a înmâna fișiere sau socluri deja deschise unui proces de pe aceeași mașină.

## Structura modulului

- `src/lib.rs`: declarații de module și reexportări la rădăcina crate-ului.
- `src/error.rs`: ramurile de eșec ale `UdsError` — `Net`, `Io`, `Closed` — și conversia către `std::io::Error`.
- `src/stream.rs`: `UnixStream`, conexiuni și preluare, închidere, transmiterea manejelor și eliberarea sincronă a manejelor la destructurare.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` și cele două bucle de acceptare.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, garda partajată internă și `ReuniteError`.
- `examples/uds_agent.rs`: demonstrație de solicitare-răspuns simulată SSH Agent cu cadre cu lungime prefixată.

## Exemplu de utilizare

Exemplul complet și rulabil de mai corespunde `examples/uds_agent.rs`, rulează pe un backend determinist în memorie, cu comportament identic pe toate platformele:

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

## Contextul designului

Fluxurile locale nu au adresă rețelei, ci doar o cale. Odată ce adresa a fost uniformată pe `Path`, apelatorul nu trebuie să cunoască tipul de descriptor, codificarea `sockaddr_un` sau constantele de platformă; asocierea, ascultarea, acceptarea și conectarea cad toate pe `UdsDriver`, deci nu există compilare condiționată pe platformă în interiorul crate-ului.

Semantica căilor învechite este lăsată în sarcina driverului, deoarece doar driverul cunoaște cauzele eșecului de asociere pe platforma respectivă. Pe macOS și Linux se poate folosi o conexiune de sondaj pentru a distinge „nimeni nu ascultă" de „fișierul este încă în uz", iar regulile `AF_UNIX` de pe Windows diferă; dacă `hio_uds` ar executa `remove_file` pe cont propriu, ar putea șterge o cale aflată în ascultare sau un fișier neconectat.

Închiderea este liniară. `close().await` explicit așteaptă finalizarea de către driver și returnează o eroare; destructorea eliberează sincron, cu alocare zero, manejele în firul apelant, prin `sock_drop`, fără a depinde de executor, și niciuna dintre cele două căi nu scapă descriptori. Împărțirea are loc doar într-un fir unic: jumătatea împrumutată constă din două referințe partajate; jumătatea de proprietate împărtășează un gardian prin `Rc`, iar eliberarea sincronă are loc la destructurarea ultimei jumătăți. Direcțiile de citire și de scriere sunt fiecare independente, dar la nivelul de gata fiecare direcție reține un singur așteptor, iar două sarcini nu pot aștepta simultan aceeași direcție.
