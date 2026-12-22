[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio se TCP-laag. Dit bied 'n lineêre sokkelbouer, luisteraar, aangekoppelde stroom en opgeskeurde helftes bo-op die sokkelbasis van [hio_net](https://docs.rs/hio_net), en vou bind, koppel, ontvang en stuur in 'n enkel-kern gebeurelus in.

Die koppelvlak is per eienaarskap ontwerp: konfigurasie-metodes verbruik en gee die bouer terug; `bind`, `listen`, `connect` oorhandig handvatsels per waarde; die twee opgeskeurde helftes deel dieselfde deskriptor, en die verbinding word gesluit wanneer die laaste helfte ontketting. Dieselfde sokkel word dus nie twee keer geregistreer nie, en tussen die helftes is ook geen atomêre telling of slotte benodig nie.

Sluiting het twee spore: eksplisiete `close().await` wag vir die drywer se voltooiing en gee 'n sluitfout terug; dekonstruksie stel die handvring sinkroon vry op die hoofdraad via `sock_drop` met nul-allokasie en blokkeer nie die gebeurtenislus nie.

## Kernkenmerke

- Bindhergebruik met punch-through: `TcpSock` stel hergebruikopsies in met `set_reuse_addr` en `set_reuse_port`; `bind` maak 'n plaaslike adres oop en bind dit; `connect` verbind direk op die reeds-gebond handvring, en die plaaslike port bly ongewysig voor en na die verbinding. As nog nie gebind nie, probeer `connect` kandidate-adresse een vir een en maak nuwe handwirings oop; die een wat misluk word eers sinkroon vrygestel voordat die volgende geprobeer word; `connect_with` laat die eerste belading saam met die handsak opgaan en keer die buffer terug op alle misluk-padde.
- Dubbelmodus-luistery: `TcpListener::bind_reused` aktiveer adres- en poort-hergebruik gelyktydig; meer kerns kan dieselfde adres bind, en die kernstelsel verdeel nuwe verbindings na elkeen se eie ranglys; `TcpListener::bind` aktiveer slegs adres-hergebruik, sodat 'n hergebruikte bediener die oorspronklike poort kan herwin. `accept_unbound` gee 'n handvat wat nog nie geregistreer is nie terug; `accept` neem op die huidige kern oor; `serve` verwerk op die plek reeks-aan-reeks; `serve_concurrent` skep 'n kern-taak per verbinding. Met die `mesh`-kenmerk geaktiveer, oorhandig `serve_dispatch` ongebonde handvatsels aan `SockCorePort`, wat deur die plaasingsstrategie na die minste belaste werk-kern gestuur word.
- Kompakte stroom en bestuurde ontvang: `TcpStream` hou tydens idle geen kernbuffer nie; die handvat, die gedeelde driver en pool-eienaars en 'n opsionele ontvangvenster pas in 'n toestand van minder as 128 byte. `recv_managed` huur blokke van die driverpool; `AsyncReadManaged::fill_buf` en `consume` lees direk op daardie blok; die venster word teruggegee sodra dit leeggelees is.
- Zero-kopiese skryf op versoek: `AsyncWriteRent::write` gaan altyd die gewone stuurpad; `write_zc` kies eksplisiet zero-kopiese en gee die belading oor aan die drywer se zero-kopiese stuur wanneer dit `SEND_ZC_THRESHOLD` (4096 byte) bereik; kleiner beladinge word nog steeds na die kernel gekopieë, om die registrasie- en voltooiing-kagteroop-koste vir klein reikings te vermied.
- Nul-atomêre dubbel-helfte vol-duplex: `split` leen `ReadHalf` en `WriteHalf` uit, sonder toewysing of verwysingsgetal-verhoging; `into_split` gee twee eienaarskap-helftes wat elk 'n gedeelde wagter hou, sodat lees en skryf gelyktydig kan plaasvind, en die handvat word gesluit wanneer die laaste helfte ontketting. `OwnedReadHalf::reunite` verenig die twee helftes van dieselfde stroom terug na 'n `TcpStream` en neem die onverbruikte ontvangvenster saam; kruis-stroom-paring gee 'n `ReuniteError` met beide helftes terug.

## Kenmerkpoort

| Kenmerk | Status | Doel |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Verstek bou | Geen kenmerke | Plaaslike bind, koppel, luistery, opskelding en verstuur/ontvang, sonder afhanklikheid van [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh` | Nie-verstek | Voeg `TcpListener::serve_dispatch` en `TcpError::Mesh` by, en bring 'n [hio_mesh](https://docs.rs/hio_mesh) afhanklikheid in |

## Moduulstruktuur

- `src/lib.rs`: Moduulverklarings en her-eksportering van die krate-wortel.
- `src/error.rs`: Die `TcpError`-misluktakke `Net`, `Io`, `Closed`, `ManagedPending` en `Mesh`, asook die omskakeling na `std::io::Error`.
- `src/sock.rs`: Die `TcpSock`-bouer en die bind- en koppelvloei.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` en drie aanvaarsiklusse.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, die bestuurde ontvangvenster en aanspasbare stuur.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, die interne gedeelde wagter en `ReuniteError`.
- `examples/tcp_echo.rs`: 'n Volledige demoprogram vir hergebruik-luistery, gatpors-styl bind, opgeskeurde-helfte-echo en bestuurd lees.

## Gebruiksvoorbeelde

Die volgende volledig uitvoerbare voorbeeld ooreenstem met `examples/tcp_echo.rs`:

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

## Ontwerp-agtergrond

'n Deskriptor kan slegs een keer geregistreer word; hierdie beperking bepaal die vorm van die koppelvlak. `TcpSock` se `bind` verbruik en gee homself terug; 'n reeds-gebonde waarde wat weer bind, lewer `InvalidInput`; `listen` en `connect` neem die handvat per waarde, en die roeper kan dit nie na oordrag verder gebruik nie. Die drie stappe wat vir gatpors nodig is, word vasgelê as hergebruik-opsies, plaaslike adres bind en teenkant koppel.

Wanneer luisteraars dieselfde adres bind, is die kernstelsel verantwoordelik om nuwe verbindings na verskillende ranglyste te verdeel; kruis-kernverdeling skep nie 'n data-oorverskuiwing nie. `accept_unbound` gee 'n handvat wat nog nie geregistreer is nie terug, sodat die plaasingsstrategie die teiken-adres kan sien voordat enige kern oorneem; `serve_dispatch` gee die handvat direk aan die werk-kern en spaar die omweg om eers op die ontvang-kern te registreer en dan oor te verskui.

Die stroom versit die kernelbuffer totdat dit werklik benodig word. Beheerde ontvang gebruik 'n poolblok om een lees te dra; die venster word onmiddellik teruggestuur nadat dit verbruik is, en inaktiewe verbindinge bespog nie blokke nie; gewone leesies gaan voort met die aanroeper se buffer te leen. Zero-kopiese stuur vereis geheure-registrasie en wag vir voltooiing; die vaste oorkost is nie die moeite werd vir klein beladinge nie, dus skakel `write_zc` by `SEND_ZC_THRESHOLD` tussen zero-kopiese en kopie; `AsyncWriteRent::write` neem nie aan daardie skakeling deel nie en gaan altyd die gewone stuurpad.

Ontkoppeling vind slegs binne 'n enkele kern plaas. Die geleende helfte hou geen verwysingsaantelling nie; die eienaarskap-helfte deel 'n wagter via `Rc`, en die laaste helfte se dekonstruksie stel sinkroon vry. Lees- en skryf-rigtings is elkeen onafhanklik, maar die gereedheidslaag hou per rigting slegs een wagter, en twee taakke kan nie gelyktyd op dieselfde rigting wag nie. Die wagter word via `sock_drop` sinkroon op die aanroeppraad vrygestel, geen taak-allokasie, geen uitvoerder-afhanklikheid nie, en geen lek nie.
