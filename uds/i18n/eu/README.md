[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio-ren Unix domeinuko socket-geruaa. [hio_trait](https://docs.rs/hio_trait)-ren `UdsDriver` bide-interfazearen gainean konektatutako flotak, entzuleak eta irakurketa/idatzi-erdizak ematen ditu; IPC lokalak, SSH Agentea eta bestelako makina bereko komunikazioak nukleo bakarreko gertaera-ziklorantz biltzen ditu.

Interfazeak `Path` bakarrik ezagutzen du; deskribatzaile-motak, helbide-egiturak edo platforma-konstanteak ez ditu agerian uzten; oinarriko gaietasun guztiak gidariari delegateatzen zaizkio, crate-ean ez dago lerro bat ere plataforma-kontzidente-kompilaziorako, eta ez du TCP, UDP, DNS, fitxategi edo sinkronizazio-paketeen menpe.

Maneak jabetaspean kudeatzen dira: `connect`, `accept` eta `accept_unbound` erregistratuak edo oraindik erregistratu gabeko maneak ematen dituzte; `close().await` gidatzaileak itxiera osatu arte itxaroten da eta errorea itzultzen du; deskonposizioak, berriz, `sock_drop` bidez deitu-leruan zero-espedifikazioarekin sinikoki askatzen du. Banatutako bi erdiek zaindaria partekatzen dute, azken erdia deskonposatzean konektioa itxiten da, beraz ez da zenbaketa atomikorik edo blokeorik behar.

## Bere ezaugarri nagusiak

- Bide-lotura eta bide zaharrei: `UnixListener::bind` eta `bind_with_backlog` bide bakarrik `UdsDriver::uds_bind`-ri ematen diote. Zahar sartuak berreskuratu daitekeen gidariak erabakitzen du; pakete honek ez du inoiz fitxategiak behar-beharrik ezabatzen, beraz ez du entzuten ari den socketik edo fitxategi ez-hartu bat gainidatzen.
- Onartu-ziklo biak: `accept_unbound` oraindik erregistratu gabeko kudeaketa-erak ematen du; deitzaileak nukleo unean jaso ditzake, edo lehenik kokapen-estrategiari eman; `accept` nukleo unean jartzen da; `serve` konektzioak tokian seriez prozesatzen ditu; `serve_concurrent` konexio bakoitzarentzat nukleo-uneko lan bat sortzen du; prozesatze slowly-ak ez du onartu-zikloa atzeratzen.
- Mailekua eta jabetza banaketa: `split` `ReadHalf` eta `WriteHalf` mailekatzen ditu, ez du banaketarik ezta referentzia-zenbaketa bat ere gehitzen; `into_split` bi erdize jabetza-dun ematen ditu zaindari partekatukoa duena, irakurketa eta idatzi bi lanetan aldi berean egin daitezke, eta kudeaketa-erak azken erdizea suntsitzean itxten dira. `OwnedReadHalf::reunite` bere baten bi erdizak `UnixStream`-era elkartzen ditu; beste baten baten artean emandako akatsak bi erdizak dituen `ReuniteError`-a bueltatzen du.
- Aukera kudeaketa-erak pasatzea: Gidariak `UdsHandlePassDriver` inplementatzen duenean, `send_with_handle` eta `recv_with_handle` mezu batean deskribatzaile natiboak atomoik bidetzen eta jaso egiten dituzte, fitxategi irekiak edo socketak makina bereko prozesuei emateko erabiltzen direnak.

## Moduluen egitura

- `src/lib.rs`: moduluen deklarazioak eta crate erro-berrikusketa-erak.
- `src/error.rs`: `UdsError`-ren akats-sakabanak: `Net`, `Io`, `Closed`, eta `std::io::Error`-ra bihurketa.
- `src/stream.rs`: `UnixStream`, konektioa eta hartzera, itxera, maneen pasapena, eta deskonposatzean maneak sinikoki askatzea.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` eta onartu-ziklo biak.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, barneko zaindari partekatua eta `ReuniteError`.
- `examples/uds_agent.rs`: luzera-aurratua koadroen bidezko SSH Agentearen eskaera-erantzun simulazio-adibidea.

## Erabilera adibidea

Behean dagoen oso exekutu daitekeen adibide honek `examples/uds_agent.rs`-i dagokio, atzealde memoriko deterministiko batean exekutatzen da, eta platforma guztietan portaera bera du:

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

## Diseinu-oinarrizko

Flota lokalak ez du sarbide-sarrera, bide bakarrik. Helbide guztiak `Path`-era batzen direnean, deitzaileak ez du deskribatzaile-motak, `sockaddr_un` kodifikazioa edo platforma-konstanteak ezagutu behar; lotura, entzutea, onartzea eta konexioa `UdsDriver`-n sartzen dira, eta beraz crate-ean ez dago platforma-kontzidente-kompilaziorik.

Bide zaharrei semantika gidariari uzten zaio, plataforma honetako lotura-hitz egitea zera dakidan gidariaren baizak ez delako. macOS eta Linux lehenik probak konexio batekin «dena entzuten» eta «fitxategia oraindik erabileran» bereiz ditzakete; Windows-eko `AF_UNIX` arauak ez dira berdinak; `hio_uds`-k bere buruaren `remove_file` deituko balu, entzuten ari den bidea edo fitxategi ez-hartuak ezabatzea balitzke.

Itxera lineala da. Esplizitzako `close().await` gidatzailea osatu arte itxaroten da eta errorea itzultzen du; deskonposizioak `sock_drop` bidez deitu-leruan zero-espedifikazioarekin sinikoki askatzen du maneak, ez da exekutorearen menpe, eta bi bideek ez dute deskribatzaileak galdu. Banaketa nukleo bakarrean gertatzen da: mailegututako erdia bi erreferentzia partekatuak dira soilik; jabetaspe-erdia `Rc` bidez zaindaria partekatzen du, eta azken erdia deskonposatzean sinikoki askatzen da. Irakurketaren eta idazketaren norabeek banaka; baina prestutasun-mailak norabeka bakoitzean itxararile bat soilik gordetzen du, eta bi lanek ezin dute unean berean norabide berean itxaroten.
