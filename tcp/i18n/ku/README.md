[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Qatê TCP yê hio. Li ser bingeha soketa [hio_net](https://docs.rs/hio_net) amadekarê soketa xêzikî, guhdar, riyê girêdayî û nîvên veqetandî dide, û girêdan, têkevtin, wergirtin û şandinê di nav loop-a bûyerên hîkernok de kom dike.

Rûber li gorî xwedîbûnî hatine sêwirandin: metodên veavakirinê amadekarê dixin û vedigerînin, `bind`, `listen`, `connect` destûyê bi nirxê derbas dikin, du nîvên veqetandî heman nûnêrê parve dikin û dema nîva dawî têk diçe girêdanê digirin. Ji ber vê yekê heman soket du caran nayê qeydkirin, û di navbera nîvan de hejmaroka atomî an kilîk hewce nabe.

Du rê ji girtinê hene: `close().await` a bi awayê diyar ji driver re hindeyê dibe û xeta girtinê vedigerîne; di dema têkçûnê de jî bi rêya `sock_drop` li ser xêla sereke bi sifir-allokeyonê bi heman-demî handle'yê serbest dixe û loop-a bûyeran narevikîne.

## Taybetmendiyên sereke

- Berdêl-girêdana bi awayê lêdanê: `TcpSock` bi `set_reuse_addr` û `set_reuse_port` vebijarkên karzimanê diyar dike; `bind` handle'a xweyî vedike û girêdide, `connect` ser bi handle'a jêrhatî ya girêdayî ve bi rasterastî girêdide, port-a xweyî berî û piştî girêdanê wekî xwe dimîne. Gira wê neyabe girêdayî, `connect` ji bo her navxêna namezêwî yek-yek handle'a nû vedike, ya ku têk diçe pêşî bi heman-demî serbest dixe û dûv re ya din diprove; `connect_with` peyama yekem bi destpêka têkilî ve derdixe û li ser hemû rêyên têkçûnê buffer-an vedigerîne.
- Guhdara du-modî: `TcpListener::bind_reused` hem navnîşanê hem portê ji nû ve bikêr tîne, çend hîkernok dikarin heman navnîşanê bigirênin, û kernek nû girêdanên nû dabeş dike nav navberên bixwe; `TcpListener::bind` tenê dubarekirina navnîşanê bikêr tîne, ji bo xizmeta veavakirî da ku rasterast vegerin portê berê. `accept_unbound` destûya neqeydkirî vedigerîne, `accept` li ser hîkernoka herêmî digire, `serve` li cihê xwe bi rê ve dike, `serve_concurrent` ji bo her girêdanê karê hîkernoka herêmî derdixe. Dema taybetmendiya `mesh` bê çalakirin, `serve_dispatch` destûya negirêdayî ji bo `SockCorePort` dide, û li gorî sêwira danîkirinê bişîne hîkernoka xizmetger a siviktirîn.
- Qeraxa tenik û wergirtina birêvebirî: `TcpStream` dema bêkar baferekê ji kernekê nadigire, destû, pêşvebirê parvekirî û xwedîya holê û pencereke wergirtinê (ewlek) di qonaxa kêmtirî 128 bayt de tê danîn. `recv_managed` bloke ji holê pêşvebirê kirê dike, `AsyncReadManaged::fill_buf` û `consume` rasterast li ser wê blokê dixwînin, dema pencere vala dibe tê vegerandin.
- Nivîsa sifir-koopiyê bi awayê bixwestinê: `AsyncWriteRent::write` her tim rêya şandinê ya asayî diçe; `write_zc` bi awayekî diyar sifir-koopiyê hilbijêre, dema bar bigihêje `SEND_ZC_THRESHOLD` (4096 bayt) dide şandina sifir-koopiyê ya driver, barê biçûktir hîn jî di nav kernel de tên koopyakirin da ku ji lêzêdeya qeydkirinê û bexşîna qedandî ji bo çarçovên biçûk dûr bixe.
- Dû-nîvê bê-atomî ya du-alî: `split` `ReadHalf` û `WriteHalf` bi kirê dide, ne kopîyê dike û ne jî hejmaroka referansê zêde dike; `into_split` du nîvên xwedîbûnî dide ku her yek xwedîya parvekirî ye, xwendin û nivîsîn dikarin di heman demê de bidome, destû dema nîva dawî têk diçe tê girtin. `OwnedReadHalf::reunite` du nîvên heman qeraxê dîsa dike `TcpStream` û pencereya wergirtina nenihşandî jî bi xwe dibîne; cotbûna di navbera qeraxên cuda de `ReuniteError` bi du nîvan vedigerîne.

## Girtina taybetmendiyan

| Taybetmendî     | Rewş   | Kar                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Arasteya berdest | Bê taybetmendî | Girêdana herêmî, têkevtin, guhdarkirin, veqetandin û wergirtin/şandin, bê guncana [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Ne berdest | `TcpListener::serve_dispatch` û `TcpError::Mesh` zêde dike, guncana [hio_mesh](https://docs.rs/hio_mesh) dixe nav |

## Sêwirana modulan

- `src/lib.rs`: Ravekirina modulan û nû-navnîşankirina kokê crate.
- `src/error.rs`: Beşên mayî yên `TcpError` wekî `Net`, `Io`, `Closed`, `ManagedPending` û `Mesh`, û veguherandina bo `std::io::Error`.
- `src/sock.rs`: Amadekarê `TcpSock` û rêyên girêdan û têkevtinê.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` û sê lûleyên qebûlê.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, pencereya wergirtina birêvebirî û şandina xweser.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, parvekirina hundirîn û `ReuniteError`.
- `examples/tcp_echo.rs`: Mînaka temam a guhdarkirina dubare, girêdana punch, nîvên veqetandî ji bo vegerandin û xwendina birêvebirî.

## Mînaka bikaranînê

Mînaka temam a erênî li jêr li gorî `examples/tcp_echo.rs` ye:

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

## Pîşesaziyê sêwirandinê

Nûnêr tenê carekê dikare bê qeydkirin, ev sînorê sêwirana rûberê diyar dike. `bind` ya `TcpSock` xwe dixwe û vedigerîne, nirxê girêdayî heke dîsa bê girêdan `InvalidInput` dide; `listen` û `connect` destûyê bi nirxê digirin, bixerîv dibe nekar e piştî veguhastinê wê bi kar bîne. Sê qonaxên pêwîst ji bo punch wekî vebijarkên dubarekirinê, girêdana navnîşana herêmî, têkevtina li hemberî ve hatine sabît kirin.

Dema guhdarkirin heman navnîşanê digirêne, kernek nû girêdanên nû dabeş dike nav navberên cuda, belavkirina hîkernok-derîn bê yek veguhastina daneyê tê. `accept_unbound` destûya neqeydkirî vedigerîne, sêwira danîkirinê ji ber vê yekê berî ku her hîkernokek bigire destû navnîşana armancê dibîne; `serve_dispatch` destûyê rasterast ji bo hîkernoka xizmetger dide, û di navbera qeydkirina li ser hîkernoka wergir û veguhastinê de demê kurt dike.

Rê dixe ku buffer-a kernelê bide paşve heya ku bi rastî pêwîst be. Wergirtina birêvebirî bi bloka hewzê ve yek xwendinê hilgirtiye, dema pencere were xerckirin bi awayekî xweş serbest dixe, girêdana bêkar blok naxe; xwendina asayî hîn jî buffer-a dewlekê bi erêkirinê bikar tîne. Şandina sifir-koopiyê qeydkirina bîrê hewzê pêwîst dike û hindeyî qedandinê, lêzêdeya sabît li ser barê biçûk qele nabe, `write_zc` ji ber vê yekê li gor `SEND_ZC_THRESHOLD` di navbera sifir-koopiyê û koopyakirinê de biguherîne; `AsyncWriteRent::write` beşdarî vê guhertinê nabe, her tim rêya şandinê ya asayî diçe.

Dabeşkirin tenê di nav yek-û-nukeriyê de pêk tê. Nîvê bi erêkirinê hejmarê referansê nagire; nîvê xwedî bi `Rc` ve parêzgerê yek parve dike, dema nîva dawî têk dibe bi heman-demî serbest dixe. Alîya xwendinê û nivîsê ji hev serbixwe ne, lê qata amadebûnê di her alî de tenê yek hindeyêkê dihêle, du kar nabin li heman alî bi hev re hindeyê bikin. Parêzger bi rêya `sock_drop` li ser xêla dewlek bi heman-demî serbest dixe, kar nediyalike, li ser ajandar nehewlîne, û derbasî nabe.
