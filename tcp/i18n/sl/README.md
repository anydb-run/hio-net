[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

TCP plast za hio. Na podlagi soketov iz [hio_net](https://docs.rs/hio_net) ponuja linearnega gradbenika soketov, poslušalca, povezani tok in razdeljeni polovici, ter združi vezanje, povezovanje, prejemanje in pošiljanje v enojno jedrno dogodkovno zanko.

Vmesnik je zasnovan po načelu lastništva: konfiguracijske metode porabijo in vrnejo gradbenika, `bind`, `listen` in `connect` prenašajo ročaje po vrednosti, dve razdeljeni polovici delita isti deskriptor in povezavo zaprejo ob uničenju zadnje polovice. Ist soket se zato nikoli ne registrira dvakrat, med polovicama pa ni nujen niti atomski števec niti zaklep.

Zapiranje poteka po dveh steajah: eksplicitno `close().await` čaka na dokončanje gonila in vrne napako zapiranja; destruktor pa prek `sock_drop` sinhrono sprosti ročico na glavni niti brez alokacije, ne da bi blokiral zanko dogodkov.

## Ključne značilnosti

- Vezanje s ponovno uporabo na prebodbni način: `TcpSock` z `set_reuse_addr` in `set_reuse_port` nastavi možnosti ponovne uporabe, `bind` odpre in poveže lokalni naslov, `connect` pa neposredno vzpostavi povezavo na že vezanem ročaju; lokalni port ostane nespremenjen pred in po povezovanju. Ko ročaj še ni vezan, `connect` za vsak kandidatni naslov odpre nov ročaj – neuspešnega najprej sinhrono sprosti in nato poskuša naslednjega; `connect_with` prvo obremenitev izpelje skupaj s protokom dogovarjanja in na vseh poteh ob napaki vrne medpomnilnik.
- Dvojno poslušanje: `TcpListener::bind_reused` hkrati omogoči ponovno uporabo naslova in porta, več jedrov se lahko veže na isti naslov, jedro pa nove povezave usmeri v svoje vrste; `TcpListener::bind` omogoči le ponovno uporabo naslova, kar omogoči ponovno zagon strežnika na prvotnem portu. `accept_unbound` vrne še ne registriran ročaj, `accept` prevzame na tem jedru, `serve` obdeluje na kraju v zaporedju, `serve_concurrent` za vsako povezavo izpelje novo nalogo na tem jedru. Z zagnano lastnostjo `mesh` `serve_dispatch` predaja nevezan ročaj v `SockCorePort`, kjer ga strategija razporejanja usmeri na delovno jedro z najmanjšo obremenitvijo.
- Kompakten tok in upravljano prejemanje: `TcpStream` v mirovanju ne drži jedrnih bufferjev, ročaj, skupni gonilec in lastnik terena ter eno izbično sprejemno okno se znesejo v stanje manj kot 128 bajtov. `recv_managed` iz terena gonilnika izposodi blok, `AsyncReadManaged::fill_buf` in `consume` neposredno berejo na tem bloku, ko se okno izprazni, ga vrne.
- Po potrebi pisanje brez kopiranja: `AsyncWriteRent::write` vedno sledi običajnemu potu pošiljanja; `write_zc` eksplicitno izbere pošiljanje brez kopiranja, ko obremenitev doseže `SEND_ZC_THRESHOLD` (4096 B), jo preda gonilu za pošiljanje brez kopiranja; manjše obremenitve se še vedno kopirajo v jedro, kar izogiba stroškom registracije in povratnih klicev ob dokončanju za majhna okna.
- Brez atomske dvojne polovice za polni dvosmerni način: `split` izposodi `ReadHalf` in `WriteHalf`, ne dodeli in ne poveča števila referenc; `into_split` odda dve polovici z lastništvom, ki imajo vsaka svoj skupni varovnik, branje in zapisovanje potekata hkrati, ročaj se zapre ob uničenju zadnje polovice. `OwnedReadHalf::reunite` združi dve polovici istega toka nazaj v `TcpStream` in prevzame še neuporabljeno sprejemno okno; medtokovni par vrne `ReuniteError` z dvema polovicama.

## Preklapljanje lastnosti

| Lastnost     | Stanje   | Vloga                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| privzeta gradnja | brez lastnosti | Lokalno vezanje, povezovanje, poslušanje, razdelitev in prejemanje/pošiljanje, brez odvisnosti od [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | neprivzeto | Dodajo `TcpListener::serve_dispatch` in `TcpError::Mesh`, uvede odvisnost [hio_mesh](https://docs.rs/hio_mesh) |

## Struktura modulov

- `src/lib.rs`: deklaracije modulov in ponovni izvoz iz korena crate-a.
- `src/error.rs`: veja neuspeha `Net`, `Io`, `Closed`, `ManagedPending` in `Mesh` pri `TcpError`, ter pretvorba v `std::io::Error`.
- `src/sock.rs`: gradbenik `TcpSock` in tok vezanja ter povezovanja.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` in tri sprejemni kroži.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, upravljana sprejemna okna in prilagodljivo pošiljanje.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, interni skupni varovnik in `ReuniteError`.
- `examples/tcp_echo.rs`: celoten prikaz ponovne uporabe poslušanja, prebijanja luknje pri vezanju, odmeva razdeljenih polovic in upravljanja branja.

## Primeri uporabe

Naslednji celoten delujoč primer ustreza `examples/tcp_echo.rs`:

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

## Ozadje oblikovanja

Deskriptor se lahko registrira le enkrat, ta omejitev določa obliko vmesnika. `bind` v `TcpSock` porabi in vrne sebe, ponovno vezanje že vezane vrednosti vrne `InvalidInput`; `listen` in `connect` prevzameta ročaj po vrednosti, klicevnik ga po predaji ne more več uporabljati. Trije koraki za prebijanje luknje so fiksni: možnosti za ponovno uporabo, vezanje lokalnega naslova, povezovanje s sogovornikom.

Ko poslušalci vežejo na isti naslov, jedro zagotavlja, da se nove povezave porazdelijo med različne vrste, medjedrno deljenje ne povzroči prenosu podatkov. `accept_unbound` vrne še ne registriran ročaj, strategija razporejanja lahko zato pred prevzemom kateregakoli jedra že vidi ciljni naslov; `serve_dispatch` ročaj neposredno odda delovnemu jedru, s tem se izogiba odstopu za registracijo na sprejemnem jedru in migraciji.

Tok jedrske medpomnilnike odlaga do trenutka, ko so dejansko potrebni. Upravljanje sprejemanja uporablja bloke iz skladišča za eno branje; ko okno vsebino porabi, bloke takoj vrne, neaktivne povezave pa blokov ne zasedajo; običajna branja še naprej posojata medpomnilnik klicalnika. Pošiljanje brez kopiranja zahteva registracijo pomnilnika in čakanje na dokončanje – fiksni strošek na majhnih obremenitvah se ne izplača, zato `write_zc` preklopi med pošiljanjem brez kopiranja in kopiranjem glede na `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` v tem preklopu ne sodeluje in vedno sledi običajnemu pošiljanju.

Razcepitev se zgodi izključno znotraj enega jedra. Posojena polovica ne nosi referenčne številke; polovica s lastništvom prek `Rc` deli enega varovnika, ko pa se zadnja polovica uniči, se varovnik sinhrono sprosti. Smeri branja in pisanja sta vsaka samostojna, vendar pripravljenostni sloj za vsako smer vzdržuje le enega čakalca – dve nalogi ne moreta hkrati čakati iste smeri. Varovnik prek `sock_drop` sinhrono sprosti ročico na kličujoči niti, ne dodeljuje nalog, ni odvisen od izvajalca in ne pušča uhajanja.
