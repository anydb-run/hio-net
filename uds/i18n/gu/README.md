[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio નું Unix ડોમેન સોકેટ સ્તર. તે [hio_trait](https://docs.rs/hio_trait) ના `UdsDriver` પાથ ઇન્ટરફેસ પર જોડાયેલ યાત્રાઓ, લિસ્ટનર અને વાંચન-લેખન અર્ધો પૂરા પાડે છે, જે સ્થાનિક IPC, SSH Agent જેવી એક જ મશીનમાં થતી સંચારને એકલા કોર ઇવેન્ટ લૂપમાં ભેગી કરે છે.

ઇન્ટરફેસ માત્ર `Path` ઓળખે છે; ડિસ્ક્રિપ્ટર પ્રકાર, પાથ રચના કે પ્લેટફોર્મ કોન્સ્ટન્ટ્સ બહાર નાખતું નથી. નીચલા સ્તરની ક્ષમતાઓ સંપૂર્ણપણે ડ્રાઇવરને સોંપવામાં આવે છે; crate ની અંદર એક પણ પંક્તિ પ્લેટફોર્મ કન્ડિશનલ કમ્પાઇલેશન નથી, અને TCP, UDP, DNS, ફાઈલ કે સિન્ક્રોનસ પેક પર કોઈ આધાર નથી.

હેન્ડલ્સ મલિકી મુજબ સંભાળવામાં આવે છે: `connect`, `accept` અને `accept_unbound` નોંધાયેલ અથવા અનુદાયિત હેન્ડલ હાંધી દે છે, `close().await` ડ્રાઇવર દ્વારા બંધ પૂર્ણ થાય ત્યાં સુધી રાહ જોય છે અને ત્રુટી પરત કરે છે, અને વિનાશક `sock_drop` માધ્યે કૉલ કરનાર થ્રેડ પર શૂન્ય આલોકન સાથે સંક્રમીત રીતે હેન્ડલ મુક્ત કરે છે. વિભાજિત થયેલા બે અડધા ભાગો એ જ ગાર્ડ શેર કરે છે; છેલ્લો અડધો ભાગ વિનાશ પામે ત્યારે જ કનેક્શન બંધ થાય છે, તેથી એટૉમિક કાઉન્ટર કે લૉકની જરૂર નથી.

## મુખ્ય લક્ષણો

- પાથ બાઇન્ડિંગ અને સ્ટેલ પાથ: `UnixListener::bind` અને `bind_with_backlog` માત્ર પાથ `UdsDriver::uds_bind` ને સોંપે છે. સ્ટેલ એન્ટ્રી રિકવરીબલ છે કે નહીં તેનું નક્કી કરવું ડ્રાઇવરનું કામ છે; આ package ફાઈલની ગાફિલે ડિલીટ કરતી નથી, તેથી ચાલતા હોય એવું સોકેટ કે અસંબંધિત ફાઈલ ઓવરરાઇટ થતી નથી.
- બે પ્રકારની accept લૂપ: `accept_unbound` અનનોંધાયેલ હેન્ડલ પરત કરે છે; કોલિંગ પાર્ટી તેને વર્ટિંગ કોરમાં હિંસા કરી શકે છે અથવા પહેલા પ્લેસમેન્ટ પોલિસીને સોંપી શકે છે. `accept` વર્ટિંગ કોરમાં હિંસા કરે છે. `serve` જગ્યાએ સીરીયલર ફેશનમાં કનેક્શન પ્રોસેસ કરે છે. `serve_concurrent` દરેક કનેક્શન માટે એક વર્ટિંગ કોર ટાસ્ક ઉત્પન્ન કરે છે, તેથી ધીમું પ્રોસેસર accept લૂપને રોકતું નથી.
- લોન અને માલિકી સ્પ્લિટ: `split` `ReadHalf` અને `WriteHalf` લોન આપે છે, કોઈ એલોકેશન કે રેફરન્સ કાઉન્ટ વધારતું નથી; `into_split` બે માલિકી અર્ધો આપે છે જેમ દરેકમાં શેર્ડ ગાર્ડ હોય છે, વાંચન અને લેખન બે ટાસ્કમાં એકસાથે ચાલી શકે છે, હેન્ડલ છેલ્લો અર્ધ ડિસ્ટ્રોય થાય ત્યારે close થાય છે. `OwnedReadHalf::reunite` એક જ સ્ટ્રિમના બંને અર્ધોને `UnixStream` માં પાછો જોડે છે, વીયોગમત સ્ટ્રિમ્સની જોડી માટે બંને અર્ધો સાથે `ReuniteError` પરત કરે છે.
- વૈકલપિક હેન્ડલ પાસિંગ: ડ્રાઇવર `UdsHandlePassDriver` અમલ કરે ત્યારે, `send_with_handle` અને `recv_with_handle` એક જ મેસેજમાં એટોમિકલી નેટિવ ડિસ્ક્રિપ્ટર મોકલે અને સ્વીકારે છે, જે ઓપન થયેલ ફાઈલ કે સોકેટ એ જ મશીન પરના પ્રોસને આપવા માટે વાપરવામાં આવે છે.

## મોડ્યુલ માળખું

- `src/lib.rs`: મોડ્યુલ ઘોષણા અને crate રુટ રી-એક્સપોર્ટ.
- `src/error.rs`: `UdsError` ના ફેલ્યુર બ્રાંચ `Net`, `Io`, `Closed`, તેમજ `std::io::Error` માં કન્વર્ઝન.
- `src/stream.rs`: `UnixStream`, કનેક્શન અને સંકલન, બંધ કરવું, હેન્ડલ પસાર કરવું, અને વિનાશ સમયે હેન્ડલનું સંક્રમીત મુક્ત કરવું.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` અને બે પ્રકારની accept લૂપ.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, આંતરિક શેર્ડ ગાર્ડ અને `ReuniteError`.
- `examples/uds_agent.rs`: લંબાઈ-પ્રિફિક્સ ફ્રેમ ધરાવતું મુખ્યાંતર SSH Agent રિક્વેસ્ટ-રિસ્પોન્સ ડેમો.

## વપરાશ ઉદાહરણ

નીચેનું સંપૂર્ણ ચાલતું ઉદાહરણ `examples/uds_agent.rs` ની ઓળખ ધરાવે છે, ડિટર્મિનિસ્ટિક મેમરી બેકએન્ડ પર ચાલે છે, બધા પ્લેટફોર્મ પર એકસમાન વર્તન દેખાય છે:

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

## ડિઝાઇન પૃષ્ઠભૂમિ

લોકલ સ્ટ્રિમ પાસે નેટવર્ક એડ્રેસ નથી, માત્ર એક જ પાથ છે. એડ્રેસને `Path` માં એકરૂપ બનાવ્યા પછી, કોલિંગ પાર્ટીએ ડિસ્ક્રિપ્ટર પ્રકાર, `sockaddr_un` નું ઇન્કોડિંગ કે પ્લેટફોર્મ કોન્સ્ટન્ટ્સ જાણવાની જરૂર નથી; બાઇન્ડ, લિસ્ટન, accept અને કનેક્શન બધું `UdsDriver` પર થાય છે, તેથી crate ની અંદર પ્લેટફોર્મ કન્ડિશનલ કમ્પાઇલેશન નથી.

સ્ટેલ પાથના અર્થને ડ્રાઇવરને છોડવાનું કારણ એ છે કે માત્ર ડ્રાઇવર જ પ્લેટફોર્મના બાઇન્ડ ફેલ્યુર કારણો જાણે છે. macOS અને Linux પર પહેલા એક પ્રોબ કનેક્શન દ્વારા "કોઈ સાંભળતું નથી" અને "ફાઈલ હજી વપરાઈ રહી છે" વચ્ચે તફાવત કાઢી શકાય છે, Windows ના `AF_UNIX` નિયમો અલગ છે; `hio_uds` પોતે `remove_file` કરે તો ચાલતા હોય એવો પાથ કે અસંબંધિત ફાઈલ ડિલીટ થઈ શકે.

બંધ કરવું રેખીય છે. સ્પષ્ટ `close().await` ડ્રાઇવર પૂર્ણ થાય ત્યાં સુધી રાહ જોય છે અને ત્રુટી પરત કરે છે; વિનાશક `sock_drop` માધ્યે કૉલ કરનાર થ્રેડ પર શૂન્ય આલોકન સાથે સંક્રમીત રીતે હેન્ડલ મુક્ત કરે છે, એક્ઝેક્યુટર પર આધારિત નથી, અને બંને માર્ગો દ્વારા દેસ્ક્રિપ્ટર લીક થતું નથી. વિભાજન ફક્ત એક જ કોરમાં થાય છે: ઉધાર અડધો ભાગ માત્ર બે શેર થયેલ ડ્રેફરન્સ છે; મલિકી અડધો ભાગ `Rc` દ્વારા એક ગાર્ડ શેર કરે છે, અને છેલ્લો અડધો ભાગ વિનાશ પામે ત્યારે સંક્રમીત રીતે મુક્ત થાય છે. વાંચન અને લેખન દિશાઓ વચ્ચે સ્વતંત્ર છે, પરંતુ રેડિનેસ સ્તરે દરેક દિશામાં ફક્ત એક જ રાહ જોતા ટાસ્ક રહે છે, તેથી બે ટાસ્ક એક જ દિશામાં એકસાથે રાહ ન જોઈ શકે.
