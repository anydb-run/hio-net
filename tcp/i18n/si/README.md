[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio හි TCP මට්ටම. එය [hio_net](https://docs.rs/hio_net) හි සොකට් පදනම මත රේඛීය සොකට් සාදනය, සවන්සකය, සම්බන්ධිත ප්‍රවාහය හා විදිලි අඩුකඩු පූර්ණයන් ලබා දී, බැඳීම, සම්බන්ධීයනය, ලබාගැනීම හා යැවීම තනි-කර්න සිදුවම් ප්‍රමුක්කයක් තුළට ගෙන යයි.

මුහුණත භාරය මත පදනම්ව සැලසුම් කර ඇත: පිහිටුම් ක්‍රියාවලි වර්තමාන සාදනය භාවිතා කර ආපසු සාදනයක් ලබා දෙයි, `bind`, `listen`, `connect` හැන්ඩලයන් අගය අනුව ගනුදෙනු කරයි, විදිලි කළ දෙ අඩුකඩු පූර්ණයන් එකම විස්චේදකයය පොදු කර අවසාන අඩුකඩු පූර්ණය විඝටනය වන විට සම්බන්ධය වසයි. එකම සොකට් එකක් එබැවින් දෙවරක් නොදායේ වන අතර, අඩුකඩු පූර්ණයන් අතරින් පරමාණුක ගණනයක් හෝ ලොක්ක් එකක් අවශ්‍ය නොවේ.

මූසිකය වැසීමේ දෙගුණයක් ඇත: පැහැදිලි `close().await` ට ඩ්රයිවරය අවසන් වන තෙක් බලාගෙන වැසීමේ දෝෂය ආපසු ලබා දෙයි; විනාශකාර ක්රියාවලිය තවත් `sock_drop` හරහා, ප්රධාන තේමාව මත බිංදුම් ආවරණයකින් තොරව සමමිතිකව හැඳින්වීම මුදාහරියි, අවසාන චක්රය අවහිර නොකරයි.

## ප්‍රධාන ලක්ෂ්‍ය

- බැන්ඩින්ග් නැවත-භාවිතය සඳහා තැනින් තැන බැන්ඩ් කිරීම: `TcpSock` හි `set_reuse_addr` සහ `set_reuse_port` භාවිතයෙන් නැවත-භාවිත විකල්ප සැකසුම් සිදු කෙරේ; `bind` දේශීය අඩ්රස් අගය විවෘත කර බැන්ඩ් කරයි; `connect` දැනට බැන්ඩ් කර ඇති හැඳින්වීම මත සෘජුව සම්බන්ධ වේ, සම්බන්ධතාවය පෙර සහ පසු දේශීය දොරටු අංකය වෙනස් නොවේ. බැන්ඩ් නොකර තිබේ නම්, `connect` අදාළ අඩ්රස් අගයන් නිසෑකව නව හැඳින්වීම් විවෘත කරයි; අසමත් අවස්ථාව තුළ පළමුව සමමිතිකව මුදාහැර ඉන්පසු පසුව උත්සාහ කරයි; `connect_with` පළමු පැකේජය අත්දැකීමේ පැකේජය සමඟ ඉවත් කිරීමට සැලැස්මක් ඇති කරයි, සහ සියලුම අසමත් මාර්ගවලදී බෆර් පිටත් කරයි.
- ද්වි-මාද්‍ය සවන්සීම: `TcpListener::bind_reused` ලිංචිය හා පෝට් අලුත් භාවිත දෙකම එකවර සක්‍රිය කරයි, කාරක කිහිපයක් එකම ලිංචියට බැඳිය හැක, කර්නලය නව සම්බන්ධයන් එකින් එක කූටයට බෙදයි; `TcpListener::bind` ලිංචිය අලුත් භාවිත පමණක් සක්‍රිය කරයි, නැවත ආරම්භ වන සර්වරයකට මුල් පෝට් සෘජුව ලබාගත හැක. `accept_unbound` තවම නොදායේ වූ හැන්ඩලයක් ආපසු ලබා දෙයි, `accept` මෙම කාරකය මත භාර ගනී, `serve` තැනින් තැන අනුක්‍රමිකව ප්‍රතිකර්මය කරයි, `serve_concurrent` සෑම සම්බන්ධයකටම මෙම කාරකයේ කාර්යයක් නිර්මාණය කරයි. `mesh` විශේෂය සක්‍රිය කළ විට, `serve_dispatch` බැඳ නොවූ හැන්ඩලය `SockCorePort` ට පත් කරයි, පිහිටුම් නිතිය මගින් අඩුතරම් භාරය ගන්නා කාර්යකාරකයට යවයි.
- සාන්ද්‍ර ප්‍රවාහය හා පාලිත ලබාගැනීම: `TcpStream` නිදහස් පරිදි කාලවලින් කර්නල බෆරයන් නොරැකයි, හැන්ඩලය, පොදු ධවජා හා ජංගම භාරකය, එසහ විකල්ප ලබාගැනීම් වින්ඩෝ එකක් බයිට් 128 ට අඩු තත්ත්වයකට සකසයි. `recv_managed` ධවජා ජංගමයෙන් තරයක් බැඳී ගනී, `AsyncReadManaged::fill_buf` සහ `consume` එම තරය මත සෘජුව කියවයි, වින්ඩෝ හි කියවීම අවසන් වූ විට ආපසු ලබා දෙයි.
- අවශ්ය විට බිංදුම් පරිභාහ සටහන් යැවීම: `AsyncWriteRent::write` සැමවිටම සාමාන්ය ද්රව්ය යැවීමේ මාර්ගය අනුගමනය කරයි; `write_zc` පැහැදිලිව බිංදුම් පරිභාහය තෝරාගනී, පැකේජය `SEND_ZC_THRESHOLD` (4096 බයිට්) දක්වා දිස්වන විට ඩ්රයිවරයේ බිංදුම් පරිභාහ ද්රව්ය යැවීම භාර දෙයි; කුඩා පැකේජ තවදුරටත් කර්නල් තුළට පිටපත් වේ, කුඩා ෆ්රේම් සඳහා පනවීම සහ අවසන් වූ පසු ක්රියාව සඳහා වන වියදම වළක්වයි.
- ශුන්‍ය-පරමාණුක දෙ-අඩුකඩු සම්පූර්ණ-ද්වි-දිශා: `split` `ReadHalf` සහ `WriteHalf` ඊමට පිළිගනී, වෙන් කිරීමක් හෝ පාරාමූල්‍ය ගණනය වර්ධනයක් නොවේ; `into_split` පොදු ආරක්ෂකයක බූදවූ භාර අඩුකඩු පූර්ණ දෙකක් ඊමට පිළිදෙන අතර, කියවීම සහ ලියැවීම එකවර සිදු කළ හැක, හැන්ඩලය අවසාන අඩුකඩු පූර්ණය විඝටනය වන විට වැසේ. `OwnedReadHalf::reunite` එකම ප්‍රවාහයේ අඩුකඩු පූර්ණ දෙක `TcpStream` ට නැවත ඒකාබද්ධ කරයි, තවම නොපූරණ කරන ලද ලබාගැනීම් වින්ඩෝ එකත් රැගෙන යයි; ප්‍රවාහ-උග්‍රහ ඒකාබද්ධයක් ආපසු ලබා දෙන්නේ අඩුකඩු පූර්ණ දෙකක් සහිත `ReuniteError` වේ.

## විශේෂ පාලනය

| විශේෂය    | තත්ත්වය  | ක්‍රියාව                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| ඉලක්කම් සාදනය | විශේෂ නොම | දේශීය බැඳීම, සම්බන්ධීයනය, සවන්සීම, විදිලි කිරීම හා ලබාගැනීම/යැවීම, [hio_mesh](https://docs.rs/hio_mesh) මත පූර්ණවශ්‍ය නොවේ                          |
| `mesh`   | ඉලක්කම් නොවේ | `TcpListener::serve_dispatch` සහ `TcpError::Mesh` එකතු කරයි, [hio_mesh](https://docs.rs/hio_mesh) පූර්ණවශ්‍යයක් ඇතුළත් කරයි |

## මොඩියුල ව්‍යුහය

- `src/lib.rs`: මොඩියුල ප්‍රකාශන සහ crate මූල ඡේදය.
- `src/error.rs`: `TcpError` හි අසාර්ථක කෞණික `Net`, `Io`, `Closed`, `ManagedPending` සහ `Mesh`, එසහ `std::io::Error` ට පරිවර්තනය.
- `src/sock.rs`: `TcpSock` සාදනය සහ බැඳීම, සම්බන්ධීයනය ක්‍රියාවලිය.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` සහ ප්‍රචාර කෞණික තුන.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, පාලිත ලබාගැනීම් වින්ඩෝ සහ ප්‍රති-ව්‍යවස්ථිත යැවීම.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, අභ්‍යන්තර පොදු ආරක්ෂකය සහ `ReuniteError`.
- `examples/tcp_echo.rs`: අලුත් භාවිත සවන්සීම, විදිලි-කළ බැඳීම, විදිලි අඩුකඩු පූර්ණයක ආපසු පිළිතුර සහ පාලිත කියවීමේ සම්පූර්ණ භාවිතා.

## භාවිතා උදාහරණ

පහත සම්පූර්ණ භාවිතා කළ හැකි උදාහරණය `examples/tcp_echo.rs` ට අනුරූපයි:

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

## සැලසුම් පසුබිම

විස්චේදකයක් වරකට පමණක් නොදායේ වන බව, මෙම සීමාව මුහුණතේ ආකාරය තීරණය කරයි. `TcpSock` හි `bind` වර්තමාන සාදනය භාවිතා කර ආපසු එය දෙයි, බැඳුණු අගය නැවත බැඳීමට උත්සාහ කළ විට `InvalidInput` ලැබේ; `listen` සහ `connect` හැන්ඩලය අගය අනුව ගනී, ක්‍රියාකාරය පත් කළ පසු නැවත භාවිතා කළ නොහැක. විදිලි කිරීමට අවශ්‍ය දෙවර්ෂ පියවර අලුත් භාවිත විකල්ප, දේශීය ලිංචිය බැඳීම, ඡේදය සමඟ සම්බන්ධ වීම ලෙස ස්ථාවර කර ඇත.

සවන්සකය එකම ලිංචියට බැඳීමේදී, කර්නලය නව සම්බන්ධයන් වෙනස් කූටවලට බෙදීමේ වගකීම් ගනී, කාරක අතර දත්ත ගෙනයාමක් එවිට නොවේ. `accept_unbound` තවම නොදායේ වූ හැන්ඩලයක් ආපසු ලබා දෙන බැවින්, පිහිටුම් නිතිය කාරකයක් භාර ගැනීමට පෙර ලක්ෂ්‍ය ලිංචිය දළ දැන ගනී; `serve_dispatch` හැන්ඩලය කාර්යකාරකයට සෘජුව පත් කරයි, පළමුව ලබාදෙන කාරකයේ දායේ කිරීම නැවත ගෙනයාමේ අවශ්‍යතාව අපතේහරයි.

දිගු ප්රවාහය කර්නල් බෆරර් අවශ්ය වන වැදගත් අවසරාත්මකය තෙක් ප්රමාද කරයි. භාරදී ඇති ග්රහණය එක් ග්රහණයක් සඳහා පොළ බිංදුම් භාවිතා කරයි; වින්ඩව භාවිත අවසන් වූ විට වහාම ආපසු දෙයි; නිෂ්ඵල සම්බන්ධතා බිංදුම් අවකාශය භාජනය නොකරයි; සාමාන්ය ග්රහණය තවදුරටත් සම්බන්ධතා කරන පාර්ශ්වයේ බෆරර් භාවිත කරයි. බිංදුම් පරිභාහ ද්රව්ය යැවීම සඳහා මතකය පනවා අවසන් වන තෙක් රබා ගැනීම අවශ්ය වේ; එය කුඩා පැකේජ මත ඇති ස්ථිර වියදම අනුකූල නොවේ; එබැවින් `write_zc` `SEND_ZC_THRESHOLD` අනුව බිංදුම් පරිභාහ සහ පිටපත් කිරීම අතර මාරු වේ; `AsyncWriteRent::write` මෙම මාරු වීමට එක්ව නොසිට, සැමවිටම සාමාන්ය ද්රව්ය යැවීමේ මාර්ගය අනුගමනය කරයි.

වෙන් කිරීම එක් ප්රොසෙසරයක් තුළ පමණක් සිදු වේ. පටිගත කරගත් අර්ධය සම්බන්ධතා සංඛ්යාව ගෙන නොසිටියි; හිමිකම් අර්ධය `Rc` භාවිත එක් රක්ෂකයක් සමඟ බෙදාගනී; අවසාන අර්ධය විනාශ වන විට සමමිතිකව මුදාහැර දෙයි. ගමන් දිශාව සහ යැවීමේ දිශාව ඒකාබද්ධ වෙන ඒවා වේ; නමුත් සූදානම් මට්ටමේ සෑම දිශාවකම එක් රබාගෙන සිටින්නෙකු පමණක් රඳවා ගනී; දෙකක කාර්යය එකවර එක දිශාව සඳහා රබාගෙන නොසිටිය හැක. රක්ෂකය `sock_drop` හරහා කැඳවීමේ තේමාව මත සමමිතිකව හැඳින්වීම මුදාහරියි; කාර්යය බෙදා නොදෙයි; එකතු කරන යන්ත්රය මත රඳා නොසිටියි; සහ නිෂ්පාදන නොවේ.
