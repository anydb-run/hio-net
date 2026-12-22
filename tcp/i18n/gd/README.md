[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Sreath TCP aig hio. Air bun-structar seocan [hio_net](https://docs.rs/hio_net), a' toirt seach tùsaichean seocan sreichte, èisteachdan, sruthan ceangailte agus leth-phàirtean sgarra, a' cur ceangal, ceangal ri, gabhail agus cur a-steach do lùb-tachartais aon-chàrnach.

Air a dhealbhadh le seilbh: bidh dòighean stèidh a' caitheamh agus a' tilleadh an tùsaiche, bidh `bind`, `listen` is `connect` a' cur an dealanach a-mach a rèir luach, bidh na dà leth-phàirt sgarra a' roinn an aon tuairme agus a' dùnadh a' cheangail nuair a tha an leth-phàirt mu dheireadh air a bhristeadh. Mar sin, cha ghabh an seoc aon a bhith clàraichte dà thuras, agus chan eil àireamhaire atamach no casg a dhìth eadar na leth-phàirtean.

Dhà shlighe aig a' dhùnadh: bidh `close().await` soilleir a' feitheamh ris an draiv a chrìochnachadh is mearachd an dhùnadh a lorg; bidh dì-ghnàthachadh, tro `sock_drop`, a' sgaoileadh a' làimhe gu sioncronach gun stòras air an srèath phrìomh, gun bacadh air lùb-tachartais.

## Prìomh fheartan

- Ath-ghnàthachadh ceangail stoidhle buaille-geala: bidh `TcpSock` a' cur roghnaichean ath-ghnàthachaidh le `set_reuse_addr` is `set_reuse_port`, bidh `bind` a' fosgladh is a' ceangal seòlaidh ionadail, bidh `connect` a' ceangal dìreach air a' chomharr cheangailte, gun atharrachadh aig a' phort ionadail ro is às deidh a' cheangail. Nuair nach eil ceangail ann, bidh `connect` a' fosgladh comharr ùr airson gach seòlaidh roghnaichte gu seachad, a' sgaoileadh am fear a dh'fhaillig gu sioncronach mus fìor an ath cheann; leigidh `connect_with` a' chiad luchd a ghluasad leis an chroiteach, a' tilleadh a' bhualadair air gach slighe a dh'fhaillig.
- Dà-mhodh èisteachd: bidh `TcpListener::bind_reused` a' cur an gnìomh aotrom seòladh is phort aig an aon àm, faodaidh barrachd chàrn ceangal ris an aon sheòladh, bidh an cridhe a' cur ceanglaichean ùra don rìogh aca fhèin; bidh `TcpListener::bind` a' cur an gnìomh aotrom sheòladh a-mhàin, airson fhaidsealan ath-thòisichte gus an port tùsail a ghabhail air ais gu dìreach. Bidh `accept_unbound` a' tilleadh dealanach nach eil clàraichte fhathast, bidh `accept` a' gabhail a-steach air a' chàrn fhèin, bidh `serve` a' pròiseas gu sreamhach ann an àite, bidh `serve_concurrent` a' toirt seach tasg-càrn ann an gach càrn airson gach ceangal. Nuair a tha feart `mesh` air a chur an gnìomh, bidh `serve_dispatch` a' cur an dealanach gun chlàradh gu `SockCorePort`, far am bi poileasaidh suidheachaidh a' cur a-mach e don chàrn-obrach as aotruime.
- Sruth teann is gabhail riaghlaid: chan eil `TcpStream` a' cumail bufair cridhe nuair a tha e a' seachain, tha an dealanach, an draibhear co-roinnte is an sealbhadair poile agus fuinneag ghabhail roghainneil air an cur a-steach do staid nas lugha na 128 byte. Bidh `recv_managed` a' iarraidh blòc bhon phoil-draibhair, bidh `AsyncReadManaged::fill_buf` is `consume` a' leughadh gu dìreach air a' bhloca sin, nuair a tha an fhunnag fholamh thilg iad a-rìribh.
- Sgrìobhadh gun chopa air feum: gabhaidh `AsyncWriteRent::write` an t-slighe cur àbhaisteach an-còmhnaidh; bidh `write_zc` a' taghadh cur gun chopa gu soilleir, a' toirt an luchd don draiv air cur gun chopa nuair a ruigeas e `SEND_ZC_THRESHOLD` (4096 byte), fhad 's a nì luchd nas lugha copadh dhan mhìre, a' seachnadh a' chosgais clàraidh is glacadh crìochnachaidh air frèaman beaga.
- Dà-lath-phàirt dà-thaobh le còpachd-neoni atamach: bidh `split` a' gabhail `ReadHalf` is `WriteHalf` ann an iomradh, gun àrach no àireamh-ghnìomhaiche a bharrachd; bidh `into_split` a' toirt seach dà leth-phàirt sgarra gach fear a' cumail sealbh a' chumanta dhìonair, faodaidh leughadh is sgrìobhadh tachairt aig an aon àm, thèid an dealanach a dhùnadh nuair a tha an leth-phàirt mu dheireadh air a bhristeadh. Bidh `OwnedReadHalf::reunite` a' toirt a dhà leth-phàirt a' chrutha seo air ais gu `TcpStream`, a' toirt a dhà na fhunnag ghabhail nach eil air a chleachdadh fhathast; bidh paidhead eadar sruthan eile a' tilleadh `ReuniteError` le dà leth-phàirt.

## Geata feartan

| Feart     | Staid      | Dhealas                                                                                              |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Togail bhonn | Gun fheart | Ceangal ionadail, ceangal ri, èisteachd, sgarra is ghabhail/cur, gun urras air [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Neo bhonn | A' cur ri `TcpListener::serve_dispatch` is `TcpError::Mesh`, a' toirt a-steach urras [hio_mesh](https://docs.rs/hio_mesh) |

## Structar modulach

- `src/lib.rs`: aithrisean modul is ath-thilleadh chun bhun-crate.
- `src/error.rs`: bràcanan `TcpError` `Net`, `Io`, `Closed`, `ManagedPending` is `Mesh`, agus cruth-atharrachadh gu `std::io::Error`.
- `src/sock.rs`: tùsaiche `TcpSock` is slighe cheangail is ceangail ri.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` is trì lùban gabhail.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, fuinneag ghabhail riaghlaid is cur gaolach.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, dìonair co-roinnte a-staigh is `ReuniteError`.
- `examples/tcp_echo.rs`: sealladh slàn de èisteachd aotrom, ceangal fuing-fuain, sgarra leth-phàirtean is eòc le gabhail riaghlaid.

## Eisimpleir cleachdaidh

Seo eisimpleir ruithidh slàn a tha a' freagairt ri `examples/tcp_echo.rs`:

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

## Cùl-rafar dealbhaidh

Chan urrainn tuairme a bhith clàraichte ach aon turas, 's e an t-suidheachadh seo a tha a' dearbhadh cruth an earrainn. Bidh `bind` `TcpSock` a' caitheamh agus a' tilleadh fhèin, nuair a cheanglas luach ceangailte a-rìribh gheibhear `InvalidInput`; bidh `listen` is `connect` a' gabhail an dealanach a rèir luach, chan urrainn don gairmiche a chleachdadh nas motha às deidh a chur a-mach. Tha na trì ceumannan a dh'fheumas fuing-fuain air an suidheachadh: roghainnean aotrom, ceangal seòladh ionadail, ceangal ri an taobh eile.

Nuair a bha èisteachdan a' ceangal ris an aon sheòladh, bidh an cridhe a' cur ceanglaichean ùra gu rìoghan eadar-dhealaichte, gun aon ghluasad dàta airson càrn eile. Bidh `accept_unbound` a' tilleadh dealanach nach eil clàraichte fhathast, mar sin faodaidh poileasaidh suidheachaidh faicinn an seòladh targaid mus tèid càrn sam bith a ghabhail a-steach; bidh `serve_dispatch` a' cur an dealanach gu dìreach don chàrn-obrach, a' seachain a' chiad chlàraidh air a' chàrn-gabhail is a' gluaisidh a-rithist.

Tha an sruth a' cur a-ghàirdean bualadair a' mhìre gu fìor theagmhais. Bidh faighneachd riaghlaidh a' caitheamh bloc àmhainn airson aon leughadh, thillear e sa bhad nuair a bheir an uinneag crìoch air; chan eil ceanglaichean a' fuireach gan gabhail. Leanas leughadh àbhaisteach a' gabhail a' bhualadair a' chuireamaich. Tha cur gun chopa a' feumachdainn cuimhne a' chlàraidh is feum air crìochnachadh, 's tha a' chosgais stèidhichte meadhanach air luchd beaga, mar sin bidh `write_zc` a' tionndadh eadar gun chopa is copadh a rèir `SEND_ZC_THRESHOLD`; chan eil `AsyncWriteRent::write` an sàs anns an tionndadh sin, gabhaidh e an t-slighe cur àbhaisteach an-còmhnaidh.

Chan eil sgaradh a' tachairt ach ann an cridhe aon. Chan eil leathad gabhail a' cumail àireamh-chomharrachaidh; bidh leathad seilbh a' roinn dìonadair aon le `Rc`, 's nuair a bhuaileas an leathad mu dheireann, nì e sgaoileadh sioncronach. Tha taobh leughaidh is taobh sgrìobhaidh neo-eisimeileach a chèile, ach chan eil ach aon feumair aig an t-sreath deiseil air gach taobh, chan urrainn do dhà thasg a bhith a' feitheamh air an aon taobh aig an aon àm. Bidh an dìonadair a' sgaoileadh a' làimhe gu sioncronach tro `sock_drop` air an srèath gairm, gun stòras tasg, gun eisimeileachd air an curram, is gun sgaothadh.
