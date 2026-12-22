[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio Unix domēna soketa slānis. Tas uz [hio_trait](https://docs.rs/hio_trait) `UdsDriver` ceļas saskarnas virsuses sniedz savienotus plūsmus, klausītājus un lasīšanas/rakstīšanas puses, ietverot lokālo IPC, SSH aģenta un citu saziņu tajā pašā mašīnā vienā kodola notikumu ciklā.

Saskarne atpazīst tikai `Path`, neatklāj deskriptoru tipus, adreses struktūras vai platformas konstantes; apakšslāņa spējas pilnībā uzticētas vadītājam, crate nav ne viena platformas nosacītās kompilācijas rindiņa un nesatur atkarību no TCP, UDP, DNS, failiem vai sinhronajām pakām.

Rūkas tiek pārvaldītas pēc īpašuma: `connect`, `accept` un `accept_unbound` nodo reģistrētas vai vēl nereģistrētas rūkas, `close().await` gaida, kamēr draivers pabeidz aizvēršanu un atgriež kļūdu, bet destrukcija ar `sock_drop` izsaukšanas vadā bez piešķīšanas sinhroni atbrīvo rūku. Abi atdalītie pusdaļas koplieto vienu un to pašu sargu, un savienojums tiek aizvērts tikai tad, kad tiek destruēta pēdējā pusdaļa, tāpēc nav nepieciešams atomārs skaitītājs vai slēdzene.

## Galvenās īpašības

- Ceļas piesaiste un novīnētie ceļi: `UnixListener::bind` un `bind_with_backlog` tikai ceļu nodod `UdsDriver::uds_bind`. Vadītājs nosaka, vai novīnētu ierakstu var atjaunot; šī pakotne nekad nemērķtiecīgi neizdzēš failus, tāpēc neaizvieto ne klausāmās soketes, ne nesavienotus failus.
- Divi pieņemšanas cikli: `accept_unbound` atgriež vēl neregistrētu roku — izsaukējs var pārņemt to pašajā kodolā vai vispirms nodot novietošanas stratēģijai; `accept` pārņem pašajā kodolā; `serve` apstrādā savienojumus sekvenciāli uz vietas; `serve_concurrent` katram savienojumam izveido kodola uzdevumu, lēns apstrādājs neaizkavē pieņemšanas ciklu.
- Izlietošana un īpašuma nošķiršana: `split` izlieto `ReadHalf` un `WriteHalf`, nealokē, nepalielina atsauces skaitītāju; `into_split` nodod divas īpašuma puses, kuras katra tur koplietoto sargu; lasīšana un rakstīšana var notikt vienlaikus divos uzdevumos, roka tiek aizvērta, kad pēdējā puse tiek iznīcināta. `OwnedReadHalf::reunite` apvieno to paša plūsmas divas puses atpakaļ uz `UnixStream`; šķērslieces pāra izveidošana atgriež `ReuniteError` ar divām pusēm.
- Neobligāta roku nodošana: kad vadītājs ievieš `UdsHandlePassDriver`, `send_with_handle` un `recv_with_handle` atomāri nosūta un saņem nativus deskriptorus vienā ziņā, izmantojot, lai nodotu atvērtu failu vai soketu procesam tajā pašā mašīnā.

## Moduļu struktūra

- `src/lib.rs`: moduļu deklarācijas un crate saknes pārezaudējumi.
- `src/error.rs`: `UdsError` kļūdas zari `Net`, `Io`, `Closed`, kā arī pārvēršana uz `std::io::Error`.
- `src/stream.rs`: `UnixStream`, savienojums un pārņemšana, aizvēršana, rūku nodošana, kā arī sinhrona rūku atbrīvošana destrukcijā.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` un divi pieņemšanas cikli.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, iekšējais koplietotais sargs un `ReuniteError`.
- `examples/uds_agent.rs`: simulētā SSH aģenta pieprasījuma-atbildes demonstrācija ar garuma prefiksa kadriem.

## Lietošanas piemērs

Tālāk esošais pilnīgs, izpildāms piemērs atbilst `examples/uds_agent.rs`, strādā uz deterministiska atmiņas pakas un visās platformās uzvedas vienādoši:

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

## Projektēšanas konteksts

Lokālai plūsmai nav tīkla adreses, ir tikai ceļš. Kad adrese tiek unificēta kā `Path`, izsaukējam nav jāzina deskriptoru tipi, `sockaddr_un` kodējuma veidi vai platformas konstantes; piesaiste, klausīšana, pieņemšana un savienojums visas atbild uz `UdsDriver`, tāpēc crate nav platformas nosacītās kompilācijas.

Novīnēto ceļu semantika uzticēta vadītājam, jo tikai vadītājs zina šīs platformas piesaistes kļūdu iemeslus. macOS un Linux var vispirms izmantot vienu izpētes savienojumu, lai atšķirtu «nēviena nav klausītājs» no «fails joprojām lietojams», bet Windows `AF_UNIX` noteikumi atšķiras; ja `hio_uds` pats izsauktu `remove_file`, tas var izdzēst akustīvi klausāmo ceļu vai nesavienotu failu.

Aizvēršana ir lineāra. Eksplicīta `close().await` gaida, kamēr draivers pabeidz un atgriež kļūdu; destrukcija ar `sock_drop` veic sinhronu atbrīvošanu bez sadales izsaukšanas šķautnē, neatkarīgi no izpildītāja, un neviens no divām ceļiem neizraisa desektoru nopludināšanu. Sadalīšana notiek tikai vienkodolā: aizdevuma puse ir tikai divi kopīgie norādes; īpašuma puse izmanto `Rc`, lai koplieto vienu sargu, un pēdējā pusi sinhroni atbrīvo destrukcijā. Lāsīšanas un rakstīšanas virziens ir katrs neatkarīgs, bet gatavības slānis katrā virzienā saglabā tikai vienu gaidītāju, un divi uzdevumi nevar vienlaikus gaidīt to pašu virzienu.
