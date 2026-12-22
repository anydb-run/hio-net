[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio Unixi domeeni soketi kiht. See pakub [hio_trait](https://docs.rs/hio_trait) `UdsDriver` teekonnaliidese kohalt ühendatud voogu, kuulajat ja lugemis- ning kirjutamispooli ning viib kohaliku IPC, SSH Agenti ja sarnase samas masinas toimuvat suhtlust ühe tuuma sündmuse tsüklisse.

Liides tunneb ainult `Path`i, ei paljasta deskriptori tüüpe, aadressistruktuure ega platvormikonstante; almasintoota on kõik delegereatud draiverile, crates ei ole ühtegi platvormikonditsioneeritud koodirida ega sõltu TCP-st, UDP-st, DNS-st, failidest ega sünkroonsest pakist.

Käsitlejaid haldetakse omamise alusel: `connect`, `accept` ja `accept_unbound` edastavad registreeritud või alles registreerimata käsitlejaid, `close().await` ootab, kuni draiver on sulgemise lõpetanud, ning tagastab vea; lakkumine vabastab käsitleja sünaarselt kutsuva vootuse sees läbi `sock_drop` ilma eralduseta. Jagunemise kaks poolt jagavad sama valvet, ühenduse sulgemine toimub alles viimase poole lakkumisel, seetõttu ei ole vaja aatomarvurit ega lukku.

## Põhitunnused

- Teekonna seotamine ja vananenud teekonnad: `UnixListener::bind` ja `bind_with_backlog` annavad teekonna vaid `UdsDriver::uds_bind`-ile. Kas vananenud kirjed on taaskasutuskõlblikud otsustab draiver; see pakett ei eemalda kunagi pimesid faile, seega ei kirjuta üle kuulamist tegevat soketit ega seotut faili.
- Kaks vastuvõtu tsüklit: `accept_unbound` tagastab veel registreerimata käsuki, kutsealane võib selle üle võtta praeguses tuumas või esmalt anda paigutuse strateegiale; `accept` võtab üle praeguses tuumas; `serve` töötleb ühendusi jada kujul samal kohal; `serve_concurrent` loob iga ühenduse jaoks ühe kohaliku tuuma ülesande, aeglane töötleja ei hoiaks vastuvõtu tsüklit tagasi.
- Laenamine ja omandusjaotus: `split` laenutab välja `ReadHalf`i ja `WriteHalf`i, ei jaota mälu ega suurenda viidete arvu; `into_split` annab välja kaks omanduspoolsust, mis omavad jagatud kaitset, lugemine ja kirjutamine saavad toimuda korraga kahes ülesandes, käsuk sulgeb viimase poole purustamisel. `OwnedReadHalf::reunite` liidab sama voo kaks poolt tagasi `UnixStream`iks, vooludevaheline paaritamine tagastab kahte poolt sisaldava `ReuniteError`.
- Valikuline käsuki edasiandmine: kui draiver teostab `UdsHandlePassDriver`i, saavad `send_with_handle` ja `recv_with_handle` ühe sõnumuga aatomiliselt edastada ja vastu võtta natiivseid deskriptoreid, et anda avatud fail või soket samas masinas asuvale protsessile.

## Moduuli struktuur

- `src/lib.rs`: moduulide deklareerimine ja crate juurtaasel eksportimine.
- `src/error.rs`: `UdsError` ebaõnnestumise harud `Net`, `Io`, `Closed` ning teisendus `std::io::Error`iks.
- `src/stream.rs`: `UnixStream`, ühendus ja ülevõtt, sulgemine, käsitlejate edastamine ning käsitleja sünaarne vabastamine lakkumisel.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` ja kaks vastuvõtu tsüklit.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, sisemine jagatud kaitse ning `ReuniteError`.
- `examples/uds_agent.rs`: pikkusprefiksiga raamidega imiteeritud SSH Agenti päringu-vastuse demo.

## Kasutuse näide

Järgmine täielik ja täituv näide vastab `examples/uds_agent.rs`-ile, töötab deterministliku mälutasandil ning käitub kõigilt platvormidelt ühtlaselt:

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

## Disaini taust

Kohalik voog ei oma võrguaadressi, vaid vaid ühte teekonda. Pärast aadressi ühtlustamist `Path`iks ei pea kutsealane teadma deskriptori tüüpi, `sockaddr_un` kodeerimist ega platvormikonstante; seotamine, kuulamine, vastuvõtt ja ühendamine jäävad kõik `UdsDriver`ile, mistõttu crates platvormikonditsioneeritud koodi ei ole.

Vananenud teekonna semantika on draiverile jäetud, sest vaid draiver teab, miks seotamine sel platvormil ebaõnnestub. macOS ja Linux saavad esmalt kasutada ühte proovühendust, et eristada «keegi ei kuula» ja «fail on ikkagi kasutusel», Windowsi `AF_UNIX` reeglid on erinevad; kui `hio_uds` ise `remove_file`i kasutaks, saaks ta kustutada kuulamisel oleva teekonna või seotut faili.

Sulgemine on lineaarne. Ekspliitne `close().await` ootab draiveri lõpetamist ja tagastab vea; lakkumine vabastab käsitleja sünaarselt kutsuva vootuse sees läbi `sock_drop` ilma eralduseta, ei sõltu teostajast ning kaks teedki ei leka kirjeldajat. Jagunemine toimub ainult ühe tuuma sees: laenu pool on vaid kaks jagatud viidet; omamise pool kasutab `Rc`-i ühe valve jagamiseks, viimase poole lakkumisel toimub sünaarne vabastamine. Lugemine ja kirjutamine on igaüks sõltumatud, kuid valmisoleku tase hoiab igas suunas ainult üht ootajat, kaks ülesannet ei saa samal ajal oodata sama suuna järgi.
