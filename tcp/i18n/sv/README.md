[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio:s TCP-skikt. Det tillhandahåller linjära socketbyggare, lyssnare, anslutna strömar och halvor ovanpå [hio_net](https://docs.rs/hio_net)s socketbas, och samlar bindning, anslutning, mottagning och sändning i en enkelkärnig evenemansloop.

Gränssnittet är designat kring ägande: konfigurationsmetoder konsumerar och returnerar byggaren, `bind`, `listen` och `connect` skickar handtag per värde, de två halvor som splittrats delar samma deskriptor och stänger anslutningen när den sista halven destrueras. En och samma socket registreras därför aldrig två gånger, och ingen atomräknare eller lås behövs mellan halvarna.

Stängning har två spår: explicit `close().await` väntar på att drivrutinen ska slutföra och returnerar stängningsfelet, medan destruktion via `sock_drop` synkront släpper handtaget på huvudtråden med noll allokering utan att blockera händelseloupen.

## Huvudkaraktäris

- Hålstickande återanvändningsbindning: `TcpSock` sätter återanvändningsalternativ med `set_reuse_addr` och `set_reuse_port`, `bind` öppnar och binder lokal adress, `connect` ansluter direkt på det redan bundna handtaget, lokal port förblir oförändrad före och efter anslutningen. Vid frånvaro av bindning öppnar `connect` ett nytt handtag per kandidatadress i ordningen, det misslyckade släpps synkront innan nästa försöks; `connect_with` låter den första lasten åså med handskak och lämnar tillbaka bufferten på alla misslyckande sökvägar.
- Lyssnare i dubbelläge: `TcpListener::bind_reused` aktiverar både adress- och portåteranvändning, så att flera kärnor kan binda samma adress medan kärnan fördelar nya anslutningar till respektive kö; `TcpListener::bind` aktiverar bara adressåteranvändning så att en återskapad server direkt kan återta sin ursprungliga port. `accept_unbound` returnerar ett ej registrerat handtag, `accept` tar över i den lokala kärnan, `serve` hanterar sekventiellt på plats, och `serve_concurrent` avleder en lokal kärnuppgift per anslutning. När `mesh`-funktionen är aktiverad, `serve_dispatch` överlämnar det ej bundna handtaget till `SockCorePort`, och placeringsstrategin skickar det till den minst belastade arbetskärnan.
- Kompakt ström och förvaltad mottagning: `TcpStream` håller inga kärnabuffertar i ledigt läge, handtag, delad drivare och poolägare samt ett valfritt mottagningsfönster rymmer i ett tillstånd på under 128 byte. `recv_managed` lånar block från drivarpoolen, `AsyncReadManaged::fill_buf` och `consume` läser direkt på det blocket, och fönstret returneras när det har lästs tomt.
- Zero-copy-skrivning efter behov: `AsyncWriteRent::write` går alltid via den vanliga sändningsvägen; `write_zc` väljer uttryckligen zero-copy och vid last som når `SEND_ZC_THRESHOLD` (4096 byte) överlämnas det till drivrutinens zero-copy-sändning, mindre laster kopieras fortfarande in i kärnan, vilket undviker registrerings- och slutförande-återroppsökostnad för små ram.
- Atomfri dubbelhalv full-duplex: `split` låner ut `ReadHalf` och `WriteHalf` utan att alloka eller öka referensräknare; `into_split` levererar två ägandehalvor som var och en innehar en delad vakt, läsning och skrivning kan pågå samtidigt, och handtaget stängs när den sista halven destrueras. `OwnedReadHalf::reunite` slår ihop de två halvarna av samma ström tillbaka till en `TcpStream` och tar med sig det ej förbrukade mottagningsfönstret; korsströmsparning returnerar en `ReuniteError` med de två halvarna.

## Featuresportning

| Funktion     | Status   | Syfte                                                                                                    |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Standardbuild | Ingen funktion | Lokal bindning, anslutning, lyssnande, splittring och mottagning/sändning, utan beroende av [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Ej standard | Läger till `TcpListener::serve_dispatch` och `TcpError::Mesh`, inför beroende av [hio_mesh](https://docs.rs/hio_mesh) |

## Modulstruktur

- `src/lib.rs`: Moduldeklarationer och crate-rot-omexporter.
- `src/error.rs`: `TcpError` misslyckasgrenar `Net`, `Io`, `Closed`, `ManagedPending` och `Mesh`, samt omvandling till `std::io::Error`.
- `src/sock.rs`: `TcpSock`-byggaren och bindning- och anslutningsflödet.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` och de tre acceptlooparna.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, förvaltade mottagningsfönster och adaptiv sändning.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, intern delad vakt och `ReuniteError`.
- `examples/tcp_echo.rs`: Komplett demo med återanvändningslyssnare, hålslagsbindning, halvorsplittrings ekot och förvaltade läsningar.

## Användningsexempel

Följande komplett körbar exempel motsvarar `examples/tcp_echo.rs`:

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

## Designbakgrund

En deskriptor kan bara registreras en gång, och denna begränsning bestämmer gränssnittets form. `TcpSock:s` `bind` konsumerar och returnerar sig själv, ett redan bundet värde som binder igen ger `InvalidInput`; `listen` och `connect` tar handtaget per värde, och anroparen kan inte fortsätta använda det efter överlämningen. De tre stegen för hålslagning är fixerade som återanvändningsalternativ, bindning av lokal adress och anslutning till peer.

När lyssnaren binder samma adress, ansvarar kärnan för att fördela nya anslutningar till olika köer, och kärnöverdragning ger ingen dataöverföring. `accept_unbound` returnerar ett ej registrerat handtag, så placeringsstrategin kan se målalldressen innan någon kärn tar över; `serve_dispatch` skickar handtaget direkt till arbetskärnan, och sparar förronden att först registrera i mottagskärnan och sedan migrera.

Strömmen skenar kärnans buffertar tills de verkligen behövs. Förvald mottagning använder poolsblock för en läsning, fönstret återlämnas direkt när det förbrukats, inaktiva anslutningar upptar inga block; vanlig läsning fortsätter att låna anropandes buffert. Zero-copy-sändning kräver minnesregistrering och väntan på slutförande, den fasta kostnaden löper sig inte för små laster, `write_zc` byter därför vid `SEND_ZC_THRESHOLD` mellan zero-copy och kopiering; `AsyncWriteRent::write` deltar inte i denna växling och går alltid via vanlig sändning.

Splittring sker endast inom en kärna. Det lånade halvdelen håller ingen referensräknare; den ägarbaserade halvdelen delar en vakt med `Rc`, den sista halvdelen släpper synkront vid destruktion. Läs- och skrivriktningarna är var för sig oberoende, men redo-lagret behåller en väntare per riktning, två uppgifter kan inte samtidigt vänta på samma riktning. Vakten släpper handtaget synkront på anropandetråden via `sock_drop`, allokerar inga uppgifter, är ej beroende av exekutören och läcker inte.
