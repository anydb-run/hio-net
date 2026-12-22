[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Ciseal TCP hio. Ar bhun soicéid [hio_net](https://docs.rs/hio_net), soláthraíonn sé tógálaí soicéad líneach, éistealaí, sreabháin nascithe agus leathanna scoilte, agus cuireann sé ceangal, nascadh, glacadh agus seoladh isteach i nglún thionchar aon-chroí.

Díchumtha de réir úinéireachta: glacann modhanna cumraíochta agus aiseirgeann siad an tógálaí, aistríonn `bind`, `listen` agus `connect` lámhaí de réir luaidhe, roinneann an dá leathán scoilte an dearscribh céanna agus dúnn siad an nasc nuair a dhíthéarmaítear an leathán deiridh. Ní ghabhfaidh an soicéad céanna a bheith cláraithe dhá uair mar sin, agus níl comhaireamh adamhach ná sealóga riachtanach idir na leathanna.

Dhá shráin ann ar dheadhú: ar an mbhealach sainiúil, fáilte le `close().await` a fháiltear le drúcht a chríochnú agus earráid dhéadaigh a fhilleadh; ar an mbhealach díghabhála, saoiltear an gluin go síncrónaigh ar an ngruaill phríomhaigh troimhe `sock_drop` le nialas aighnídaithe, gan an lúb imeachta a bhlocáil.

## Príomhthréithe

- Ceangal athúsála briseadh-poll: úsáideann `TcpSock` `set_reuse_addr` agus `set_reuse_port` chun roghanna athúsála a shocrú; osclaíonn `bind` agus ceanglaíonn an seoladh áitiúil; ceanglaíonn `connect` díreach ar an ngluin atá ceangailte cheana, agus fanann an port áitiúil neamhathaithe sular ceanglaítear agus i ndiaidh. Nuair nach ceanglaítear, osclaíonn `connect` glúin nua i gcomhartha le gach seoladh iarmharach go leath cheile; saoiltear an ceann a theip ar shíncrónaigh sula dtosaítear ar an gcéann eile; ligeann `connect_with` don íosluchta chéadaigh a bheith i mbliain sa ghreamúin, agus cuirtear an bhapallach ar ais ar gach bealach teip.
- Éisteacht dhúbh-mhodhach: chomhghníomhaíonn `TcpListener::bind_reused` athúsáid seoladh agus athúsáid port, is féidir le gach croí ceangal ar an seoladh céanna agus roinneann an córn naisc nua chuig ceadarsaí éagsúla; níos úsáideann `TcpListener::bind` ach athúsáid seoladh, chun go nfhéadfadh freastalaí a athshosuithe a port bunaidh a ghlacadh ar ais go díreach. Aiseirgeann `accept_unbound` lámh nach bhfuil cláraithe fós, glacann `accept` ar an gcroí seo, déanann `serve` próiseáil srabhdhreachta ar an áit, agus cruthaíonn `serve_concurrent` tasc ar an gcroí seo do gach nasc. Nuair atá an tréith `mesh` chumasaithe, sheolann `serve_dispatch` an lámh neamh-chuingithe d'`SockCorePort` agus treasaíonn an straitéis suiteacháin chuig an gcroí oibre is lú ualaithe.
- Sreabhán compaict agus glacadh ábhartha: ní choinníonn `TcpStream` bhufair chórnaí nuair atá sé saor; cuireann sé an lámh, an tiúchain choiteann agus ábharthóir an phaiic in aithris fuinneoig ghlacadh roghnach, i ngnáthchóimheas stáit faoi bhun 128 bheavach. Iarrann `recv_managed` bloic ón bpaic tiúchain, léann `AsyncReadManaged::fill_buf` agus `consume` go díreach ar an mbloc sin, agus aiseirgeadh nuair a bhíonn an fhuinneog folamhnaithe.
- Scríobh nialas-choipeála ar iarratas: tagann `AsyncWriteRent::write` i gcónaí ar an bhealach seolta ginearálta; roghnaíonn `write_zc` nialas-choipeála go sainiúil, agus nuair a shroicheann an íosluchta `SEND_ZC_THRESHOLD` (4096 bheart), thugtar isteach í don drúcht a sholáthar nialas-choipeála; fós cuirtear íosluchtacha níos lú isteach sa chroícheann, chun costas cláraithe agus arachain chríochnaithe a sheachaint do fhrámaí beaga.
- Dúbh-alban fhoildhúbhal gan adamh: aiseirgeann `split` `ReadHalf` agus `WriteHalf` mar ábhar, gan aon dáileadh ná méadú comhaireamh; aistríonn `into_split` dhá leathán úinéireachta a gcoinníonn cosaint choiteann ar leith, agus is féidir léamh agus scríobh a dhéanamh ag an am céanna, agus dúnn an lámh nuair a dhíthéarmaítear an leathán deiridh. Aithíonn `OwnedReadHalf::reunite` an dá leathán den tsreabhán céanna ar ais i `TcpStream`, agus toglann sé an fuinneog ghlacadh nach nglactar fós; aiseirgeann páiríocht idir-sreabhán `ReuniteError` le dhá leathán.

## Dorás Tréithe

| Tréith     | Stádas   | Feidhm                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Tógáil réamhshocraithe | Gan tréith | Ceangal, nascadh, éisteacht, scoilteadh agus seoladh/glacadh áitiúil, gan spleáchas ar [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Neamh-réamhshocraithe | Cuireann sé `TcpListener::serve_dispatch` agus `TcpError::Mesh` leis, agus toigheann sé spleáchas [hio_mesh](https://docs.rs/hio_mesh) |

## Struchtúr Módúil

- `src/lib.rs`: Ráití móidín agus ath-easpaoruithe fréamh an chráite.
- `src/error.rs`: Gaíonna teip `TcpError` — `Net`, `Io`, `Closed`, `ManagedPending` agus `Mesh` — agus aistriú chuig `std::io::Error`.
- `src/sock.rs`: Tógálaí `TcpSock` agus sreabhadh ceangail agus naisc.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` agus trí lúb glacadh.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, fuinneog ghlacadh ábhartha agus seoladh oiriúnaitheach.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, cosaint choiteann inmheánach agus `ReuniteError`.
- `examples/tcp_echo.rs`: Taispeántas iomlán ar éisteacht athúsáide, ceangal deirgtheach, leathanna scoilte ar ais agus léamh ábhartha.

## Samplaí Úsáide

Is é an sampla iomlán rithiúil thíos a fhreagraíonn do `examples/tcp_echo.rs`:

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

## Comhthéacs Deise

Ní féidir dearscribh a chlóradh ach uair amháin, agus é sin a chinneann cruth an aighéin. Glacann `bind` ar `TcpSock` agus aiseirgeann sé féin; má cheanglaítear luach cheangailte arís, faightear `InvalidInput`; glacann `listen` agus `connect` an lámh de réir luaidhe, agus níl an glacadóir in ann í a úsáid arís i ndiaidh a aistrithe. Cuimsítear trí chéim deirgtheachta i roghanna athúsáide, ceangal seoladh áitiúil, agus nascadh leis an taobh eile.

Nuair a cheanglaíonn éistealaí an seoladh céanna, roinneann an córn naisc nua chuig ceadarsaí éagsúla, gan aon iompar sonraí trasnúil. Aiseirgeann `accept_unbound` lámh nach bhfuil cláraithe fós, agus feiceann an straitéis suiteacháin mar sin an seoladh sprioc roimh aon chroí a ghlacann; sheolann `serve_dispatch` an lámh go díreach chuig an gcroí oibre, ag seachaint trasnu phléaraí ar an gcroí glactha sula n-aistrítear.

Chuirtear ar fad carnáin croícheann an chroícheann go dtí go bhfuil ar iarracht i ndáirí. Glacann glacadh ábhartha le bloic olltáim chun léamh amháin a iompar; deirtear an bhfuinneog chomh luath is a chuirtear ar ais; ní ghlacann ceangal folamh le bloic. Leanann léamh ginearálta ag iarracht carnán an glaoighéire. Teastaíonn clárú cuimhne agus fáilte ar chríochnú do sheoladh nialas-choipeála; tá costas seasmhach níos casta ar íosluchtacha beaga, mar sin roghnaíonn `write_zc` idir nialas-choipeáil agus cóipeáil de réir `SEND_ZC_THRESHOLD`; níl páirt ag `AsyncWriteRent::write` sa rogha sin, agus tagann sé i gcónaí ar an bhealach seolta ginearálta.

Ní bhíonn scaoileadh ach laistigh den chroí aonair. Ní choinníonn an leath iarrta ríomh tagairtí; roinneann an leath seilbhe aghaidh amháin trí `Rc`, agus nuair a dhíghabhailtear an leath deiridh, saoiltear go síncrónaigh. Tá treo léim agus treo scríobh neamhspleách óna chéile, ach ar an leath réidh, ní bhíonn ach aghaidh amháin i dtreo gach ceann, agus ní féidir le dhá thasún fanacht ar an dtreo chéanna ag an am céanna. Scaoileann an aghaidh troimhe `sock_drop` an gluin go síncrónaigh ar an ngruaill ghlaoigh, gan tasún a ghiniúint, gan spleáchas ar ghníomhaire, agus gan leathnú a bheith ann.
