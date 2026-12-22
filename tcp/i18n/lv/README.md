[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio TCP slānis. Balstoties uz [hio_net](https://docs.rs/hio_net) ligzdu pamatu, tas nodrošina lineāru ligzdu būvētāju, klausītāju, savienoto plūsmu un sadalītās pusdaļas, savācot saistīšanu, savienošanu, saņemšanu un sūtīšanu vienā kodola notikumu ciklā.

Saskarne ir projektota pēc īpašuma principa: konfigurācijas metodes patērē būvētāju un to atgriež, `bind`, `listen`, `connect` pārnēsā rokturus pēc vērtības, divas sadalītās pusdaļas dalās ar vienu un to pašu aprakstītāju un aizver savienojumu, kad tiek iznīkota pēdējā pusdaļa. Tāpēc viena un tā pati ligzda netiek reģistrēta divas reizes, un starp pusdaļām nav nepieciešams atomārs skaitītājs vai slēdze.

Slēgšanai ir divi ceļi: eksplīta `close().await` gaida dzinēja pabeigšanu un atgriež slēgšanas kļūdu, destruktors caur `sock_drop` sinhroni atbrīvo rokturi galvenajā pavedienā bez atmiņas piešķiršanas, neaizkavējot notikumu apriti.

## Galvenās īpašības

- Atkārtota saistīšana caurlaužas veidā: `TcpSock` izmanto `set_reuse_addr` un `set_reuse_port`, lai iestātu atkārtotas lietošanas opcijas, `bind` atver un saista lokālo adresi, `connect` tieši izveido savienojumu jau saistītajā rokturī, lokālais ports paliek nemainīts gan pirms, gan pēc savienojuma. Ja rokturs nav saistīts, `connect` secīgi atver jaunu rokturi katrai kandidātu adresei; neizdevušos mēģinājumu vispirms sinhroni atbrīvo, pēc tam mēģina nākamo. `connect_with` ļauj pirmo slodzi iznest kopā ar sākumpaklīzi un visos neveiksmes ceļos atgriež buferi.
- Divu režimu klausīšana: `TcpListener::bind_reused` vienlaikus aktivizē adreses un porta atkārtotu izmantošanu, vairāki kodoli var saistīt vienu un to pašu adresi, un kodols sadala jaunus savienojumus pa saviem rindām; `TcpListener::bind` aktivizē tikai adreses atkārtotu izmantošanu, ļaujot pārraustītajam serverim tieši atgūt sākotnējo portu. `accept_unbound` atgriež vēl nereaģistrētu rokturi, `accept` paņem pārvaldību šajā kodolā, `serve` apstrādā sekvenciāli uz vietas, `serve_concurrent` katram savienojumam izveido uzdevumu šajā kodolā. Aktivizējot `mesh` funkciju, `serve_dispatch` nodod nesaistītu rokturi `SockCorePort`, un novietošanas politika to sūta uz mazāk noslogoto darba kodolu.
- Kompakta plūsma un pārvaldīta saņemšana: `TcpStream` brīvajā laikā neaturā kodola buferi; rokturis, kopīgais vadītājs un pulka īpašnieks, kā arī neobligāta saņemšanas logs, ietilpst stāvoklī, kas nepārsniedz 128 baitus. `recv_managed` izlēņo blokus no vadītāja pulka, `AsyncReadManaged::fill_buf` un `consume` tieši lasa no šī bloka, un logs tiek atgriezts, tiklīdz ir izlasīts.
- Pieprasījuma nulles kopijas rakstīšana: `AsyncWriteRent::write` vienmēr izmanto parasto sūtīšanas ceļu; `write_zc` eksplīti izvēlas nulles kopiju, kad slodze sasniedz `SEND_ZC_THRESHOLD` (4096 baitus), to nodod dzinēja nulles kopijas sūtīšanai; mazākās slodzes joprojām tiek kopētas iekš kodola, lai izvairītos no reģistrācijas un pabeigšanas atpakaļsauciena izmaksām maziem kadriem.
- Nulles atomārs divpusu pilnā dubultvirziena režīms: `split` izsniedz `ReadHalf` un `WriteHalf` aizdevumā, neizveido un nepalielina pievienojumskaitītājus; `into_split` nodod divas pusdaļas, katra no kurām tur īpašuma kopīgu sargu, lasīšana un rakstīšana var notikt vienlaicīgi, un rokturis tiek aizvērts, kad tiek iznīkota pēdējā pusdaļa. `OwnedReadHalf::reunite` apvieno vienas un tās pašas plūsmas divas pusdaļas atpakaļ `TcpStream`, aizņemot patērēto saņemšanas logu; krusteniska plūsmu pārošana atgriež `ReuniteError` ar divām pusdaļām.

## Funkciju slēdži

| Funkcija     | Statuss   | Ietekme                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Noklusējuma būve | Bez funkcijām | Lokāla saistīšana, savienošana, klausīšana, sadalīšana un sūtnis-uzņēmums, bez atkarības no [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Nav noklusēta | Papildina ar `TcpListener::serve_dispatch` un `TcpError::Mesh`, ievieš [hio_mesh](https://docs.rs/hio_mesh) atkarību |

## Moduļu struktūra

- `src/lib.rs`: moduļu deklarācijas un crate saknes pārlikšana.
- `src/error.rs`: `TcpError` kļūdu zari `Net`, `Io`, `Closed`, `ManagedPending` un `Mesh`, kā arī pāreja uz `std::io::Error`.
- `src/sock.rs`: `TcpSock` būvētājs un saistīšanas, savienošanas plūsma.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` un trīs pieņemšanas cikli.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, pārvaldīts saņemšanas logs un adaptīva sūtīšana.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, iekšējais kopīgais sargs un `ReuniteError`.
- `examples/tcp_echo.rs`: pilnīga demonstrācija ar atkārtotu klausīšanu, caurredzes veida saistīšanu, sadalīto pusdaļu atspoguļošanu un pārvaldītu lasīšanu.

## Lietošanas piemēri

Šeit ir pilns, palaidams piemērs, kas atbilst `examples/tcp_echo.rs`:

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

## Projektēšanas konteksts

Aprakstītāju var reģistrēt tikai vienu reizi, un šis ierobežojums nosaka saskarnes formu. `TcpSock` `bind` patērē un atgriež pats, jau saistītas vērtības atkārtota saistīšana dod `InvalidInput`; `listen` un `connect` pēc vērtības paņem rokturi, un izsaukējs vairs nevar to izmantot pēc nodošanas. Caurredzei nepieciešamie trīs soļi ir nostiprināti kā atkārtotas izmantošanas opcijas, lokālās adreses saistīšana un pretējos gala punkta savienošana.

Klausītājam saistot vienu un to pašu adresi, kodols atbild par jauno savienojumu sadalīšanu dažādos rindās, un starpkodolu slodzes sadale nerada vienu datu pārnēsāšanu. `accept_unbound` atgriež vēl nereaģistrētu rokturi, tāpēc novietošanas politika var redzēt mērķa adresi pirms kāds kodols to paņem; `serve_dispatch` nodod rokturi tieši darba kodolam, izvairoties no reģistrācijas saņemšanas kodolā un pēc tam migrācijas.

Plūsma atliek kodola buferi līdz brīdim, kad tas patiešām ir nepieciešams. Pārvadātā saņemšanā pulka bloks nes vienu lasīšanu, logs, kad pilnībā patērēts, nekavējoties to atgriež; tukšie savienojumi neaizņem blokus. Parastā lasīšana joprojām izmanto izsauceja buferi. Nulles kopijas sūtīšanai ir jāreģistrē atmiņa un jāgaida pabeigums, fiksētās izmaksas mazākām slodzēm ir neizdevīgas, tāpēc `write_zc` atbilstoši `SEND_ZC_THRESHOLD` pārslēdzas starp nulles kopiju un parasto kopēšanu; `AsyncWriteRent::write` tajā pārslēgšanā nepiedalās, vienmēr izmanto parasto sūtīšanu.

Sadalīšana notiek tikai vienkodolā. Izaņemtā pusne nesatur atsauces skaitītāju; īpašnieka pusne ar `Rc` koplieto vienu sargu, pēdējās puses destruktors to sinhroni atbrīvo. Lasīšanas un rakstīšanas virzieni ir neatkarīgi, tomēr gatavības slānis katram virzienam saglabā tikai vienu gaidītāju, divi uzdevumi nevar vienlaicīgi gaidīt vienā virzienā. Sargs caur `sock_drop` sinhroni atbrīvo rokturi izsaucošajā pavedienā, nepiešķir uzdevumus, neatsaukas uz izpildītāju un nerada noplūdes.
