[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

UDP sloj za hio. Gradi se na soketskoj osnovi [hio_net](https://docs.rs/hio_net) i ugovoru o datagram pokretaču [hio_trait](https://docs.rs/hio_trait), a pruža vezanje bazena portova, povezane sokete, zapremno slanje i primanje 64 paketa, podešavanje segmentacije i spajanja offload te neblokiranu brzu staz bez prebacivanja suživoti tijekom vrućih izbijanja.

Datagramska stoga ima dvije brzine. Asinkrono sučelje običava zadatak i budi ga tek kad jezgra napreduje; serija `try_` upošljava samo jedan sistemski poziv i odmah vraća `None` kad je soket prazn. Isti skup ručica nude obje, reaktor može uzastopno poslati desetine `try_` poziva da isprazni red i tek kad je zaista prazn pasti u asinkrono čekanje.

## Ključne značajke

- Kontinuirani portpool: `UdpSock::bind_pool` prema `cnt` vezuje uzastopne portove. Kada je zadan port `P`, vezuju se redom `P, P+1, …`; kada je port 0, prvo se veže privremeni port, zatim se port odabrani od kernela koristi za nastavak vezivanja sljedećih slotova, pa su portovi u poolu uvijek uzastopni. Kada se portovi iscrpe ili bilo koji slot ne uspije, svi vezani soketi sinkhrono se oslobađaju, bez ostavljanja deskriptora.
- Preuzimanje ručice i bušenje rupa: `UdpSock::from_std` izravno preuzima već vezani standardni soket, ne otvara opisnik ponovno, portovi odabrani tijekom faze bušenja i stanje jezgre ostaju nepromijenjeni; `from_unbound` preuzima ručicu koja još nije registrirana. `connect` fiksira zadanog krajnjeg, `into_connected` isporučuje `ConnectedUdp` koji drži istu ručicu, on pamti adresu krajnjeg, kasniji slanje i primanje ne prenoše više adresu.
- Zapremani u jednom sistemskom pozivu: `UdpSendBatch` čuva opterećenja i adrese primatelja u paru prema gornjoj granici `BATCH_CAP` (64), `UdpRecvBatch` priprema za svako mjesto jednu upisnu međupamet i jedan metapodatak. Oba implementiraju ugovore vlasništva `UdpBatch` i `UdpBatchMut`, dok jezgra drži opterećenje zapremni kontejner se može sigurno vratiti. Vračen broj je broj paketa koje je jezgra prihvatila, može biti manji od duljine reda; nakon `drain_front` uklanja se taj poslan prefiks i može se nastaviti slanje ostataka, slanje praznog zapremnja odbija se s `EmptyBatch` bez proslijeđenja pokretaču.
- Bazenski primaći mjesta: `UdpRecvBatch::from_net_pool` pozajmi bloke razine `SizeClass::K2` (2 KB, jedan Ethernet okvir s protokolnim zaglavljem) iz jezgrenog `NetBufPool`, tijekom stabilnih izbijanja vraćaju se samo bazenski blokov, bez daljnjih dodijeljenja. Svako mjesto se nuli jednom pri učitavanju, `try_recv_batch` zato može sigurno predati cijeli kapacitet jezgri.
- Podešavanje offloada: `set_gro` uključuje/isključuje spajanje primanja, `gso_max_seg` izvjешtava maksimalno opterećenje jednog segmenta (1 znači nepodržano), `set_tos_ecn` postavlja bajt klase prometa s ECN bitom. Nepodržane platforme prihvaće zahtjev i zadržavaju ponašanje, pozivniku nije potrebna otkrivanja platforme.
- Neblokirano ispražnjenje: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` strogo vraćaju `None` samo kod `WouldBlock` ili `EAGAIN`, svi ostali rezultati (uključujući tvrdne pogreške) upakirani su u `Some`, reaktor ne tumači tvrdne pogreške kao "privremeno nema podataka" i ne ponovljava. `send_gso` i `try_send_gso` odbijaju s `InvalidSegSize` i vraćaju međupamet kad je duljina segmenta 0; jedno `try_send_gso` pokriva najviše `BATCH_CAP` segmenata, duže međupameti nastavljaju se slati prema vraćenom broju bajtova.

## Struktura modula

- `src/lib.rs`: deklaracije modula i ravna preusmjeravanja korijena crate-a.
- `src/error.rs`: grane neuspjeha `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, te pretvorba u `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` i dvije zapremne implementacije vlasništva.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, čuvar zatvaranja i svi staze slanja i primanja.
- `examples/udp_batch.rs`: potpuna demonstracija zapremenog slanja 64 paketa, zapremenog ispražnjenja i segmentiranog slanja.

## Primjer upotrebe

Sljedeći potpun pokretan primjer odgovara `examples/udp_batch.rs`:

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

## Pozadina dizajna

Propusnost višestrukih putova ovisi o dvije stvari: koliko datagrama se može odnijeti jednim buđenjem i koliko se može predati jednim sistemskim pozivom. Paketi-paket asinkrono slanje i primanje naplaćuje jedno buđenje stanja mašine po paketu tijekom vrućih izbijanja, zapremna sučelja ugradi 64 datagrama u jedan sistemski poziv, uz hardversku segmentaciju (GSO na Linuxu, USO na Windowsu, `sendmsg_x` na macOS) i spajanje primanja (GRO/URO/`recvmsg_x`), broj bajtova po buđenju raste višeputno.

Zapremni kontejneri zato su projektirani s fiksnom gornjom granicom. `BATCH_CAP` je konstanta u vrijeme kompilacije, tablice oba kontejnera ne premašuju ga, skala izbijanja ograničena je na jednom mjestu. Slanja zapremni čuva opterećenja i adrese primatelja u dvije paralelne tablice, uzima adresu po indeksu bez skakanja između struktura; primaći zapremni dodaje jedan metapodatak za svako mjesto, adresa izvora, duljina opterećenja, duljina offload segmenta i ECN bit vraćaju se odjednom.

Primaći mjesta dolaze izravno iz jezgrenog bazena na razini 2 KB. MTU od 1500 bajtova s protokolnim zaglavljem točno upada u jedan blok, bazenski blokov se ponovno koriste izbijanje za izbijanjem, u stabilnom stanju primanje ne proizvodi dodjeljenja spon. Mjesto se nuli pri učitavanju, cijeli kapacitet je zato inicijaliziranih bajtova, neblokiran zapremni primanje može predati gola rezice jezgri bez neinicijaliziranog čitanja.

Neblokirano i asinkrono dijele isti skup ručica, razlika je samo u semantici. Serija `try_` strogo poštuje "samo `WouldBlock`/`EAGAIN` je `None`", reaktor koji naiđe na stvarnu pogrešku ne bude zaveden da ponovljava; asinkrono sučelje nastavlja odrađivati običanje i buđenje. Pozivnik može prvo ispražniti, tek onda čekati, čime se broj buđenja svede na isti red veličine kao broj izbijanja.

Handle su linearni. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` i `from_unbound` predaju jedinstvenog vlasnika, `close` i `into_connected` uzimaju po vrijednosti; destrukcija kroz `sock_drop` vrši sinkhrono oslobađanje bez alokacije u pozivačkom threadu, eksplicitni `close().await` čeka asinkrono zatvaranje drajvera i vraća pogrešku; niti jedna od dviju staza ne uzrokuje curenje deskriptora.
