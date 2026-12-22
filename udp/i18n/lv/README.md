[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio UDP slānis. Būvēts uz [hio_net](https://docs.rs/hio_net) ligzdu pamatnes un [hio_trait](https://docs.rs/hio_trait) datagramu vadītāja līguma, tas nodrošina portu poola saistīšanu, savienotās ligzdas, 64 pakšu partiju nosūtīšanu un saņemšanu, segmentācijas un saplūšanas atgrīšanas regulējumu, kā arī bezblokēšanas ātrā ceļa, kas karstā straujā plūsmā nepārslēdz kordinātus.

Datagramu stei ir divi ātrumi. Asinhronais interfeiss aptur uzdevumu, gaidot, kamēr iekšiene veic progress, un tad to pamodina; `try_` sērija veic tikai vienu sistēmas izsaukumu, un, ja ligzda ir tukša, nekavējoties atgriež `None`. Viens un tas pats rokrīks nodrošina abas režimus, un reaktors var vispirms izpildīt desmitiem `try_` izsaukumu, iztukšojot rindu, un tikai tad, kad tiešām ir tukšs, pāriet uz asinhrono gaidīšanu.

## Galvenās īpašības

- Nepārtrauktu portu pulks: `UdpSock::bind_pool` pēc `cnt` saista nepārtrauktus portus. Norādot portu `P`, tiek secīgi saistīti `P, P+1, …`; ja ports ir 0, vispirms tiek saistīts pagaidu ports, tad ar kodola izvēlēto portu tiek turpināta saistīšana turpmākos slotos, tāpēc pulkā porti vienmēr ir nepārtraukti. Ja portu ir izlietoti vai kāds slots neizdodas, visi jau saistītie ligzdas tiek sinhroni atbrīvoti, neatstājot deskriptorus.
- Rokrīka pārņemšana un NAT caurdūršana: `UdpSock::from_std` tieši pārnem jau saistītu standarta ligzdu, neatverot deskriptoru vēlreiz; caurdūšanas fāzē izvēlētais ports un iekšienes stāvoklis saglabājas nemainīti; `from_unbound` pārnem vēl nesaistītu rokrīku. `connect` fiksē noklusēto pretinieku, `into_connected` nodod `ConnectedUdp`, kas tur to pašu rokrīku; tas saglabā pretinieka adresi, un tālākās nosūtīšanas un saņemšanas vairs nepārnēsā adresi.
- Vienkāršs sistēmas izsaukums partijām: `UdpSendBatch` ar `BATCH_CAP` (64) kā augšējo robežu pāriem saglabā slodzi un mērķa adresi, `UdpRecvBatch` katram vietai sagatavo rakstāmu buferi un vienu metadatu ierakstu. Abi atsevišķi realizē `UdpBatch` un `UdpBatchMut` īpašuma līgumus — kamēr iekšiene tur slodzi, partijas konteiners var droši atgriezt. Atgrieztais skaitlis ir iekšienes pieņemto pakšu skaits, kas var mazāks par rindas garumu; `drain_front` noņem jau nosūtīto priekšgalu, pēc kura var turpināt atlikušo daļu, bet tukšas rindas partijas nosūtīšana tiek noraidīta ar `EmptyBatch` un nenodota vadītājam.
- Poola saņemšanas vietas: `UdpRecvBatch::from_net_pool` no iekšējā `NetBufPool` aizlieg `SizeClass::K2` (2 KB, viens ietherna ietvars kopā ar protokola galvenēm) klases blokus; stabilā straujā plūsmā tiek atgriezti tikai poola bloki, bez jaunas alokēšanas. Katra vieta tiek nullejota vienu reizi uz ielādēšanas, tāpēc `try_recv_batch` var droši nodot visu kapacitāti iekšienei.
- Atgrīšanas regulējums: `set_gro` ieslēg saņemšanas saplūšanu, `gso_max_seg` ziņo par vienas segmenta maksimālo slodzi (1 nozīmē, ka nav atbalsta), `set_tos_ecn` ierīko plūsmas klases bajtu ar ECN bitiem. Neatbalstošās platformas pieņem pieprasījumu un saglabā sākotnējo uzvedību — izsaukuma iniciators nav jāpārbauda platforma.
- Bezblokēšanas iztukšošana: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` stingri atgriež `None` tikai pie `WouldBlock` vai `EAGAIN`; pārējie rezultāti (ieskaitot cietas kļūdas) tiek iesaiņoti `Some`, lai reaktors cietas kļūdas nenomainītu ar „pagaidu datu trūkumu" un nenemēģinātu atkārtot. `send_gso` un `try_send_gso` noraida ar `InvalidSegSize` un atgriež buferi, ja segmenta garums ir 0; viens `try_send_gso` izsaukums pārklāj ne vairāk kā `BATCH_CAP` segmentu — garāku buferi turpina nosūtīt saskaņā ar atgriezto bajtu skaitu.

## Moduļa struktūra

- `src/lib.rs`: moduļu deklarācijas un crate saknes plakano pārradījumu.
- `src/error.rs`: `UdpError` kļūdu zari `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, kā arī pārvēršana uz `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` un divas partijas īpašuma implementācijas.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, slēgšanas sargs un visi nosūtīšanas un saņemšanas ceļi.
- `examples/udp_batch.rs`: pilns 64 pakšu partijas nosūtīšanas, partijas iztukšošanas un segmentētas nosūtīšanas demonstrācija.

## Lietošanas piemēri

Sekojošais pilnībā izpildāmais piemērs atbilst `examples/udp_batch.rs`:

```rust
//! Moves a burst of datagrams through one batched system call and drains the
//! replies through the non-blocking path.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, net::Ipv4Addr, rc::Rc};

use hio_buf::{PooledBuf, SizeClass};
use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{DriverCfg, IoBufMut};
use hio_udp::{BATCH_CAP, UdpRecvBatch, UdpSendBatch, UdpSock};

/// Datagrams one burst moves.
const PKT_CNT: usize = BATCH_CAP;

/// Payload length of one datagram.
const PKT_LEN: usize = 64;

/// Segment payload size of the coalesced send.
const SEG_LEN: u16 = 256;

/// Bytes the coalesced send carries, spread over several segments.
const GSO_LEN: usize = SEG_LEN as usize * 4;

/// Rents one 2 KB pool block holding `len` bytes of `seq`.
fn payload_block(core: &NetCore<MockDriver>, seq: u8, len: usize) -> PooledBuf {
  let mut buf = core.pool().alloc_class(SizeClass::K2);
  for slot in &mut buf.as_uninit()[..len] {
    slot.write(seq);
  }
  // SAFETY: the loop above initialized exactly the first `len` bytes, which never
  // exceeds the block capacity.
  unsafe { buf.set_len(len) };
  buf
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Both sockets bind an ephemeral loopback port.
  let sender = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let receiver = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let peer = receiver.local_addr()?;

  exec.block_on(async move {
    // One batch queues one datagram per block rented from the core pool, and the
    // whole queue goes out in a single system call.
    let mut batch = UdpSendBatch::new();
    for seq in 0..PKT_CNT {
      batch.push(payload_block(&core, seq as u8, PKT_LEN), peer)?;
    }
    let (res, _batch) = sender.send_batch(batch).await;
    assert_eq!(res?, PKT_CNT);

    // The receiver drains the burst with one batched receive, then reads the
    // metadata of every datagram it published.
    let mut burst = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP);
    let cnt = receiver
      .try_recv_batch(&mut burst)
      .expect("a queued burst never waits")
      .expect("batched receive");
    assert_eq!(cnt, PKT_CNT);
    for idx in 0..cnt {
      let (payload, meta) = burst.pkt(idx).expect("published datagram");
      assert_eq!(payload.len(), meta.len);
      assert_eq!(meta.addr, sender.local_addr()?);
    }

    // A coalesced send splits one buffer into fixed segments, and the receiver
    // reports one metadata entry per datagram the kernel delivered.
    let payload = payload_block(&core, 0xA5, GSO_LEN);
    let (res, _buf) = sender.send_gso(payload, peer, SEG_LEN).await;
    assert_eq!(res?, GSO_LEN);
    let mut got = 0;
    while got < GSO_LEN {
      match receiver.try_recv_batch(&mut burst) {
        Some(Ok(seg_cnt)) => {
          for idx in 0..seg_cnt {
            let (part, _meta) = burst.pkt(idx).expect("published datagram");
            got += part.len();
          }
        }
        Some(Err(err)) => return Err(err.into()),
        None => break,
      }
    }
    assert_eq!(got, GSO_LEN);

    sender.close().await?;
    receiver.close().await?;
    println!("moved {PKT_CNT} datagrams in one batch and drained {got} segmented bytes");
    Ok::<_, Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## Projekta fons

Daudzceļu agregācijas caurlaide ir atkarīga no divām lietām: cik datagramu viena pamodinājuma var aizņemt un cik viena sistēmas izsaukums var iesniegt. Pakšu pa pakšu asinhrona nosūtīšana un saņemšana karstā straujā plūsmā katrai paketē samaksā vienu stāvokļa automata pamodinājumu; partiju interfeiss iespiež 64 datagramas vienā sistēmas izsaukumā, un, kombinācijā ar aparatūras segmentāciju (Linux GSO, Windows USO, macOS `sendmsg_x`) un saņemšanas saplūšanu (GRO/URO/`recvmsg_x`), bajtu skaits uz vienu pamodinājumu pieaug daudzkārši.

Partiju konteineri tāpēc ir projektēti ar fiksētu augšējo robežu. `BATCH_CAP` ir kompilācijas laika konstante; abu konteinieru tabulu garums nepārsniedz to, un straujā plūsmas mērogs ir ierobežots vienā vietā. Nosūtīšanas partija ievieto slodzi un mērķa adresi divās paralēlās tabulās — pa indeksu ņem adresi, nav jāpāriet starp strukturām; saņemšanas partijai katram vietai tiek piešķirts viens metadatu ieraksts: avota adrese, slodzes garums, atgrīšanas segmenta garums un ECN bitis tiek atgriezti vienā reitā.

Saņemšanas vietas tieši nāk no iekšējā poola 2 KB klases. 1500 bajtu MTU kopā ar protokola galvenēm precīzi ietilpst vienā blokā; poola bloki starp straujām plūsmām tiek atgriezti atkārtojami, stabilā stāvoklī saņemšana nerada kaudes alokēšanu. Vietas tiek nullejotas uz ielādēšanas, tāpēc visa kapacitāte ir inicializēti bajti — bezblokēšanas partiju saņemšana var nodot apļa griezumu iekšienei bez neinitializēta lasīšanas.

Bezblokēšanas un asinhronā režimi lieto vienu un to pašu partiju rokrīku, atšķirība ir tikai semantikā. `try_` sērija stingri ievēro principu, ka tikai `WouldBlock`/`EAGAIN` dod `None`, un reaktors, sastopot reālu kļūdu, netiktu maldināts mēģināt atkārtot; asinhronais interfeiss turpina veikt apturēšanu un pamodinājumu. Izsaukuma iniciators var vispirms iztukšot un tad gaidīt, samazinot pamodinājumu skaitu līdz straujā plūsmas reižu skaitam.

Rokturis ir lineārs. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` nodod vienīgo īpašnieku, `close` un `into_connected` paņem pa vērtību; destrukcija caur `sock_drop` izsaukšanas vītnē bez atmiņas piešķiršanas sinhroni atbrīvo, savukārt eksplicīts `close().await` sagaida draivera asinhrono aizvēršanu un atgriež kļūdu, nevienā no abiem ceļiem nenoplūst deskriptori.
