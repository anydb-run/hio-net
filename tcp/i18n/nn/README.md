[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

TCP-laget i hio. Det byggjer på sokkelsjiktet til [hio_net](https://docs.rs/hio_net) og tilbyr lineære sokkelbyggjarar, lyttarar, tilkopla straumar og delte halvdelar, og felar bind, tilkopling, mottak og sending i ein enkjerna hendelseløkke.

Grensesnittet er bygd etter eigarskap: konfigureringsmetodane forbrukar og returnerar byggjaren, `bind`, `listen` og `connect` overfører handtak etter verdi, dei to delte halvdelane del same skildar og lukkar tilkoplinga når siste halvdel blir øydd. Same sokkel vert difor ikkje registrert to gongar, og ingen atomiske teljarar eller lås er naudsynt mellom halvdelane.

Stenging har to spor: det eksplisitte `close().await` ventar på at drivaren fullfører og gir attende stengjingsfeil, medan destruksjon via `sock_drop` frigir handtaki synkront utan tildelingar i hovudtråden, utan å blokkere hendingssykla.

## Kjernetrekk

- Portpunching-rebindings med gjenbruk: `TcpSock` setjer gjenbruksalternativa med `set_reuse_addr` og `set_reuse_port`, `bind` opnar og binder den lokale adressen, `connect` koplar direkte på det allereie bundne handtaki, og den lokale porten er uendra før og etter koplinga. Når ikkje bunden, opnar `connect` nye handtak eitt etter eitt i følgje kandidatadresseane; eit mislukka forsøk blir først frigjeve synkront før det neste vert prøvd. `connect_with` sender den fyrste lasten saman med handslaget og gir buffern attende på alle mislukkingsvegane.
- To-modus-lytting: `TcpListener::bind_reused` aktiverer både adresse- og portgjenbruk, fleire kjernar kan binde same adresse, kjernen fordelar nye tilkoplingar til respektive køar; `TcpListener::bind` aktiverer berre adressagjenbruk, for at ein omstarta tenar kan hente originalport direkte. `accept_unbound` returnerer ikkje registrert handtak, `accept` tek over på denne kjernen, `serve` handterer serielt på staden, `serve_concurrent` sprettar ein lokale oppgåve for kvar tilkopling. Når `mesh`-treknet er aktivert, `serve_dispatch` overlever ikkje bundne handtak til `SockCorePort`, som plasseringsstrategien sender til den minst belasta arbeidskjernen.
- Kompakt straum og forvalta mottak: `TcpStream` held ingen kjernebuffar når han er idle; handtak, delte drivar, pooleigar og eit valfrå mottaksvindau tek mindre enn 128 byte. `recv_managed` lånar blokkar frå drivarpoolen; `AsyncReadManaged::fill_buf` og `consume` les direkte på blokken; vindauget vert returnert når alle data er forbruka.
- Zero-copy-skriving etter behov: `AsyncWriteRent::write` går alltid via den vanlege sendevegen; `write_zc` vel eksplisitt zero-copy og overlever lasten til drivaren si zero-copy-sendekan når ho når `SEND_ZC_THRESHOLD` (4096 byte), medan mindre last framleis kopierer til kjernen for å unngå kostnad ved registrering og fullføringskallbak for små ramar.
- Full-dupleks med to halvdelar utan atomiske operasjonar: `split` lånar ut `ReadHalf` og `WriteHalf`, utan å allokerer eller auker referanstell; `into_split` overlever to eiga halvdelar som kvar held eigen delt vokter, lesing og skriv kan gå samstundes, handtak vert lukka når siste halvdel blir øydd. `OwnedReadHalf::reunite` samansett dei to halvdelane frå same straum att til `TcpStream`, og tek med ikkje forbruka mottaksvindau; paring over straumar gjev `ReuniteError` med to halvdelar.

## Trekkport

| Trekk     | Status   | Verknad                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Standardbygg | Ingen trekk | Lokal bind, tilkopling, lytting, splitting og sending/mottak, utan avhengigheit av [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Ikkje standard | Legg til `TcpListener::serve_dispatch` og `TcpError::Mesh`, innfører avhengigheit av [hio_mesh](https://docs.rs/hio_mesh) |

## Modulstruktur

- `src/lib.rs`: Moduldeklarasjon og omeksport frå crate-rota.
- `src/error.rs`: Mislykkingsgrener `Net`, `Io`, `Closed`, `ManagedPending` og `Mesh` for `TcpError`, samt konvertering til `std::io::Error`.
- `src/sock.rs`: `TcpSock`-byggjar og bind/tilkoplingsflyt.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` og tre acceptløklar.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, forvalta mottaksvindau og adaptiv sending.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, interne delte vokter og `ReuniteError`.
- `examples/tcp_echo.rs`: Komplett demonstrasjon av gjenbrukslytting, hullboringsbind, delte halvdelar eko og forvalta lesing.

## Brukseksampel

Følgjande komplett køyrbart døme samsvarar til `examples/tcp_echo.rs`:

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

Skildar kan berre registrerast éin gong; denne begrensing bestemmer forma på grensesnittet. `bind` i `TcpSock` forbrukar og returnerer sjølv, allereie bundne verdiar gjev `InvalidInput` ved ny bind; `listen` og `connect` tek handtak etter verdi, kallar kan ikkje bruke handtaket lenger etter overlevering. Stiga for hullboring er fastsett: gjenbruksval opsjonar, bind lokal adresse, tilkopling motpart.

Når lyttarar binder same adresse, kjernen fordelar nye tilkoplingar til ulike køar; krysskjernefordeling krev ikkje éin enkelt dataoverføring. `accept_unbound` returnerer ikkje registrert handtak, slik at plasseringsstrategien kan sjå måladresse før noko kjerne tek over; `serve_dispatch` gjev handtak direkte til arbeidskjernen, og sparer rundturen med først å registrere på mottaks-kjernen før overføring.

Strømmen seinar opp kjernebuffarane til dei verkeleg trengst. Forvalta mottaking bruker pulebløkkar for eitt les; når vindauget er konsumert, gjev bløkken straks att, og inaktive koplingar okkuperer ingen bløkkar. Vanlege lesingar lener framleis på kallar sin buffer. Zero-copy-sending krev at minnet vert registrert og at ein ventar på fullføring; faste kostnader på små laster er ikkje lønsame, difor byter `write_zc` mellom zero-copy og kopiering etter `SEND_ZC_THRESHOLD`. `AsyncWriteRent::write` deltek ikkje i dette skiftet og går alltid via vanleg sending.

Delinga skjer berst inne i éin kerne. Den lente halvdelen held ingen referanseteljing; eigedoms-halvdelen deler ein vakt via `Rc`, og den siste halvdelen frigir handtaki synkront ved destruksjon. Les- og skrive-retningane er kvar for seg, men klarheitslaget held berst éin ventande per retning – to oppgåver kan ikkje vente samstundes på same retning. Vakten frigir handtaki synkront i kallartråden via `sock_drop`, utan å tildele oppgåver, utan avhengigheit av utføraren, og utan lekkasje.
