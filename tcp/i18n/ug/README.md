[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio نىڭ TCP قاتلىمى. ئۇ [hio_net](https://docs.rs/hio_net) نىڭ سوكت بېسىقلىقى ئۈستىدە سىزىقلىق سوكت بىنىشچىسى، كۈزەتكۈچ، ئۇلىنغان ئېقىم ۋە بۆلۈنمىش يېرىم قىسىملارنى تەمىنلەيدۇ، باغلاش، ئۇلىنىش، قوبۇل ۋە يوللىشىشنى يەككە يادرۇ ۋەقەل ھالقىسىغا يىغىدۇ.

ئارايۈز ئىگىلىك بويىچە لايىھەلەنگەن: تەڭشەش ئۇسۇللىرى بىنىشچىنى سەۋەپ قىلىپ قايتۇرىدۇ، `bind`، `listen`، `connect` قولدا قىممەتنى قىممەت بويىچە ئۆتكۈزىدۇ، بۆلۈنمىش ئىككى يېرىم قىسىم ئوخشاش تەسۋىرلىگۈچنى ھەمبەھىرلەيدۇ ۋە ئاخىرقى يېرىم قىسىم يوقىتىلغاندا ئۇلىنىش تاقىلىدۇ. شۇڭا ئوخشاش سوكت ئىككى قېتىم تىزىملىتىلمەيدۇ، يېرىم قىسىملار ئارىسىدا ئاتوم ساناق ياكى قۇلۇپمۇ كېرەك ئەمەس.

يېپىشتا ئىككى يول بار: ئېنىق `close().await` ھەرىكەتلەندۈرگۈچنىڭ تاماملىنىشىنى كۈتۈپ يېپىش خاتالىقىنى قايتۇرىدۇ، ۋاقىتسىزلىنىش بولسا `sock_drop` ئارقىلىق ئاساسىي ئىشلەتمە يولىدا نۆل تەقسىمات بىلەن ھەمۋاھىت ئالغۇچنى بوشىتىدۇ، ۋەقەل ھەلقىنى توسمايدۇ.

## تۈپ مۆلچەرمۇ

- تىرەك ئېچىش شەكلىدىكى قايتا ئىشلىتىش باغلىنىشى: `TcpSock` `set_reuse_addr` ۋە `set_reuse_port` ئارقىلىق قايتا ئىشلىتىش تاللاشلارنى تەڭشەيدۇ، `bind` ئورۇنلىق ئادرىسنى ئېچىپ باغلايدۇ، `connect` باغلانغان ئالغۇچنىڭ ئۈستىدە بىۋاسىتە ئۇلىنىدۇ، ئورۇنلىق پورت ئۇلىنىشتىن بۇرۇن ۋە كېيىن ئۈزگەرمەس ساقلىنىدۇ. باغلىنمىغان ھالدا، `connect` نامزات ئادرىسلارنى بىر-بىردىن يېڭى ئالغۇچ ئېچىپ، مۇۋەپپەقىيەتسىز بولغان قېتىمىنى ئالدى بىلەن ھەمۋاھىت بوشىتىپ كېيىنكىسىنى سىنايدۇ؛ `connect_with` بىرىنچى يۈكنى قول قولاش بىلەن تاشىللىشىدۇ، ۋە بارلىق مەغلۇپ يوللاردا بۇفەرنى قايتۇرىدۇ.
- قوش كۈچلۈك كۈزەتمە: `TcpListener::bind_reused` ئادرېس ۋە پورت قايتا ئىشلىتىشنى بىر ۋاقىتتا قوزغاتىدۇ، بىر نەچچە يادرۇ ئوخشاش ئادرېسقا باغلىنالايدۇ، كېرنېل يېڭى ئۇلىنىشلارنى ھەر قايسى پاتىرىيىگە تەقسىملىدۇ؛ `TcpListener::bind` پەقەت ئادرېس قايتا ئىشلىتىشنى قوزغاتىدۇ، قايتا قوزغىتىلغان مۇلازىمېتخانا ئەسلى پورتنى بىۋاسىتە ئېلىپ كېلىش ئۈچۈن. `accept_unbound` تېز تىزىملىتىلمىگەن قولدا قىممەتنى قايتۇرىدۇ، `accept` بۇ يادرۇدا قوبۇل قىلىدۇ، `serve` ئورۇندا سىزىقلىق قىلىدۇ، `serve_concurrent` ھەر بىر ئۇلىنىش ئۈچۈن بىر يادرۇ مەشغۇلاتىنى پەيدا قىلىدۇ. `mesh` ئالاھىدىلىكى قوزغاتقاندا `serve_dispatch` تىزىملىتىلمىگەن قولدا قىممەتنى `SockCorePort` غا تاپشۇرىدۇ، جايلاشتۇرۇش ستراتېگىيەسى ئارقىلىق يۈكى ئەڭ يېنىك خىرەك يادرۇسىغا يوللىدۇ.
- زىچ ئېقىم ۋە باشقۇرۇلغان قوبۇل: `TcpStream` بوش ۋاقىتتا كېرنېل باسقۇچىنى ساقلىمايدۇ، قولدا قىممەت، ھەمبەھىر ھەرىكەتلەندۈرگۈچ ۋە پوت ئىگىسى ھەمدە بىر ئىختىيارىي قوبۇل تېرەزىسى 128 بايتتىن تۆۋەن ھالەتكە سىغدۇرۇلغان. `recv_managed` ھەرىكەتلەندۈرگۈچ پوتىدىن بۆلەك ئىجارىگە ئالىدۇ، `AsyncReadManaged::fill_buf` ۋە `consume` بىۋاسىتە شۇ بۆلەكتە ئوقۇيدۇ، تېرەزە بوشتىن تۇشقاندا ھەمرا قۇيدۇرىدۇ.
- ئېھتىياج بويىچە نۆل كۆچۈرۈش يېزىش: `AsyncWriteRent::write` ھەمىشە ئادەتتىكى ئەۋەتىش يولىدىن ئۆتىدۇ؛ `write_zc` ئوچۇق نۆل كۆچۈرۈشنى تاللايدۇ، يۈك `SEND_ZC_THRESHOLD` (4096 ۋىت) غا يېتكەندە ھەرىكەتلەندۈرگۈچنىڭ نۆل كۆچۈرۈش ئەۋەتىشىگە تاپشۇرىدۇ، كىچىك يۈكلەرنى يادروغا كۆچۈرۈش ھالەتتە ساقلايدۇ، كىچىك كادىرلار ئۈچۈن تىزىملىتىش ۋە تاماملىنىش قايتۇرۇش تۈگىشىنى ئېلىپ تۇرماقچى بولمايدۇ.
- نۆل ئاتوم قوش يېرىم تولۇق ئىككى تەرەپلىمە: `split` `ReadHalf` ۋە `WriteHalf` نى قارىماز ئۆتكۈزىدۇ، ئاجرىم بەلگىسى ياكى ئىنكاس ساناقى قوشمايدۇ؛ `into_split` ئىككى ئىگىلىك يېرىم قىسىم بېرىدۇ، ھەر بىرى ئورتاق گاردنى ئىگەلىگەن، ئوقۇش ۋە يازىش بىر ۋاقىتتا داۋاملاشتۇرۇلىدۇ، قولدا قىممەت ئاخىرقى يېرىم قىسىم يوقىتىلغاندا تاقىلىدۇ. `OwnedReadHalf::reunite` ئوخشاش ئېقىمنىڭ ئىككى يېرىم قىسىمىنى قايتىدە `TcpStream` غا بىرلەشتۈرىدۇ ۋە سەۋەل قىلىنمىغان قوبۇل تېرەزىسىنى ئېلىپ كېتىدۇ؛ ئېقىملار ئارىسىدا جۈپلەش ئىككى يېرىم قىسىم ئۆز ئىچىدە `ReuniteError` قايتۇرىدۇ.

## ئالاھىدىلىك تاللاش

| ئالاھىدىلىك | ھالەت   | ۋەزىپە                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| بېشىلا لايىھە | ئالاھىدىلىك يوق | يەرلىك باغلاش، ئۇلىنىش، كۈزەتمە، بۆلۈنۈش ۋە قوبۇل-يوللىشىش، [hio_mesh](https://docs.rs/hio_mesh) غا باغلانمايدۇ                          |
| `mesh`   | بېشىلا ئەمەس | `TcpListener::serve_dispatch` ۋە `TcpError::Mesh` قوشىدۇ، [hio_mesh](https://docs.rs/hio_mesh) باغلانمىسىنى كىرگۈزىدۇ |

## مودۇل قۇرۇلمىسى

- `src/lib.rs`: مودۇل ئېلان ۋە crate يىلتىز قايتا ئېلان.
- `src/error.rs`: `TcpError` نىڭ مەغلۇب بۆلەكلىرى `Net`، `Io`، `Closed`، `ManagedPending` ۋە `Mesh`، شۇنداقلا `std::io::Error` غا ئايلاندۇرۇش.
- `src/sock.rs`: `TcpSock` بىنىشچىسى ۋە باغلاش، ئۇلىنىش ئېتىكى.
- `src/listener.rs`: `TcpListener`، `DEFAULT_BACKLOG` ۋە ئۈچ خىل قوبۇل ھالقىسى.
- `src/stream.rs`: `TcpStream`، `SEND_ZC_THRESHOLD`، باشقۇرۇلغان قوبۇل تېرەزىسى ۋە ماسلىشىشچان يوللىشىش.
- `src/split.rs`: `ReadHalf`، `WriteHalf`، `OwnedReadHalf`، `OwnedWriteHalf`، ئىچكى ئورتاق گارد ۋە `ReuniteError`.
- `examples/tcp_echo.rs`: قايتا ئىشلىتىلگەن كۈزەتمە، دەھل كېچۈرۈش باغلىشى، بۆلۈنمىش يېرىم قىسىم ئەكسى ۋە باشقۇرۇلغان ئوقۇشنىڭ تولۇق كۆرسىتىشى.

## ئىشلىتىش مىسالى

تۆۋەندىكى تولۇق ئىجرا قىلىشچان مىسال `examples/tcp_echo.rs` غا ماس كېلىدۇ:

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

## لايىھە تارىخى

تەسۋىرلىگۈچ پەقەت بىر قېتىم تىزىملىتىلىشى مۇمكىن، بۇ چەكلەش ئارايۈزنىڭ شەكلىنى بەلگىلەيدۇ. `TcpSock` نىڭ `bind` ئۆزىنى سەۋەپ قىلىپ قايتۇرىدۇ، باغلانغان قىممەتنى قايتا باغلاش `InvalidInput` بېرىدۇ؛ `listen` ۋە `connect` قولدا قىممەتنى قىممەت بويىچە ئالىدۇ، چاقىرىغۇچى تاپشۇرۇپ بېرىشتىن كىيىن ئىشلىتەلمەيدۇ. دەھل كېچۈرۈش ئۈچۈن زۆرۈر بولغان ئۈچ قەدەم قايتا ئىشلىتىش تاللاشلىرى، يەرلىك ئادرېسنى باغلاش، قارشى تەرەپكە ئۇلىنىش شەكلىدە گۈۋەلەندۈرۈلگەن.

كۈزەتكۈچلەر ئوخشاش ئادرېسقا باغلانغاندا كېرنېل يېڭى ئۇلىنىشلارنى ھەر خىل پاتىرىيىگە تەقسىملىيدۇ، يادرۇلار ئارىسىدا بىر قېتىملىق سانلىق مەلۇمات يۆتكىلىشى يۈز بېرمەيدۇ. `accept_unbound` تىزىملىتىلمىگەن قولدا قىممەتنى قايتۇرىدۇ، جايلاشتۇرۇش ستراتېگىيەسى شۇڭا ھەر قايسى يادرۇنىڭ ئىگىلەشتىن بۇرۇن نىشان ئادرېسنى كۆرەلەيدۇ؛ `serve_dispatch` قولدا قىممەتنى بىۋاسىتە خىرەك يادرۇسىغا تاپشۇرىدۇ، ئالدى بىلەن قوبۇل يادرۇسىدا تىزىملىتىپ كىيىن يۆتكىتىش يول-ئاراقىسىنىڭدىن ساقلىنىدۇ.

توم ئىچىدە يادرو بۇفېرى ھەقىقەتەن كېرەكلىك بولغان ۋاقىتقىچە كېچىكتۈرىلىدۇ. ئىدارى قىلىنىدىغان قوبۇل پول بۆلىكى بىلەن بىر قېتىملىق ئوقۇشنى توشۇيدۇ، قوبۇل پەترىزى توشۇلغاندا بۆلەكنى ئالدى بىلەن قايتۇرىدۇ، بوش ئالاقىلىك بۆلەك تۇتۇمىدۇ؛ ئادەتتىكى ئوقۇش چاقىرىغۇچى تەرەپنىڭ بۇفېرىنى قىلىپ ئىشلىتىدۇ. نۆل كۆچۈرۈش ئەۋەتىش يادىرا تىزىملىتىش ۋە تاماملىنىشنى كۈتۈشنى تەلەپ قىلىدۇ، مۇقىم تۈگى كىچىك يۈككە تەگسە ئۇنىقلىق ئەمەس، شۇڭا `write_zc` `SEND_ZC_THRESHOLD` بويىچە نۆل كۆچۈرۈش بىلەن كۆچۈرۈش ئارىسىدا ئالماشتۇرىدۇ؛ `AsyncWriteRent::write` بۇ ئالماشتۇرۇشقا قاتنىشمايدۇ، ھەمىشە ئادەتتىكى ئەۋەتىشتىن ئۆتىدۇ.

پارچىلىنىش پەقەت بىر يادرودا ئېلىپ بېلىنىدۇ. قىلىنغان يېرىم رېفېرېنسان ھېسابلىمىنى تۇتمايدۇ؛ ئىگىلىك يېرىمى `Rc` ئارقىلىق بىر ساقچىنى ھاسىل ئۆز مەبلەگە قايتۇرىدۇ، ئاخىرقى يېرىم ۋاقىتسىزلىنغاندا ھەمۋاھىت بوشىتىدۇ. ئوقۇش ۋە يېزىش يۆنىلىشى ئايرىم-ئايرىم مۇستەقىل، ئەمما تىيارلىق قاتلامى ھەر بىر يۆنىلىشتە پەقەت بىر ساقلىغۇچىنى ساقلايدۇ، ئىككى ۋەزىپە ئوخشاش يۆنىلىشتىن بىر ۋاقىتتا ساقلىنمايدۇ. ساقچى `sock_drop` ئارقىلىق چاقىرىش ئىشلەتمە يولىدا ھەمۋاھىت ئالغۇچنى بوشىتىدۇ، ۋەزىپە تەقسىملىمەيدۇ، ئىجرا قىلغۇچقا باغلانمايدۇ، يەنە ۋەسسىتەشمەيدۇ.
