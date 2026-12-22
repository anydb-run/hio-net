[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

TCP vrstva hio. Nad soketovým základem [hio_net](https://docs.rs/hio_net) poskytuje lineární generátor soketu, naslouchač, připojený proud a rozdělené poloviny, přičemž vazbu, připojení, příjem i odeslání soustředí do udalostního cyklu jednoho jádra.

Rozhraní je navrženo na principu vlastnictví: konfigurační metody generátor spotřebují a vrátí, `bind`, `listen` i `connect` předávají deskriptory podle hodnoty, obě poloviny vzniklé rozdělením sdílejí stejný deskriptor a připojení se uzavře při destrukci poslední poloviny. Tentýž soket se tudíž nemůže dvakrát zaregistrovat a mezi polovinami není potřeba atomové počítadlo ani zámek.

Zavírání má dvě dráhy: explicitní `close().await` čeká na dokončení driveru a vrácení chyby zavírání; destruktor pak prostřednictvím `sock_drop` synchronně uvolní handle v hlavním vlákně s nulovou alokací, aniž by blokoval udalostní smyčku.

## Hlavní vlastnosti

- Prokoupávací opětovné přiřazování: `TcpSock` pomocí `set_reuse_addr` a `set_reuse_port` nastaví možnosti opakovaného použití, `bind` otevře a přiřadí lokální adresu, `connect` na již přiřazeném handle přímo naváže spojení; lokální port zůstane beze změny před i po spojení. Pokud handle není přiřazen, `connect` postupně pro každou kandidátní adresu otevře nový handle — ten neúspěšný se nejdřív synchronně uvolní, pak se zkusí další; `connect_with` nechá první payload odletět spolu s handshake a na všech neúspěšných cestách buffer vrátí.
- Dvojrežimové naslouchání: `TcpListener::bind_reused` současně aktivuje znovuaktivaci adresy i portu, více jader může vázat tutéž adresu a kernel rozděluje nová připojení do jednotlivých front; `TcpListener::bind` aktivuje pouze znovuaktivaci adresy, aby restartovaný server mohl přímo získat původní port. `accept_unbound` vrací deskriptor, který ještě není zaregistrovaný, `accept` převezme na aktuálním jádře, `serve` zpracovává přímo serialně, `serve_concurrent` pro každé připojení vytvoří úlohu na aktuálním jádře. Po zapnutí vlastnosti `mesh` předává `serve_dispatch` nevázaný deskriptor do `SockCorePort` a strategie umístění ho pošle na nejméně zatížené pracovní jádro.
- Kompaktní proud a spravovaný příjem: `TcpStream` v nečinném stavu nepodržuje buffer kernelu; deskriptor, sdílený ovladač, vlastník poolu a jedno volitelné okno příjmu se vejdou do stavu menšího než 128 bajtů. `recv_managed` vypůjčí blok z poolu ovladače, `AsyncReadManaged::fill_buf` i `consume` čtou přímo na tomto bloku a okno se při vyčerpání okamžitě vrátí.
- Zero-copy zápis při požadavku: `AsyncWriteRent::write` vždy jde přes běžnou cestu odesílání; `write_zc` explicitně zvolí zero-copy — když payload dosáhne `SEND_ZC_THRESHOLD` (4096 B), předá ho driveru pro zero-copy odeslání; menší payloady se stále kopírují do jádra, čímž se předejde poplatkům za registraci a dokonovací callback u malých snímků.
- Bez atomových operací – duplexní dvojice polovin: `split` vypůjčí `ReadHalf` a `WriteHalf`, nealokuje ani nezvyšuje referenční počet; `into_split` předá dvě poloviny s vlastnictvím, z nichž každá drží sdílenou strážku, čtení i zápis mohou probíhat současně a deskriptor se uzavře při destrukci poslední poloviny. `OwnedReadHalf::reunite` sloučí dvě poloviny téhož proudu zpět do `TcpStream` a přebere nespotřebované okno příjmu; párování napříč proudy vrací `ReuniteError` s oběma polovinami.

## Řízení vlastností

| Vlastnost     | Stav   | Účel                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Výchozí build | Bez vlastností | Lokální vazba, připojení, naslouchání, rozdělení a příjem/odeslání, bez závislosti na [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Nevýchozí | Přidává `TcpListener::serve_dispatch` a `TcpError::Mesh`, zavádí závislost na [hio_mesh](https://docs.rs/hio_mesh) |

## Struktura modulů

- `src/lib.rs`: Deklarace modulů a přeexporty z kořene crate.
- `src/error.rs`: Větvě chyby `TcpError` – `Net`, `Io`, `Closed`, `ManagedPending` a `Mesh` – a konverze do `std::io::Error`.
- `src/sock.rs`: Generátor `TcpSock` a průběh vazby a připojení.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` a tři přijímací smyčky.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, spravované okno příjmu a adaptivní odesílání.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, interná sdílená strážka a `ReuniteError`.
- `examples/tcp_echo.rs`: Kompletní ukázka naslouchání s znovuaktivací, probíjecí vazby, zrcadlení rozdělených polovin a spravovaného čtení.

## Příklad použití

Následující kompletní spustitelný příklad odpovídá `examples/tcp_echo.rs`:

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

## Pozadí návrhu

Deskriptor lze registrovat jen jednou – toto omezení určuje tvar rozhraní. `bind` u `TcpSock` spotřebuje objekt a vrátí ho zpět; nová vazba již vázané hodnoty vrací `InvalidInput`; `listen` i `connect` vezmou deskriptor podle hodnoty a volající po předání nemůže dále pokračovat. Tři kroky potřebné k probíjení jsou zpevněny: možnosti znovuaktivace, vazba lokální adresy a připojení ke vzdálené straně.

Když naslouchače váží tutéž adresu, kernel odpovídá za rozdělování nových připojení do různých front; rozložení napříč jádry nevyžaduje žádné přemístění dat. `accept_unbound` vrací deskriptor, který ještě není zaregistrovaný, strategie umístění tak ještě před převzetím jakýmkoliv jádrem vidí cílovou adresu; `serve_dispatch` předá deskriptor přímo pracovnímu jádru a přitom vynechá cestu tam a zpět mezi registrací na přijímači a migrací.

Přítok odkládá jádrové buffery až do skutečné potřeby. Spravované přijímání nosí jedno čtení na bloku z poolu; okno po spotřebě blok okamžitě vrátí a volné spojení žádné bloky nezabírá. Běžné čtení dál půjčuje buffer volajícího. Zero-copy odeslání vyžaduje registraci paměti a čekání na dokončení — fixní náklad u malých payloadů se nevyplatí, proto `write_zc` podle `SEND_ZC_THRESHOLD` přepíná mezi zero-copy a kopírováním; `AsyncWriteRent::write` se do tohoto přepínání nezapojuje a vždy jde přes běžnou cestu odesílání.

Rozdělování probíhá pouze uvnitř jednoho jádra. Půjčená polovina nenese referenční počet; vlastní polovina sdílí jeden guard přes `Rc` a destruktor poslední poloviny synchronně uvolní. Směry čtení a zápisu fungují nezávisle, ale ready vrstva pro každý směr drží jen jednoho čekače — dvě úlohy nemohou současně čekat na tentýž směr. Guard přes `sock_drop` synchronně uvolní handle ve volajícím vlákně, nepřiřazuje úlohy, nezávisí na executoru a k úniku nedojde.
