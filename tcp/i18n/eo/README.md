[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

La TCP-nivelo de hio. Ĝi provizas linearan soket-konstruilon, aŭskultilon, ligitan fluson kaj dividitajn duonojn super la soketa bazo de [hio_net](https://docs.rs/hio_net), kaj enmetas ligiton, konekton, ricevon kaj sendon en ununuklan eventociklon.

La interfaco estas projektita laŭ posedeco: agordmetodoj konsumas kaj revenigas la konstruilon; `bind`, `listen`, `connect` pasas povaloran manipulon; la du dividitaj duonoj dividis la saman deskriptilon kaj fermas la konekton kiam la lasta duono estas detruita. Do la sama soketo ne estas registrata dufoje, kaj inter la duonoj ne necesas atomaj kalkuloj nek ŝlosiloj.

Fermado havas du vojojn: eksplicita `close().await` atendas la ŝoforon ĝis ĝia fino kaj rezervas la eraron de fermo; destreo per `sock_drop` sur la ĉefa fadeno, sen aloko, ĉuste liberigas la poĝon, sen bloki la event-cirklon.

## Ĉefaj trajtoj

- Trapika reuzligado: `TcpSock` per `set_reuse_addr` kaj `set_reuse_port` metas la reuzopciojn; `bind` malfermas kaj ligas la lokalan adreson; `connect` rekte konektas sur la jam ligita poĝo, kaj la loka pordo ne ŝanĝiĝas antaŭ aŭ post la konekto. Kiam ne ligita, `connect` por ĉiu kandidata adreso malfermas novan poĝon unu post la alia; la malsukcesa ĉuste liberiĝas antaŭ la sekva provado; `connect_with` elsendas la unuan ŝargon kun la mansakrabatado kaj remonas la bufrilon en ĉiuj malsukcesaj vojoj.
- Du-reĝima aŭskultado: `TcpListener::bind_reused` aktivigas samtempe adresan kaj portan reanon, do pluraj nukoj povas ligi la saman adreson, kaj la kerno dividas novajn konektojn al diversaj vicoj; `TcpListener::bind` aktivigas nur adresan reanon, por ke restartita servilo povas repreni la originan porton. `accept_unbound` revenigas ne registritan manipulon; `accept` prenas perenon en la nuna nuko; `serve` procesas seriale surloke; `serve_concurrent` derivas lokalan nukotaskon por ĉiu konekto. Post aktivigo de la `mesh` trajto, `serve_dispatch` transdonas la neligitan manipulon al `SockCorePort`, kaj la lokigo-politiko sendas ĝin al la plej malŝarĝita laboro-nuko.
- Kompakta fluso kaj administrita ricevo: `TcpStream` tenas neniun kernan buferon dum inaktiveco; la manipulo, la dividita ŝoforo kaj polumperanto kaj elektenda ricevfenestro enmontiĝas en stato de malpli ol 128 bajtoj. `recv_managed` pruntojas blokon el la ŝofora pulo; `AsyncReadManaged::fill_buf` kaj `consume` legas rekte sur tiu bloko; kiam la fenestro estas lege plej plene, ĝi estas restigita.
- Postpostula nul-kopia skribo: `AsyncWriteRent::write` ĉiam sekvas la normalan sendvojon; `write_zc` eksplicite elektas nul-kopierecon, kaj kiam la ŝargo atingas `SEND_ZC_THRESHOLD` (4096 bajtojn), transdonas al la nul-kopia sendado de la ŝoforo; pli malgrandaj ŝargoj restas kopiataj en la kernon, evitante la koston de registrado kaj finaj alvokiloj por malgrandaj kadreroj.
- Senatomaj du-duonaj plendirekciaj: `split` pruntojas `ReadHalf` kaj `WriteHalf` sen alokado kaj sen pligrandigo de referencnumeroj; `into_split` transdonas du posedajn duonojn, ĉiu tenanta komunan gvardiston; legado kaj skribado povas okazi samtempe, kaj la manipulo fermiĝas kiam la lasta duono detruas. `OwnedReadHalf::reunite` kunmetas la du duonojn de la sama fluso ree en `TcpStream` kaj forprenas la ankoraŭ ne konsumitan ricevfenestron; inter-flusa paraigo revenigas `ReuniteError` kun la du duonoj.

## Trajta pordo

| Trajto | Stato | Funkcio |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Defulta konstruo | Neniu trajto | Loka ligado, konekto, aŭskultado, dividado kaj send-ricevo, sen dependo de [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh` | Ne defulta | Aŭgas `TcpListener::serve_dispatch` kaj `TcpError::Mesh`, enkondukante [hio_mesh](https://docs.rs/hio_mesh) dependon |

## Modula strukturo

- `src/lib.rs`: modula deklaro kaj crate-radena re-eksporto.
- `src/error.rs`: malsukcesaj branĉoj de `TcpError`: `Net`, `Io`, `Closed`, `ManagedPending` kaj `Mesh`, kaj la konverto al `std::io::Error`.
- `src/sock.rs`: `TcpSock` konstruilo kaj procezoj de ligado kaj konekto.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` kaj tri akcept-cikloj.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, administrita ricevfenestro kaj adapta sendado.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, interna dividita gvardisto kaj `ReuniteError`.
- `examples/tcp_echo.rs`: plena demonstrado de reenajna aŭskultado, trabora ligado, dividita-duona ekho kaj administrita legado.

## Uz-ekzemploj

La sekvanta plena, executebla ekzemplo korespondas al `examples/tcp_echo.rs`:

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

## Projekta fono

Deskriptilo povas esti registrata nur unufoje; tiu limo determinas la formon de la interfaco. La `bind` de `TcpSock` konsumas kaj revenigas sin; jam ligita valoro donas `InvalidInput` ĉe dua ligado; `listen` kaj `connect` prenas la manipulon povalore, kaj la vokanto ne povas plu uzi ĝin post la transdono. La tri paŝoj por trabora konekto estas fiksitaj kiel reenaj opcioj, ligado de loka adreso kaj konekto al la kontraŭa fino.

Kiam aŭskultilo ligas la saman adreson, la kerno dividas novajn konektojn al diversaj vicoj; la inter-nuka disdivido ne kaŭzas datumsalton. `accept_unbound` revenigas ne registritan manipulon, do la lokigo-politiko povas vidi la celadreson antaŭ ol iu nuko prenas perenon; `serve_dispatch` rekte transdonas la manipulon al laboro-nuko, forigante la rondegon de antaŭa registrado en la ricev-nuko kaj poste migrado.

La fluo postenigas la kernerajn bufrilojn ĝis vere bezonata tempo. Administrita ricevo uzas pultblokojn por unu legado; kiam la fenestro konsumiĝas, ili tuj reĝoj; neaktivaj konektoj ne okupas blokojn; normala legado plu pruntas de la apelanta bufrilo. Nul-kopia sendado postulas memori-registradon kaj atendon de fino; la fiksita kosto sur malgrandaj ŝargoj ne rapas, do `write_zc` ŝanĝas inter nul-kopiereco kaj kopio laŭ `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` ne partoprenas tiun ŝanĝon, ĉiam sekvas la normalan sendvojon.

La disdivido okuras nur ene de unu nuko. La prunta duono ne tenas referent-nombron; la poseda duono per `Rc` dividendas unu gvardion; kiam la lasta duono destroiĝas, ĝi ĉuste liberiĝas. Legado kaj skribo estas sendependaj, sed la pretiga kato en ĉiu direkto tenas nur unu atendanton; du taskoj ne povas samtempe atendi saman direkton. La gvardio per `sock_drop` sur la apelanta fadeno ĉuste liberigas la poĝon, ne asignas taskojn, ne dependas de ekzekutilo, kaj ne fuĝas.
