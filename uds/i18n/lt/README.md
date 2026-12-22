[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio Unix domeninių lizdų sluoksnis. Ant [hio_trait](https://docs.rs/hio_trait) `UdsDriver` kelio sąsajos jis teikia prisijungusius srautus, klausytojus ir skaitymo bei rašymo puses, į vienkario branduolio įvykių ciklą integruodamas vietinį IPC, SSH Agent ir panašaus tipo tą pačią mašiną sujungiantį ryšį.

Sąsaja atpažįsta tik `Path`; deskriptorių tipų, adresų struktūrų ar platformos konstantų nepateikia; visos žemesnio lymenio galimybės deleguotos vairui, krate nėra nė vienos platformos sąlyginės kompiliacijos eilutės, taip pat nepriklauso nuo TCP, UDP, DNS, failų ar sinchroninių paketų.

Rankelės valdomos pagal savinystę: `connect`, `accept` ir `accept_unbound` grąžina registruotas arba dar neregistruotas rankeles, `close().await` palaukia, kol vairas užbaigs uždarymą, ir grąžina klaidą, o destrukcija per `sock_drop` atlieka sinchroninį išlaidinimą be išskaičių kviestuvo gijoje. Dvi išskaidytos puses dalijasi ta pačia sargyba, jungtis uždaroma tik tada, kai destrukcija patenka paskutinę pusę, todėl nereikia atominio skaitiklio ar spynės.

## Pagrindinės savybės

- Kelio priskyrimas ir pasenusi keliai: `UnixListener::bind` ir `bind_with_backlog` tik perduoda kelią `UdsDriver::uds_bind`. Ar pasenusis įrašas gali būti atkurtas, sprendžia vairas; šis paketas niekada aklai nenurašo failų, todėl neperparašo veikiantį klausymo lizdą ar nesusijusio failo.
- Du priėmimo ciklai: `accept_unbound` grąžina dar neregistruotą rankelę, kviečiantis gali ją perimti šiame branduolyje arba pirmiausia perduoti įdėliojimo strategijai; `accept` perima šiame branduolyje; `serve` vietoje sekvenciškai apdoroja jungtis; `serve_concurrent` kiekvienai jungčiai sukuria šio branduolio užduotį, lėtas apdorotojas nešlukina priėmimo ciklo.
- Skolinimas ir savinystės skaidymas: `split` išskolina `ReadHalf` ir `WriteHalf`, nealokuoja, nepadidina referencijų skaitiklio; `into_split` perduoda dvi savinystės puses, iš kurių kiekviena laiko bendrą sargybą, skaitymas ir rašymas gali vykti vienu metu dviejose užduotyse, rankelė uždaroma, kai destrukcija patenka paskutinę pusę. `OwnedReadHalf::reunite` sujungia to paties srauto dvi puses atgal į `UnixStream`, skirtingų srautų poravimas grąžina `ReuniteError`, turintį dvi puses.
- Pasirinktinis rankelės perdavimas: kai vairas įgyvendina `UdsHandlePassDriver`, `send_with_handle` ir `recv_with_handle` atomiškai siunčia ir gauna natūralųjį deskriptorių vienoje žinybėje, skirta perduoti atidarytą failą ar lizdą tos pačios mašinos procesui.

## Modulių struktūra

- `src/lib.rs`: modulių deklaracijos ir pakelės šaknies perkvalifikavimas.
- `src/error.rs`: `UdsError` klaidos šakos `Net`, `Io`, `Closed`, taip pat konversija į `std::io::Error`.
- `src/stream.rs`: `UnixStream`, jungtis ir perėmimas, uždarymas, rankelės perdavimas, bei sinchroninis rankelės išlaidinimas destrukcijos metu.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` ir du priėmimo ciklai.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, vidinė bendra sargyba ir `ReuniteError`.
- `examples/uds_agent.rs`: simuliuotas SSH Agent užklausų ir atsakymų demonstravimas su rėmais, kuriems pridedamas ilgio prefiksas.

## Naudojimo pavyzdys

Žemiau esantis pilnas veikiamas pavyzdys atitinka `examples/uds_agent.rs`, veikia deterministiniame atminties galinyje, veikia vienodai visose platformose:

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

## Projektavimo kontekstas

Vietiniai srautai neturi tinklo adreso, turi tik vieną kelią. Suvienojus adresą į `Path`, kviečiantis nebeturi žinoti deskriptoriaus tipo, `sockaddr_un` kodavimo būdo ar platformos konstantų; priskyrimas, klausymas, priėmimas ir jungtis visi tenka `UdsDriver`, todėl krate nėra platformos sąlyginės kompiliacijos.

Pasenusių kelių semantika paliekama vairui, nes tik vairas žino, kodėl priskyrimas nesėkmingas šioje platformoje. macOS ir Linux gali vienu bandymo jungtimi atskirti „niekas neklausia" nuo „failas vis dar naudojamas", o Windows `AF_UNIX` taisyklės skiriasi; jei `hio_uds` pats atliktų `remove_file`, galėtų ištrinti veikiantį klausymo kelią ar nesusijusį failą.

Uždarymas yra tiesinis. Eksplizitas `close().await` palaukia, kol vairas užbaigs, ir grąžina klaidą; destrukcija per `sock_drop` sinchroniškai išlaidina rankelę kviestuvo gijoje be išskaičių, nepriklauso nuo vykdytojo, abieji keliai negali praleisti deskriptoriaus. Skaidymas vyksta tik viename branduolyje: skolintos puses yra tik dvi bendros nuorodos; savinystės puses `Rc` bendrina vieną sargybą, paskutinės pusės destrukcijos metu išlaidinama sinchroniškai. Skaitymo ir rašymo kryptys nepriklausomos, bet pasirengimo sluoksnyje kiekviena kryptis laiko tik vieną laukiantį, dvi užduotys negali vienu metu laukti toje pačioje kryptyje.
