[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio TCP-kiht. See pakub [hio_net](https://docs.rs/hio_net) soketi baasil lineaarse soketikonstruktori, kuulaaja, ühendatud voogu ja lõkatud poole, koondades sidumise, ühenduse, vastuvõtu ja saatmise ühe tuuma sündmustsüklisse.

Liides on projekteeritud omanduse printsiibil: seadistamismeetodid tarbivad ja tagastavad konstruktori, `bind`, `listen` ja `connect` edastavad käepidemeid väärtusega, lõkatud kaks poolt jagavad sama deskriptorit ja ühendus suletakse viimase poole destruktsioonil. Sama sokett ei registreerita seega kaks korda ja poole vahel ei ole vaja atomaarset loendurit ega lukku.

Sulgemisel on kaks rada: ekspliitselt `close().await` ootab draiveri lõpule saamist ja tagastab sulgemise vea; lahutamine vabastab käepideme sünkroonselt peahelme nullallokatsiooniga `sock_drop` kaudu, ilma sündmustsüklit takistamata.

## Põhiomadused

- Taaskasutamise sidumine aukude löömiseks: `TcpSock` määrab taaskasutusvalikud `set_reuse_addr` ja `set_reuse_port`, `bind` avab ja sidub lokaalse aadressi, `connect` ühendab otse juba sidutud käepidemel, lokaalne port püsib ühenduse algusest lõpuni muutumatu. Sidumata olekus `connect` avab kandidaadiaadresside kaupa uued käepidemed üksikult; ebaõnnestumisel vabastatakse esmalt sünkroonselt ja seejärel proovitakse järgmist; `connect_with` edastab esimest koormust kohe käepideme avamisel ja tagastab buferi kõigil ebaõnnestumiste teedel.
- Kaksmoodne kuulemine: `TcpListener::bind_reused` aktiveerib korraga aadressi ja porte ümberkasutuse, mitu tuuma saab siduda sama aadressi ja tuumaja suunab uued ühendused omale ridade; `TcpListener::bind` aktiveerib ainult aadressi ümberkasutuse, et taastunud server saaks otseselt taastada algse porte. `accept_unbound` tagastab registreerimata käepideme, `accept` võtab üle selles tuumas, `serve` töötab originaalses kohas järjestuslikult, `serve_concurrent` loob iga ühenduse jaoks selle tuuma ülesande. `mesh` omaduse aktiveerimisel edastab `serve_dispatch` seotud käepideme `SockCorePort`-ile, paigutuse strateegia suunab käepideme vähim koormatud töötuuma.
- Kompaktne voog ja haldatav vastuvõtt: `TcpStream` ei hoiata tuumaja puuvisi puhkeolekus, käepide, jagatud draiver ja püsi omanik ning valikuline vastuvõtuakenne mahuvad alla 128 baidi oleku. `recv_managed` laenab bloki draiveri püsist, `AsyncReadManaged::fill_buf` ja `consume` loevad otse selles blois, aken tühjaks lugemisel tagastatakse.
- Nõudmisel nullkoopia kirjutamine: `AsyncWriteRent::write` kasutab alati tava saateteed; `write_zc` valib ekspliitselt nullkoopia ja kui koormus jõuab `SEND_ZC_THRESHOLD` (4096 baiti) tasemele, antakse draiveri nullkoopia saatele; väiksemad koormused kopeeritakse ikka tuumasse, vältides väikeste raamide registreerimise ja lõpukäsitluse kulu.
- Nul.atomaarne topelt-pool täistelgeline: `split` laenab välja `ReadHalf` ja `WriteHalf`, ei allokeeri ega suurenda viidete arvestit; `into_split` annab kahe poolkassi, mis omavad jagatud kaitsjat, lugemine ja kirjutamine võivad toota samal ajal, käepide suletakse viimase poole destruktsioonil. `OwnedReadHalf::reunite` ühendab sama voo kaks poolt tagasi `TcpStream`-i, viies endiselt tarbitamata vastuvõtuakna; voolude vaheline paarisu suunab kahe poolkassi `ReuniteError` tagasi.

## Omaduste luuk

| Omadus    | Olek    | Toim                                                           |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Vaikimisi koostamine | Omadusi pole | Lokaalne sidumine, ühendamine, kuulemine, lõgastamine ja saatmine/vastuvõtt, ilma [hio_mesh](https://docs.rs/hio_mesh) sõltuvusteta                          |
| `mesh`   | Ei ole vaikimisi | Lisab `TcpListener::serve_dispatch` ja `TcpError::Mesh`, toob [hio_mesh](https://docs.rs/hio_mesh) sõltuvuse |

## Moodulite struktuur

- `src/lib.rs`: moodulite deklaratsioonid ja crate juure re-ekspordi.
- `src/error.rs`: `TcpError` ebaõnnestumise harud `Net`, `Io`, `Closed`, `ManagedPending` ja `Mesh`, ning teisendus `std::io::Error`-i.
- `src/sock.rs`: `TcpSock` konstruktor ja sidumise/ühendamise töövoogud.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` ja kolm vastuvõtu tsüklit.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, haldatav vastuvõtuakenne ja kohanlik saatmine.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, sise jagatud kaitsja ja `ReuniteError`.
- `examples/tcp_echo.rs`: ümberkasutamise kuulemise, aukestusliku sidumise, lõgastatud poole peegelduse ja haldatava lugemise täisdemo.

## Kasutuse näide

Järgmine täielik töötav näidis vastab `examples/tcp_echo.rs`:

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

## Disaini taust

Deskriptorit saab registreerida ainult üks kord – see piirang määrab liidese kuju. `TcpSock` `bind` tarbib end ja tagastab end, juba seotud väärtuse uuesti sidumine annab `InvalidInput`; `listen` ja `connect` võtavad käepideme väärtusega, nii et kutsumine ei saa jätkata üleandmise järgsel. Aukestuseks vajalikud kolm sammu on kinnitatud ümberkasutuse valikuteks, lokaalse aadressi sidumiseks ja kauguse ühenduseks.

Kuulaaja sidumisel sama aadressi juures vastutab tuumaja uute ühenduste jaotamise erinevate ridade vahel, tuumade vaheline jaotamine ei tekita andmesaatmist. `accept_unbound` tagastab registreerimata käepideme, paigutuse strateegia näeb seega siht aadressi enne mis tahes tuuma ülevõtmist; `serve_dispatch` edastab käepideme otse töötuuma, vältides vajadust esmalt registreerida vastuvõtjatuumas ja seejärel üle kanda.

Voog lükkab tuumapudrude kasutamise edasi kuni see tegelikult vajalik. Haldatav vastuvõtt kasutab ühe lugemise kandmiseks reserviiri blokki, aken kasutatuna blokk taastatakse kohe; vaikeseisundis ühendused ei hoi blokke; tavaline lugemine laenutab ikka väljastaja puhvrit. Nullkoopia saatmine nõuab mälu registreerimist ja lõpule ootamist, fikseeritud kulu väikeste koormuste puhul ei ole tasuväärtnina, seetõttu `write_zc` lülitub `SEND_ZC_THRESHOLD` alusel nullkoopia ja kopeerimise vahel; `AsyncWriteRent::write` selle lülitumissse ei osale ja kasutab alati tava saatemist.

Lahutamine toimub ainult ühe tuuma sees. Laenutatud pool ei hoi viidete arvestust; omanduspool jagab `Rc` abil üht valvet, kui viimane pool lahutatakse, vabastatakse käepide sünkroonselt. Lugemine ja kirjutamine on omavahel sõltumatud, kuid valmisoleki kiht hoi igas suunas ainult üht ootajat – kaks ülesannet ei saa sama suuna järgi samaaegselt oodata. Valve vabastab käepideme sünkroonselt helmega `sock_drop` kaudu, ilma ülesannete eraldamata, ilma täitja sõltuvuseta, ilma lekketa.
