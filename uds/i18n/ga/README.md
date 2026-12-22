[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Sraith cosán réigiúin Unix do hio. Ar an eangáil cosáin `UdsDriver` i [hio_trait](https://docs.rs/hio_trait), soláthraíonn sé sruthanna ceangailte, éisteoirí agus leathcheannacha léim/scríobh, ag bailiú cumarsáide ar an máilín céanna (IPC áitiúil, gníomhaí SSH, srl.) isteach i lúb imeachta aon-chroí.

Aithníonn an eangáil `Path` amháin; ní nochtann sí cáineas dearcaire, struchtú seolta, ná tairisigh ardáin. Déanann an gníomháraí gach cumas iomlán; níl aon líne chomhdhéanta ardfhinse sa chrate, agus ní bhraitheann sé ar TCP, UDP, DNS, comhaid, ná pacáiste in aice.

Taiscítear láimhseoirí de réir mhaoiniúil: tugann `connect`, `accept` agus `accept_unbound` láimhseoirí cláraithe nó gan clárú fós amach, fanann `close().await` leis an gcuiditheoir an dúnta a chríochnú agus earráid a fhilleadh, agus scaoileann an díghníomhaireachta an láimhseoir go huathoibríneach ar an snáithe glaocháin le glanailt nialasach trína `sock_drop`. Coinníonn na leathanna a roinntear an cosntóir céanna, agus ní dhúnann an leath deireanach an nasc ach nuair a dhíscaoileann sé, mar sin ní gá comhaireamh adamach ná glas.

## Príomhghnéithe

- Ceangal cosáin agus cosáin stálacha: ní thugann `UnixListener::bind` ná `bind_with_backlog` ach an cosán chuig `UdsDriver::uds_bind`. Is é an gníomháraí a chinneann an féidir le huirlis stálacha a athghabháil; ní dhíláigh an chrate seo comhaid cionn féin riamh, mar sin ní scriobhfaidh sí thar chosán a bhfuil sé ag éisteacht nó thar chomhaid ar leith.
- Dá lúb ghlac: thugann `accept_unbound` lámh atá gan chlárú fós; is féidir leis an ghlaoighéiriú sí a ghlacadh ar an gcroí atá ann, nó í a thabhairt ar dtús do chuingeacht chur chun cinn. Glacann `accept` sí ar an gcroí atá ann; déanann `serve` gach ceangal in áit go seicheamhach; déanann `serve_concurrent` tasc do gach ceangal ar an gcroí atá ann, agus ní choinneoidh láimhseálaí mall an lúb ghlac.
- Éalú agus roinnt úinéireachta: éalaíonn `split` `ReadHalf` agus `WriteHalf`, gan aon chomhcheangal, gan comhaireamh tagairte. Thugann `into_split` dhá leathcheann úinéireachta, gach ceann acu le cosanta roinnte; is féidir léamh agus scríobh a bheith ag rith in aithris ar dhá thasg, agus dúnann an lámh nuair a dhíoltar an leathcheann deireanach. Athchodlaíonn `OwnedReadHalf::reunite` an dá leathcheann den sruth céanna ar `UnixStream`; tagann páiríniú tras-shruth ar `ReuniteError` le dhá leathcheann.
- Lámhchur roghnóil: nuair a chomhlíonann an gníomháraí `UdsHandlePassDriver`, gnothaíonn `send_with_handle` agus `recv_with_handle` dearcairí dúchacha go haonfhoirmitheach i niaideach amháin, chun comhaid oscailte nó cosáin a thabhairt do phróisis ar an máilín céanna.

## Struchtúr modúil

- `src/lib.rs`: declaraíon mhdúl agus ath-eisriú ó fhreomh an chráite.
- `src/error.rs`: eangaile teip `UdsError` (`Net`, `Io`, `Closed`) agus a aistrithe go `std::io::Error`.
- `src/stream.rs`: `UnixStream`, ceangal agus ghabháil, dúnta, aistríocht láimhseora, agus scaoileadh uathoibríneach an láimhseora ag an díghníomhaireachta.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` agus dá lúb ghlac.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, cosanta inmheánach roinnte agus `ReuniteError`.
- `examples/uds_agent.rs`: sampla iarratais/freagartha gníomhaí SSH dhúchasach le frámaí le réamhréidhmhéada.

## Samplaí úsáide

Is é an sampla iomlán rithiúil thíos atá comhghaolmhar le `examples/uds_agent.rs`, ar chúlra cuimhne dhéineamhach, ar mhúnlaí ar gach ardán:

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

## Cúlra dearaithe

Níl seoladh aigear ag sruthanna áitiúla, ach cosán amháin. Nuair a aonítear an seoladh mar `Path`, ní gá don ghlaoighéiriú eolas faoi cháineas dearcaire, codáil `sockaddr_un`, ná tairisigh ardáin; an ceangal, an t-éisteacht, an t-glac agus an nascadh — tá gach ceann acu ar `UdsDriver`, agus mar sin níl aon chomhdhéanta ardfhinse sa chrate.

Is é an gníomháraí a chinníonn séimintic na gcossna stálacha, toisc gur é amháin a bhíonn eolas aige ar chúiseanna teip ceangail ar an gclár seo. Is féidir le macOS agus Linux aon ghnóthú nascanna deimhneach a úsáid chun "níl aon duine ag éisteacht" a dhéanamh ó "fós an comhad in úsáid"; tá rialacha `AF_UNIX` Windows éagsúil. Má dhéanann `hio_uds` `remove_file` féin, d'fhéadfadh sé cosán a bhfuil sé ag éisteacht nó comhaid ar leith a dhíláigh.

Is díneach an dúnta. Fanann `close().await` leideach leis an gcuiditheoir a chríochnú agus earráid a fhilleadh; scaoileann an díghníomhaireachta an láimhseoir go huathoibríneach ar an snáithe glaocháin le glanailt nialasach trína `sock_drop`, gan brath ar rithitheoir, agus ní scaoileann comharthóir ar bith sna dhá bhealach. Ní tarlaíonn an roinnt ach laistigh d'aon chinniúin amháin: is réferaisí comhroinnte éigin is ea na leathanna fiortharbhaithe; úsáideann na leathanna maoiniúla `Rc` chun cosntóir amháin a roinnt, agus scaoiltear go huathoibríneach nuair a dhíscaoileann an leath deireanach. Tá uatháil ar na treoracha léimh agus scríbhne, ach ní choinníonn an sraith réidh ach fanaitheoir amháin in aghaidh an treo, agus ní féidir le dhá thasc fanacht ar an treo céanna ag an am céanna.
