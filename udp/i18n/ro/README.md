[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Stratul UDP al hio. Construiește pe fundamentul de socket-uri din [hio_net](https://docs.rs/hio_net) și pe contractul de șofer de datagramă din [hio_trait](https://docs.rs/hio_trait), oferând legarea unei bănci de porturi, socket-uri conectate, trimitere/receptare în loturi de 64 de pachete, ajustare pentru segmentare și consolidare (offload), precum și o cale rapidă non-blocantă care nu comută corutine în timpul unor rafale intense.

Stiva de datagramă are două ritmuri. Interfața asincronă suspendă sarcina, așteptând ca nucleul să progreseze înainte de a o trezi; seria `try_` emite un singur apel de sistem și returnează imediat `None` când socket-ul este gol. Aceleași mănuiri oferă ambele în același timp, permițând reactorului să lanseze zeci de apeluri `try_` consecutiv pentru a epuiza coada, recursând la așteptare asincronă doar când este cu adevărat gol.

## Caracteristici principale

- Piscină de porturi continue: `UdpSock::bind_pool` leagă porturi consecutive conform valorii `cnt`. Când se specifică portul `P`, se leagă în ordine `P, P+1, …`; când portul este 0, se leagă mai întâi un port temporar, apoi se continuă legarea sloturilor următoare cu portul alocat de nucleu, astfel încât porturile din piscină rămân mereu consecutive. Când porturile se epuizează sau un slot eșuează, toate socketurile deja legate sunt eliberate sincron, fără a lăsa descriptori.
- Preluarea mănuirilor și traversarea de guri: `UdpSock::from_std` preia direct un socket standard deja legat, fără a redeschide descriptorul; portul și starea de nucleu alese în faza de traversare sunt păstrate intacte. `from_unbound` preia o mănuire care nu a fost încă înregistrată. `connect` fixează corespunzătorul implicit, iar `into_connected` înmânează un `ConnectedUdp` care deține aceeași mănuire; acesta din urmă reține adresa corespunzătorului, iar transmisiile ulterioare nu mai necesită trecerea adreselor.
- Procesare în lot cu un singur apel de sistem: `UdpSendBatch` stochează pe perechi sarcina și adresa destinației, cu `BATCH_CAP` (64) ca limită superioară; `UdpRecvBatch` pregătește pentru fiecare slot o zonă de memorie scriabilă și un înregistrare de metadate. Acestea implementează contractele de posesie `UdpBatch` și, respectiv, `UdpBatchMut`, permițând containerului de lot să se întoarcă în siguranță în timp ce nucleul deține sarcina. Numărătoarea returnată este numărul de pachete acceptate de nucleu, care poate fi mai mic decât lungimea cozii; `drain_front` elimină prefixul deja trimis, permitând continuarea trimiterii restului; trimiterea în lot a unei cozii goale este respinsă prin `EmptyBatch` fără a fi pasată mai departe către șofer.
- Sloturi de receptare din bancă: `UdpRecvBatch::from_net_pool` împrumută din `NetBufPool` intern blocuri de clasă `SizeClass::K2` (2 KB, un cadru Ethernet plus antete de protocol); în regim de rafale stabile se reciclează doar blocurile din bancă, fără alocări noi. Fiecare slot este zeroat o singură dată la încărcare, astfel `try_recv_batch` poate înmâna nucleului întreaga capacitate a blocului în mod sigur.
- Ajustare offload: `set_gro` activează/dezactivează consolidarea la receptare (GRO), `gso_max_seg` raportează sarcina maximă pe segment (1 = nesuportat), `set_tos_ecn` configurează octetul de clasă de trafic care conține biții ECN. Platformele nesuportate acceptă cererea și păstrează comportamentul anterior; apelantul nu trebuie să sondeze platforma.
- Epuizare non-blocantă: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` returnează `None` strict doar în caz de `WouldBlock` sau `EAGAIN`; toate celelalte rezultate (inclusiv erori grave) sunt encapsulate în `Some`, astfel reactorul nu va interpreta o eroare gravă ca „date temporar indisponibile" și nu va relua. `send_gso` și `try_send_gso` resping cu `InvalidSegSize` și restituie bufferul când lungimea segmentului este 0; o singură chemare `try_send_gso` acoperă cel mult `BATCH_CAP` segmente, iar bufferele mai lungi se continuă conform numărului de octeți returnați.

## Structura modulului

- `src/lib.rs`: declarații de moduli și re-export plat la rădăcina crate-ului.
- `src/error.rs`: ramurile de eroare `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` ale `UdpError`, precum și conversia la `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` și cele două implementări de posesie pentru lot.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, gardul de închidere și toate căile de trimitere/receptare.
- `examples/udp_batch.rs`: demonstrație completă de trimitere în lot de 64 de pachete, epuizare în lot și trimitere segmentată.

## Exemple de utilizare

Următorul exemplu complet, executabil, corespunde fișierului `examples/udp_batch.rs`:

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

## Contextul de proiectare

Puterea de procesare a agregării multi-cale depinde de două lucruri: câte datagrame se pot extrage la o singură trezire și câte se pot transmite la un singur apel de sistem. Transmisierea/receptarea asincronă pachet cu pachet, în timpul unei rafale intense, plătește o trezire a mașinii de stări pentru fiecare pachet; interfața de lot împinge 64 de datagrame într-un singur apel de sistem, combinat cu segmentare hardware (GSO pe Linux, USO pe Windows, `sendmsg_x` pe macOS) și consolidare la receptare (GRO/URO/`recvmsg_x`), numărul de octeți transportați per trezire crește de câteva ori.

Containerele de lot sunt, prin urmare, concepute cu o limită superioară fixă. `BATCH_CAP` este o constantă de compilare; lungimea tabelului ambelor containere nu depășește această valoare, iar scară rafalei este constrânsă într-un singur loc. Lotul de trimitere plasează sarcina și adresa destinației în două tabele paralele, adresarea fiind prin index, fără sărituri între structuri; lotul de receptare asociază fiecărui slot un înregistrare de metadate, aducând o singură dată adresa sursă, lungimea sarcinii, lungimea segmentului offload și biții ECN.

Sloturile de receptare provin direct din clasa de 2 KB a bancei interne. MTU-ul de 1500 de octeți plus antetele de protocol încap exact într-un bloc; blocurile din bancă sunt reciclate între rafale, iar în regim staționar receptarea nu produce alocări pe heap. Slotul este zeroat la încărcare, astfel întreaga capacitate a blocului conține octeți inițializați, iar receptarea non-blocantă în lot poate înmâna nucleului o felie crudă (slice) fără citiri neinițializate.

Non-blocant și asincron împart aceeași serie de mănuiri, diferența fiind doar semantică. Seria `try_` respectă strict regula „doar `WouldBlock`/`EAGAIN` returnează `None`", astfel reactorul nu va fi indus în eroare de a relua la o eroare reală; interfața asincronă continuă să gestioneze suspendarea și trezirea. Apelantul poate epuiza mai întâi și apoi aștepta, reducând numărul de treziri la aceeași ordine de mărime cu numărul de rafale.

Mănuirile sunt liniare. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` transmit un singur deținător, iar `close` și `into_connected` preiau pe valoare; distrugearea prin `sock_drop` eliberează sincron, fără alocări, în firul apelant, iar `close().await` explicit așteaptă închiderea asincronă a driverului și returnează erori — ambele căi nu scapă descriptori.
