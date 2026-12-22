[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Vrstva UNIX doménových socketů pro hio. Nad rozhraním cesty `UdsDriver` v [hio_trait](https://docs.rs/hio_trait) poskytuje připojené streamy, naslouchače a poloviny čtení i zápisu a zastrkává místní IPC, SSH Agent a podobnou komunikaci v rámci jednoho stroje do event loopu jednoho jádra.

Rozhraní přijímá pouze `Path`, neznezrazuje typy deskriptorů, adresní struktury ani platformové konstanty; veškeré základní schopnosti jsou svěřeny driverovi, v crate není ani jeden řádek podmíněného kompilování dle platformy a nezávisí na TCP, UDP, DNS, souborech ani synchronizačních balicích.

Handle se řídí podle vlastnictví: `connect`, `accept` a `accept_unbound` předávají zaregistrované či dosud neregistrované handle, `close().await` počká, dokud ovladač dokončí uzavření, a vrátí chybu; destruktor pak přes `sock_drop` uvolní handle synchronně na volacím vláknu s nulovou alokací. Dvě poloviny vzniklé rozdělením sdílejí jeden strážce a spojení se uzavře až při destrukci té poslední – atomický čítač ani zámecká ochrana nejsou potřeba.

## Klíčové vlastnosti

- Vazba cesty a zastaralé cesty: `UnixListener::bind` i `bind_with_backlog` pouze předají cestu do `UdsDriver::uds_bind`. Zda lze zastaralý záznam uvolnit rozhoduje driver; tento paket nikdy neodstraní soubor slepě, a tím nemůže přepsat naslouchající socket ani nesouvisející soubor.
- Dva typy akceptačních smyček: `accept_unbound` vrací ještě neregistrovaný handle, volající může v aktuálním jádře převzít, ale může ho nejdřív svěřit strategii umístění; `accept` přebírá v aktuálním jádře; `serve` zpracovává spojení sériově na místě; `serve_concurrent` pro každé spojení odvozuje jeden úkol v aktuálním jádře, pomalý procesor tak nebrzdí akceptační smyčku.
- Rozdělení odkazem i vlastnictvím: `split` zapůjčí `ReadHalf` i `WriteHalf`, nic nepřiřazuje a referenční počítadlo nezvyšuje; `into_split` předá dvě poloviny s vlastnictvím, které samostatně drží sdílený guard – čtení i zápis mohou probíhat současně ve dvou úkolech, handle se uzavře při destrukci poslední poloviny. `OwnedReadHalf::reunite` sloučí dvě poloviny stejného streamu zpět do `UnixStream`, spárování napříč streamy vrátí `ReuniteError` s oběma polovinami.
- Volitelné předávání handle: když driver implementuje `UdsHandlePassDriver`, `send_with_handle` i `recv_with_handle` v jedné zprávě atomicky odesílají a přijímají nativní deskriptory, slouží k předání otevřeného souboru nebo socketu procesům na stejném stroji.

## Struktura modulů

- `src/lib.rs`: deklarace modulů a přeexportování z kořene crate.
- `src/error.rs`: větvě selhání `UdsError` – `Net`, `Io`, `Closed` – a konverze do `std::io::Error`.
- `src/stream.rs`: `UnixStream`, připojení a převzetí, uzavření, předání handle a synchronní uvolnění handle při destrukci.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` a dva typy akceptačních smyček.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, interní sdílený guard a `ReuniteError`.
- `examples/uds_agent.rs`: demonstrace dotaz–odpověď simulovaného SSH Agentu s rámy s předponou délky.

## Příklad použití

Následující kompletní a spustitelný příklad odpovídá `examples/uds_agent.rs`, běží na deterministickém paměťovém backendu, na všech platformách se chová stejně:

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

## Pozadí návrhu

Místní stream nemá síťovou adresu, jen cestu. Po sjednocení adresy do `Path` volající nemusí znát typ deskriptoru, způsob kódování `sockaddr_un` ani platformové konstanty; vazba, naslouchání, akceptace i připojení spadají celé na `UdsDriver`, v crate tedy chybí podmíněné kompilování dle platformy.

Sémantiku zastaralých cest svěřujeme driverovi, protože jen ten zná příčiny selhání vazby na dané platformě. macOS i Linux nejdřív rozliší jednou zkušební spojení „neslouší nikdo" od „soubor je stále v provozu"; pravidla `AF_UNIX` na Windows jsou jiná; kdyby `hio_uds` sám zavolal `remove_file`, mohl by smazat cestu, která právě naslouchá, nebo nesouvisející soubor.

Uzavírání je lineární. Explicitní `close().await` počká na dokončení ovladače a vrátí chybu; destruktor přes `sock_drop` uvolní handle synchronně na volacím vláknu bez alokací a nezávisle na executoru – na žádné z obou cest nedojde k úniku deskriptorů. Rozdělování probíhá pouze uvnitř jednoho jádra: zapůjčené poloviny jsou jen dvě sdílené reference; poloviny s vlastnictvím sdílejí jeden strážce přes `Rc` a poslední polovina uvolní synchronně při destrukci. Směry čtení a zápisu jsou nezávislé, ale vrstva readiness drží pro každý směr pouze jednoho čekajícího, takže dva úkoly nemohou čekat na stejný směr zároveň.
