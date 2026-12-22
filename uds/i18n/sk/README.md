[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Unix doménová soketová vrstva hio. Nad cestovým rozhraním `UdsDriver` v [hio_trait](https://docs.rs/hio_trait) poskytuje pripojené prúdy, počuovaťateľa a čítacie a zápisové polovice a integruje lokálnu IPC, SSH Agent a iné komunikácie v rámci jedného stroja do jednójadrového udalostného slučka.

Rozhranie prijíma len `Path`, neukazuje typy deskriptorov, štruktúry adries ani platformové konštanty; všetky schopnosti nižšej úrovne sú delegované na ovládač, v krate neexistuje ani riadok platformovo podmieneného kompilovania a nezávisí na TCP, UDP, DNS, súboroch ani synchronných balíkoch.

Spracovanie handleov podľa vlastníctva: `connect`, `accept` a `accept_unbound` vracajú registrované alebo neregistrované handle; `close().await` čaká, kým vodič dokončí uzavretie, a vráti chybu; deštruktor cez `sock_drop` synchronne uvoľní handle na volajúcom vlákne s nulovou alokáciou. Obe polovičky vzniknuté rozštiepením zdieľajú toho istého strážcu; pripojenie sa uzavrie až pri deštruke poslednej polovičky, preto nie je potrebný atómový počítadlo ani uzamykavací mechanizmus.

## Kľúčové vlastnosti

- Viazanie ciest a zastarané cesty: `UnixListener::bind` a `bind_with_backlog` odovzdajú cestu len `UdsDriver::uds_bind`. Či je zastaraný záznam možné vyčistiť, rozhoduje ovládač; toto balíčko nikdy nezvážene smaže súbory, preto nepreje soku, ktorý práve počuje, ani nesúvisiaci súbor.
- Dva druhy prijímacích slučkov: `accept_unbound` vráti neregistrovaný deskriptor, volajúca strana ho môže prebrať na tomto jadre alebo najprv odovzdať stratégie umiestňovania; `accept` preberá na tomto jadre; `serve` spracúva spojenia sériovo na mieste; `serve_concurrent` odvodí jednu úlohu na tomto jadre pre každé spojenie, pomalý spracovateľ nepridržiava prijímací slučka.
- Preníkanie a rozdelenie vlastníctva: `split` požičia `ReadHalf` a `WriteHalf`, nealokuje, nezvyšuje referenčné počítadlo; `into_split` odovzdá dve vlastniace polovice, ktoré každý majú zdieľaného strážcu, čítanie a zápis môžu prebiehať súčasne v dvoch úlohách, deskriptor sa uzavrie pri deštrukcii poslednej polovice. `OwnedReadHalf::reunite` zlúči obe polovice toho istého prúdu späť do `UnixStream`, spájanie medzi rôznymi prúdmi vráti `ReuniteError`, ktorý nesie obe polovice.
- Voliteľné odovzdávanie deskriptorov: keď ovládač implementuje `UdsHandlePassDriver`, `send_with_handle` a `recv_with_handle` atomovo odošlú a prejímajú natívny deskriptor v jednej správe, čo slúži na odovzdanie otvoreného súboru alebo soketu procesu na rovnakom stroji.

## Štruktúra modulov

- `src/lib.rs`: deklarácie modulov a opätovný export z koreňa crate.
- `src/error.rs`: zlyhané vetvy `Net`, `Io`, `Closed` pre `UdsError` a prevod na `std::io::Error`.
- `src/stream.rs`: `UnixStream`, pripájanie a preberanie, uzavretie, prenos handleov a synchronné uvoľnenie handleov pri deštruke.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` a dva druhy prijímacích slučkov.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, interný zdieľaný strážca a `ReuniteError`.
- `examples/uds_agent.rs`: ukážka simulácie požiadaviek a odpovedí SSH Agent s dĺžkovým predponovým rámom.

## Príklady použitia

Nasledujúci kompletný a vykonateľný príklad zodpovedá `examples/uds_agent.rs`, beží na deterministickom pamäťovom pozadí a na všetkých platformách sa správa jednotne:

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

## Pozadie dizajnu

Lokálne prúdy nemajú sieťovú adresu, majú len cestu. Po zjednotení adresy na `Path` volajúca strana nepotrebuje poznať typ deskriptora, kódovanie `sockaddr_un` ani platformové konštanty; viazanie, počuovanie, prijímanie a pripojenie sú celé na `UdsDriver`, v krate preto neexistuje platformovo podmienené kompilovanie.

Semantika zastaraných ciest sa zveruje ovládaču, pretože len on pozná príčiny zlyhania viazania na danej platforme. macOS a Linux môžu najprv pomocou skúšobného spojenia odlíšiť „nikto nepočuje" od „súbor je stále v použití", pravidlá `AF_UNIX` v Windows sú iné; keby `hio_uds` sám zavolal `remove_file`, mohol by zmazať cestu, ktorá práve počuje, alebo nesúvisiaci súbor.

Uzávieranie je lineárne. Explicitné `close().await` čaká na dokončenie vodičom a vráti chybu; deštruktor cez `sock_drop` synchronne uvoľní handle na volajúcom vlákne s nulovou alokáciou, bez závislosti od executora, a ani jedna z dvoch ciest nevyteká deskriptor. Rozštiepenie sa deje iba v rámci jedného jadra: požičaná polovička je len dve zdieľané referencie; polovička s vlastníctvom zdieľa jedného strážcu prostredníctvom `Rc` a posledná polovička sa synchronne uvoľní pri deštruke. Čítanie a zapisovanie sú navzájom nezávislé, ale vrstva pripravenosti udržiava pre každý smer iba jedného čakajúceho; dve úlohy nemôžu súčasne čakať na ten istý smer.
