[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio-യുടെ Unix ഡൊമെയ്ൻ സോക്കറ്റ് പാളി. [hio_trait](https://docs.rs/hio_trait)-ലെ `UdsDriver` പാത്ത് ഇന്റർഫേസിന് മുകളിൽ കണക്റ്റ് ചെയ്ത സ്റ്റ्रीം, ലിസ്റ്റനറും റീഡ്/വ്രൈറ്റ് അർദ്ധഭാഗങ്ങളും നൽകി, ലോക്കൽ IPC, SSH Agent തുടങ്ങിയ ഒരേ മെഷീനിലെ ആൽപാസ്കരണങ്ങളെ ഒരേ കോർ ഇവൻറ് ലൂപ്പിൽ ചേർക്കുന്നു.

ഇന്റർഫേസ് `Path` മാത്രം തിരിച്ചറിയുന്നു; ഡിസ്ക്രിപ്റ്റർ ടൈപ്പ്, ആഡ്രസ് ഘടന, പ്ലാറ്റ്ഫോം കോൺസ്റ്റന്റ് എന്നിവ പുറത്തേക്ക് അറിയില്ല. അടിസ്ഥാന ശേഷികൾ മുഴുവൻ ഡ്രൈവിന് ഏൽപ്പിക്കുന്നു; crate-ൽ പ്ലാറ്റ്ഫോം-അവലംബമായ കോംപൈലേഷൻ ഒരിലയുമില്ല, TCP, UDP, DNS, ഫയൽ അല്ലെങ്കിൽ സിങ്ക്റൊണസ് പാക്കേജുകൾക്കും ആശ്രയ്യതയില്ല.

ഹെന്റലുകൾ ഉടമസ്ഥതാപ്രകാരം നിയന്ത്രിക്കുന്നു: `connect`, `accept` എന്നിവയും `accept_unbound`-ഉം റെജിസ്റ്റർ ചെയ്തതോ അല്ലാത്തതോ ആയ ഹെന്റലുകൾ പകർന്നുതരുന്നു; `close().await` ഡ്രൈവർ അടയ്ക്കൽ പൂർത്തിയാക്കുന്നതുവരെ കാത്തിരിക്കുകയും പിശക് തിരിച്ചു നൽകുകയും ചെയ്യുന്നു; ഡ്രോപ്പ് സിങ്കിൽ `sock_drop` വഴി വിളിക്കുന്ന ത്രെഡിൽ പൂജ്യം ആലോകനത്തോടെ സിങ്ക്രണൈസ്ഡ് റിലീസ് ചെയ്യുന്നു. വിഭജിച്ച രണ്ട് അർദ്ധങ്ങൾ ഒരേ ഗാർഡ് പങ്കിടുന്നു; അവസാന അർദ്ധം ഡ്രോപ്പ് ചെയ്യുമ്പോൾ മാത്രം കണക്ഷൻ അടയ്ക്കുന്നതിനാൽ, അറ്റോമിക് കൗണ്ടർ അല്ലെങ്കിൽ ലോക്ക് ആവശ്യമില്ല।

## പ്രധാന സവിശേഷതകൾ

- പാത്ത് ബൈൻഡിങ്ങും പ്രായം ചെലിഞ്ഞ പാത്തുകളും: `UnixListener::bind` ഉം `bind_with_backlog` എന്നിവ പാത്ത് `UdsDriver::uds_bind`-ന് മാത്രം കൈമാറുന്നു. പഴയ എൻട്രി പുനരുപയോഗിക്കാൻ അനുവദിക്കണോ എന്ന് തീരുമാനിക്കുന്നത് ഡ്രൈവാണ്; ഈ പാക്ക് ഫയലുകൾ ബോധമില്ലാതെ മായ്ക്കുന്നില്ല, അതിനാൽ പ്രോഗ്രസ്സിൽ ഇരിക്കുന്ന സോക്കറ്റുകളെയോ ബന്ധമില്ലാത്ത ഫയലുകളെയോ ഓവർറൈറ്റ് ചെയ്യുന്നില്ല.
- രണ്ട് ഏക്കസൽ ലൂപ്പുകൾ: `accept_unbound` രജിസ്റ്റർ ചെയ്യാത്ത ഹാൻഡിളുകൾ നൽകുന്നു; വിളിക്കുന്നയാൾ നിലവിലെ കോറിൽ ഏറ്റെടുക്കാമോ അല്ലെങ്കിൽ ആദ്യം പ്ലേസ്‌മെൻറ് സ്ട്രാറ്റജിക്ക് കൈമാറമോ; `accept` നിലവിലെ കോറിൽ ഏറ്റെടുക്കുന്നു; `serve` ഓൺ-പ്ലേസ് സീരിയൽ പ്രോസസ്സു; `serve_concurrent` ഓരോ കണക്ഷനിലും ഒരു ലോക്കൽ കോർ ടാസ്ക് ഉണ്ടാക്കുന്നു, മന്ദ പ്രോസസ്സറുകൾ ഏക്കസൽ ലൂപ്പ് തടയുന്നില്ല.
- ബോറോയിംഗും സാമ്പിരത്വ വിഭജനവും: `split` `ReadHalf` ഉം `WriteHalf` എന്നിവ ലോണിൽ നൽകുന്നു — അലോക്കേഷനോ റെഫറൻസ് കൗണ്ടിംഗ് വർദ്ധനവും ഇല്ല. `into_split` രണ്ട് സ്വതന്ത്ര സാമ്പിരത്വ അർദ്ധഭാഗങ്ങൾ നൽകുന്നു, ഓരോന്നും പങ്കിട്ട ഗാർഡ് ധരിക്കുന്നു; റീഡും വ്രൈറ്റും രണ്ട് ടാസ്കുകളിൽ ഒരേസമയം നടത്താം; ഹാൻഡിൾ അവസാന അർദ്ധഭാഗം ഡിസ്‌ട്രോയ് ചെയ്യുമ്പോൾ അടയ്ക്കപ്പെടുന്നു. `OwnedReadHalf::reunite` ഒരേ സ്റ്റ्रीമിന്റെ രണ്ട് അർദ്ധഭാഗങ്ങൾ `UnixStream`-ലേക്ക് ചേർക്കുന്നു; ക്രോസ്-സ്റ്റ्रीം ജോഡികൾക്ക് രണ്ട് അർദ്ധഭാഗങ്ങളോടെ `ReuniteError` കിട്ടുന്നു.
- ഓപ്ഷണൽ ഹാൻഡിൾ പാസിംഗ്: ഡ്രൈവ് `UdsHandlePassDriver` നടപ്പാക്കുമ്പോൾ, `send_with_handle` ഉം `recv_with_handle` എന്നിവ ഒരു മെസേജിൽ അറ്റോമിക്ക്രമേണ നേറ്റീവ് ഡിസ്ക്രിപ്റ്ററുകൾ അയയ്ക്കാനും കൈക്കൊള്ളാനും ഉപയോഗിക്കുന്നു; ഇത് ഒരേ മെഷീനിൽ തന്നെ പ്രോഗ്രസ്സുകൾക്ക് തുറന്ന ഫയലുകളോ സോക്കറ്റുകളോ കൈമാറാൻ സഹായിക്കുന്നു.

## മോഡ്യൂൾ ഘടന

- `src/lib.rs`: മോഡ്യൂൾ പ്രഖ്യാപനങ്ങളും crate മൂലം പുനർനിയോഗിംഗുകളും.
- `src/error.rs`: `UdsError`-ന്റെ പരാജയം ശാഖകൾ — `Net`, `Io`, `Closed` — അങ്ങനെ `std::io::Error`-ലേക്ക് മാറ്റൽ.
- `src/stream.rs`: `UnixStream`, കണക്ഷനും ടേകോവറും, അടയ്ക്കൽ, ഹെന്റൽ പകർന്നുതരൽ, ഡ്രോപ്പ് സമയത്ത് ഹെന്റൽ സിങ്ക്രണൈസ്ഡ് റിലീസ്।
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` ഉം രണ്ട് ഏക്കസൽ ലൂപ്പുകളും.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, അന്തർഗത പങ്കിട്ട ഗാർഡും `ReuniteError`.
- `examples/uds_agent.rs`: നീളം-പരിധി ഫ്രെയിമുകളുടെ സിമുലേറ്റഡ് SSH Agent അന്വേഷണ-ഉത്തരം ഡെമോ.

## ഉപയോഗ ഉദാഹരണം

താഴെ പറയുന്ന പൂർണ്ണമായ പ്രവർത്തനക്ഷമമായ ഉദാഹരണം `examples/uds_agent.rs`-ന് അനുയോജ്യമാണ്; നിർണ്ണായക ഓർമ്മ-അടിസ്ഥാന ഡ്രൈവിൽ പ്രവർത്തിക്കുന്നു, എല്ലാ പ്ലാറ്റ്ഫോമുകളിലും സമാന പ്രകടനം:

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

## രൂപകൽപ്പന പശ്ചാത്തലം

ലോക്കൽ സ്റ്റ्रीമുകൾക്ക് നെറ്റ്വർക്ക് ആഡ്രസ് ഇല്ല, ഒരു പാത്ത് മാത്രമേ ഉള്ളൂ. ആഡ്രസ് `Path`-മായി ഏകീകരിച്ച ശേഷം, വിളിക്കുന്നയാളിന് ഡിസ്ക്രിപ്റ്റർ ടൈപ്പ്, `sockaddr_un`-ന്റെ എൻകോഡിംഗ്, പ്ലാറ്റ്ഫോം കോൺസ്റ്റന്റ് എന്നിവ അറിയാൻ വേണ്ടിവരില്ല; ബൈൻഡ്, ലിസൺ, ഏക്കസൽ, കണക്ഷൻ എന്നിവ മുഴുവൻ `UdsDriver`-ലേക്ക് മാറുന്നു; അതിനാൽ crate-ൽ പ്ലാറ്റ്ഫോം-അവലംബമായ കോംപൈലേഷൻ ഇല്ല.

പ്രായം ചെലിഞ്ഞ പാത്ത് സെമന്തിക്സ് ഡ്രൈവിന് കൈമാറുന്നത്, പ്ലാറ്റ്ഫോമിന്റെ ബൈൻഡിംഗ് പരാജയ കാരണങ്ങൾ ഡ്രൈവിന് മാത്രം അറിയാമെങ്കിലൂടെ. macOS ഉം Linux-ഉം ഒരു പ്രോബ് കണക്ഷൻ ഉപയോഗിച്ച് "ആരും ശ്രദ്ധിക്കുന്നില്ല" ഉം "ഫയൽ ഇപ്പോഴും ഉപയോഗത്തിലാണ്" എന്നവ വേർതിരിക്കാൻ കഴിയും; Windows-ലെ `AF_UNIX` നിയമങ്ങളൊരു വ്യത്യസ്തം. `hio_uds` സ്വയം `remove_file` ചെയ്താൽ, പ്രോഗ്രസ്സിൽ ഇരിക്കുന്ന പാത്ത് അല്ലെങ്കിൽ ബന്ധമില്ലാത്ത ഫയൽ നഷ്ടപ്പെടാം.

അടയ്ക്കൽ രേഖീയമാണ്。എക്സ്പ്ലിസിറ്റ് `close().await` ഡ്രൈവർ പൂർത്തിയാക്കുന്നതുവരെ കാത്തിരിക്കുകയും പിശക് തിരിച്ചു നൽകുകയും ചെയ്യുന്നു; ഡ്രോപ്പ് സിങ്കിൽ `sock_drop` വഴി വിളിക്കുന്ന ത്രെഡിൽ പൂജ്യം ആലോകനത്തോടെ സിങ്ക്രണൈസ്ഡ് റിലീസ് ചെയ്യുന്നു, എക്സിക്യൂട്ടറിന് ആശ്രിതമല്ല, രണ്ട് പാതകളും ഡിസ്ക്രിപ്റ്റർ ലീക്ക് ചെയ്യില്ല。വിഭജനം സിംഗിൾ-കോറിലേക്കാണ്: ബോറോ അർദ്ധം രണ്ട് പങ്കിട്ട റഫറൻസുകൾ മാത്രമാണ്; ഓണർഷിപ്പ് അർദ്ധം `Rc` ഉപയോഗിച്ച് ഒരു ഗാർഡ് പങ്കിടുന്നു, അവസാന അർദ്ധം ഡ്രോപ്പ് ചെയ്യുമ്പോൾ സിങ്ക്രണൈസ്ഡ് റിലീസ്。റെഡ്, വൈറ്റ് ദിശകൾ വ്യത്യസ്തമാണ്, പക്ഷേ റെഡി റേണിൽ ഓരോ ദിശയിലും ഒരു വെയ്റ്റർ മാത്രം അടിക്കുന്നു; രണ്ട് ടാസ്കുകൾ ഒരേ ദിശയിൽ ഒരേ സമയം കാത്തിരിക്കാൻ സാധിക്കില്ല।
