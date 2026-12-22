[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

A hio Unix doménszoket-rétege. A [hio_trait](https://docs.rs/hio_trait) `UdsDriver` útvonal-interface alapján csatlakoztatott streameket, figyelőket és olvasási/írási feleket biztosít, és a helyi IPC, SSH Agent és hasonló, egyetlen gépen belüli kommunikációkat egyetlen magon futó eseménykörbe integrál.

A felület kizárólag `Path`-ot fogad el, deskriptortípusokat, címstruktúrákat és platform-állandókat nem tesz közzé; az alsó réteg kapacitása teljes egészében a driverre települ, a crate-ban nincs egyetlen platform-feltételes fordítási sor sem, és nem függ TCP-, UDP-, DNS-, fájl- vagy szinkron csomagoktól.

A markotókat az ownership szerint kezeljük: a `connect`, `accept` és `accept_unbound` regisztrált vagy még nem regisztrált markotókat ad át, a `close().await` addig várakozik, amíg a hajtó befejezi a lezárást, majd hibát ad vissza, a dekonstruktor pedig a `sock_drop` révén nulla memóriakiosztással szinkronban adja fel a markotót a hívó szálon. A felhasított két fele ugyanazt a guard-ot osztja meg, és csak az utolsó fel dekonstrukciója zárja le a kapcsolatot, így nem szükséges atomi számláló vagy zárszín.

## Fő jellemzők

- Útvonal-kötés és elavult útvonalak: az `UnixListener::bind` és a `bind_with_backlog` kizárólag az útvonalat adja át a `UdsDriver::uds_bind`-nek. Az elavult bejegyzések visszanyerhetőségét a driver dönti el; a csomag soha nem töröl vakon fájlokat, ezért nem ír felül egy figyelésben lévő szoketet vagy idegen fájlt.
- Két fogadási ciklus: az `accept_unbound` még nem regisztrált kezelőt ad vissza, a hívó az aktuális magon átveheti, vagy előbb elhelyezési stratégiának adja át; az `accept` az aktuális magon veszi át; a `serve` helyben, sorban kezeli a kapcsolatokat; a `serve_concurrent` minden kapcsolathoz külön magon futó feladatot indít, így a lassú feldolgozó nem lassítja a fogadási ciklust.
- Hitel- és tulajdonlás-alapú szétválasztás: a `split` hitelt ad az `ReadHalf` és a `WriteHalf` feléből, nem allokuje, nem növeli a referenciaszámot; az `into_split` két, mindegyik saját megosztott őrös (guard) rendelkező tulajdonlás-alapú felet ad, az olvasás és írás két külön feladatban egyszerre zajlik, a kezelő pedig az utolsó fél destruktálásakor záródik le. Az `OwnedReadHalf::reunite` ugyanabban a streamben lévő két felet visszakapcsol `UnixStream`-má, a streamek közötti párosítás pedig a két felet tartalmazó `ReuniteError`-t ad vissza.
- Opcionális kezelőátadás: ha a driver implementálja a `UdsHandlePassDriver`-t, a `send_with_handle` és a `recv_with_handle` egyetlen üzeneten belül atomikusan küldi és fogadja a natív deskriptorokat, így egy megnyitott fájlt vagy szoketet átadhat ugyanazon gépen futó processzusoknak.

## Moduláris szerkezet

- `src/lib.rs`: modul-nyilatkozatok és a crate gyökér-újexportálások.
- `src/error.rs`: az `UdsError` hibaágai: `Net`, `Io`, `Closed`, valamint a `std::io::Error`-re való konvertálás.
- `src/stream.rs`: `UnixStream`, kapcsolat és átvezetés, lezárás, markotó-átadás, valamint dekonstrukció alkalmával történő szinkron markotó-leadás.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` és a két fogadási ciklus.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, belső megosztott őr (guard) és `ReuniteError`.
- `examples/uds_agent.rs`: hossz-előtagolt keretekkel működő, szimulált SSH Agent kérés–válasz demonstráció.

## Használati példa

Az alábbi teljesen futtatható példa az `examples/uds_agent.rs`-hez tartozik, determinisztikus memóriaháttérre fut, és minden platformon azonos viselkedést mutat:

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

## Tervezési háttér

A helyi streameknek nincs hálózati címe, csupán egy útvonaluk van. Miután a címet egységesítjük `Path`-ra, a hívónak nem kell tudnia a deskriptortípusokról, a `sockaddr_un` kódolásáról vagy a platform-állandókról; a kötési, figyelési, fogadási és csatlakozási műveletek mind a `UdsDriver`-re települnek, így a crate-ben nincs platform-feltételes fordítás.

Az elavult útvonalak szémantikája a driverhez tartozik, mert csak a driver ismeri az adott platformon a kötési hiba okait. A macOS és Linux egy előzetes próba-csatlakozással megkülönböztetheti a „nem figyel senki" és a „fájl még használatban van" állapotokat, a Windows `AF_UNIX` szabályai pedig mások; ha a `hio_uds` magától `remove_file`-t hajtana végre, az törölhetne egy figyelésben lévő útvonalat vagy idegen fájlt.

A lezárás lineáris. A kifejezett `close().await` addig várakozik, amíg a hajtó befejezi a műveletet, és hibát ad vissza; a dekonstruktor a `sock_drop` révén nulla memóriakiosztással szinkronban adja fel a markotót a hívó szálon, nem függ a futtatótól, egyik útvonal sem szivárogtat leírókat. A felhasítás csak egyetlen magon belül történik: a kölcsönözött felek csupán két megosztott referencia; az ownership-felek `Rc`-cel osztják meg egyetlen guard-ot, az utolsó fel dekonstrukciója szinkronban adja fel a markotót. Az olvasási és írási irányok egymástól függetlenek, de a readiness réteg minden irányban egyetlen várakozót tart fenn, két feladat nem egyidejűleg várhat ugyanarra az irányra.
