[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio-ren TCP gerua. [hio_net](https://docs.rs/hio_net)-ren socket oinarriaren gainean socket eraikitzaile lineala, entzulea, konektatutako fluxua eta zatitako erdiak ematen ditu, lotura, konektazioa, jasotzea eta bidaltzea nukleo bakarreko gertaera-ibilgailuan bilduz.

Interfazeak jabetzaren arabera diseinatuak daude: konfigurazio-metodoek eraikitzailea kontsumitu eta itzultzen dute, `bind`, `listen`, `connect` eskuila balioz pasatzen dute, zatitako erdi biak deskriptore bera partekatzen dute eta azken erdia suntsitzen denean konektatua ixten da. Beraz, socket bera ez da bi aldiz erregistratuko, eta erdien artean ez da zenbaketa atomikoa edo harrapatzaile beharrezkoa.

Bi bide daude itxerarako: adierazgarriko `close().await` gidariak amaitu arte itxaroten du eta itxerako akatsa itzultzen du; deskonposaketa, berriz, `sock_drop` bidez hile nagusian zeru-esleketarekin sinkronikoki askatzen du eskuraga, ez du gertaeren zikloa blokeatzen.

## Ezaugarri nagusiak

- Zulo-jarra berrerasoko lotura: `TcpSock`-k `set_reuse_addr` eta `set_reuse_port` bidez berrerasoko aukerak ezartzen ditu, `bind`-ek lokalko helbidea zabaldu eta lotzen du, `connect`-ek jada lotutako eskuragan zuzenean konektatzen du, eta lokalko portua konektatu aurretik eta ondoren aldatu gabe mantentzen da. Lotu gabe dagoenean, `connect`-k hautagai helbide bakoitzean eskuraga berria zabaldu eta huts egiten duenak lehenbizi sinkronikoki askatzen du, gero hurrengoa probatzen du; `connect_with`-k lehenengo karga elkarkeetarekin kanpora dezitzen du eta hutsaren bide guztietan buferra itzultzen du.
- Bikoitz moduko entzulea: `TcpListener::bind_reused` helbide eta porta berriz erabiltzea aktibatzen ditu aldi berean, nukleo anitzek helbide berean lotu dezakete, nukleoa konektatze berriak kide bakoitzaren ilarara banatzen ditu; `TcpListener::bind` helbidea berriz erabiltzea soilik aktibatzen du, berrabiaraztako zerbitzarien porta jatorria zuzenean berreskura dezaten. `accept_unbound`-k oraindik erregistratu gabeko eskuila itzultzen du, `accept`-k nukleo lokalean hartzeko, `serve`-k tokian jarraian prozesatzen du, `serve_concurrent`-k konektatze bakoitzerako nukleo-eraketa deribatzen du. `mesh` ezaugarria gaituta, `serve_dispatch`-k lotu gabeko eskuila `SockCorePort`-ri ematen dio, kokapen-estrategiak karga arinena duen lan-nukleara bidaltzen duela.
- Fluxu trinkoak eta jaso kudeatuak: `TcpStream`-k ez du nukleo-bufferrik gordetzen inaktibo dagoenean, eskuila, partekatutako gidaria eta pool-jabea eta jasoko leiho aukeragarri bat 128 byte baino gutxiago duen egoeratan sartzen dira. `recv_managed`-k gidari-pooltik blokeak mailegatzen ditu, `AsyncReadManaged::fill_buf` eta `consume` bloke horretan zuzenean irakurten dituzte, leihoa huts eginda berehala itzultzen da.
- Beharrezko zero-kopiatzeko idazketa: `AsyncWriteRent::write` beti bidalketa arruntaren bidea jarraitzen du; `write_zc`-k adierazgarriki zero-kopia aukeratzen du, kargak `SEND_ZC_THRESHOLD` (4096 byte) iristen denean gidariaren zero-kopiatzeko bidalketari ematen dio, karga txikiagoak oraindik nukleora kopiatzen dira, marka txikietan erregistroa eta osatze deien gainkostua ekiditeko.
- Atomo zer biko erdi osagai: `split`-k `ReadHalf` eta `WriteHalf` mailegatzen ditu, ez du banatzen ere erreferentzia-zenbaketa handitzen; `into_split`-k bi erdi jabetza emanen ditu partekatutako gordailu berea duena, irakurketa eta idazketa aldi berean egin daitezke, eskuila azken erdia suntsitzen denean ixten da. `OwnedReadHalf::reunite`-k fluxu bereko bi erdiak `TcpStream`-an batu eta jasoko leiho kontsumitu gabea eramaten du; fluxu ezberdinen arteko parekatzeak bi erdiak dituen `ReuniteError` itzultzen du.

## Ezaugarri-ateak

| Ezaugarria     | Egoera   | Funkzioa                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Eraikuntza lehenetsia | Ezaugarri gabe | Lotura lokal, konektazioa, entzulea, zatiketa eta irakurketa/bidalketa, [hio_mesh](https://docs.rs/hio_mesh)-en araberako inongo menpekotasunik gabe                          |
| `mesh`   | Lehenetsia ez | `TcpListener::serve_dispatch` eta `TcpError::Mesh` gehitzen du, [hio_mesh](https://docs.rs/hio_mesh) menpekotasuna sartzen du |

## Modulo-egitura

- `src/lib.rs`: modulo-deklarazioak eta crate oin-eraketa berr-esportaketa.
- `src/error.rs`: `TcpError` huts-erama `Net`, `Io`, `Closed`, `ManagedPending` eta `Mesh`, eta `std::io::Error`-rako bihurketa.
- `src/sock.rs`: `TcpSock` eraikitzailea eta lotura, konektazio prozesuak.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` eta hiru onartu-egonkari.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, jasoko leihoa kudeatua eta bidalketa egokigarria.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, barneko partekatutako gordailua eta `ReuniteError`.
- `examples/tcp_echo.rs`: berriz erabiltzeko entzulea, zulo-estiloko lotura, zatitako erdien ehoko eta irakurketa kudeatuaren adibide osasuna.

## Erabilera-adibideak

Beheko bide egin dezakeen adibide osasuna `examples/tcp_echo.rs`-ei dagokie:

```rust
//! Echo one payload through a reused listener and a split, full-duplex stream.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, io, net::Ipv4Addr, rc::Rc};

use hio_buf::IoBufExt;
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_tcp::{OwnedReadHalf, OwnedWriteHalf, SEND_ZC_THRESHOLD, TcpListener, TcpSock};
use hio_trait::{AsyncReadManaged, AsyncReadRent, DriverCfg, TcpDriver};

/// Sends the whole initialized prefix through the shared write half.
///
/// A send may accept only part of the payload, so the unsent tail is retried as
/// a slice of the returned buffer.
async fn send<D: TcpDriver>(wr: &OwnedWriteHalf<D>, mut buf: Vec<u8>) -> io::Result<Vec<u8>> {
  let mut sent = 0;
  while sent < buf.len() {
    let (res, view) = wr.write_zc(buf.slice(sent..)).await;
    buf = view.into_inner();
    match res? {
      0 => return Err(io::Error::from(io::ErrorKind::WriteZero)),
      cnt => sent += cnt,
    }
  }
  Ok(buf)
}

/// Echoes every received byte back through the shared halves.
async fn echo<D: TcpDriver>(
  mut rd: &OwnedReadHalf<D>,
  wr: &OwnedWriteHalf<D>,
) -> io::Result<usize> {
  let mut total = 0;
  // One buffer is reused across iterations; a receive replaces its prefix.
  let mut buf = vec![0u8; SEND_ZC_THRESHOLD];
  loop {
    let (res, back) = rd.read(buf).await;
    let cnt = res?;
    buf = back;
    if cnt == 0 {
      return Ok(total);
    }
    total += cnt;
    // `write_zc` takes the zero-copy path at or above 4 KiB and copies below.
    buf = send(wr, buf).await?;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Address and port reuse lets several cores bind the same listening address.
  let listener = TcpListener::bind_reused(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let addr = listener.local_addr()?;

  exec.block_on(async move {
    // Reuse flags let the client pick its local port before connecting, so the
    // bound address survives the handshake.
    let bound = TcpSock::new_v4(core.clone())
      .set_reuse_addr(true)
      .set_reuse_port(true)
      .set_nodelay(true)
      .bind((Ipv4Addr::LOCALHOST, 0))?;
    let local = bound.local_addr()?;
    let client = bound.connect(addr).await?;

    let (server, peer) = listener.accept().await?;
    assert_eq!(peer, local);

    // The server halves run on their own task: one direction reads while the
    // other writes.
    let (rd, wr) = server.into_split();
    let echo_task = spawn_local(async move { echo(&rd, &wr).await });

    // The client writes from its own task while this task reads the echoes.
    let (mut crd, cwr) = client.into_split();
    let payload = vec![b'e'; SEND_ZC_THRESHOLD];
    let writer = spawn_local(async move {
      let buf = send(&cwr, payload).await?;
      Ok::<_, io::Error>((cwr, buf))
    });

    // Managed windows read the echo: fill, copy the bytes, then consume them.
    let mut got = Vec::with_capacity(SEND_ZC_THRESHOLD);
    while got.len() < SEND_ZC_THRESHOLD {
      let window = crd.fill_buf().await?;
      if window.is_empty() {
        return Err(io::Error::new(
          io::ErrorKind::UnexpectedEof,
          "echo ended before the payload came back",
        ));
      }
      let cnt = window.len().min(SEND_ZC_THRESHOLD - got.len());
      got.extend_from_slice(&window[..cnt]);
      crd.consume(cnt);
    }

    let (cwr, echoed) = writer.await??;
    assert_eq!(echoed, got);

    // Rejoining the halves restores one stream, which is closed explicitly.
    let stream = crd.reunite(cwr).expect("halves belong to the same stream");
    stream.close().await?;

    let total = echo_task.await??;
    assert_eq!(total, SEND_ZC_THRESHOLD);
    println!("echoed {total} bytes");

    // The same address stays reusable: a second live listener shares `addr`.
    let second = TcpListener::bind_reused(core, addr)?;
    assert_eq!(second.local_addr()?, addr);

    second.close().await?;
    listener.close().await?;
    Ok(())
  })?;
  Ok(())
}
```

## Diseinu-oinarrizko testuingurua

Deskriptorea behin bakarrik erregistratu daiteke, murrizketa horrek interfazearen forma zehazten du. `TcpSock`-ren `bind`-k bera kontsumitu eta itzultzen du, lotu dagoen balioa berriro lotzeak `InvalidInput` ematen du; `listen` eta `connect`-k eskuila balioz hartzen dute, deitzaileak ezin du transferitzen ondoren erabiltzen jarraitu. Zuloak egiteko hiru pausoak finkatuta daude: berriz erabiltzeko aukerak, helbide lokal lotzea, beste aldea konektatzea.

Entzuleek helbide bera lotzean, nukleoa konektatze berriak ilara ezberdinetara banatzen ditu, nukleo arteko banaketak ez du datu-mugimendu bakarrak sortzen. `accept_unbound`-k oraindik erregistratu gabeko eskuila itzultzen du, kokapen-estrategiak nukleo berak hartzero helbidea ikusi dezakeena; `serve_dispatch`-k eskuila zuzenean lan-nukleari ematen dio, jaso-nukloan erregistratu eta migratzeko joan-etorria saihesten du.

Fluxuak nukleoko buferrak benetan behar direnean atzeratzen ditu. Kudeatutako jasotzeko pool-eko blokeek irakurketa bakarra eraman ohi dute, leihoak kontsumitu eta berehala itzultzen da, lotune inaktiboenek ez dute blokerik okupatzen; irakurketa arruntenek deitzailearen buferra maileguratzen dute. Zero-kopiatzeko bidalketak memorian erregistratu eta osatze dea itxaroten du, finko gainkostua karga txikietan ez da merkeia, `write_zc` beraz `SEND_ZC_THRESHOLD`-ren arabera zero-kopia eta kopiatzearen artean aldatzen du; `AsyncWriteRent::write` ez du parte hartzen aldaketa horretan, beti bidalketa arruntaren bidea jarraitzen du.

Banaketa nukleo bakarrean gertatzen da. Mailegaturiko erdia ez du erreferentzia-zenbaketa; jabetzako erdia `Rc` bidez zainketa bat partekatzen du, azken erdia deskonposatzean sinkronikoki askatzen da. Iraakurketa eta idazketa norabideak bananduta daude, baina prestutasun mailak norabide bakoitzean itxarailan bakar bat mantentzen du, bi zereginek ezin dute norabide berean aldi berean itxaron. Zainkak `sock_drop` bidez deitzailearen hilean sinkronikoki askatzen du eskuraga, ez du zerenik esleitzen, ez da exekutatzaileari menperatu, ez du ihesik ere.
