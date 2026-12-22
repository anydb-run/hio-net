[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

UDP sloj u hio. Na osnuci soketa iz [hio_net](https://docs.rs/hio_net) i datagramskog drajverskog ugovora iz [hio_trait](https://docs.rs/hio_trait), pruža vezivanje pool-ova portova, povezane sokete, slanje i primanje u serijama od 64 paketa, podešavanje segmentacije i koalescencije offloada, kao i neblokerajući brzi put koji tokom intenzivnog bursta ne prekida korutinu.

Datagramski stek radi dve brzine. Asinhroni interfejs suspenduje zadatak i budi ga tek kad kernele napreduje; `try_` serija šalje samo jedan sistemski poziv i odmah vraća `None` kada je soket prazan. Isti set ručki pruža oba pristupa — reaktor može da upali desetine `try_` poziva i time isprazni red, a asinhrono čekanje uključuje tek kad je zaista prazno.

## Ključne karakteristike

- Kontinuirani bazen portova: `UdpSock::bind_pool` veže kontinuirane portove prema `cnt`. Kada je naveden port `P`, vezuju se redom `P, P+1, …`; kada je port 0, prvo se veže privremeni port, zatim se port izabrani od strane jezgra koristi za povezivanje preostalih slotova, pa portovi u bazenu uvek ostaju kontinuirani. Kada portovi budu iscrpljeni ili bilo koji slot ne uspe, sva već vezana soketa se sinkhrono oslobađaju, ne ostaje nijedan deskriptor.
- Preuzimanje ručke i proboj NAT-a: `UdpSock::from_std` direktno preuzima već vezani standardni soket, bez ponovnog otvaranja deskriptora — port i kernelno stanje odabrana u fazi bušenja ostaju nepromenjena; `from_unbound` preuzima ručku koja još nije registrovana. `connect` fiksira podrazumevanog partera, `into_connected` izdaje `ConnectedUdp` koji drži istu ručku i čuva adresu partera, pa u daljem slanju i primanju više nije potrebna adresa.
- Serijska obrada u jednom sistemskom pozivu: `UdpSendBatch` čuva parove tereta i ciljne adrese u serijama sa gornjom granicom `BATCH_CAP` (64), a `UdpRecvBatch` za svaki slot priprema upisivu bafer i jednu metadatu. Oba implementiraju ugovore o vlasništvu `UdpBatch` i `UdpBatchMut`; dok kernele drži teret, serijski kontejner se bezbedno može vratiti. Vraćeni brojač je broj paketa koje je kernele prihvatio i može biti manji od dužine reda; `drain_front` uklanja taj već poslati prefiks nakon čega se može nastaviti slanje preostalog dela, a serijsko slanje sa praznim redom odbija se sa `EmptyBatch` bez prenosa ka drajveru.
- Pool-ovani slotovi za primanje: `UdpRecvBatch::from_net_pool` uzima na zajam blokove klase `SizeClass::K2` (2 KB, jedan etarneti okvir plus protokoliski headeri) iz `NetBufPool` u kerneleu; u stabilnom burstu se vrće samo blokovi iz poola, bez nove alociracije. Svaki slot se jednom nuli pri popunjavanju, pa `try_recv_batch` može bezbedno da preda ceo kapacitet kerneleu.
- Podešavanje offloada: `set_gro` uključuje/isključuje koalescenciju primanja, `gso_max_seg` izveštava o maksimalnom teretu po segmentu (1 znači nepodržano), `set_tos_ecn` postavlja TOS bajt koji nosi ECN bitove. Platforme koje ne podržavaju primećuju zahtev i zadržavaju postojeće ponašanje; pozivaocu nije potrebno da detektuje platformu.
- Neblokerajuće praznjenje: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` strogo vraćaju `None` samo u slučaju `WouldBlock` ili `EAGAIN`; svi ostali rezultati (uključujući tvrde greške) upakovani su u `Some`, pa reaktor ne tumači tvrdu grešku kao „privremeno nema podataka" i ne ponavlja poziv. `send_gso` i `try_send_gso` odbijaju se sa `InvalidSegSize` i bafer se vraća kada je dužina segmenta 0; jedan poziv `try_send_gso` pokriva najviše `BATCH_CAP` segmenata, duži bafer se nastavlja prema vraćenom broju bajtova.

## Struktura modula

- `src/lib.rs`: Deklaracije modula i ravni re-eksport iz korena cratea.
- `src/error.rs`: Grane kvara `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` — kao i konverzije ka `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` i dve serijske implementacije ugovora o vlasništvu.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, stražar zatvaranja i svi putovi slanja i primanja.
- `examples/udp_batch.rs`: Kompletan primer slanja u serijama od 64, praznjenja serije i segmentisanog slanja.

## Primeri korišćenja

Sledeći kompletan, pokrenjiv primer odgovara `examples/udp_batch.rs`:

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

Propusna sposobnost multiputnog agregovanja zavisi od dve stvari: koliko datagrama jedno probuđenje odnese i koliko se može podneti jednim sistemskim pozivom. Asinhrono slanje i primanje paket po paket u intenzivnom burstu naplaćuje jedno probuđenje mašine stanja po paketu; serijski interfejs sabija 64 datagrama u jedan sistemski poziv, uz hardversku segmentaciju (GSO na Linuxu, USO na Windowsu, `sendmsg_x` na macOS-u) i koalescenciju primanja (GRO/URO/`recvmsg_x`), broj bajtova prenetih po probuđenju raste višestruko.

Serijski kontejneri su zato dizajnirani po fiksnom gornjem limitu. `BATCH_CAP` je konstanta u vreme kompilacije; dužine tabela oba kontejnera ne prelaze tu granicu, pa se veličina bursta kontroliše na jednom mestu. Serijsko slanje čuva teret i ciljne adrese u dve paralelne tabele, pristup se dešava po indeksu bez skoka između struktura; serijsko primanje daje svakom slotu jednu metadatu — izvorna adresa, dužina tereta, dužina offload segmenta i ECN bitovi vraćaju se odjednom.

Slotovi za primanje dolaze direktno iz 2KB klase u kerneleskom pool-u. MTU od 1500 bajtova plus protokoliski headeri tačno odgovara jednom bloku; blokovi poola ponovno se koriste između burstova, pa u stabilnom radu primanje ne generiše alociracije na heap-u. Slotovi se nuliraju pri popunjavanju, pa je ceo kapacitet bloka inicijalizovanih bajtova — neblokerajuće serisko primanje može da prede siroš rez kerneleu bez neinicijalizovanog čitanja.

Neblokerajuće i asinhrono koriste iste ručke; razlika je samo u semantici. `try_` serija strogo poštuje pravilo „samo `WouldBlock`/`EAGAIN` daje `None`", pa reaktor se pri stvarnoj grešci ne zavede u ponavljanje; asinhroni interfejs i dalje nosi suspendovanje i buđenje. Pozivaoc može prvo da prazni red, pa da čeka, time smanjujući broj probuđenja na red veličine broja burstova.

Ručke su linearne. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` i `from_unbound` prebacuju jedinstveno vlasništvo; `close` i `into_connected` preuzimaju po vrednosti; destruktor preko `sock_drop` sinkhrono oslobađa bez alokacija u pozivnom thread-u, a eksplicitno `close().await` čeka asinhrono zatvaranje drajvera i vraća grešku; nijedna od dve staze ne curi deskriptore.
