[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

A hio TCP-rétege. A [hio_net](https://docs.rs/hio_net) socket-alapja fölött lineáris socket-építőt, figyelőt, csatlakoztatott áramot és szétválasztható feleket biztosít, a bind-et, connect-et, fogadást és küldést egyetlen magos eseménykörbe integrálva.

A felület tulajdonjog-alapú: a konfigúrációs metódusok felhasználozzák és visszaadják az építőt, a `bind`, `listen`, `connect` értékenként adja át a kezelőt, a szétválasztott két fél ugyanazt a deskriptort megosztja, és az utolsó fél destrukciója zárja be a kapcsolatot. Ugyanaz a socket így nem kerül bejegyzésre kétszer, a felek között atomi számlálóra vagy zárlatra sincs szükség.

A bezárásnak két útvonala van: az explicit `close().await` megvárja, amíg a meghajtó befejezi a műveletet, és visszaadja a bezárási hibát; a destruktor viszont a `sock_drop` útján, a főszálon, memóriafoglalás nélkül, szinkron módon szabadítja fel a leírót, és nem blokkolja az eseményciklust.

## Fő jellemzők

- Újrahasznosított bindelés hole punchinghoz: a `TcpSock` a `set_reuse_addr` és a `set_reuse_port` segítségével beállítja az újrahasznosítási opciókat, a `bind` megnyitja a leírót és helyi címhez köti, a `connect` pedig a már bindelt leíróval közvetlenül kapcsolódik, miközben a helyi port a kapcsolatfelvétel előtt és után változatlan marad. Bindelés nélkül a `connect` minden jelölt címhez egyesével új leírót nyit; a sikertelen kísérlet leíróját előbb szinkron módon felszabadítja, és csak ezután próbálkozik a következővel. A `connect_with` az első hasznos adatot a kézfogással együtt küldi el, és minden hibaágban visszaadja a puffert.
- Két módú figyelés: a `TcpListener::bind_reused` egyszerre engedi be a cím- és port-újrahasznosítást, több mag köthet ugyanahhoz a címhez, a kernel pedig az új kapcsolatokat a saját sorukba osztja; a `TcpListener::bind` csak cím-újrahasznosítást enged be, így az újraindított szerver közvetlenül visszaszerzi az eredeti portot. Az `accept_unbound` még be nem jegyzett kezelőt ad vissza, az `accept` a helyi magon veszi át, a `serve` a helyén sorosan feldolgozza, a `serve_concurrent` minden kapcsolathoz egy helyi magos feladatot szül. A `mesh` functió engedélyezésekor a `serve_dispatch` a nem kötött kezelőt a `SockCorePort`-nak adja át, és a helyezési stratégia a legkevésbé terheltséggel rendelkező dolgozó magra továbbítja.
- Kompakt áram és kezelt fogadás: a `TcpStream` üresjáratban nem tart kerneli puffert; a kezelő, a megosztott vezérlő és pool-tulajdonos, valamint egy opcionális fogadóablak egy 128 byte-nál kisebb állapotba fér el. A `recv_managed` blokkot kölcsönöz a vezérlő pooljából, az `AsyncReadManaged::fill_buf` és a `consume` közvetlenül ezen a blokkon olvas, az ablak kiolvasás után azonnal visszaadva kerül.
- Zero-copy írás igény szerint: az `AsyncWriteRent::write` mindig a szokásos küldési útvonalat használja; a `write_zc` explicit módon a zero-copy módot választja, és amikor a hasznos adat mérete eléri a `SEND_ZC_THRESHOLD` értékét (4096 bájt), a meghajtó zero-copy küldési műveletére bízza. A kisebb adatokat továbbra is a kernelbe másolja, így kis kereteknél elkerüli a regisztrációval és a befejezési visszahívásokkal járó többletköltséget.
- Atommentes, kétfeles full duplex: a `split` a `ReadHalf`-t és a `WriteHalf`-ot kölcsönöz, allocáció és referencaszámláló-növekedés nélkül; az `into_split` két tulajdonjogos felet ad, mindegyik saját megosztott őrjével, az olvasás és írás egyszerre fut, a kezelőt pedig az utolsó fél destrukciója zárja. Az `OwnedReadHalf::reunite` ugyanannak az áramnak a két felét egyesíti vissza `TcpStream`-mé, és magával viszi a még nem fogyasztott fogadóablakot; áramok közötti párosítás esetén a `ReuniteError` mindkét féllel tér vissza.

## Functiókapcsolás

| Functió  | Állapot  | Működés                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Alapértelmezett build | Nincs functió | Helyi bind, connect, figyelés, szétválasztás és fogadás-küldés, [hio_mesh](https://docs.rs/hio_mesh) függőség nélkül                          |
| `mesh`   | Nem alapértelmezett | `TcpListener::serve_dispatch` és `TcpError::Mesh` hozzáadása, [hio_mesh](https://docs.rs/hio_mesh) függőség bevonásával |

## Modulstruktúra

- `src/lib.rs`: modulnyilatkozatok és a crate gyökére újraböjtölt exportok.
- `src/error.rs`: a `TcpError` `Net`, `Io`, `Closed`, `ManagedPending` és `Mesh` hibagelei, valamint a `std::io::Error`-ra való konverzió.
- `src/sock.rs`: a `TcpSock` építő és a bind, connect folyamat.
- `src/listener.rs`: a `TcpListener`, a `DEFAULT_BACKLOG` és a három fogadási ciklus.
- `src/stream.rs`: a `TcpStream`, a `SEND_ZC_THRESHOLD`, a kezelt fogadóablak és az adaptív küldés.
- `src/split.rs`: a `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, a belső megosztott őr és a `ReuniteError`.
- `examples/tcp_echo.rs`: teljes demó az újrahasznosító figyelésről, átfúró bind-rol, szétválasztott felekkel történő echo-ról és kezelt olvasásról.

## Használati példák

Az alábbi teljes, futtatható példa a `examples/tcp_echo.rs`-hoz tartozik:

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

## Tervezési háttér

A deskriptor csak egyszer regisztrálható, ez a korlát határozza meg a felület formáját. A `TcpSock` `bind` metódusa felhasználja és visszatéríti önmagát, már kötött érték újbóli kötésekor `InvalidInput`-t kapunk; a `listen` és a `connect` értékenként elviszi a kezelőt, a hívó a továbbítás után nem használhatja tovább. Az átfúráshoz szükséges három lépés rögzítetté válik: újrahasznosítási opciók, helyi cím kötése, a távoli vég csatlakoztatása.

Amikor figyelők ugyanahhoz a címhez kötnek, a kernel felel az új kapcsolatok különböző sorokba osztásáért, a magok közötti megosztás egyetlen adatátvitelt sem eredményez. Az `accept_unbound` még be nem jegyzett kezelőt ad vissza, így a helyezési stratégia bármelyik mag átvétele előtt megláthatja a célcímet; a `serve_dispatch` a kezelőt közvetlenül a dolgozó magra adja, elkerülve a fogadó magon történő bejegyzés és utána költöztetés oda-vissza útját.

A stream csak akkor foglal kernelpuffert, amikor arra tényleg szükség van. A felügyelt fogadás egy poolblokkot használ egyetlen olvasás végrehajtására; amint az ablak összes adatát feldolgozták, azonnal visszaadja a blokkot, így a tétlen kapcsolatok nem foglalnak le blokkot. A szokásos olvasás továbbra is a hívó pufferét kölcsönzi. A zero-copy küldéshez regisztrálni kell a memóriát, és meg kell várni a művelet befejeződését; kis adatmennyiségnél a fix többletköltség nem éri meg, ezért a `write_zc` a `SEND_ZC_THRESHOLD` alapján vált a zero-copy és a másolásos mód között. Az `AsyncWriteRent::write` nem vesz részt ebben a váltásban, mindig a szokásos küldési útvonalat használja.

A szétválasztás csak egyetlen magon belül történik. A kölcsönzött fele nem tart referenciaszámlálót; a birtokló fele `Rc`-vel oszt meg egyetlen őrt, és az utolsó fele destrukciójakor szinkron módon szabadul fel. Az olvasási és az írási irány egymástól független, de a readiness-rétegben minden irányban csak egy várakozó marad – két feladat nem várhat egyszerre ugyanarra az irányra. Az őr a `sock_drop` révén a hívó szálban szinkron módon szabadítja fel a leírót: nem oszt ki feladatot, nem függ a futtatóról, és nem szivárog.
