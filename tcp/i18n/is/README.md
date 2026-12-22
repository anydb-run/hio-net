[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

TCP-lag hio. Það býður upp á línulegan sokkasmíðara, hlustara, tengda strauma og klofna hálfa ofan á sokkagrunninum í [hio_net](https://docs.rs/hio_net), og sameinar bindingu, tengingu, móttöku og sendingu í einkjarna atburðalykkju.

Viðmótinu er hannað út frá eignarhaldi: stillingaraðferðir taka eignarhald á smíðaranum og skila honum, `bind`, `listen` og `connect` taka biðslurnar sem gildi, og báðar klofnu hálvarnar deila sama lýsara og loka tengingunni þegar síðasta hálfan er fellig. Sami sokkurinn er því aldrei skráður tvisvar og hálvarnar þurfa hvorki atómtalningu né læsingu.

Lokun hefur tvær leiðir: skýr `close().await` bíður eftir að drifinn hafi lokið og skilar lokunarvilla; niðurbrot frjálsar víst samstillt án úthlutunar á meindráttinum með `sock_drop` og stekkur ekki atburðahring.

## Helstu eiginleikar

- Endurnýtingartenging með hole-punching: `TcpSock` stillir endurnýtingarvalmöguleika með `set_reuse_addr` og `set_reuse_port`, `bind` opnar og tengir staðbundna netföng, `connect` tengir beint á bundna vísnum, staðbundinn netnumur breytist ekki fyrir eða eftir tengingu. Ef vísnum er ekki bundið, opnar `connect` nýjan víst fyrir hvern kost netfang annað undir annað, sá kostur sem mistekst er frjálsaður samstillt áður en næsti er reyndur; `connect_with` látar fyrstu hleðsluna fara með höndstökkinu og skilar bústöðvætti á öllum leiðum þar sem hlutur mistekst.
- Tvíhátta hlustun: `TcpListener::bind_reused` virkjar bæði endurnotkun vistfangs og gáttar, svo fleiri kjarnar geta bundið sama vistfang og kjarninn dreifir nýjum tengingum á þeirra biðraðir; `TcpListener::bind` virkjar aðeins endurnotkun vistfangs, svo endurræstir þjónar geti tekið upprunalegu gáttina aftur beint. `accept_unbound` skilar biðslum sem enn hafa ekki verið skráðir, `accept` tekur yfir á núverandi kjarna, `serve` meðhöndlar raðbundið á staðnum og `serve_concurrent` ræsir verk á núverandi kjarna fyrir hverja tengingu. Þegar `mesh`-eiginleikinn er virkur afhendir `serve_dispatch` óbundna biðslu til `SockCorePort` og staðsetningarstefnan sendir hana til vinnukjarnans sem er minnst álagður.
- Þjappaðir straumar og stýrð móttaka: `TcpStream` heldur engu kjarnabiðminni þegar það er aðgerðalaust; biðslur, sameiginlegur rekill og póleigandi og valfrjáll móttökugluggi rúmast í ástandi sem er minna en 128 bæti. `recv_managed` leigir blokk úr pól rekilsins, `AsyncReadManaged::fill_buf` og `consume` lesa beint úr blokkinni og blokkinni er skilað um leið og glugginn er tómur.
- Zero-copy skrifting eftir þörf: `AsyncWriteRent::write` fer alltaf í gegnum venjulega sendiheið; `write_zc` velur skýrt zero-copy, þegar hleðsla nær `SEND_ZC_THRESHOLD` (4096 bít) er hún gæfð drifnum í zero-copy sendi, minni hleðslur færist samt inn í kjarnann til að forðast kostnað skráningar og lögðra viðvöruna við smáfræmu.
- Atómlaus tvíhálf full-duplex: `split` lánar `ReadHalf` og `WriteHalf` án úthlutanar og án þess að auka vísunartalninguna; `into_split` skilar tveimur eignarhálfum sem halda hvor um sig sameiginlegum vörð, lesa og skrifa má samtímis og biðslunum er lokað þegar síðasta hálfan er fellig. `OwnedReadHalf::reunite` sameinar hálvar sama straums aftur í `TcpStream` og tekur með óneyttan móttökuglugga; ef hálvar úr mismunandi straumum eru paraðar saman kemur `ReuniteError` sem inniheldur báðar hálvarnar.

## Stýring með eiginleikum

| Eiginleiki | Staða | Hlutverk |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Sjálfgefin bygging | Engir eiginleikar | Staðvær binding, tenging, hlustun, klofning og sending og móttaka, án þess að treysta á [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh` | Ekki sjálfgefið | Bætir við `TcpListener::serve_dispatch` og `TcpError::Mesh` og gerir [hio_mesh](https://docs.rs/hio_mesh) að háði |

## Einingaskipan

- `src/lib.rs`: einingayfirlýsingar og endurútflutningur frá craterót.
- `src/error.rs`: bilanaafbrigðin `Net`, `Io`, `Closed`, `ManagedPending` og `Mesh` í `TcpError` og umbreyting í `std::io::Error`.
- `src/sock.rs`: `TcpSock`-smíðarinn og bindingar- og tengiferlið.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` og þrjár móttökulykkjur.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, stýrður móttökugluggi og aðlögunarhæf sending.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, innri sameiginlegur vörður og `ReuniteError`.
- `examples/tcp_echo.rs`: fullkomið sýnidæmi um endurnotuða hlustun, götunarbindingu, bergmál með klofnum hálfum og stýrða lestur.

## Notkunardæmi

Eftirfarandi fullkomna og keyranlega dæmi samsvarar `examples/tcp_echo.rs`:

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

## Hönnunarbakgrunnur

Lýsara má aðeins skrá einu sinni og þessi skorða ákvarðar lögun viðmótsins. `bind` á `TcpSock` tekur eignarhald á sjálfu sér og skilar því; ef þegar bundnu gildi er bundið aftur fæst `InvalidInput`. `listen` og `connect` taka biðslurnar sem gildi, svo kallandi getur ekki haldið áfram að nota þær eftir afhendingu. Þau þrjú skref sem götun krefst eru föst sem endurnotunarvalkostir, binding við staðvært vistfang og tenging við mótaðila.

Þegar hlustarar binda sama vistfang sér kjarninn um að dreifa nýjum tengingum á mismunandi biðraðir og dreifingin milli kjarna kallar ekki á neina gagnaflutninga. `accept_unbound` skilar biðslum sem enn hafa ekki verið skráðir, svo staðsetningarstefnan getur séð áfangavistfangið áður en einhver kjarni tekur yfir; `serve_dispatch` afhendir biðslurnar beint til vinnukjarna og sleppir því ferðinni fram og til baka sem felst í að skrá þær fyrst á móttökjukjarna og flytja þær síðan.

Streymi frestrar kjarnabústöðvætti þar til það er raunverulega nauðsynlegt. Stjórntað móttökum notar pólblock fyrir einn les; gluggi sem er notað er strax skilað, óvirkar tengingar nýta ekki block; venjuleg les fer áfram að lána bústöðvætti kallarans. Zero-copy sendi krefst skráningar minni og bíður eftir loki; fastur kostnaður á minni hleðslur er ekki skiljanlegt, `write_zc` skipti því á milli zero-copy og afritunar eftir `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` tekur ekki þátt í því skipti, fer alltaf í gegnum venjulega sendiheið.

Að skipta verður aðeins innan einnar kjarna. Lánaður helmingur haldar ekki vísunartölu; eiginleghelmingur notar `Rc` til að deila vörð; þegar síðasti helmingur niðurbrotast er hann samstillt frjálsaður. Les- og skrifaheið eru hvort um sig óháðar, en klárleikslagið heldur aðeins einum biðanda í hverri heið; tveir verkefni geta ekki samtíma biðið á sömu heið. Vörðin frjálsar víst samstillt á kallaradráttinum með `sock_drop`; hún úthlutar ekki verkefni, reiðurst ekki á framkvæmdaraðila, og lekir ekki.
