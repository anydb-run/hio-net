[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Strato UDP di hio. Si poggia sulla base socket di [hio_net](https://docs.rs/hio_net) e sul contratto di driver datagramma di [hio_trait](https://docs.rs/hio_trait), offrendo binding di pool di porte, socket connessi, invio e ricezione in batch di 64 pacchetti, tuning di offload per segmentazione e coalescing, oltre a un fast path non bloccante che non commuta coroutine durante i burst intensi.

Lo stack datagramma opera a due velocità. L'interfaccia asincrona sospende il task e lo riattiva quando il kernel fa avanzamento; la serie `try_` emette un'unica system call e restituisce immediatamente `None` quando la socket è vuota. Lo stesso set di handle mette a disposizione entrambe le modalità: il reattore può lanciare in sequenza una ventina di `try_` per svuotare la coda e ricorrere all'attesa asincrona solo quando è effettivamente vuota.

## Caratteristiche principali

- Pool di porte consecutive: `UdpSock::bind_pool` esegue il bind di `cnt` porte consecutive. Quando viene specificata la porta `P`, esegue il bind in sequenza di `P, P+1, …`; quando la porta è 0, esegue prima il bind di una porta effimera, quindi utilizza la porta scelta dal kernel per il bind degli slot successivi, così le porte del pool sono sempre consecutive. Se le porte si esauriscono o il bind di uno qualsiasi degli slot non riesce, tutti i socket già associati vengono rilasciati in modo sincrono, senza lasciare descrittori aperti.
- Presa in consegna degli handle e hole punching: `UdpSock::from_std` prende in consegna direttamente una socket standard già bound, senza riaprire il descriptor; le porte selezionate nella fase di hole punching e lo stato del kernel restano invariati. `from_unbound` prende in consegna handle non ancora registrati. `connect` fissa il peer predefinito, `into_connected` restituisce un `ConnectedUdp` che detiene lo stesso handle, il quale memorizza l'indirizzo del peer: i successivi invii e ricezioni non richiedono più la trasmissione dell'indirizzo.
- Batch con una singola system call: `UdpSendBatch` memorizza coppie di payload e indirizzo di destinazione con un limite di `BATCH_CAP` (64), mentre `UdpRecvBatch` prepara per ogni slot un buffer scrivibile e una record di metadati. I due implementano rispettivamente i contratti di ownership di `UdpBatch` e `UdpBatchMut`: durante la detenzione del payload da parte del kernel, il contenitore batch può tornare in sicurezza. Il conteggio restituito è il numero di pacchetti accettati dal kernel, che può essere inferiore alla lunghezza della coda; `drain_front` rimuove il prefisso già inviato, consentendo di continuare con il resto; l'invio batch su coda vuota viene rifiutato con `EmptyBatch` e non viene propagato al driver.
- Slot di ricezione a pool: `UdpRecvBatch::from_net_pool` ottiene in prestito dal `NetBufPool` in-kernel blocchi della classe `SizeClass::K2` (2 KB, un frame Ethernet più le intestazioni di protocollo); sotto burst stabili si recuperano solo i blocchi del pool, senza nuove allocazioni. Ogni slot viene azzerato una volta al momento del caricamento, così `try_recv_batch` può consegnare in sicurezza l'intera capacità del blocco al kernel.
- Tuning degli offload: `set_gro` attiva o disattiva il coalescing in ricezione, `gso_max_seg` riporta il payload massimo per singolo segmento (1 indica non supportato), `set_tos_ecn` imposta il byte di classe di traffico che ospita i bit ECN. Le piattaforme non supportate accettano la richiesta e mantengono il comportamento originale, senza che il chiamante debba rilevare la piattaforma.
- Svuotamento non bloccante: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` restituiscono `None` esclusivamente in caso di `WouldBlock` o `EAGAIN`; tutti gli altri esiti (compresi gli errori hard) sono racchiusi in `Some`, in modo che il reattore non li confonda con "dato non ancora disponibile" e non ritenti. `send_gso` e `try_send_gso` rifiutano con `InvalidSegSize` e restituiscono il buffer quando la lunghezza del segmento è 0; una singola chiamata a `try_send_gso` copre al massimo `BATCH_CAP` segmenti, e buffer più lunghi vengono continuati in base al numero di byte restituito.

## Struttura dei moduli

- `src/lib.rs`: dichiarazioni dei moduli e re-export flat alla radice della crate.
- `src/error.rs`: rami di errore di `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` — e la conversione in `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` e le due implementazioni di ownership batch.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, guardia di chiusura e tutti i percorsi di invio e ricezione.
- `examples/udp_batch.rs`: demo completa di invio batch di 64 pacchetti, svuotamento batch e invio a segmenti.

## Esempi di utilizzo

Il seguente esempio completo ed eseguibile corrisponde a `examples/udp_batch.rs`:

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

## Contesto del design

Il throughput dell'aggregazione multi-path dipende da due fattori: quanti datagramma un singolo wakeup può trasferire e quanti ne può sottoporre una singola system call. L'invio e la ricezione asincroni pacchetto-per-pacchetto pagano un wakeup della state machine per ogni pacchetto sotto burst intensi; l'interfaccia batch spinge 64 datagramma in una sola system call e, abbinata alla segmentazione hardware (GSO su Linux, USO su Windows, `sendmsg_x` su macOS) e al coalescing in ricezione (GRO/URO/`recvmsg_x`), moltiplica i byte trasferiti per unità di wakeup.

I contenitori batch sono dunque progettati con un limite fisso. `BATCH_CAP` è una costante a tempo di compilazione e la lunghezza delle tabelle di entrambi i contenitori non la supera: la scala del burst è vincolata in un unico punto. Il batch di invio pone payload e indirizzi di destinazione in due tabelle parallele, recuperando l'indirizzo per indice senza salti tra strutture; il batch di ricezione associa a ogni slot una record di metadati che riporta in un colpo solo indirizzo sorgente, lunghezza del payload, lunghezza del segmento offload e bit ECN.

Gli slot di ricezione provengono direttamente dalla classe 2 KB del pool in-kernel. Un MTU di 1500 byte più le intestazioni di protocollo rientra esattamente in un blocco: i blocchi del pool vengono recuperati ripetutamente tra un burst e l'altro, e in regime stazionario la ricezione non genera allocazioni sulla heap. Ogni slot viene azzerato al momento del caricamento, così l'intera capacità del blocco è composta da byte inizializzati e la ricezione batch non bloccante può consegnare slice grezze al kernel senza letture di memoria non inizializzata.

Non bloccante e asincrono condividono lo stesso set di handle; la differenza sta solo nella semantica. La serie `try_` rispetta rigorosamente "solo `WouldBlock`/`EAGAIN` restituisce `None`", così il reattore non viene ingannato da errori reali in un retry; l'interfaccia asincrona continua a gestire sospensione e wakeup. Il chiamante può prima svuotare e poi attendere, comprimendo il numero di wakeup alla stessa ordine di grandezza del numero di burst.

Gli handle sono lineari. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` e `from_unbound` cedono la proprietà esclusiva, mentre `close` e `into_connected` consumano l'handle per valore; il distruttore, tramite `sock_drop`, esegue il rilascio in modo sincrono e senza allocazioni nel thread chiamante, mentre solo la chiamata esplicita a `close().await` attende la chiusura asincrona da parte del driver e restituisce eventuali errori. Nessuno dei due percorsi comporta perdite di descrittori.
