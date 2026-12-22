[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

UDP слојot na hio. Vrz soketot osnovata od [hio_net](https://docs.rs/hio_net) i dogovорот za datagramski driver od [hio_trait](https://docs.rs/hio_trait), obebeduva vrzuvaење na pul so portovi, povrzani soketi, grupno praaње i priem na 64 paketi, podesuvanje na offload za segmentacija i spoyuvanje, i neblokirashti brz pat bez prekivuvanje na koregin pri vrel bus.

Datagramsiot стек ima dve brzini. Asinhronskiot interfejs ja suspendira zaadata, checkajki ja jadrotо da napreduje pred budednieto; serijata `try_` pravi samo eden sistemski povik i koga soketot e prazen vednaš vraša `None`. Istata račka i dvetе gi obebeduva – reaktorot moze prvo da isprati desetici `try_` za da go prasni redot i da se vrati na asinhronsko čekanje samo koga navistina e prazen.

## Kluchni karakteristiki

- Консекутивен пулс на портови: `UdpSock::bind_pool` врзува консекутивни портови според `cnt`. Кога е наведен порт `P`, ги врзува по редослед `P, P+1, …`; кога портот е 0, прво се врзува привремен порт, па се продолжува врзувањето на наредните слотови со портоот што ќе го избере кернелот, па затоа порти во пулсот секогаш остануваат консекутивни. Кога ќе се исцрпат портови или кога било кој слот не успеје, сите веќе врзани сокети синхронизирано се ослободуваат, без да останат дескриптори.
- Prevezemane račka i probivuvanje: `UdpSock::from_std` direktno ja prezema vrzenoto standarden soket, bez povtorno otvoraење deskriptor, portot i sostojata na jadrotо od fazata na probivuvanje se zadruvat bez promeni; `from_unbound` ja prezema račka što ušte ne e registrirana. `connect` go fiksrira osnovniot kontradresat, `into_connected` predava `ConnectedUdp` što ja drzi istata račka, koja ja chova adresata na kontradresatot, poshnite praaња i priemi poveќе ne prenèsuvat adresa.
- Grupuvanje so eden sistemski povik: `UdpSendBatch` chuva parovi od teret i celna adresa so gorn limit `BATCH_CAP` (64), `UdpRecvBatch` za sekoe slot podgotvuvuva vrisliv bufer i eden metadatun. Dvata gi ostvaruvavat dogovorit za sopstvenost na `UdpBatch` i `UdpBatchMut` – dodeka jadrotо gi drits teretite, grupniot konteiner moze bezbedno da se vrati. Vrateniot broe e brojot na paketi što jadrotо gi prifatiло, što može da bide pomalo od doljina на redot; `drain_front` ja strnuva isprateniot prefiks i potea moze da prodlui so ostatot del, a grupno praaње so prazen red se otfra со `EmptyBatch` bez da se spuse do draiverot.
- Pul-priemni slotovi: `UdpRecvBatch::from_net_pool` pozaimuva blok od klasata `SizeClass::K2` (2KB, eden Ethernet fream so protokolен zaglaviye) od jadreniot `NetBufPool`, pri stabelen bus samo se rekriliraat pul-blokovi, bez novo alokiranje. Sekoe slot se nuliра ednaš pri postavuvanje, `try_recv_batch` zatoa moze bezbedno da mu ja preda celoto kapacitet na jadrotо.
- Podesuvanje na offload: `set_gro` vklučuvа/isklučuvа spoyuvanje na priem, `gso_max_seg` javuva maksimalen teret za eden segмент (1 znači ne e poddržan), `set_tos_ecn` ja postavuva klasata na trafick što nosi ECN bit. Platformi što ne go poddržuvat go prifačaat baruvanje i go zadržuvат prvichnoto odnesuvanje, povicuvачot ne mora da ja detektira platformata.
- Neblokirashto prasneње: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` striktno vrašaat `None` samo kaj `WouldBlock` ili `EAGAIN`, site ostani rezultati (vklučuvaki tvari greški) se zavrtkani vo `Some`, reaktorot nema da gi tritira tvardite greški kako „privremeno nema podatoци" i da obiduva povtorno. `send_gso` i `try_send_gso` kaj doljina na segмент 0 se otfraат so `InvalidSegSize` i se vrašaat buferite; eden `try_send_gso` pokriuva najmnogu `BATCH_CAP` segmenti, podolgi buferi prodlujivat so vratieniот broj na bajtovi.

## Struktura na moduli

- `src/lib.rs`: Deklaracii na moduli i ramen re-export od korenот na crate.
- `src/error.rs`: Graniki za nespeh na `UdpError` – `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, i konverzija kon `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` i dvetе implementacii na grupna sopstvenost.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, gardi za zatvoruvanje i site patišta za praaње i priem.
- `examples/udp_batch.rs`: Celosna demonstracija na grupno praaње na 64 paketi, grupno prasneње i segmentirano praaње.

## Primer za koreštevane

sledniот celosno izvediv primer odgovara na `examples/udp_batch.rs`:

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

## Dizajnska pozadina

Propustot na multipath agregacija zavisi od dve raboti: kolu datagrami može da se odnesat so edno budeње i kolu može da se dostavi so eden sistemski povik. Paket-po-paket asinhronsko praaње i priem pri vrel bus plaša edno budeње na avtomat za sostojba za sekoe paket, grupniot interfejs gi sparkuva 64 datagrami vo eden sistemski povik, vo kombinacija so hardverska segmentacija (GSO na Linux, USO na Windows, `sendmsg_x` na macOS) i spoyuvanje na priem (GRO/URO/`recvmsg_x`), brojot na preneseni bajtovi po budedње se zgomnuva nekolikokratno.

Grupnite kontejneri zatoa se dizajnirani so fiksен gorn limit. `BATCH_CAP` e kompilatorska konstanta, doljinata na dvetе tabele na kontejnerite ne go nadminuva toj limit, razmerot na busot e ograničen na edno mesto. Prračkiot bat teretot i celnata adresa gi chuva vo dve paralelni tabele, adresata se zema po indeks, bez skok meѓu strukturi; priemniot bat za sekoe slot nosi eden metadatun, izvorna adresa, doljina na teret, doljina na offload segмент i ECN bit se vrašaat zaedno.

Priemnite slotovi direktno doagajat od 2KB klasata na jadreniot pul. MTU od 1500 bajta so protokolnо zaglaviye tocno se vklopuvat vo eden blok, pul-blokovite se rekriliraat meѓu busovi, pri stabelna sostojka priemet ne kreira heap alokacija. Sloto se nuliра pri postavuvanje, celoto kapacitet zatoa se inicijalizirani bajtovi, neblokirashtiot grupen priem može da mu preda surav slice na jadrotо bez neinicijalizirani chitaња.

Neblokirashtiot i asinhronskiot režim delat ista serija rački, razlikata e samo vo semantikata. Serijata `try_` striktno ja počitava „samo `WouldBlock`/`EAGAIN` e `None`", reaktorot pri realna greška ne e vovlečen vo povtorno obid; asinhronskiot interfejs prodluva da gi prenosi suspendiranjeto i budednieto. Povikuvačot može prvo da go prasni, a potea da cheka, namiruvajќi go brojot na budedња do ist red so busovite.

Рачете се линеарни. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` го предаваат единствениот сопственик, `close` и `into_connected` го земаат по вредност; деконструкторот преку `sock_drop` синхронизирано ослободува без алокација во нитта на повикувачот, експлицитното `close().await` чекате асинхроното затворање од страна на драјверот и вратува грешка, ниту едната патека не истекува дескриптори.
