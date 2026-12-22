[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Nivo Unix domenskih vtičnic za hio. Na vmesniku poti `UdsDriver` iz [hio_trait](https://docs.rs/hio_trait) ponuja povezane toke, poslušalnike in polovici branja in pisanja ter lokalno IPC, SSH Agent in drugo komunikacijo znotraj istega stroja vključi v enojedroveno zanko dogodkov.

Vmesnik sprejme le `Path`; ne izpostavlja vrst opisnikov, struktur naslovov niti platformnih konstant; vse podnožne sposobnosti so delegirane gonilniku, v crate-u ni nobene vrstice platformno pogojenega kodiranja in ni odvisnosti od TCP, UDP, DNS, datotek ali sinhronih paketov.

Ročice se upravljajo po lastninskih pravilih: `connect`, `accept` in `accept_unbound` izdajo registrirane ali še neregistrirane ročice, `close().await` počaka, da gonilnik konča zapiranje in vrne napako, razgradnja pa prek `sock_drop` sinhrono sprošča ročico brez alokacij na kličočem nizdu. Polovici, ki ju loči razcepitev, delita istega stražarja; povezava se zapre šele ob razgradnji zadnje polovice, zato atomarnih števcev ali zaklenitev ni treba.

## Glavne značilnosti

- Povezovanje poti in zastarele poti: `UnixListener::bind` in `bind_with_backlog` pot preprosto izročita `UdsDriver::uds_bind`. Ali je zastal vnos obnovljiv, odloča gonilnik; ta paket nikoli ne briše datotek na slepo, zato ne prepiše vtičnice v stanju poslušanja niti nezveze datoteke.
- Dve zanki sprejanja: `accept_unbound` vrne še neregistrirano ročko, kličatelj pa jo lahko prevzame na trenutnem jedru ali najprej izroči postavitveni politiki; `accept` prevzame na trenutnem jedru; `serve` povezave zaporedno obdeluje na mestu; `serve_concurrent` za vsako povezavo izrodi nalogo na trenutnem jedru, počasni obdelovalci zato ne zadržijo zanke sprejanja.
- Posoja in posedovanje z razdelitvijo: `split` posoji `ReadHalf` in `WriteHalf` brez alokacije ali povečanja števila referenc; `into_split` izroči dve posedovanski polovici, ki vsaka nosi skupni varovnik, branje in pisanje pa tečeta sočasno v dveh nalogah, ročka pa se zapre, ko se poruši zadnja polovica. `OwnedReadHalf::reunite` združi dve polovici istega toka nazaj v `UnixStream`; križna povezava med različnima tokoma vrne `ReuniteError` z obema polovicama.
- Izbirno posredovanje ročk: ko gonilnik implementira `UdsHandlePassDriver`, `send_with_handle` in `recv_with_handle` v eni poruki atomarno pošljeta oziroma sprejmata domenske opisnike, kar omogoča izročitev odprtih datotek ali vtičnic procesom na istem stroju.

## Struktura modulov

- `src/lib.rs`: deklaracije modulov in ponovni izvozi s korena crate-a.
- `src/error.rs`: neuspešne veje `UdsError` — `Net`, `Io`, `Closed` — ter pretvorba v `std::io::Error`.
- `src/stream.rs`: `UnixStream`, povezovanje in prevzem, zapiranje, predajanje ročic ter sinhrono sproščanje ročic ob razgradnji.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` in dve zanki sprejanja.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, notranji skupni varovnik in `ReuniteError`.
- `examples/uds_agent.rs`: simulacija SSH agenta z zahtevami in odzivi v okvirih s predznakom dolžine.

## Primer uporabe

Naslednji celosten, lahko zagon primer ustreza `examples/uds_agent.rs`, teče na determinističnem pomnilniškem podlagi in se na vseh platformah obnaša enako:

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

## Ozadje oblikovanja

Lokalni toki nimajo mrežnega naslova, imajo le eno pot. Ko se naslov združi v `Path`, kličatelj ne potrebuje znanja o vrstah opisnikov, kodiranju `sockaddr_un` niti platformnih konstant; povezovanje, poslušanje, sprejemanje in vzpostavljanje povezave so v celoti na `UdsDriver`, zato crate ne vsebuje nobene platformno pogojene kode.

Semantika zastalih poti je prepuščena gonilniku, ker le ta pozna razloge za neuspešna povezovanja na platformi. macOS in Linux najprej z raziskovalno povezavo ločita »nikogar ni v stanju poslušanja« od »datoteka je še v uporabi«, pravila za `AF_UNIX` na Windowsu pa so spet drugačna; če bi `hio_uds` sam izvajal `remove_file`, bi lahko izbrisal pot v stanju poslušanja ali nezvezo datoteko.

Zapiranje je linearno. Javno izveden `close().await` počaka, da gonilnik konča in vrne napako; razgradnja prek `sock_drop` sinhrono sprošča ročico brez alokacij na kličočem nizdu in ne odvisi od izvrševalnika, nobena od dveh poti pa ne pušča opisovalca. Razcepitev se zgodi samo v notranjosti enega jedra: posojena polovica je le dva skupna skliceva; lastninska polovica prek `Rc` deli enega stražarja, ročica pa se sinhrono sproži ob razgradnji zadnje polovice. Smeri branja in pisanja delujeta samostojno, a v sloji pripravljenosti se za vsako smer ohrani le en čakalec, zato dve nalogi ne moreta hkrati čakati iste smeri.
