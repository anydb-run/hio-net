[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hios TCP-lag. Den bygger på sokkelfundamentet i [hio_net](https://docs.rs/hio_net) og tilbyr en lineær sokkelbygger, lytter, koblet strøm og delte halver, og samler binding, forbindelse, mottak og sending i én kjerne-eventlus.

Grensesnittet er designet etter eierskap: konfigurasjonsmetoder forbruker og returnerer byggeren, `bind`, `listen`, `connect` overfører håndtak per verdi, de to delte halvdelene deler samme deskriptor og lukker forbindelsen når siste halvdel destrueres. Samme sokkel registeres derfor aldri to ganger, og halvdelene trenger ingen atomar teller eller lås mellom seg.

Å lukke har to spor: eksplisitt `close().await` venter på at driveren fullfører og returnerer en lukkefeil, mens destruksjon frigjør håndtaket synkront med nullallokering på hovedtråden gjennom `sock_drop`, uten å blokkere hendelsessyklusen.

## Sentrale egenskaper

- Hullgjenbruksbinding: `TcpSock` setter gjenbruksvalg med `set_reuse_addr` og `set_reuse_port`, `bind` åpner og binder lokaladresse, `connect` kobler direkte til det allerede bundede håndtaket, og den lokale porten forblir uforandret før og etter kobling. Når det ikke er bundet, åpner `connect` nye håndtak ett etter ett for hver kandidatadresse; det mislykkede frigjøres synkront før neste forsøk; `connect_with` medfører at den første lasten sendes med håndtrykket og at bufferen returneres på alle feilbaner.
- Dobbelmodus-lytte: `TcpListener::bind_reused` aktiverer både adresse- og portgjenbruk, flere kjerner kan binde samme adresse, kjernen fordeler nye forbindelser til hver sin kø; `TcpListener::bind` aktiverer kun addressgjenbruk, slik at en omstartet tjener kan hente den opprinnelige porten direkte. `accept_unbound` returnerer et håndtak som ennå ikke er registrert, `accept` tar over på kjernen, `serve` behandler sekvensielt på plass, `serve_concurrent` avleder en kjernetask per forbindelse. Når egenskapen `mesh` er aktivert, gir `serve_dispatch` det ubundne håndtaket til `SockCorePort`, og plasseringsstrategien sender det til kjernen med laveste belastning.
- Kompakt strøm og administrert mottak: `TcpStream` holder ingen kjernebuffer når den er inaktiv, håndtak, delt driver og pool-eier samt et valgfritt mottaksvindu packes inn i en tilstand på mindre enn 128 byte. `recv_managed` låner blokker fra driverpulen, `AsyncReadManaged::fill_buf` og `consume` leser direkte på den blokken, vinduet returneres når det er lest tomt.
- Nullkopieskriving etter behov: `AsyncWriteRent::write` bruker alltid den vanlige sendebanen; `write_zc` velger eksplisitt nullkopiering og overlater til driverens nullkopie-sending når lasten når `SEND_ZC_THRESHOLD` (4096 bytes), mens mindre laster fortsatt kopieres inn i kjernen – for å unngå registrerings- og fullføringskallbakekostnaden for små rammesendinger.
- Null-atomare doble halver i full duplex: `split` låner ut `ReadHalf` og `WriteHalf` uten å allokere eller øke referanseantall; `into_split` overgir to eierhalver som hver holder en delt vakt, lesing og skriving kan skje samtidig, håndtaket lukkes når siste halvdel destrueres. `OwnedReadHalf::reunite` forener de to halvdelene av samme strøm tilbake til `TcpStream`, og tar med seg det ukonsumerte mottaksvinduet; kryssstrømparreturnerer `ReuniteError` med to halver.

## Egenskapsporting

| Egenskap       | Status       | Formål                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Standardbygge  | Ingen egenskaper | Lokal binding, forbindelse, lytte, deling og mottak/sending, uten avhengighet av [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh`       | Ikke standard | Legger til `TcpListener::serve_dispatch` og `TcpError::Mesh`, introduserer [hio_mesh](https://docs.rs/hio_mesh) som avhengighet |

## Modulstruktur

- `src/lib.rs`: moduldeklarasjoner og crate-rot-eksport.
- `src/error.rs`: mislykkedesgrener i `TcpError` – `Net`, `Io`, `Closed`, `ManagedPending` og `Mesh`, samt konvertering til `std::io::Error`.
- `src/sock.rs`: `TcpSock`-bygger og bindings- og forbindelsesflyt.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` og tre akseptlus.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, administrert mottaksvindu og adaptiv sending.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, intern delt vakt og `ReuniteError`.
- `examples/tcp_echo.rs`: fullstendig demonstrasjon med gjenbrukt lytte, punch-through-binding, ekkotilbakke med delte halver og administrert lesing.

## Brukseksempel

Følgende fullt kjørbart eksempel svarer til `examples/tcp_echo.rs`:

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

## Designbakgrunn

Deskriptor kan kun registeres en gang, denne begrensningen bestemmer formen på grensesnittet. `TcpSock` sin `bind` forbruker og returnerer seg selv, å binde en allerede bundet verdi gir `InvalidInput`; `listen` og `connect` mottar håndtaket per verdi, kalleren kan ikke lenger bruke det etter overføring. De tre trinnene som punch-through krever er fastlagt som gjenbruksalternativer, binding av lokal adresse, kobling til motpart.

Når lytteren binder samme adresse, kjernen fordeler nye forbindelser til ulike køer, tverrkjernefordeling gir ingen dataoverføring. `accept_unbound` returnerer et håndtak som ennå ikke er registrert, plasseringsstrategien kan derfor se måladressen før noen kjerne tar over; `serve_dispatch` gir håndtaket direkte til arbeidskjernen, og unngår reisen med først å registrere på mottakskjernen og deretter flytte.

Strømmen utsetter kjernebuffer til de virkelig trengs. Forvalte mottak bruker polumblokker for ett lesesett, og vinduet returnerer dem umiddelbart når de er konsumert; inaktive tilkoblinger benytter ikke blokker. Vanlige lesinger fortsetter å låne kallerens buffer. Nullkopie-sending krever minneregistrering og venter på fullføring; den faste kostnaden lønner seg ikke for små laster, så `write_zc` bytter derfor mellom nullkopiering og kopiering basert på `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` deltar ikke i dette byttet og bruker alltid den vanlige sendebanen.

Deling skjer kun innenfor en enkelt kjernenhet. Den lånede halvdel holder ingen referanseantall; eierskaps-halvdel deler en vakt via `Rc`, og den siste halvdel som destrueres frigjør synkront. Les- og skrive-retning er hver for seg uavhengige, men beredskapslaget holder bare én venter per retning, slik at to oppgaver ikke kan vente på samme retning samtidig. Vakten frigjør håndtaket synkront på kallertråden via `sock_drop`, allokterer ingen oppgaver, er avhengig av ingen utfører og lekker ikke.
