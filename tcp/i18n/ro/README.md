[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Stratul TCP pentru hio. Peste baza de socket din [hio_net](https://docs.rs/hio_net), oferă constructori de socket liniari, ascultătoare, fluxuri conectate și jumătăți separate, reunificând legarea, conectarea, primirea și trimiterea într-o buclă de evenimente pe un singur nucleu.

Interfața este proiectată pe bază de deținere (ownership): metodele de configurare consumă constructorul și îl revin, iar `bind`, `listen` și `connect` transmit manerele pe valoare. Cele două jumătăți rezultate din separare împărtășesc același descriptor, iar conexiunea se închide când ultima jumătate este destructată. Același socket nu va fi astfel niciodată înregistrat de două ori, iar între jumătăți nu sunt necesare contoare atomice sau lock-uri.

Închiderea se face pe două căi: `close().await` așteaptă explicit completarea driverului și returnează eroarea de închidere, iar distrugerea eliberează sincron, cu alocare zero, descriptorul pe firul principal prin `sock_drop`, fără a bloca bucla de evenimente.

## Caracteristici principale

- Legare cu reutilizare prin perforare: `TcpSock` setează opțiunile de reutilizare prin `set_reuse_addr` și `set_reuse_port`, `bind` deschide și leagă adresa locală, iar `connect` inițiază conexiunea direct pe descriptorul deja legat, portul local rămânând neschimbat înainte și după stabilirea conexiunii. Dacă nu s-a efectuat legare, `connect` deschide un descriptor nou pentru fiecare adresă candidată; cel eșuat este eliberat sincron înainte de a se încerca următoarea; `connect_with` permite primei sarcini de date să fie transmisă odată cu negocierea și restituie memoria tampon pe toate căile de eșec.
- Ascultare bimod: `TcpListener::bind_reused` activează simultan reutilizarea adresei și a portului, astfel încât mai multe nuclee pot lega aceeași adresă, iar kernelul distribuie conexiunile noi către cozile respective; `TcpListener::bind` activează doar reutilizarea adresei, permițând unui server reluat să preia direct portul original. `accept_unbound` returnează un maner neînregistrat; `accept` preia controlul pe nucleul local; `serve` procesează secvențial pe loc; `serve_concurrent` lansează un task pe nucleul local pentru fiecare conexiune. Cu trăsătura `mesh` activată, `serve_dispatch` înmânează manerul nelegat către `SockCorePort`, iar politica de plasare îl direcționează către nucleul de lucru cu cea mai mică încărcare.
- Flux compact și primire administrată: `TcpStream` nu deține tamponuri de kernel atunci când este inactiv; manerul, driverul și proprietarul de pool partajate, precum și o fereastră de primire opțională, se încadrează într-o stare de sub 128 de octeți. `recv_managed` închiriază blocuri din pool-ul driverului; `AsyncReadManaged::fill_buf` și `consume` citesc direct pe acel bloc, iar fereastra se restituie imediat ce este citită complet.
- Scriere cu zero-copiere la cerere: `AsyncWriteRent::write` urmează întotdeauna calea de trimitere obișnuită; `write_zc` alege explicit zero-copiere și, când sarcina de date atinge pragul `SEND_ZC_THRESHOLD` (4096 de octeți), o preda driverului pentru trimitere cu zero-copiere, în timp ce sarcinile mai mici sunt încă copiate în nucleu, evitând overhead-ul de înregistrare și al apelurilor la împlinire pentru cadrele mici.
- Full-duplex pe două jumătăți, fără operații atomice: `split` împrumută `ReadHalf` și `WriteHalf`, fără alocare și fără incrementare a contorului de referințe; `into_split` emite două jumătăți cu ownership, fiecare deținând un gardian partajat, permițând lectura și scrierea simultan; manerul se închide când ultima jumătate este destructată. `OwnedReadHalf::reunite` îmbină cele două jumătăți ale aceluiași flux într-un `TcpStream`, preluând și fereastra de primire neconsumată; perechile între fluxuri diferite returnează un `ReuniteError` care conține ambele jumătăți.

## Poartele de trăsături

| Trăsătură     | Stare   | Rol                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Construcție implicită | Fără trăsături | Legare, conectare, ascultare, separare și trimitere/primire locale, fără dependență de [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Neimplicită | Adaugă `TcpListener::serve_dispatch` și `TcpError::Mesh`, introduce dependența de [hio_mesh](https://docs.rs/hio_mesh) |

## Structura modulelor

- `src/lib.rs`: declarații de module și re-export de la rădăcina crate.
- `src/error.rs`: ramurile de eșec ale `TcpError` – `Net`, `Io`, `Closed`, `ManagedPending` și `Mesh` –, precum și conversia la `std::io::Error`.
- `src/sock.rs`: constructorul `TcpSock` și fluxurile de legare și conectare.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` și cele trei bucle de acceptare.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, fereastra de primire administrată și trimiterea adaptivă.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, gardianul partajat intern și `ReuniteError`.
- `examples/tcp_echo.rs`: demonstrație completă cu ascultare cu reutilizare, legare pe model NAT hole-punching, eșou pe jumătăți separate și citire administrată.

## Exemplu de utilizare

Următorul exemplu complet și funcțional corespunde fișierului `examples/tcp_echo.rs`:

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

## Contextul de proiectare

Un descriptor poate fi înregistrat o singură dată; această constrângere determină forma interfeței. `bind` al `TcpSock` consumă și revine pe sine însuși; o valoare deja legată, la a doua legare, produce `InvalidInput`; `listen` și `connect` preiau manerul pe valoare, astfel încât apelantul nu-l mai poate folosi după cedare. Cele trei pași necesari pentru NAT hole-punching sunt cristalizate: setarea opțiunilor de reutilizare, legarea adresei locale și conectarea la celălăt.

Când un ascultător leagă aceeași adresă, kernelul se ocupă de distribuirea conexiunilor noi către cozile diferite; echilibrarea sarcinii pe nuclee nu implică o copie de date. `accept_unbound` returnează un maner neînregistrat, astfel încât politica de plasare poate vedea adresa țintă înainte ca orice nucleu să preia controlul; `serve_dispatch` înmânează manerul direct nucleului de lucru, economisind turul dus-întors de a înregistra mai întâi pe nucleul de primire și apoi migra.

Fluxul amână alocarea memoriei tampon a nucleului până devine cu adevărat necesară. Recepția administrată utilizează un bloc din pool pentru o citire; fereastra îl restituie imediat după consumare, iar conexiunile inactive nu ocupă blocuri; citirea obișnuită continuă să folosească memoria tampon a apelantului. Trimiterea cu zero-copiere necesită memorie înregistrată și așteaptă completarea, overhead-ul fix nefiind rentabil pentru sarcini mici; de aceea `write_zc` comută între zero-copiere și copiere pe baza `SEND_ZC_THRESHOLD`, în timp ce `AsyncWriteRent::write` nu participă la această comutare, urmând întotdeauna calea de trimitere obișnuită.

Despărțirea are loc exclusiv în interiorul unui singur nucleu. Jumătatea împrumutată nu deține un numărător de referințe; jumătatea proprietară folosește `Rc` pentru a partaja un singur paznic, iar destructorul ultimei jumătăți eliberează sincron. Direcțiile de citire și scriere sunt independente, dar stratul de pregătire păstrează un singur așteptător pe direcție, iar două sarcini nu pot aștepta simultan aceeași direcție. Paznicul eliberează descriptorul sincron pe firul apelant prin `sock_drop`, fără alocări de sarcini, fără dependență de un executor și fără scurgeri.
