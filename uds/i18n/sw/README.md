[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Tabaka la socket ya nyanjari ya Unix la hio. Juu ya kilele cha njia cha `UdsDriver` cha [hio_trait](https://docs.rs/hio_trait), linatoa mifumo iliyofungwa, washirika na nusu za kusoma na kuandika, likikusanya mawasiliano kwenye kompyuta moja kama IPC ya ndani na SSH Agent kwenye pete ya matukio ya kiini kimoja.

Kilele kinatambua `Path` tu, hakiufungulia aina ya kielelezo, muundo wa eneo au konstanti za mfumo; uwezo wa chini wote unakabidhiwa kwa driver, hakuna mstari mmoja wa usindikaji wa sharti la mfumo ndani ya crate, wala hutegemea TCP, UDP, DNS, faili au pakiti za uwiano.

Kibali kina dhibitiwa kwa uwanja: `connect`, `accept` na `accept_unbound` hukabidhi kibali kilichosajiliwa au kisichosasajiliwa, `close().await` inasubiri driver kumaliza kufunga na kurudisha hitilafu, destructor hupitia `sock_drop` kufunga kibali kwa usawa kwenye mstari ulioita bila kutegemeza utengano wa hifadhi yoyote. Nusu mbili zilizogawanywa zinashiriki kinga moja, muunganisho unafungwa tu wakati nusu ya mwisho inapotelemwa, hivyo hakuna haja ya hesabu ya atomiki au kufunga.

## Sifa kuu

- Kuunganisha njia na njia za kale: `UnixListener::bind` na `bind_with_backlog` huzichukulia njia kwa `UdsDriver::uds_bind` tu. Ikiwa njia za kale zinaweza kutolea inadhani na driver, pakiti hii haitoi kufuta faili bila maana, hivyo haiwahi kufunua socket inayosikiliza au faili isiyoungani.
- Mzunguko mbili wa kukubaliana: `accept_unbound` inarudisha kitu kisichosasajiliwa, mtu anayepiga anaweza kulihamisha kwenye kiini cha sasa au kuliweka kwa mkakati wa uwekezaji; `accept` inalihamisha kwenye kiini cha sasa; `serve` hushughulikia muungano kwa mfuatano huko; `serve_concurrent` inatengeneza kazi ya kiini cha sasa kwa kila muungano, msimulizi wa polepole haihimili mzunguko wa kukubaliana.
- Kutumia na ugaaji wa kugawanya: `split` inatoa `ReadHalf` na `WriteHalf` kama kumbukumbu, haitengeshi, haiongezi kiasi cha maudhui; `into_split` hutoa nusu mbili za ugaaji zinazoshikilia kinga shirikishi, kusoma na kuandika vinaweza kufanyika pamoja katika kazi mbili, vituo hufungwa akishikishwa nusu ya mwisho. `OwnedReadHalf::reunite` inaunganisha nusu mbili za mfululuo mmoja kurudi `UnixStream`, kushikilia mfululuo wa tofauti kinarudisha `ReuniteError` yenye nusu mbili.
- Uhamishaji wa vituo wa elekezi: driver ikifanya `UdsHandlePassDriver`, `send_with_handle` na `recv_with_handle` zinajitoa kielelezo cha asili kwa ujumbe mmoja kwa usahihi, zikitumika kutoa faili au socket iliyofunguliwa kwa mchakoto wa kompyuta ileile.

## Muundo wa moduli

- `src/lib.rs`: vito vya moduli na kutoa tena mizizi ya crate.
- `src/error.rs`: kundi la kutoka kwa `UdsError` la `Net`, `Io`, `Closed`, na kubadilishana na `std::io::Error`.
- `src/stream.rs`: `UnixStream`, muunganisho na kuchukua, kufunga, ushawishi wa kibali, na kufunga kibali kwa usawa wakati wa destructor.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` na mzunguko mbili wa kukubaliana.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, kinga ya ndani shirikishi na `ReuniteError`.
- `examples/uds_agent.rs`: maonyesho ya maswali na majibu ya SSH Agent yenye fram zenye urefu upya.

## Mifano ya kutumia

Mfano kamili unaobeba uliokuwa ndani ya `examples/uds_agent.rs`, unaendelea kwenye misingi ya kumbukumbu ya uamuzi, kila mfumo unaenda vilevile:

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

## Historia ya muundo

Mifumo ya ndani haina eneo la mtandao, ina njia moja tu. Baada ya kuinganisha eneo kuwa `Path`, mtu anayepiga hahitaji kujua aina ya kielelezo, mfululuo wa `sockaddr_un` au konstanti za mfumo; kuunganisha, kusikiliza, kukubaliana na kuunga zote zinajipanga kwenye `UdsDriver`, hivyo crate haina usindikaji wa sharti la mfumo.

Maana ya njia za kale yamewaachwa kwa driver, kwa sababu driver pekee ndiyo inayojua chini gani ya kushindwa kwa kuunganisha kwenye mfumo wake. macOS na Linux zinaweza kutumia muungano wa utafutaji kwanza kutofautisha hakuna anayemiliza na faili bado inatumika; kanuni za `AF_UNIX` za Windows ni tofauti; `hio_uds` ikitofautisha `remove_file`, inaweza kufuta njia inayosikiliza au faili isiyoungani.

Kufunga ni moja kwa moja. `close().await` ya wazi inasubiri driver kumaliza na kurudisha hitilafu; destructor hupitia `sock_drop` kufunga kibali kwa usawa kwenye mstari ulioita, isiyoegemea executor, njia zote mbili hazipotezi maelezo. Ugawanyaji hutokea tu kwenye kiini kimoja: nusu ya boroni ni marejeo mawili ya pamoja tu; nusu ya uwanja inatumia `Rc` kushiriki kinga moja, kibali kinafungwa kwa usawa wakati nusu ya mwisho inapotelemwa. Mwelekeo wa kusoma na kuandika ni huru kila mmoja, lakita tabaka la utayari kwa kila mwelekeo linahifadhi msubiri mmoja tu, kazi mbili hazishawiweza kusubiri mwelekeo mmoja wakati mmoja.
