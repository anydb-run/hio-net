[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

TCP slojot na hio. Vrzuva na socket-osnovata od [hio_net](https://docs.rs/hio_net), nudi linearen socket graditel, listener, povezan tok i podeleni polovini, gi vključuva vrsuvanje, povrsuvanje, primanje i ispraćanje vo ednojadren event loop.

Interfejsot e dizajniran po poseduvanje: metodite za konfiguracija go potrosuvaat i go vraќaat graditelot, `bind`, `listen`, `connect` go prenesuvaat handleot po vrednost, dvete podeleni polovini deleat ist descriptor i go zatvoraat povesuvanjeto koga poslednata polovina se dekonstruira. Istiot socket nema da beje registriran dva pati, niti treba atomski prebrojuvac ili lock meѓu polovinite.

Затворањето има две патеки: експлицитниот `close().await` чека возачот да ја заврши операцијата и враќа грешка од затворањето, додека деструкцијата преку `sock_drop` синхронски ја ослободува раката на главната нитка со нула алокација, без да го блокира циклусот на настани.

## Ključni osobini

- Повторување врз основа на пробивање дупки: `TcpSock` ги поставува опциите за повторување со `set_reuse_addr` и `set_reuse_port`, `bind` ја отвора и ја врзува локалната адреса, `connect` директно се поврзува на веќе врзаната рачка, локалниот порт останува непроменет пред и по поврзувањето. Кога не е врзано, `connect` отвора нови рачки за секоја кандидатска адреса по ред; неуспешната се ослободува синхронски пред да се обиде следната; `connect_with` го праќа првиот товар заедно со ракуењето и го враќа буферот на сите патеки на неуспех.
- Dvoestopen listener: `TcpListener::bind_reused` istovremeno aktivira reuse za adresa i port, više jadra mogaat da se vezat na ista adresa, kernelot gi rasdeluva novite poveseni po site redovi; `TcpListener::bind` aktivira samo reuse za adresa, za restartiran server da ja zavzeme prvobitniot port. `accept_unbound` vraќa handle koj ne e registriran, `accept` go preuzima na ovaa jadro, `serve` obraduvava serijski na mestoto, `serve_concurrent` za sekoja povesena izvestuva task na ovaa jadro. Koga `mesh` karakteristikata e aktivna, `serve_dispatch` gi daava nevezanite handles na `SockCorePort`, strategijata za plasman ke ja poslede kon najlakovoto delovno jadro.
- Kompaktien tok i uprava no primanje: `TcpStream` nema kernel buffer koga e idle, handle, soodelen driver i pool soednik so eden opcionalen pramen za primanje se smestaat vo status pod 128 bajta. `recv_managed` ja jaime bloka od driver poolot, `AsyncReadManaged::fill_buf` i `consume` go citaat direktno na bloka, pramenot se vracna koga ke se isprazni.
- Нула-копирање пишување по потреба: `AsyncWriteRent::write` секогаш оди преку обичниот пат за испраќање; `write_zc` експлицитно го избира нула-копирањето и кога товарот ја достигнува `SEND_ZC_THRESHOLD` (4096 бајти) го предава на нула-копирањето испраќање на возачот, помалите товари сепак се копираат во кернелот, избегнувајќи трошење на регистрација и повици за завршување за мали рамки.
- Bez atomski operaciji, dve polovini vo poln duplex: `split` ja daava `ReadHalf` i `WriteHalf` po zaduvka, ne alokira niti zgovaluva referentni broj; `into_split` gi predava dvete polovini so poseduvanje, sekoja drzi soedilka, citanje i pisuvanje mogaat da se odvijat istovremeno, handleot se zatvora koga poslednata polovina se dekonstruira. `OwnedReadHalf::reunite` gi spoja dvete polovini od istiot tok nazad vo `TcpStream` i ja zema nepotrošenata pramen za primanje; meѓu toki vraќa `ReuniteError` so dvete polovini.

## Karakteristici po gate

| Karakteristika | Status | Deystvie |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Podrazber | Bez karakteristika | Lokalno vrsuvanje, povrsuvanje, listener, podela i primanje/ispraćanje, bez zavissnost od [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh` | Nepodrazber | Dodava `TcpListener::serve_dispatch` i `TcpError::Mesh`, uvodi zavissnost od [hio_mesh](https://docs.rs/hio_mesh) |

## Struktura na modulite

- `src/lib.rs`: deklaracija na modovi i re-export na crate korenot.
- `src/error.rs`: granici za neuspeh na `TcpError` – `Net`, `Io`, `Closed`, `ManagedPending` i `Mesh`, i prevod vo `std::io::Error`.
- `src/sock.rs`: `TcpSock` graditel i tokovi na vrsuvanje i povrsuvanje.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` i tri pristanovi za accept.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, uprava no primanje pramen i adaptivno ispraćanje.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, vnatresna soedilka i `ReuniteError`.
- `examples/tcp_echo.rs`: celokupno demonstracija so reuse listener, prolomuvački vrsuvanje, echo od polovini i uprava no citanje.

## Primeri za koristuvanje

Sljedešniot celokupno izvedliv primer odgovaara na `examples/tcp_echo.rs`:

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

## Pozadina na dizajn

Descriptor može da se registrira samo edna pat, toa ograničeno ja definira oblikot na interfejsot. `TcpSock` `bind` go potrosuva i go vrača sam sebe, pak vrsuvanje na vec vezanot vrednost daava `InvalidInput`; `listen` i `connect` ja zemat handleot po vrednost, povikuvacot nema da se koristi po predavanjeto. Tri chinita za prolom se fiksiraat: reuse opcii, lokalno vrsuvanje, povrsuvanje na protivna strana.

Koga listeneri se vezat na ista adresa, kernelot odgovara za rasdeluvanje na novi poveseni po site redovi, rasdeluvanje meѓu jadra ne predizvikuva edno prerabuvanje na podatoci. `accept_unbound` vraќa handle koj ne e registriran, strategijata za plasman moze da ja vidie adresa pred sekoja jadro da ja zavzeme; `serve_dispatch` direktno mu ja dava handleot na delovno jadro, izbegnuvaat prva registracija na primanoto jadro a pak transfer.

Струјата го одложува кернелскиот буфер сè до навистина треба. Управуваниот прием користи блокови од пул за едно читање, прозорекот веднаш се враќа по консумирање, неактивните врски не заземаат блокови; обичните читања продолжуваат да позајмуваат буфер на повикувачот. Нула-копирање испраќање бара регистрација на меморија и чекање на завршување; фиксните трошоци за мали товари не се исплатливи, `write_zc` затоа префрла меѓу нула-копирање и копирање според `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` не учествува во тоа префрлување, секогаш оди преку обично испраќање.

Разделувањето се случува само во едно јадро. Пазаната половина не држи бројач на референци; сопственичката половина користи `Rc` за да сподели еден чувар, последната половина синхронски се ослободува при деструкција. Насоките за читање и пишување се секоја за себе, но слојот за подготвеност задржува само еден чекач по насока; две задачи не можат истовремено да чекаат на иста насока. Чуварот ја ослободува раката синхронски преку `sock_drop` на нитката на повикувачот, не алоцира задачи, не зависи од извршителот и не истекува.
