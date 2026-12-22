[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Sgìre sochaid-lìn raoin Unix aig hio. Air aghaidh eadar-aghaidh slighe `UdsDriver` ann an [hio_trait](https://docs.rs/hio_trait), bheir e sruthan ceangailte, nasgnoirean is leth-sruthan leugh/sgrìobh, a' toirt IPC ionadail, SSH Agent is eile a-steach do chuid aon chridhe anns a' chuairt-thachartasan.

Chan aithnic an t-eadar-aghaidh ach `Path`, chan eil seòrsa mìneachair, structar seòil no cunbhalachd foirmle air an leasachadh; tha gach cumadh fo bhonn air a chur an urra ris an drìobaire, chan eil loidhne aon-ghleidh compileadh cumhach foirmle sa chrate, agus chan eil e an urra ri TCP, UDP, DNS, faillean no pacaichean cionnach.

Tha làimhsichean air an stiùradh a rèir seilbheachd: bidh `connect`, `accept` is `accept_unbound` a' foighinn làimhsichean clàraichte no chan eil fhathast air am clàradh; bidh `close().await` a' feitheamh gus am crìochnaich an draibhear an dùnadh is a' tilleadh mearachd; is bidh an dì-chnàmhdaiche a' sgaoileadh gu co-shiubail gun sgaoileadh air an t-snàithne a chuir tro `sock_drop`. Tha an dà leth-phàirt a chaidh a sgàradh a' co-roinn aon dìonadair, is chan eil a' cheangal air a dhùnadh ach nuair a thèid an t-ìomhaig dheireannach a dhì-chnàmhdaiche, mar sin chan eil cunntadair atomic no cùis a dhìth.

## Prìomh shonrachasan

- Ceangal slighe is slighean seann: chan eil `UnixListener::bind` is `bind_with_backlog` a' toirt ach an t-slighe dha `UdsDriver::uds_bind`. Is e an drìobaire a cho-dhùn a bheil ionadan seann a' gabhail a' glanadh; chan eil am pacadh seo a' toirt air falbh faillean gun mhaol, mar sin cha chur e thar sochaid a' nasg no faile neo-cheangailte.
- Dà leabhar nasg: tha `accept_unbound` a' tilleadh làmh neo-chlàraichte, faodaidh an t-ùghdar gabhail air an cridhe-làithreach, no a thoirt don phoileasag suidheachadh an toiseach; tha `accept` a' gabhail air an cridhe-làithreach; tha `serve` a' làimhseachadh ceangal sreathach anns an àite; tha `serve_concurrent` a' cruthachadh tasg cridhe-làithreach airson gach ceangal, cha thòisich làimhseadairean slaodach an leabhar nasg.
- Èasbhaid is roinneadh seilbhe: tha `split` a' èasbhadh `ReadHalf` is `WriteHalf`, gun tasg, gun àireamh-ath-bhriseadh; tha `into_split` a' toirt dhà leth-roinn seilbhe, gach aon a' cumail dìonadair co-roinnte, faodaidh leugh is sgrìobh a' dol aig an aon àm ann an dà thasg, tha an làmh air a dhùnadh nuair a tha an leth mu dheireadh air a sgaoileadh. Tha `OwnedReadHalf::reunite` a' toirt air ais dhà leth den aon shruth chun `UnixStream`, tha càr eadar-sruthan a' tilleadh `ReuniteError` le dà leth.
- Seachn làimh roghainneil: nuair a tha an drìobaire a' cur an gnìomh `UdsHandlePassDriver`, tha `send_with_handle` is `recv_with_handle` a' cur is a' gabhail mìneachairean d'àith gu atomach ann an aon teachdair, airson faile fosgailte no sochaid a thoirt do phròiseasan a' choimpiutair aon.

## Structar moduilean

- `src/lib.rs`: dearbhaidhean moduilean is ath-eadar-mhàil freumh a' chrate.
- `src/error.rs`: càrnan theargaidh `UdsError` — `Net`, `Io`, `Closed` — is tionndadh gu `std::io::Error`.
- `src/stream.rs`: `UnixStream`, ceangal is gabhail thairis, dùnadh, seachad làimhsichean, is sgaoileadh làimhsichean gu co-shiubail nuair a thèid an dì-chnàmhdaiche.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` is an dà leabhar nasg.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, dìonadair co-roinnte a-staigh is `ReuniteError`.
- `examples/uds_agent.rs`: taisbeanadh mock iarrtas/freagairt SSH Agent le frèam ro-chuid.

## Eisimpleirichean cleachdaidh

Is e an eisimpleir slàn a-ruidh gu h-ìosal a tha a' freagairt air `examples/uds_agent.rs`, a' ruith air cùl-taic cuimhne cinnteach, le eagar aon-fhiosrachd air gach foirmle:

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

## Cùl-raon dealbhaidh

Chan eil seòl-lìn aig sruthan ionadail, ach aon shlighe a-mhàin. Aig a' chuid a' seòil a' cur gu `Path` a-mhàin, chan fheum an t-ùghdar a bhith eòlach air seòrsa mìneachair, codachadh `sockaddr_un` no cunbhalachd foirmle; tha ceangal, nasg, gabhail is ceangal uile air `UdsDriver`, mar sin chan eil compileadh cumhach foirmle sa chrate.

Tha ciall slighean seann air a chur an urra ris an drìobaire, oir is e an drìobaire a-mhàin a tha eòlach air adhbharan theargaidh ceangal air an fhòirle. Faodaidh macOS is Linux ceangal-deuchainn a chleachdadh an toiseach gus "gun neach a' nasg" is "faile fhathast air a chleachdadh" a sgaradh; tha riaghailtean `AF_UNIX` Windows eadar-dhealaichte; nam biodh `hio_uds` a' dèanamh `remove_file` fhèin, dh'fhaodadh e an t-slighe a' nasg no faile neo-cheangailte a thoirt air falbh.

Tha an dùnadh sreathach. Bidh `close().await` so-leòir a' feitheamh gus am crìochnaich an draibhear is a' tilleadh mearachd; bidh an dì-chnàmhdaiche a' sgaoileadh làimhsichean gu co-shiubail gun sgaoileadh air an t-snàithne a chuir tro `sock_drop`, gun bhith an urra ris an seachadaire, is chan eil an dà shlighe a leac tuairgsearan. Chan eil an sgaradh a' tachairt ach a-staigh niùcl aon: is e dì dhà iomradh co-roinnte a th' ann na leth-pàirtean fiach; bidh na leth-pàirtean seilbheach a' co-roinn aon dìonadair tro `Rc`, is bidh an t-ìomhaig dheireannach a' sgaoileadh gu co-shiubail nuair a thèid a dhì-chnàmhdaiche. Tha na taobhan leughaidh is sgrìobhaidh neo-eisimeach bho chèile, ach chan eil an sreath deiseil a' cumail ach aon neach-fheitheamh gach taobh, is chan urrainn do dhà thasg feitheamh air an aon taobh aig an aon àm.
