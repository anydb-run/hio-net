[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

TCP sloj u hio. Na temelju soketne osnove iz [hio_net](https://docs.rs/hio_net) pruža linearni soketni tvorac, poslužitelj, povezani tok i razdvojene polovice, a vezanje, povezivanje, primanje i slanje sabire u jednonuklearnu događajnu petlju.

Sučelje je projektirano prema vlasništvu: metode konfiguracije troše i vraćaju tvorac, `bind`, `listen` i `connect` predaju upravljač po vrijednosti, a dvije razdvojene polovice dijele isti deskriptor te zatvore poveziv kad se posljednja polovica uništi. Isti soket se time ne registrira dva puta, a između polovica nije potreban ni atomički brojač niti zaključavanje.

Zatvaranje ima dvije trake: eksplicitni `close().await` čeka da pokretač završi i vraća pogrešku zatvaranja, destrukcija oslobađa ručku sinkrono, bez alociranja, na glavnoj nitki putem `sock_drop`, bez blokiranja petlje događaja.

## Glavne značajke

- Punčersko vezivanje s ponovnim korištenjem: `TcpSock` postavlja opcije ponovnog korištenja putem `set_reuse_addr` i `set_reuse_port`, `bind` otvara i veže lokalnu adresu, `connect` se izravno povezuje na već vezanoj ručki, a lokalni port ostaje nepromijenjen prije i poslije povezivanja. Kad nema veze, `connect` za svaku kandidatsku adresu otvara novu ručku jednu po jednu; neuspjelu prvo sinkrono oslobodi pa pokuša sljedeću; `connect_with` šalje prvo opterećenje zajedno s ručkom uspostave i na svim neuspjelim putovima vraća buffer.
- Dvostruko posluživanje: `TcpListener::bind_reused` istovremeno omogućuje ponovnu upotrebu adrese i porta, pa više jezgri može vezati istu adresu dok jezgra raspoređuje nove povezive na njihove pojedinačne redove; `TcpListener::bind` omogućuje samo ponovnu upotrebu adrese, da poslužitelj nakon ponovnog pokretanja izravno preuzme izvorni port. `accept_unbound` vraća još neregistrirani upravljač, `accept` preuzima ga na ovoj jezgri, `serve` obrađuje serijski na licu mjesta, a `serve_concurrent` za svaku poveziv izvodi zadatak na ovoj jezgri. S uključenom značajkom `mesh`, `serve_dispatch` predaje nevezani upravljač u `SockCorePort`, a strategija raspoređivanja šalje ga na radnu jezgru s najmanjim opterećenjem.
- Kompaktni tok i upravljano primanje: `TcpStream` u praznom stanju ne drži jezgrin spremnik — upravljač, zajednički upravitelj i vlasnik bazena te neobavezni primni prozor stanu u stanje od manje od 128 bajtova. `recv_managed` iznajmljuje blok iz jezgrenog bazena, a `AsyncReadManaged::fill_buf` i `consume` izravno čitaju na tom bloku; kad se prozor isprazni, blok se vraća.
- Nulokopirno pisanje po potrebi: `AsyncWriteRent::write` uvijek ide običnim putem slanja; `write_zc` eksplicitno bira nulokopiranje — kad opterećenje dosegne `SEND_ZC_THRESHOLD` (4096 bajtova), prepušta ga nulokopirnom slanju pokretača; manja opterećenja i dalje se kopiraju u jezgru, čime se izbjegava trošak registracije i povratnih poziva završetka za male okvire.
- Bez atomičnosti, dvostruke polovice u full-duplexu: `split` posuđuje `ReadHalf` i `WriteHalf` bez alociranja i bez povećavanja brojača referenci; `into_split` predaje dvije polovice vlasništva koje svaka drže zajednički čuvar, pa se čitanje i pisanje mogu odvijati istovremeno, a upravljač se zatvara kad se posljednja polovica uništi. `OwnedReadHalf::reunite` spaja dvije polovice istog toka natrag u `TcpStream` i odnosi još neiscrpljeni primni prozor; spajanje iz različitih tokova vraća `ReuniteError` s obje polovice.

## Ograničenja značajki

| Značajka       | Status     | Uloga                                                                                                  |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Zadani build | Bez značajki | Lokalno vezanje, povezivanje, posluživanje, razdvajanje i primanje/slanje, bez ovisnosti o [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh`     | Nezadano | Dodaje `TcpListener::serve_dispatch` i `TcpError::Mesh`, uvodi ovisnost o [hio_mesh](https://docs.rs/hio_mesh) |

## Struktura modula

- `src/lib.rs`: izjave modula i ponovni izvoz iz korijena cratea.
- `src/error.rs`: grane neuspjeha `TcpError` — `Net`, `Io`, `Closed`, `ManagedPending` i `Mesh` — te pretvorba u `std::io::Error`.
- `src/sock.rs`: tvorac `TcpSock` te tok vezanja i povezivanja.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` i tri vrste primanja u petlji.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, upravljani primni prozor i adaptivno slanje.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, interni zajednički čuvar i `ReuniteError`.
- `examples/tcp_echo.rs`: potpuna demonstracija s posluživanjem ponovne upotrebe, vezanjem s probijanjem rupa, razdvojenim polovicama za odašiljanje i upravljanim čitanjem.

## Primjeri uporabe

Sljedeći potpuno pokretan primjer odgovara `examples/tcp_echo.rs`:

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

## Pozadina dizajna

Deskriptor se može registrirati samo jednom; to ograničenje određuje oblik sučelja. `bind` u `TcpSock` troši i vraća samu sebe, a ponovno vezanje već vezane vrijednosti vraća `InvalidInput`; `listen` i `connect` preuzimaju upravljač po vrijednosti, pa ga pozivnik nakon predaje ne može više koristiti. Tri koraka za probijanje rupa fiksirani su kao: opcije ponovne upotrebe, vezanje lokalne adrese i povezivanje s krajnjim točkom.

Kad poslužitelj veže istu adresu, jezgra raspoređuje nove povezive na različite redove, a podjela između jezgri ne zahtijeva nijedno premještanje podataka. `accept_unbound` vraća još neregistrirani upravljač, pa strategija raspoređivanja prije nego ga preuzme bilo koja jezgra već može vidjeti ciljanu adresu; `serve_dispatch` predaje upravljač izravno radnoj jezgri, izbjegavajući odlazak na jezgru za primanje i zatim migraciju.

Tok odgađa jezgrine buffere do trenutka dok nisu stvarno potrebni. Upravljano zaprimanje koristi pool blokove za jedno čitanje; prozor ih odmah vraća čim ih potroši, a neaktivna povezivanja ne zauzimaju blokove; obično čitanje i dalje posuđuje buffer pozivatelja. Nulokopirno slanje zahtijeva registraciju memorije i čekanje završetka, pa fikšni trošak na malim opterećenjima nije isplativ — `write_zc` stoga prema `SEND_ZC_THRESHOLD` prelazi između nulokopiranja i kopiranja; `AsyncWriteRent::write` ne sudjeluje u tom prelaženju, uvijek ide običnim putem slanja.

Razdvajanje događa se samo unutar jedne jezgre. Posuđena polovica ne drži brojač referenci; vlasnička polovica dijeli jednu stražu putem `Rc`, a kad se zadnja polovica destruira, oslobađa se sinkrono. Smjerovi čitanja i pisanja neovisni su, ali sloj spremnosti zadržava jednog čekatelja po smjeru — dva zadatka ne mogu istovremeno čekati isti smjer. Straža oslobađa ručku sinkrono na pozivačkoj nitki putem `sock_drop`, ne dodjeljuje zadatke, ne ovisi o izvršitelju i ne curi.
