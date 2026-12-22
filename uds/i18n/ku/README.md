[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Qatî soketa dêmeyî ya Unix a hio. Li ser înterfeya rêya `UdsDriver` ya [hio_trait](https://docs.rs/hio_trait) ve, rêyên girêdayî, guhdar û nîvên xwendinê-nivîsandinê pêşkêş dike, û têkçûnên nav heman amêrê — wek IPC-ê herêmî, SSH Agent û hwd. — daxe xelekê bûyerên yek-ker ve.

Înterfe tenê `Path` nas dike, cureyên nîşander, pîvaneyên navnîşanê an domahiyên platformê nadin der; hemû qebîleyên binpêçan bêyî hiştinê ji basker ve tên wergirtin, di crate-ê de yek xeta kompîleya şertdar a platformê tune ye, û ne ji TCP, UDP, DNS, pel an pakêtên hevgirtinî dixweste.

دەستەکان بە بنەمای خاوەنداری بەڕێوەدەچن: `connect`، `accept` و `accept_unbound` دەستە تۆمارکراوەکان یان نەتۆمارکراوەکان بەدەست دەدەن، `close().await` چاوەڕوانی تەواوبوونی داخستن لەلایەن درایفەرەوە دەکات و هەڵە دەگەڕێنێتەوە، تێکچوونش بە ڕێگای `sock_drop` لە هێڵی بانگکردن بەبێ دابەشکردن بە شێوەیەکی ڕێکەوت دەستە ئازاد دەکات. دوو نیوەی جیاکراوە هەمان پارێزەری هاوبەشیان هەیە، پەیوەندی تەنها لە کاتی تێکچوونی دوایینی نیوە دا داخرا دەکرێت، بۆیە پێویستی بە هەژمارکردنی ئاتۆم یان قوفاڵ نییە.

## Taybetmendiyên bingehîn

- Girêdana rê û rêyên kade: `UnixListener::bind` û `bind_with_backlog` tenê rêyê ji `UdsDriver::uds_bind` re difirînin. Ka çarçoveyên kade bi kar werbin an na basker texmîn dike, ev pak qet pelên bi kar nake jêgirtinê, ji ber vê yekê soketa guhdarî an pelên bê têkiliyê nayên sererûnkirin.
- Du xelekên qebûnkirinê: `accept_unbound` mîhengên hîn qeydkirî nê vedigerîne, balêkêr dikare li ser vî kera bixwe bistîne, an berê jî ji destûra danîstina ve bike; `accept` li ser vî kera bixwe digire; `serve` girêdanên bixwe li cihê xwe bi rêz xebat dike; `serve_concurrent` ji bo her girêdanekê xebateke kera niha çêdike, ji ber vê yekê xebatkerên hêdî xelekê qebûnkirinê nê dike.
- Berdan û veqetandina mîlê: `split` `ReadHalf` û `WriteHalf` bi bîranê derdixin, ne alokirin ne zêdekirina hejmara nasnameyê; `into_split` du nîvên mîlk yên her yek jî perwerê parvekirî hê dike, xwendin û nivîsandin dikarin bi sererû ve di du xebatan de bişin, mîheng dema nîva dawî destpêke tê girtin. `OwnedReadHalf::reunite` du nîvên heman rêyê dîsa digereîne `UnixStream`, gundekîna di navbera rêyan de `ReuniteError` bi du nîvan vedigerîne.
- Guhestina mîhengê (ne pêwîst): dema basker `UdsHandlePassDriver` pêk tîne, `send_with_handle` û `recv_with_handle` di pirtûkek de nîşanderên cîhanê bi awayê atomîk dişêrin û digirin, ji bo ku pelên vekirî an soketan ji destpêka heman amêrê ve bike.

## Pîvaneya modûlan

- `src/lib.rs`: Rêzkirinên modûlan û ji nû ve derxistina kokê crate.
- `src/error.rs`: Berciyên şikestina `UdsError` — `Net`, `Io`, `Closed` — û veguherandina bo `std::io::Error`.
- `src/stream.rs`: `UnixStream`، پەیوەندیکردن و وەرگرتنی دەستکە، داخستن، گواستنەوەی دەستە، و ئازادکردنی دەستە بە شێوەیەکی ڕێکەوت لە کاتی تێکچوون.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` û du xelekên qebûnkirinê.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, perwerê navxweyî ya parvekirî û `ReuniteError`.
- `examples/uds_agent.rs`: Nîşandana daxwaz-bersiva SSH Agent-ê simulîkî bi çarçoveyên pêş-derxistina dirêjahiyan.

## Mînakên bikaranînê

Mînaka temam a xebatbar a jêrîn bi `examples/uds_agent.rs` ve tê girêdan, li ser paşxaneya navxweyî ya diyarkirî xebat dike, û li hemû platforman heman mezinahiyê nîşan dide:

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

## Paşxaneya sêwbûnê

Rêyên herêmî navnîşana torê nîn e, tenê yek rê heye. Piştî ku navnîşan bi `Path` ve yekgirtin, balêkêr ne hewce ye ku bi cureyên nîşander, nîşandana `sockaddr_un` an domahiyên platformê bibe; girêdan, guhdarî, qebûnkirin û girêdan hemû li `UdsDriver` tên avakirin, ji ber vê yekê di crate-ê de kompîleya şertdar a platformê tune ye.

Wateya rêyên kade ji basker ve tête, ji ber ku tenê basker sedemên nekarîbûna girêdanê li ser vê platformê dizane. macOS û Linux dikarin pêş bi girêdaneke kontrolê ve "tu kes guhdarî nake" ji "pel hîn di kar de ye" cuda bikin; rêya `AF_UNIX` a Windows jî cuda ye; heke `hio_uds` xwe `remove_file` bike, dibe ku rêyekê ku guhdarî tê an pelê bê têkiliyê jê bibe.

داخستن ڕیزبەندە. داخستنە ڕوونەکی `close().await` چاوەڕوانی تەواوبوون لەلایەن درایفەرەوە دەکات و هەڵە دەگەڕێنێتەوە؛ تێکچوون بە ڕێگای `sock_drop` لە ڕیزە-دڵکەوتنی بانگکردن بەبێ دابەشکردن بە شێوەیەکی ڕێکەوت دەستە ئازاد دەکات، بەبێ پشت بەبەستنان بە جێبەجێکەر، هەر دوو ڕێڕەوە دیسکریپتەر نادەڕێنن. جیابوونەوە تەنها لە ناو هەرزی تەکە دەبێت: نیوەی باوەرکراو تەنها دوو سەردانەوەی هاوبەشیان هەیە؛ نیوەی خاوەنداری بە `Rc` هەمان پارێزەری هاوبەش دەکەن، کاتێک دوایینی نیوە تێکچوون بێت بە شێوەیەکی ڕێکەوت ئازاد دەکات. ئاراستەی خوێندنەوە و نووسین هەر یەک جیاوازن، بەڵام قەبارەی ئامادەبوون لە هەر ئاراستەیەک تەنها چاوەڕوانێکی هەیە، دوو کار ناتوانن لە کاتێکی هەماندا چاوەڕوانی هەمان ئاراستە بکەن.
