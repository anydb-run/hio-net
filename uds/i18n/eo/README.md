[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

La Unix-doma-ŝuseta tavolo de hio. Ĝi provizas konektitajn fluojn, aŭskultilojn kaj legado-skribo-duonojn super la voja interfaĉo de `UdsDriver` en [hio_trait](https://docs.rs/hio_trait), kunigante lokalan IPC, SSH Agent kaj aliajn komunikojn sam-maŝine en ununura kerna eventa cirklo.

La interfaĉo agnoskas nur `Path`, ne eksponas priskribilajn tipojn, adresajn strukturojn aŭ platformajn konstantojn; ĉiuj subaj kapabloj estas delegitaj al la ŝoforo, en la krate ne ekzistas eĉ unu linio de platforma kondiĉa kompilado, kaj ne dependas de TCP, UDP, DNS, dosieroj aŭ sinkronaj pakaĵoj.

Teniloj estas administrataj laŭ posedo: `connect`, `accept` kaj `accept_unbound` transdonas registritajn aŭ ankoraŭ neregistritajn tenilojn, `close().await` atendas, ĝis la pelilo finos la fermadon, kaj redonas erarojn, dum la detruilo per `sock_drop` sinkrone liberigas ilin en la vokanta fadeno sen memoralokado. La du duonoj rezultantaj el disigo kunhavas la saman gardilon, kaj la konekto fermiĝas nur kiam la lasta duono estas detruata, do nek atoma referencokalkulado nek ŝlosiloj estas bezonataj.

## Ĉefaj trajtoj

- Voja alligo kaj malnovaj vojoj: `UnixListener::bind` kaj `bind_with_backlog` nur donas la vojon al `UdsDriver::uds_bind`. Ĉu malnovaj enskriboj estas forigeblaj decidas la ŝoforo; ĉi tiu pakaĵo neniam malprudente forigas dosierojn, do ne kovros ŝuseton kiun oni aŭskultas aŭ nerelatan dosieron.
- Du akcept-cirkloj: `accept_unbound` revenigas ne-registritan manikon, la vokanto povas preni superon en ĉi-tiu kerno aŭ unue transdoni al lokigo-strategio; `accept` prenas superon en ĉi-tiu kerno; `serve` traktas konektojn sekvence in-situ; `serve_concurrent` derivas unu kerneran taskon por ĉiu konekto, malrapida traktisto ne haltigas la akcept-cirklojn.
- Emprunteco kaj posedo-divido: `split` empruntas `ReadHalf` kaj `WriteHalf`, sen aloko, sen kreskigo de referenc-nombro; `into_split` eldonas du posedajn duonojn, ĉiu tenanta la kompartumitan gardilon, lego kaj skribo povas samtempe progresi en du taskoj, la maniko fermiĝas kiam la lasta duono estas distrita. `OwnedReadHalf::reunite` rekomprenas la du duonojn de la sama fluo en `UnixStream`; inter-flua gepariĝo revenigas `ReuniteError` kun du duonoj.
- Opcia manika pasigo: kiam la ŝoforo plenumas `UdsHandlePassDriver`, `send_with_handle` kaj `recv_with_handle` atome sendas kaj ricevas naturajn priskribilojn en unu mesaĝo, uzata por transdoni malfermitajn dosierojn aŭ ŝusetojn al sam-maŝinaj procezoj.

## Modula strukturo

- `src/lib.rs`: modulaj deklaroj kaj krate-rajaj reeksportoj.
- `src/error.rs`: malsukcesaj branĉoj `Net`, `Io`, `Closed` de `UdsError`, kaj transformoj al `std::io::Error`.
- `src/stream.rs`: `UnixStream`, konektado kaj transpreno, fermado, transdono de teniloj, kaj sinkrona liberigo de teniloj dum detruado.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` kaj du akcept-cirkloj.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ena kompartumita gardilo kaj `ReuniteError`.
- `examples/uds_agent.rs`: demo de simulata SSH Agent peto-respondo kun longan-prefiksaj kadroj.

## Uzado-ekzemplo

Sube sekvas plena, elexecutebla ekzemplo, korespondanta al `examples/uds_agent.rs`, ekzistantan sur determinisma memora fono, kun konsista konduto sur ĉiuj platformoj:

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

## Dezajna fono

Lokaj fluoj ne havas retajn adresojn, nur unu vojon. Post unuigo de la adreso en `Path`, la vokanto ne bezas koni priskribilajn tipojn, `sockaddr_un`-kodon aŭ platformajn konstantojn; alligo, aŭskultado, akcepto kaj konektado ĉio falas sur `UdsDriver`, do en la krate ne ekzistas platforma kondiĉa kompilado.

Semantiko de malnovaj vojoj estas delegita al la ŝoforo, ĉar nur la ŝoforo scias la kialojn de allig-malsukceso en la platformo. macOS kaj Linux povas unue uzi esplor-konekton por distingi «neniu aŭskultas» de «dosiero daŭre uzata», dum la reguloj de `AF_UNIX` en Windows denove malsamas; se `hio_uds` farus `remove_file` mem, ĝi povus forigi vojon kiu aŭskultas aŭ nerelatan dosieron.

Fermado estas lineara. Eksplicita `close().await` atendas, ĝis la pelilo finos, kaj redonas erarojn; detruado per `sock_drop` sinkrone liberigas la tenilon en la vokanta fadeno sen memoralokado, ne dependas de ekzekutoro, kaj neniu el la du vojoj ellasas priskribilojn. Disigo okazas nur ene de unu kerno: pruntitaj duonoj estas nur du kunhavataj referencoj; posedantaj duonoj per `Rc` kunhavas unu gardilon, kaj ĉe detruado de la lasta duono okazas sinkrona liberigo. La legada kaj skribada direktoj sendependas unu de la alia, sed la preteca tavolo konservas nur unu atendanton por ĉiu direkto, do du taskoj ne povas samtempe atendi la saman direkton.
