[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Unix-dómsgagnasöfnihlið hio. Hún veitir tengdir straumar, hlustarar og les-/skrifhlutdeilur á ofan við slóðagjörðina í `UdsDriver` í [hio_trait](https://docs.rs/hio_trait) og tekur samskipti á sömu tækjum, eins og heimilaðri IPC og SSH Agent, inn í eina kjarnaátburðasýrku.

Gjörðin tekur aðeins `Path`, sýnir ekki lýskjarhátt, slóðbyggingu né kerfisfasti; allur undirliggjandi getnaður er veittur á drifinn. Engin kerfisgátanendurkóðun er í pakknum og hann er ekki háður TCP, UDP, DNS, skráum né samstilltum pökkum.

Handfang eru stýrð eftir eiguréttrétt: `connect`, `accept` og `accept_unbound` skila skráðum eða óskráðum handföngum, `close().await` bíður eftir að driflinn hafi lokið stungu og kemur aftur með villu, og afvígir losar handfangið samfyrir á boðandiþráðnum án úthlutana með `sock_drop`. Hin tvær helmar sem skiptar eru deila sama vörðinum, og tengingin er lokað aðeins þegar síðasta helma er afvígð, þannig að óþarfi er fyrir atómtalara eða lásu.

## Forðraugar

- Slóðatenging og gamlar slóðir: `UnixListener::bind` og `bind_with_backlog` skila slóðinni aðeins til `UdsDriver::uds_bind`. Drifir ákvarðar hvort gömul hnit er endurnýjanlegt; pakkinn eyðir aldrei skráum óhlutrækt og getur því ekki skáðað hlustandi gagnaefni né ópertar skrár.
- Tveir takasýrkur: `accept_unbound` skilar gripi sem er enn óskráður; kallaandinn getur tekið yfir á þessum kjarna eða skilað til staðsetningarskipulags fyrst; `accept` tekur yfir á þessum kjarna; `serve` meðhöndlar tengingar röðum á stað; `serve_concurrent` skapar kjarnavinnu fyrir hverja tengingu, svo hægir meðhöndlara halda ekki aftur af takasýrkunni.
- Lán og eigandaskipting: `split` lánar `ReadHalf` og `WriteHalf` án skipta og án vísunartölunar; `into_split` skila tveimur eigandahlutdeilum sem hver og ein ber sameiginlegan vörð; les og skrif geta átt sér stað samtímis á tveimur vinnuþræðum og greipin loksast þegar síðasta hlutdeilin er framskapuð. `OwnedReadHalf::reunite` sameinar báðar hlutdeilur sama straums aftur í `UnixStream`; parunur milli tveggja strauma skila `ReuniteError` með báðum hlutdeilunum.
- Valkvæm greiparsending: þegar drifir útfærir `UdsHandlePassDriver`, senda `send_with_handle` og `recv_with_handle` upprunalega lýskjara á atóma leið í einni boðgögn, til að færa opnar skrár eða gagnaefni öðrum vinnuþræðum á sama tæki.

## Modúlbyrði

- `src/lib.rs`: Modúltilkynningar og endurútgá af rætur pakkans.
- `src/error.rs`: Villustígir `UdsError` – `Net`, `Io`, `Closed` – og umbreyting í `std::io::Error`.
- `src/stream.rs`: `UnixStream`, tengingar og upptaka, stunga, handfangaflutningur og samfyrrið losun handfangs við afvígur.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` og tveir takasýrkur.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, innri sameiginlegur vörður og `ReuniteError`.
- `examples/uds_agent.rs`: Frumgerð SSH Agent-beiðning/þving með rammaskipun með lengdarupphæfingu.

## Notkunarmynd

Eftirfarandi fullkominn keyr-sýni samsvarar `examples/uds_agent.rs` og keyr á skilgreindri minnisgrunnskrá; hegðun er eins á öllum kerfum:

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

## Hönnunarbakgrunnur

Heimil straumar hafa enga netslóð, aðeina slóð. Eftir að slóð var sameinuð í `Path` þurfa kallaendur ekki að vita um lýskjarhátt, kóðunarhátt `sockaddr_un` né kerfisfasti; tenging, hlustun, tak og tenging liggja alltaf á `UdsDriver`, þess vegna engin kerfisgátanendurkóðun í pakknum.

Gagnvæga um gamlar slóðir eru veittar á drifinn, því aðeins drifir veit ástæður tengingarvilla á kerfinu. macOS og Linux geta notað skoðunartengingu til að greina á milli „enginn hlustar" og „skráin er í notkun", en reglur `AF_UNIX` á Windows eru aðrar; ef `hio_uds` myndi sjálft kalla `remove_file` gæti það eytt hlustandi slóð eða ópertri skrá.

Stunga er línuleg. Sýnileg `close().await` bíður eftir að driflinn hafi lokið stungu og kemur aftur með villu; afvígir losar handfangið samfyrir á boðandiþráðnum án úthlutana með `sock_drop`, án þess að reiða sig á stilla, og engin af báðum leiðunum lætur lýsara leka. Skipting gerist aðeins innan einra kjarna: lánhelmar eru tveir deildir viðmiðunir, en eiguréttsíðuhelmar nota `Rc` til að deila einum vörð, og síðasta helma losar handfangið samfyrir við afvígur. Lesa- og skrifaatriðin eru hvort um sig óháð, en kláðlagskiptin geyma aðeins einn bíðanda á hvort atrið, og tvö verkefni geta ekki bíðað á sama atrið í sama tíma.
