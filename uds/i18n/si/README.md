[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio හි Unix භෞමික සොකට් ස්ථරය. එය [hio_trait](https://docs.rs/hio_trait) හි `UdsDriver` මාර්ග අතුරුමුහුණත මත සම්බන්ධිත ස්‍රෝත, ෆුළුවක සහ කියවුම්/ලිඛිත අර්ධාංශ සැපයේ; නිදහස් IPC, SSH Agent වැනි එකම යන්ත්‍රය තුළ සිදුවන සන්නිවේදනය තනි-මුඛ්‍ය අවස්ථා චක්‍රයක් තුළට ඇතුළත් කරයි.

අතුරුමුහුණත `Path` මිස ඊට වෙනත් දේවක් මැනවිය; විස්තාරක ප්‍රාකාර, ලිපින ව්‍යුහ හෝ පද්ධති මාත්‍රා පෙන්වන්නේ නැත; පහළ ස්ථර හැකියාවන් සියල්ල චාලකයට පරිහර්ෂ කරන අතර, crate එකේ පද්ධති-නිශ්චිත කොන්දේසි සංකලනයක් නොමැතිව, TCP, UDP, DNS, ගොනු හෝ සමකාලීන පැකේජ වලට යැපෙන්නේ ද නැත.

හැන්ඩ්ලය අයිතිය අනුව කළමනාකරණය කෙරේ: `connect`, `accept` සහ `accept_unbound` ලියාපදිංචි වූ හෝ තවම ලියාපදිංචි වී නොමැති හැන්ඩ්ලය අතින් ගෙනයයි, `close().await` ඩ්‍රයිවරය සම්පූර්ණ කිරීමට රැඳී පවතී දෝෂයක් මුදත්තුවේ, විනාශකරුවා `sock_drop` හරහා ඉදිරිපත් කළ thread එකේ ශුන්ය වෙන්වීම සමමිතිකව හැන්ඩ්ලය මුදත්තුවේ. බෙදූ අගකොටස් දෙක එකම ආරක්ෂකයා බෙදා ගනී, අවසාන අගකොටස විනාශ වූ විටයි සම්බන්ධය අවසන් වන බැවින් පරමාණුක ගණන් හෝ අගුලුවක් අවශ්‍ය නොවේ.

## ප්‍රධාන ලක්ෂණ

- මාර්ග බැඳීම සහ පරණ මාර්ග: `UnixListener::bind` සහ `bind_with_backlog` මාර්ගය `UdsDriver::uds_bind` ට පමණක් ඉදිරිපත් කරයි. පරණ ප්‍රවේශයක් ප්‍රතිඵාජනය කළ හැකිද යන තීරණය චාලකය විසින් ගනී; මෙම පැකේජය කිසිදින අවබෝධවශයෙන් ගොනු මැකීමක් නොකරන අතර, එබැවින් ෆුළුවක සිටින සොකට් හෝ අදාල නොවන ගොනු මත ව්‍යාප්ත නොවේ.
- ස්වීකරණ චක්‍ර දෙක: `accept_unbound` තවම ලියාපදිංචි නොකළ උන්තරයක් ආපසු ලබා දෙන අතර, කථිතරයා දෘෂ්‍යමාන මුඛ්‍යයෙන් අනුග්‍රහයක් ගනු ලබන්නේද නැතහොත් පළමුව ස්ථානගත කිරීමේ උපායට ඉදිරිපත් කරන හැකියාව ඇත; `accept` දෘ෕ෂ්‍යමාන මුඛ්‍යයෙන් අනුග්‍රහයක් ගනී; `serve` ස්ථානයේම සාමාන්‍යාකාරයෙන් සම්බන්ධතා සකසයි; `serve_concurrent` සෑම සම්බන්ධතාවයක් සඳහා දෘෂ්‍යමාන මුඛ්‍ය කාර්යයක් ගොඩනඟන අතර, මන්දගාමී සකසකරු ස්වීකරණ චක්‍රය තර්ජනය නොකරයි.
- ආයතමණය සහ ධර්මායික්‍රම බෙදීම: `split` `ReadHalf` සහ `WriteHalf` ආයතමණ කරන අතර, වෙන් කිරීමක් හෝ සබඳතා ගණන වැඩි කිරීමක් නොවේ; `into_split` එකින් එක හමුදුරු ආරක්ෂකකරුවෙකු හිමි කර ගන්නා ධර්මායික්‍රම අර්ධ දෙකක් සපයන අතර, කියවීම සහ ලිඛනය එකවර කාර්ය දෙකකින් සිදු කළ හැක, උන්තර අවසාන අර්ධය විනාශ වූ විට වසා දැමේ. `OwnedReadHalf::reunite` එකම ස්‍රෝතයේ අර්ධ දෙක `UnixStream` ට නැවත ගනු ලබයි, ස්‍රෝත අතර ගැළපුමකදී අර්ධ දෙකක් හා `ReuniteError` ආපසු ලබා දේ.
- විකල්ප උන්තර හුවමාරුව: චාලකය `UdsHandlePassDriver` ක්‍රියාත්මක කරන විට, `send_with_handle` සහ `recv_with_handle` තනි පණිවිඩයකින් පරමාණුකව මූලදේශීය විස්තාරක ප්‍රේෂණය/ප්‍රතිලාභය සිදු කරයි, විවෘත ගොනුවක් හෝ සොකට් එකක් සමාන යන්ත්‍රයේ ක්‍රියාවලියකට සපයා දීම සඳහා.

## මොඩියුල ව්‍යුහය

- `src/lib.rs`: මොඩියුල ප්‍රකාශ සහ crate මූල ප්‍රති-නිර්දේශය.
- `src/error.rs`: `UdsError` හි මංගල අංශ `Net`, `Io`, `Closed`, සහ `std::io::Error` වෙත පරිවර්තනය.
- `src/stream.rs`: `UnixStream`, සම්බන්ධනය සහ ගැනීම, අවසානය, හැන්ඩ්ලය ගැනීම, සහ විනාශයේදී සමමිතිකව හැන්ඩ්ලය මුදත්තුව.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` සහ ස්වීකරණ චක්‍ර දෙක.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, අභ්‍යන්තර හමුදුරු ආරක්ෂකකරු සහ `ReuniteError`.
- `examples/uds_agent.rs`: දිග-පෙරමුඛ කොටස් ඇති ආකෘති SSH Agent ඉල්ලුම්-ප්‍රතිචාර ප්‍රදර්ශනය.

## භාවිතා උදාහරණ

පහත සම්පූර්ණව ක්‍රියාත්මක කළ හැකි උදාහරණය `examples/uds_agent.rs` සමඟ අනුකූල වන අතර, නිශ්චිත ස්මෘති පසුබිමක් මත ක්‍රියාත්මක වන අතර, සෑම පද්ධතියකදී ද ඒකාකාරී ප්‍රතිචාර දක්වයි:

```rust
//! Simulated SSH agent request and response over a Unix domain socket.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform. Every message is a `u32` big-endian length followed by
//! that many payload bytes, the framing a real agent uses.

use std::{error::Error, io, path::Path, rc::Rc};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{AsyncReadRent, AsyncWriteRent, DriverCfg};
use hio_uds::{UnixListener, UnixStream};

/// Length of the big-endian frame prefix.
const HEAD_LEN: usize = 4;

/// Payload of one simulated `SSH_AGENTC_SIGN_REQUEST`.
const REQUEST: &[u8] = b"sign this payload";

/// Local path of the simulated agent socket.
const AGENT_PATH: &str = "/tmp/hio_uds_agent_demo.sock";

/// Writes one length-prefixed frame.
async fn write_frame<S: AsyncWriteRent>(sink: &mut S, payload: &[u8]) -> io::Result<()> {
  let len = u32::try_from(payload.len()).expect("frame length fits u32");
  let mut framed = Vec::with_capacity(HEAD_LEN + payload.len());
  framed.extend_from_slice(&len.to_be_bytes());
  framed.extend_from_slice(payload);
  let (res, _buf) = sink.write_all(framed).await;
  res
}

/// Reads one length-prefixed frame.
async fn read_frame<S: AsyncReadRent>(src: &mut S) -> io::Result<Vec<u8>> {
  let (res, head) = src.read_exact(vec![0u8; HEAD_LEN]).await;
  res?;
  let len = usize::try_from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]))
    .expect("frame length fits usize");
  let (res, body) = src.read_exact(vec![0u8; len]).await;
  res?;
  Ok(body)
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // The path is bound once; the driver decides whether a stale entry may be
  // reclaimed, so a live agent is never replaced.
  let listener = UnixListener::bind(core.clone(), Path::new(AGENT_PATH))?;

  exec.block_on(async move {
    // The agent accepts one connection, answers the request and closes.
    let agent_task = spawn_local(async move {
      let mut agent = listener.accept().await?;
      let request = read_frame(&mut agent).await?;
      let mut response = vec![0x0e];
      response.extend_from_slice(&[0x42; 256]);
      write_frame(&mut agent, &response).await?;
      Ok::<_, io::Error>(request)
    });

    // The client connects and splits, so one direction writes while the other
    // reads the reply through the shared half.
    let client = UnixStream::connect(core, Path::new(AGENT_PATH)).await?;
    let (rd, wr) = client.into_split();
    let mut out = &wr;
    write_frame(&mut out, REQUEST).await?;
    let mut src = &rd;
    let response = read_frame(&mut src).await?;

    let request = agent_task.await??;
    assert_eq!(request, REQUEST);
    assert_eq!(response.len(), 257);
    println!("agent answered {} bytes", response.len());
    Ok::<(), io::Error>(())
  })?;
  Ok(())
}
```

## නිර්මාණයේ පසුබිම

නිදහස් ස්‍රෝතවලට ජාල ලිපින නොමැත, මාර්ගයක් පමණක් ඇත. ලිපින `Path` ලෙස එකග කළ පසු, කථිතරයාට විස්තාරක ප්‍රාකාර, `sockaddr_un` කෝඩ්වර්ග ස්වභාවය හෝ පද්ධති මාත්‍රා දැන ගැනීම අවශ්‍ය නොවේ; බැඳීම, ෆුළුවක කිරීම, ස්වීකරණය සහ සම්බන්ධතාවය සියල්ල `UdsDriver` මත පවත්වා ගනී, එබැවින් crate එකේ පද්ධති-නිශ්චිත කොන්දේසි සංකලනයක් නොමැත.

පරණ මාර්ග ව්‍යාචනාව චාලකයට පරිහර්ෂ කිරීමට හේතුව, මෙම පද්ධතියේ බැඳීම අසාර්ථක වීමේ හේතු චාලකයට පමණක් හේතු දැන ඇති නිසාය. macOS සහ Linux පළමුව පරීක්ෂා සම්බන්ධතාවයක් භාවිතයෙන් "කිසිදු එකෙක් ෆුළුවා නොමැත" සහ "ගොනුව තවම භාවිතයේ" අතර වෙනස හඳුනා ගත හැක; Windows හි `AF_UNIX` නීති වෙනස් ය; `hio_uds` විසින් `remove_file` ස්වායත්තව කළහොත්, ෆුළුවක සිටින මාර්ගය හෝ අදාල නොවන ගොනුවක් මැකිය හැක.

අවසානය රේඛීයයි. ස්පෘෂ්ට `close().await` ඩ්‍රයිවරය සම්පූර්ණ කිරීමට රැඳී පවතී දෝෂයක් මුදත්තුවේ; විනාශකරුවා `sock_drop` හරහා ඉදිරිපත් කළ thread එකේ ශුන්ය වෙන්වීම සමමිතිකව හැන්ඩ්ලය මුදත්තුවේ, උපයන්තයක් මත රඳා පවතී නොව, මාර්ග දෙකෙන්ම විස්තරක අඩුපාඩුවක් සිදු නොවේ. බෙදීම තනි නියුක්ලියස් එකක් තුළට සීමා වේ: උදව් අගකොටස යනු සමබද්ධ අපේක්ෂා දෙකක් පමණි; අයිතිය අගකොටස `Rc` මගින් එකම ආරක්ෂකයා බෙදා ගනී, අවසාන අගකොටස විනාශ වූ විට සමමිතිකව මුදත්තුවේ. කියවීම, ලිවීම දිශා තෝරා තුනට ස්වායත්ත වේ, නමුත් සූදානම් ස්ථරය එකක් එක් එක් දිශාවකට පමණක් රැකී සිටියි, කාර්ය දෙකක් එකම දිශාවක එකවර බලා නොපවතී.
