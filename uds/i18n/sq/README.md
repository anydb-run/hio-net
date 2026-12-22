[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Shtresë e soketeve Unix domain për hio. Mbi ndërfacen e shtegut `UdsDriver` në [hio_trait](https://docs.rs/hio_trait), ajo ofron lëngje të lidhura, dëgjues dhe gjysma leximi/shkrimi, duke e mblidhur komunikacionin brenda të njëjtësisë makine – si IPC lokal dhe Agjenti SSH – në një cikël ngjarjesh me një bërës.

Ndërfaqja njihet vetëm `Path`, nuk zbulon lloje përshkruesësh, struktura adreshesh a konstantë platforme; aftësitë nën-shtresë delegohen plotësisht te motori, në crate nuk ekziston asnjë rresht kompilimi me kusht për platformë dhe nuk ka varësi nga TCP, UDP, DNS, skedare a pako sinkrone.

Gjaku menaxhohet sipas pronësisë: `connect`, `accept` dhe `accept_unbound` dorëzojnë gjaqe të regjistruara ose ende të pa-regjistruara, `close().await` pret që drivëri të përfundojë mbylljen dhe kthen gabimin, ndërsa distriktorja liRon gjaqen përmes `sock_drop` në trytin e thirrësit, pa qartim dhe sinkron. Dy gjysmët e ndara ndajnë të njëjtin rojtës; lidhja mbyllet vetëm kur gjysma e fundme të distriktet, prandaj nuk kërkohet numërues atomik as kyçje.

## Veçoritë kryesore

- Lidhja e shtegut dhe shtegjet e vjetruara: `UnixListener::bind` dhe `bind_with_backlog` vetëm i dorëzojnë shtegun `UdsDriver::uds_bind`. A mundet një hyrje e vjetruar të rikuperohet, e vendos motori; paketa kurrë nuk fshin skedare pa u menduar, prandaj nuk e mban mbi një soket që po dëgjohet a një skedar të pangjashëm.
- Dy lloje ciklesh pranimi: `accept_unbound` kthen drushin ende të pa-regjistruar; thirrësi mund ta marrë me dorë te bërësi i rradhës ose ta dorëzojë strategjisë vendosjeje; `accept` e merr me dorë te bërësi i rradhës; `serve` i përpunon lidhjet serialisht në vend; `serve_concurrent` fillon një detyrë lokale për çdo lidhje, kështu që procesues të ngadaltë nuk e ndalojnë ciklin e pranimit.
- Ndarje me huë e me pronësi: `split` i jep `ReadHalf` dhe `WriteHalf` me huë, pa shpërndarë a rritë numrin e referencave; `into_split` dorëzon dy gjysma pronësie, secila mban një mbrojtës të përbashkët – leximi dhe shkrimi mund të kryhen njëkohësisht në dy detyra, dhe drushi mbyllet kur zbërthehet gjysma e fundit. `OwnedReadHalf::reunite` i bashkon përsëri dy gjysmat e së njëjtës lëngje në `UnixStream`; çiftimi ndërlëngjesh kthen `ReuniteError` me dy gjysma.
- Dorëzimi opsional i drusheve: kur motori implementon `UdsHandlePassDriver`, `send_with_handle` dhe `recv_with_handle` dërgojnë e marrin përshkrues natyrorë atomikisht në një mesazh të vetëm, për të i dhënë skedar të hapur a soket një procesi të të njëjtësisë makine.

## Struktura e moduleve

- `src/lib.rs`: Deklarimi i moduleve dhe re-eksportimi nga rrënja e crates.
- `src/error.rs`: Degët e dështimit të `UdsError` – `Net`, `Io`, `Closed` – si dhe konvertimi te `std::io::Error`.
- `src/stream.rs`: `UnixStream`, lidhja dhe marrëza, mbyllja, kalimi i gjaqeve, si dhe çlirimi sinkron i gjaqeve gjatë distriktorjes.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` dhe dy llojet e cikleve pranimi.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, mbrojtësi i përbashkët i brendshëm dhe `ReuniteError`.
- `examples/uds_agent.rs`: Demonstrim kërkuar-përgjigje për Agjentin SSH me korniza të parapangjeshme gjatësie.

## Shembuj përdorimi

Shembulli i plotë dhe ekzekutues më poshtë korrespondon me `examples/uds_agent.rs`, ekzekutohet mbi një shtresë nënsejshmorie deterministike dhe sjellet njësoj në të gjitha platformat:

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

## Sfondi i dizajnimit

Lëngjet lokale nuk kanë adresë rrjeti, vetëm një shteg. Pasi adresa unifikohet në `Path`, thirrësi nuk ka nevojë të dijë llojin e përshkruesit, kodimin e `sockaddr_un` a konstantet e platformës; lidhja, dëgjimi, pranimi dhe lidhja e re bien të gjitha mbi `UdsDriver`, prandaj në crate nuk ka kompilim me kusht për platformë.

Semantika e shtegeve të vjetruara i luhet motorit, sepse vetëm motori di shkaqet e dështimit të lidhjes në platformën në fjalë. macOS dhe Linux mund të përdorin një lidhje zbuluese për të dalluar «askush nuk po dëgjon» nga «skedari është ende në përdorim», ndërsa rregullat e `AF_UNIX` te Windows janë të ndryshme; nëse `hio_uds` vetë të fuste `remove_file`, mund të fshinte shtegin që po dëgjohet a një skedar të pangjashëm.

Mbyllja është lineare. `close().await` eksplicit pret që drivëri të përfundojë dhe kthen gabimin; distriktorja liRon gjaqen përmes `sock_drop` në trytin e thirrësit, pa qartim dhe sinkron, pa u varur nga ekzekutori; asnjëra nga dy rrugët nuk shkakton humbje të deskriptorit. Ndarja ndodh vetëm brenda bërësit të vetëm: gjysmat e huaja janë vetëm dy referenca të ndara; gjysmat e pronësisë përdorin `Rc` për të ndarë një rojtës, dhe çlirimi sinkron ndodh kur gjysma e fundme të distriktet. Drejtuesit leximi dhe shkrimi janë të pavarur, por shtresa e gatishmërisë ruan vetëm një prisës për çdo drejtues, dhe dy detyra nuk mund të prisin të njëjtin drejtues njëkohësisht.
