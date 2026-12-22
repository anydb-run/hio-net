[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Haen TCP hio. Mae'n darparu, ar sail seiti [hio_net](https://docs.rs/hio_net), adeiladwr seiti llinol, clywyr, llifoedd cysylltedig a hannerau rhannu, gan roi bind, cysylltu, derbyn a gorffen mewn cylch digwyddiadau un craidd.

Mae rhyngwynebau wedi'u dylunio yn ôl perthyniaeth: mae dulliau cyflunadu yn defnyddio ac yn dychwelyd yr adeiladwr, mae `bind`, `listen`, `connect` yn pasio dolennau fel gwerth, a'r ddau hanner a rhannwyd yn rhannu'r un disgrifiwr ac yn cau'r cysylltiad pan gaiff yr hanner olaf ei ddadgweithredu. Felly ni all yr un seiti gael ei gofrestru ddwywaith, ac nid oes angen cyfrif atomig na llechi rhwng hannerau.

Mae cau â dau olwyn: mae `close().await` eglawn yn aros hyd nes i'r gyfrwng orffen ac yn dychwelyd gwall cau; mae datbryd yn rhyddhau'r deal yn gyson trwy `sock_drop` ar y prif linyn heb alw am newid, heb ffinio'r cylch digwyddiadau.

## Nodweddion craidd

- Dolen ddefnyddio eto mewn ffordd twilio: mae `TcpSock` yn gosod opsiynau ddefnyddio eto gyda `set_reuse_addr`, `set_reuse_port`; mae `bind` yn agor a chysylltu cyfeiriad lleol; mae `connect` yn cysylltu'n uniongyrchol ar y deal sydd eisbles wedi'i gysylltu, gan gadw'r porth lleol yn annewidiol cyn ac ar ôl y cysylltiad. Pan nad oes cysylltiad, mae `connect` yn agor deal newydd ar gyfer pob cyfeiriad rhagarwchol un wrth un, gan ryddhau'r un anaf yn gyson cyn ceisio'r nesaf; mae `connect_with` yn caniatáu i'r llwyth cyntaf gael ei gyfleudio gyda'r gwybodaeth cysylltu, ac yn dychwelyd y byffor ar bob llwybr methu.
- Glywed ar ddwy fodd: mae `TcpListener::bind_reused` yn galluogloi defnyddiad eto cyfeiriad a phorth ar yr un pryd, gall nifer o gerneudau roi'r un cyfeiriad, ac mae'r kernell yn dosbarthu cysylltiadau newydd i'u hollwynion eu hunain; mae `TcpListener::bind` yn galluogloi defnyddiad eto cyfeiriad yn unig, i gael y porth gwreiddiol yn ôl gan weithredwr adgychwyn. Mae `accept_unbound` yn dychwelyd dolen heb ei chofrestru eto, mae `accept` yn cymryd drosodd ar y craidd lleol, mae `serve` yn prosesu'n gyfresol ar y safle, a `serve_concurrent` yn ennyn dasg craidd lleol ar gyfer pob cysylltiad. Ar ôl galluogloi'r nodwedd `mesh`, mae `serve_dispatch` yn rhoi dolennau heb eu rhoi i `SockCorePort`, ac mae Strategaeth Lefoli yn eu hanfon i'r craidd gweithio lleiaf gweithredol.
- Llif cryno a derbyn gofreiddiol: nid oes gan `TcpStream` garchrau kernell wrth ei fod ar gau; caiff y dolen, y gyrru cyfrannol a berchennog y pwll ac un porth derbyn dewisol eu pacio mewn cyflwr o lai nag 128 beid. Mae `recv_managed` yn prynnu bloc o bwll y gyrru; mae `AsyncReadManaged::fill_buf` a `consume` yn darllen yn uniongyrchol ar y bloc hwnnw, ac mae'r porth yn cael ei ddychwelyd yn syth pryd pan fo wedi'i darllen yn wag.
- Copïo sero yn unig pan fo angen: mae `AsyncWriteRent::write` bob amser yn dilyn llwybr anfon arferol; mae `write_zc` yn dewis copïo sero yn eglawn, gan ysgynnu i anfon copïo sero y gyfrwng pan fydd y llwyth yn cyrraedd `SEND_ZC_THRESHOLD` (4096 beit), mae llwythau llai yn dal i gael eu copïo i'r cenhedl, gan osgod cost cofrestru a chaelbwaith cwblhau ar ymddirion fach.
- Dau-hanner llawn-duble zero-atomig: mae `split` yn prynu `ReadHalf` a `WriteHalf` heb alloco na chynyddu cyfrif cyfeirio; mae `into_split` yn rhoi ddau hanner perthyniaeth sy'n caru gwarchodwr cyfrannol eu hunain, gall darllen a sgrifennu gweithred ar yr un pryd, ac mae'r dolen yn cael ei chau pan gaiff yr hanner olaf ei ddadgweithredu. Mae `OwnedReadHalf::reunite` yn cyfuno'r ddau hanner o'r un llif yn ôl i `TcpStream`, gan gymryd y porth derbyn heb ei ddefnyddio eto; mae pâr rhwng lifoedd yn dychwelyd `ReuniteError` gyda dau hanner.

## Goleuo nodweddion

| Nodwedd | Statws | Gweithred                                                                                              |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Adeiladu rhagosod | Dim nodweddion | Bind, cysylltu, gwylio, rhannu a derbyn/anfon lleol, heb ddatgwyddiad ar [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh` | Nid rhagosod | Yn ychwanegu `TcpListener::serve_dispatch` a `TcpError::Mesh`, yn cyflwyno dibyniaeth ar [hio_mesh](https://docs.rs/hio_mesh) |

## Strwythur modwl

- `src/lib.rs`: Datganiadau modwl a ail-allguddiadau gwreiddyn y crate.
- `src/error.rs`: Cangen methiant `TcpError` – `Net`, `Io`, `Closed`, `ManagedPending` a `Mesh` – a throsi i `std::io::Error`.
- `src/sock.rs`: Adeiladwr `TcpSock` a proses bind a chysylltu.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` a thri chylch derbyn.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, porth derbyn gofreiddiol a anfon addasol.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, gwarchodwr cyfrannol mewnol a `ReuniteError`.
- `examples/tcp_echo.rs`: Dangos lawn o glywed defnyddiad eto, bind trwy draffrwd pinhole, hannerau rhannu adlew a darllen gofreiddiol.

## Enghreifftiau defnydd

Mae'r enghraifft lawn a gweithredol ganlynol yn cyfateb i `examples/tcp_echo.rs`:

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

## Cefndir dyluniadol

Gall disgrifiwr gael ei gofrestru unwaith yn unig, ac mae'r cyfyngiad hwn yn pennu siâp y rhyngwyneb. Mae `bind` `TcpSock` yn defnyddio ac yn dychwelyd ei hun; mae gwerth wedi'i roi yn rhoi eto yn rhoi `InvalidInput`; mae `listen` a `connect` yn cymryd y dolen fel gwerth, felly ni all yr alwerydd barhau i'w defnyddio ar ôl cludo. Caiff y tri cham sydd eu hangen ar draffrwd eu selio fel opsiynau defnyddiad eto, rhoi cyfeiriad lleol, a chysylltu â'r pen llall.

Pan fo clywyr yn rhoi'r un cyfeiriad, mae'r kernell yn gyfrifol am ddosbarthu cysylltiadau newydd i gwestai gwahanol, ac nid yw cyfrannu craidd croes yn cynhyrchu un trosglwyddo data. Mae `accept_unbound` yn dychwelyd dolen heb ei chofrestru eto, felly gall Strategaeth Lefoli weld y cyfeiriad targed cyn i unrhyw gwaith gymryd drosodd; mae `serve_dispatch` yn rhoi'r dolen yn uniongyrchol i'r craidd gweithio, gan osgoi'r taith ymlaen ac yn olaf o gofrestru ar y craidd derbyn yn gyntaf ac yna trosglwyddo.

Mae'r llif yn oedi byfforau cenhedlesol hyd nes ydynt yn wirioneddol rhaid eu defnyddio. Mae derbyn rheolol yn defnyddio bloci poel i gynnal un darlleniad, gan eu dychwelyd yn syth wrth i'r ffenestr eu defnyddio'n llawn; nid ydy cysylltiadau gwag yn meddu bloci; mae darlleniadau arferol yn parhau i brydlyngu byffor y galwyr. Mae anfon copïo sero angen cofrestru cof ac aros am gwmpletiad, nid yw'r gost sefydlog ar llwythau bach yn werth, felly mae `write_zc` yn newid rhwng copïo sero a chopïo yn ôl `SEND_ZC_THRESHOLD`; nid yw `AsyncWriteRent::write` yn cymryd rhan yn y newid hwnnw, bob amser yn dilyn llwybr anfon arferol.

Mae rhannu yn digwydd o fewn un craig yn unig. Nid yw'r hanner byddlyngol yn cymhwyso cyfrif cyfeirnod; mae'r hanner perchnaol yn defnyddio `Rc` i rannu gwarchodwr, ac yn rhyddhau yn gyson wrth i'r hanner olaf gael ei ddadfar. Mae cyfeiriadau darllen ac sgrifennu ar wahân, ond mae'r haen baroddeb yn cadw dim ond un arosydd fesul cyfeiriad, ni all dau ddarpar arhos ar y cyfeiriad un yr un pryd. Mae'r gwarchodwr yn rhyddhau'r deal yn gyson trwy `sock_drop` ar y linyn galw, heb ddoealu darparau, heb dibynnu ar weithredydd, ac heb ffinio.
