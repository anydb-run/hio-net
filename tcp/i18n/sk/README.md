[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

TCP vrstva v hio. Na základe socketovej základne [hio_net](https://docs.rs/hio_net) poskytuje lineárne socketové buildere, listenery, pripojené prúdy a rozdelené polovičky, pričom viazanie, pripájanie, prijímanie aj odosielanie zapadá do jednovejaderového event loopu.

Rozhranie je koncipované podľa vlastníctva: konfiguračné metódy konzumujú a vrácajú builder, `bind`, `listen` a `connect` prenášajú handlery hodnotou; dve rozdelené polovičky zdieľajú ten istý dešriptor a spojenie sa uzavrie pri drop poslednej polovičky. Ten istý socket sa preto nikdy neregistruje dvakrát a medzi polovičkami nie sú potrebné ani atómové počítadlá, ani uzamky.

Zatváranie prebieha po dvoch cestách: explicitné `close().await` čaká na dokončenie ovládača a vráti chybu zatvárania; deštruktor prostredníctvom `sock_drop` synchronne uvoľní identifikátor s nulovou alokáciou na hlavnom vlákne, bez blokovania udalostnej slučky.

## Kľúčové vlastnosti

- Preklepavé opätovné viazanie: `TcpSock` nastavuje možnosti opätovného použitia pomocou `set_reuse_addr` a `set_reuse_port`; `bind` otvorí a viaže lokálnu adresu; `connect` sa priamo pripojí na už viazaný identifikátor, lokálny port sa pred a po pripojení nemení. Keď nie je viazaný, `connect` postupne otvára nové identifikátory podľa kandidátnych adries; ten, ktorý zlyhá, sa najprv synchronne uvoľní, potom sa skúsi ďalší; `connect_with` prepúšťa prvý payload s handshakeom a na všetkých cestách zlyhania vráti buffere.
- Dvomožnostné nasúvanie: `TcpListener::bind_reused` súčasne povoľuje opätovné použitie adresy aj portu, viacero jádr môže viazať na tú istú adresu a jadro distribuuje nové spojenia do vlastných frontov; `TcpListener::bind` povoľuje len opätovné použitie adresy, aby obnovený server mohol priamo prebrať pôvodný port. `accept_unbound` vráti ešte neregistrovaný handler, `accept` prevezme na tomto jadre, `serve` spracúva sériovo na mieste, `serve_concurrent` odvedie jednu lokálnu úlohu pre každé spojenie. Po zapnutí vlastnosti `mesh` odovzdá `serve_dispatch` neviazaný handler do `SockCorePort`, ktorý ho podľa umiestňovacej stratégie smeruje na najmenej zaťažené pracovné jadro.
- Kompaktné prúdy a spravované prijímanie: `TcpStream` v pohotovostnom stave nedrží jadrové buffere – handler, zdieľaný ovládač, vlastník poolu a nepovinné prijímacie okno sa zmestia do stavu pod 128 bajtov. `recv_managed` požičia blok z ovládačského poolu, `AsyncReadManaged::fill_buf` a `consume` čítajú priamo na tomto bloku, a keď sa okno prečíta, blok sa vráti.
- Zero-copy zápis podľa potreby: `AsyncWriteRent::write` vždy prechádza bežnou odosielať cestou; `write_zc` explicitne vyberá zero-copy, keď payload dosiahne `SEND_ZC_THRESHOLD` (4096 bajtov), odovzdá sa zero-copy odosielaniu ovládača; menšie payloady sa stále kopírujú do jadra, čím sa vyhnú nákladom na registráciu a dokončenie spätných volaní pre malé rámce.
- Bezatomický dvopolovičkový plný duplex: `split` požičia `ReadHalf` a `WriteHalf` bez alokácie ani zvýšenia odkazového počtu; `into_split` odovzdá dve vlastnícké polovičky, z ktorých každá drží zdieľaný guard – čítanie aj písanie môžu prebiehať súčasne, handler sa uzavrie pri dropu poslednej polovičky. `OwnedReadHalf::reunite` spojí dve polovičky toho istého prúdu späť do `TcpStream` a odnesie nepoužité prijímacie okno; párovanie naprieč prúdmi vráti `ReuniteError` s dvoma polovičkami.

## Bránenie vlastností

| Vlastnosť   | Stav    | Účel                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Vývýstavná build | Bez vlastností | Lokálne viazanie, pripojenie, nasúvanie, rozdeľovanie a odosielanie/prijímanie, bez závislosti na [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Nevývýstavné | Pridá `TcpListener::serve_dispatch` a `TcpError::Mesh`, zaviedie závislosť na [hio_mesh](https://docs.rs/hio_mesh) |

## Štruktúra modulov

- `src/lib.rs`: deklarácie modulov a preexporty z koreňa crate.
- `src/error.rs`: zlyhané vetvy `TcpError` – `Net`, `Io`, `Closed`, `ManagedPending` a `Mesh` – a konverzia na `std::io::Error`.
- `src/sock.rs`: builder `TcpSock` a tok viazania a pripájania.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` a tri prijímačky slučky.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, spravované prijímacie okno a adaptívne odosielanie.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, interný zdieľaný guard a `ReuniteError`.
- `examples/tcp_echo.rs`: kompletná ukážka s opätovným použitím nasúvania, zásadovým viazaním, echo cez rozdelené polovičky a spravovaným čítaním.

## Príklad použitia

Nižšie uvedený kompletný spustiteľý príklad zodpovedá súboru `examples/tcp_echo.rs`:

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

## Pozadie dizajnu

Dešriptor sa dá registrovať len raz – toto obmedzenie určuje tvar rozhrania. `bind` v `TcpSock` konzumuje a vráti seba; opätovné viazanie už viazanej hodnoty vráti `InvalidInput`. `listen` a `connect` odobrazia handler hodnotou, volajúci sa po prevode nemôže ďalej používať. Tri kroky zásadovania sú pevné: nastavenie možností opätovného použitia, viazanie lokálnej adresy, pripojenie na protistranu.

Keď listenery viažu na tú istú adresu, jadro distribuuje nové spojenia do rôznych frontov – cross-core rozdeľovanie nepredstavuje žiadny prenos dát. `accept_unbound` vráti ešte neregistrovaný handler, umiestňovacia stratégia preto cílí adresu skôr, než ktorékoľvek jadro prevezme. `serve_dispatch` odovzdá handler priamo pracovnému jadr, čím sa vynechá prázdní prechod cez registráciu na prijímacom jadre a následné presunutie.

Prúd odkladá jadrové buffere až do skutočnej potreby. Spravované prijímanie používa blok z poolu na jedno načítanie; okno po spotrebe okamžite vráti blok, voľné spojenie neobsadzuje žiadne bloky; bežné čítanie pokračuje v požičiavaní bufferu volajúceho. Zero-copy odosielanie vyžaduje registráciu pamäte a čakanie na dokončenie; fixné náklady na malých payloadoch sa neoplatia, `write_zc` preto prepní medzi zero-copy a kopírovaním podľa `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` sa do tohto prepínania nezapája a vždy prechádza bežným odosielaním.

Rozdelenie sa deje iba v rámci jedného jadra. Požičiavajúca polovica nepresahuje referenčné počty; vlastnícka polovica zdieľa jednu strážcu cez `Rc`; keď sa deštruuje posledná polovica, strážca sa synchronne uvoľní. Čítací a zapisovací smer sú nezávislé, ale pripravenostná vrstva drží iba jedného čakajúceho na každý smer – dve úlohy nemôžu súčasne čakať na ten istý smer. Strážca prostredníctvom `sock_drop` synchronne uvoľní identifikátor na volajúcom vlákne, nealokuje úlohy, nezávisí od spúšťača a neuniká.
