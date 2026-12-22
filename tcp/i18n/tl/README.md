[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Ang TCP layer ng hio. Sa ibabaw ng socket base ng [hio_net](https://docs.rs/hio_net), nagbibigay ito ng linear socket builder, listener, connected stream, at split half, at isinasama ang pag-bind, pag-connect, pag-receive, at pag-send sa isang single-core event loop.

Idinisenyo ang interface ayon sa ownership: kinokonsumo at ibinabalik ng mga configuration method ang builder, ipinapasa nang ayon sa value ng `bind`, `listen`, at `connect` ang mga handle, at nagbabahagi ang dalawang split half ng iisang descriptor at isinasara ang koneksyon kapag na-drop ang huling half. Kaya hindi nare-rehistro nang dalawang beses ang iisang socket, at hindi rin kailangan ng atomic counting o lock sa pagitan ng mga half.

Ang pagpupura ay may dalawang landas: ang eksplisitong `close().await` ay humihintay na makumpleto ang driver bago ibalik ang error ng pagpupura; ang destructor naman ay inirerelease ang handle nang zero-allocation at synchronous sa pamamagitan ng `sock_drop` sa main thread, nang hindi nagsasaklin ang event loop.

## Mga pangunahing katangian

- Hole-punch na reuse binding: ginagamit ng `TcpSock` ang `set_reuse_addr` at `set_reuse_port` upang i-set ang mga reuse option; binubuksan at binabagay ng `bind` ang lokal na address; i-connect ng `connect` nang direkta sa nakabound nang handle, at ang lokal na port ay mananatili na iisang bago at pagkatapos ng koneksyon. Kapag hindi pa nakabound, binubuksan ng `connect` ang bagong handle nang isa-isa ayon sa mga candidate address; ang nabigong pag-try ay inirerelease nang synchronous muna bago subukan ang susunod; pinapalabas ng `connect_with` ang unang payload kasama ang handshake, at ibinubalik ang buffer sa lahat ng failure path.
- Dual-mode na pag-listen: sabay na pinapagana ng `TcpListener::bind_reused` ang address at port reuse, kaya maaaring mag-bind ang maraming core sa iisang address, at ipinamamahagi ng kernel ang mga bagong koneksyon sa kani-kanilang queue; address reuse lamang ang pinapagana ng `TcpListener::bind`, upang direktang mabawi ng server na ni-restart ang dating port. Nagbabalik ang `accept_unbound` ng handle na hindi pa nakarehistro, sa kasalukuyang core pinangangasiwaan ng `accept` ang handle, sunud-sunod na nagpoproseso ang `serve` sa parehong core, at nagspa-spawn ang `serve_concurrent` ng task sa kasalukuyang core para sa bawat koneksyon. Kapag pinagana ang `mesh` feature, ipinapasa ng `serve_dispatch` ang unbound handle sa `SockCorePort`, at ipinapadala ito ng placement policy sa worker core na may pinakamagaan na load.
- Compact na stream at managed receive: hindi naghahawak ng kernel buffer ang `TcpStream` kapag idle, at ang handle, shared driver at pool owner, at isang opsyonal na receive window ay nakapapaloob sa state na wala pang 128 byte. Nanghihiram ang `recv_managed` ng block mula sa driver pool, direktang nagbabasa mula sa block ang `AsyncReadManaged::fill_buf` at `consume`, at ibinabalik ang block sa sandaling maubos ang window.
- Zero-copy write ayon sa kailangan: laging gumagamit ng normal na send path ang `AsyncWriteRent::write`; ang `write_zc` ay eksplisitong pumipili ng zero-copy, at kapag umabot ang payload sa `SEND_ZC_THRESHOLD` (4096 bytes), ipinapatupad ito sa zero-copy send ng driver; ang mas maliliit na payload ay ipinagpapasa pa rin sa pamamagitan ng pag-copy sa kernel, upang maiwasan ang registration at completion callback na overhead para sa maliliit na frame.
- Full duplex nang walang atomic, gamit ang dalawang half: nagbabalik ang `split` ng hiram na `ReadHalf` at `WriteHalf` nang hindi nagla-allocate o nagdaragdag ng reference count; nagbibigay naman ang `into_split` ng dalawang owned half na bawat isa ay may hawak na shared guard, kaya sabay na maaaring magbasa at magsulat, at isinasara ang handle kapag na-drop ang huling half. Pinagsasama muli ng `OwnedReadHalf::reunite` ang dalawang half ng iisang stream sa isang `TcpStream`, at isinasama ang receive window na hindi pa nakokonsumo; ang pagpapares ng magkaibang stream ay nagbabalik ng `ReuniteError` na naglalaman ng dalawang half.

## Feature gating

| Feature | Katayuan | Gamit |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Default na build | Walang feature | Lokal na pag-bind, pag-connect, pag-listen, pag-split, at pag-receive/pag-send, nang walang dependency sa [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh` | Hindi default | Nagdaragdag ng `TcpListener::serve_dispatch` at `TcpError::Mesh`, at nagpapakilala ng dependency sa [hio_mesh](https://docs.rs/hio_mesh) |

## Estruktura ng module

- `src/lib.rs`：Mga deklarasyon ng module at mga re-export sa crate root.
- `src/error.rs`：Mga failure variant ng `TcpError` na `Net`, `Io`, `Closed`, `ManagedPending`, at `Mesh`, at ang conversion nito sa `std::io::Error`.
- `src/sock.rs`：Builder ng `TcpSock` at daloy ng pag-bind at pag-connect.
- `src/listener.rs`：`TcpListener`, `DEFAULT_BACKLOG`, at tatlong uri ng accept loop.
- `src/stream.rs`：`TcpStream`, `SEND_ZC_THRESHOLD`, managed receive window, at adaptive send.
- `src/split.rs`：`ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, panloob na shared guard, at `ReuniteError`.
- `examples/tcp_echo.rs`：Kumpletong demonstrasyon ng pag-listen nang may reuse, pag-bind para sa hole punching, echo gamit ang split half, at managed read.

## Halimbawa ng paggamit

Ang sumusunod na kumpleto at mapapatakbong halimbawa ay tumutugma sa `examples/tcp_echo.rs`:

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

## Konteksto ng disenyo

Maisisr ehistro nang isang beses lamang ang descriptor, at ang limitasyong ito ang nagtatakda ng anyo ng interface. Kinokonsumo at ibinabalik ng `bind` ng `TcpSock` ang sarili nito; ang muling pag-bind sa isang value na nakabind na ay magbabalik ng `InvalidInput`; kinukuha nang ayon sa value ng `listen` at `connect` ang handle, kaya hindi na ito magagamit ng caller pagkatapos ipasa. Ang tatlong hakbang na kailangan para sa hole punching ay itinakda bilang mga reuse option, pag-bind sa lokal na address, at pag-connect sa peer.

Kapag nagba-bind ang mga listener sa iisang address, ang kernel ang namamahagi ng mga bagong koneksyon sa magkakaibang queue, kaya ang pamamahagi ng load sa maraming core ay hindi nagdudulot ng kahit isang paglilipat ng data. Dahil nagbabalik ang `accept_unbound` ng handle na hindi pa nakarehistro, nakikita ng placement policy ang target address bago pa mangasiwa ang alinmang core; direktang ibinibigay naman ng `serve_dispatch` ang handle sa worker core, kaya iniiwasan ang round trip ng pagrehistro muna sa accepting core bago ilipat.

Iniiwan ng stream ang kernel buffer hanggang sa talagang kailangan. Ang managed na receive ay gumagamit ng pool block upang dalhin ang isang pagbasa; kapag na-consume na ng window, agad na ibinabalik; ang idle na connection ay hindi nakaka-occupy ng block; ang normal na pagbasa ay patuloy na humihiram ng buffer ng caller. Kailangan ng zero-copy send na i-register ang memory at humintay ng completion; ang fixed overhead ay hindi magkasya sa maliliit na payload, kaya ang `write_zc` ay naglilipat sa pagitan ng zero-copy at copy ayon sa `SEND_ZC_THRESHOLD`; hindi kasama ang `AsyncWriteRent::write` sa switching na ito, laging gumagamit ng normal na send.

Ang paghihiwa ay nangyayari lamang sa loob ng iisang core. Walang reference count ang borrowed na kalahati; ang owned na kalahati ay gumagamit ng `Rc` upang i-share ang isang guard, at nang ibubuga ang huling kalahati, inirerelease nang synchronous. Mag-isa ang read at write direksyon, ngunit ang readiness layer ay may isang waiter lamang bawat direksyon, hindi maaaring mag-hintay nang sabay ang dalawang task sa iisang direksyon. Inirerelease ng guard ang handle nang synchronous sa pamamagitan ng `sock_drop` sa calling thread, walang inia-allocate na task, hindi nakadepende sa executor, at hindi maaaring mag-leak.
