[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio's TCP-lag. Det bygger på socket-basen i [hio_net](https://docs.rs/hio_net) og tilbyder en lineær socket-bygger, lytter, forbundne streams samt split-halvdele, der samler binding, forbindelse, modtagelse og afsending i ét enkeltkernet-eventløb.

Interface'et er designet omkring ejerret: konfigurationsmetoder forbruger byggeren og returnerer den, `bind`, `listen` og `connect` overfører håndtag som værdi, og de to split-halvdele deler samme deskriptor og lukker forbindelsen, når den sidste halvdel frigives. Et socket kan derfor ikke registreres to gange, og halvdele kræver ingen atomære tællere eller låse.

Lukning har to baner: den eksplicite `close().await` venter på driverens færdiggørelse og returnerer lukkefejl, mens destruktionsbanen via `sock_drop` synkront frigiver håndtaget på hovedtråden med nul allokeringer uden at blokere eventloopet.

## Kernefunktioner

- Hullerboring-baseret genbrugsbinding: `TcpSock` sætter genbrugsvalgmulighederne via `set_reuse_addr` og `set_reuse_port`, `bind` åbner og binder den lokale adresse, `connect` forbinder direkte på den allerede bounde håndle, og den lokale port forbliver uændret før og efter forbindelsen. Når der ikke er bundet, åbner `connect` nye håndter for hver kandidatadresse én ad gangen; den mislykkede frigives synkront før næste forsøg. `connect_with` lader den første payload rejse sammen med håndtrykket og returnerer bufferen på alle fejlbaner.
- Lytning i to tilstande: `TcpListener::bind_reused` aktiverer både adresse- og portgenbrug, så flere kerne kan binde samme adresse, og kernen fordeler nye forbindelser til respektive køer; `TcpListener::bind` aktiverer kun adressegenbrug, så genstartede servere direkte kan genoprette den oprindelige port. `accept_unbound` returnerer et uregistreret håndtag, `accept` overtages af den lokale kerne, `serve` behandler serielt på stedet, og `serve_concurrent` opretter en lokal kerneopgave pr. forbindelse. Når `mesh`-egenskabet er aktiveret, overlever `serve_dispatch` det uregistrerede håndtag til `SockCorePort`, og placeringstrategien sender det til den mindst belastede worker-kerne.
- Kompakt stream og håndteret modtagelse: `TcpStream` holder ingen kernelbuffer, når den er inaktiv; håndtag, delt driver, pool-ejer samt et valgfrit modtagelsesvindue er pakket i et tilstandsfelt på under 128 byte. `recv_managed` låner blokke fra driverpoolen, `AsyncReadManaged::fill_buf` og `consume` læser direkte i blokken, og vinduet afleveres, når det er læst ud.
- Zero-copy-skrift efter behov: `AsyncWriteRent::write` følger altid den almindelige sendebane; `write_zc` vælger eksplicit zero-copy, og når payload rammer `SEND_ZC_THRESHOLD` (4096 byte), overlades den til driverens zero-copy-send, mens mindre payloads stadig kopieres ind i kernen, så undgår man at betale registrerings- og færdighedscallback-omkostninger for små frames.
- Zero-atom dual-halv full duplex: `split` udlejer `ReadHalf` og `WriteHalf` uden allokering eller referencetælling; `into_split` overdrager to halvdele med respektive ejerskab af en delt vagt, så læsning og skrivning kan foregå samtidigt, og håndtag lukkes, når den sidste halvdel frigives. `OwnedReadHalf::reunite` samler to halvdele fra samme stream tilbage til `TcpStream` og medbringer et ikke-konsumeret modtagelsesvindue; krydstream-parring returnerer en `ReuniteError` med begge halvdele.

## Egenskabsgate

| Egenskab | Tilstand | Funktion                                                                                                  |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Standardbuild | Ingen egenskaber | Lokal binding, forbindelse, lytning, split og ind-/udsendelse uden afhængighed af [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh` | Ikke standard | Tilføjer `TcpListener::serve_dispatch` og `TcpError::Mesh`, indfører [hio_mesh](https://docs.rs/hio_mesh)-afhængighed |

## Modulstruktur

- `src/lib.rs`: Moduldeklarationer og crate-rod-omudgiver.
- `src/error.rs`: Fejlgrene i `TcpError` – `Net`, `Io`, `Closed`, `ManagedPending` og `Mesh` – samt konvertering til `std::io::Error`.
- `src/sock.rs`: `TcpSock`-bygger samt bindings- og forbindelsesflow.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` og tre acceptløb.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, håndteret modtagelsesvindue og adaptiv afsending.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, intern delt vagt og `ReuniteError`.
- `examples/tcp_echo.rs`: Fuldt demonstrerende eksempel med genbrugslytning, hole-punching-binding, echo med split-halvdele og håndteret læsning.

## Brugsdeksempler

Følgende fuldt kørbart eksempel svarer til `examples/tcp_echo.rs`:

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

## Designbaggrund

En deskriptor kan kun registreres én gang, og denne begrænsning bestemmer interface'ets form. `TcpSock`s `bind` forbruger og returnerer sig selv; en allerede bound værdi, der binder igen, giver `InvalidInput`; `listen` og `connect` tager håndtaget som værdi, så kalderne ikke kan fortsætte efter overførsel. De tre trin, der er nødvendige for hole-punching, er fastgjort som genbrugsindstillinger, lokal binding og forbindelse til modparten.

Når lyttere binder samme adresse, er kernen ansvarlig for at fordele nye forbindelser til forskellige køer, så tværkerne-fordeling ikke kræver én dataflytning. `accept_unbound` returnerer et uregistreret håndtag, så placeringstrategien kan se måladressen, før nogen kerne overtager; `serve_dispatch` overlever håndtaget direkte til worker-kerne og undgår en tur med at registrere i modtagekerne og derefter flytte.

Streamen udsætter kernebufferne til de faktisk behøves. Driftsmodtaget bærer ét læs med poolblokke, og vinduet returnerer blokken straks, når den er forbrugs; inaktive forbindelser optager ingen blokke, mens almindelige læsninger fortsætter med at låne kallerens buffer. Zero-copy-send kræver registreret hukommelse og ventning på færdiggørelse; de faste omkostninger er ikke hensigtsmæssige for små payloads, og `write_zc` skifter derfor mellem zero-copy og kopi baseret på `SEND_ZC_THRESHOLD`. `AsyncWriteRent::write` deltager ikke i skiftet og følger altid den almindelige sendebane.

Opdeling sker kun inden for en enkelt kerne. Den lånte halvdel holder ingen referencertal; den ejede halvdel deler en vagt via `Rc`, og når den sidste halvdel destrueres, frigives den synkront. Læse- og skrive-retninger er hver for sig uafhængige, men klarheds-laget holder kun én venter pr. retning; to opgaver kan ikke vente på samme retning samtidigt. Vagten frigiver håndtaget synkront via `sock_drop` på kaldeforetagende tråd, allokerer ikke opgaver, er ikke afhængig af en executor og lækker ikke.
