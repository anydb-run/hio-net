[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Το στρώμα UDP του hio. Βασισμένο στη socket υποδομή του [hio_net](https://docs.rs/hio_net) και στη σύμβαση οδηγού πακέτων του [hio_trait](https://docs.rs/hio_trait), παρέχει σύνδεση πιστωτικού θύρων, συνδεδεμένα socket, μαζική αποστολή/λήψη 64 πακέτων, ρύθμιση εκφόρτωσης τμηματοποίησης και ενοποίησης, καθώς και μη-μπλοκάρουσα γρήγορη διαδρομή χωρίς εναλλαγή coroutine σε θερμό burst.

Η επιφάνεια πακέτων έχει δύο ταχύτητες. Η ασύγχρονη διεπαφή αναστέλλει το task, περιμένοντας την πρόοδο του πυρήνα πριν ξυπνήσει· η σειρά `try_` εκτελεί μόνο ένα system call, επιστρέφοντας αμέσως `None` όταν το socket είναι άδειο. Το ίδιο handle παρέχει και τα δύο· ο reactor μπορεί να εκτελέσει δεκάδες `try_` διαδοχικά για να εκκενώσει την ουρά, καταφεύγοντας σε ασύγχρονη αναμονή μόνο όταν είναι πραγματικά άδειο.

## Βασικά χαρακτηριστικά

- Συλλογή συνεχών θυρών: Το `UdpSock::bind_pool` δεσμεύει συνεχείς θύρες σύμφωνα με το `cnt`. Όταν καθοριστεί θύρα `P`, δεσμεύονται εν σειρά `P, P+1, …`. Όταν η θύρα είναι 0, δεσμεύεται πρώτα μία προσωρινή θύρα και οι επόμενες θέσεις δεσμεύονται στη συνέχεια με θύρες που επιλέγονται από τον πυρήνα, οπότε οι θύρες εντός της συλλογής παραμένουν πάντα συνεχείς. Όταν εξαντληθούν οι θύρες ή αποτύχει οποιαδήποτε θέση, όλες οι ήδη δεσμευμένες υποσυνδέσεις απελευθερώνονται ταυτόχρονα, χωρίς να αφήνονται περιγραφείς.
- Παράδοση handle και διάτρηση: `UdpSock::from_std` παραλαμβάνει άμεσα ήδη συνδεδεμένο standard socket χωρίς ξαναστοίχιση descriptor, διατηρώντας την επιλεγμένη θύρα και την κατάσταση του πυρήνα από το στάδιο διάτρησης· `from_unbound` παραλαμβάνει handle που δεν έχει ακόμα καταχωρηθεί. `connect` σταθεροποιεί τον προεπιλεγμένο αποδέκτη, `into_connected` παραδίδει `ConnectedUdp` που κατέχει το ίδιο handle, το οποίο αποθηκεύει τη διεύθυνση αποδέκτη, ώστε οι μετέπειες αποστολές/λήψεις να μην μεταδίδουν διεύθυνση.
- Μαζική επεξεργασία με ένα system call: `UdpSendBatch` αποθηκεύει φορτίο και διεύθυνση προορισμού σε ζεύγη με ανώτατο όριο `BATCH_CAP` (64), `UdpRecvBatch` ετοιμάζει για κάθε θέση ένα γραπτέο buffer και ένα μεταδεδομένο. Και τα δύο υλοποιούν αντίστοιχα τη σύμβαση ιδιοκτησίας `UdpBatch` και `UdpBatchMut`, ώστε το μαζικό δοχείο να μπορεί να επιστρέψει ασφαλώς ενώ ο πυρήνας κατέχει το φορτίο. Ο επιστρεφόμενος αριθμός είναι τα πακέτα που δέχτηκε ο πυρήνας, που μπορεί να είναι μικρότερος του μήκους ουράς· μετά από `drain_front` που αφαιρεί αυτό το ήδη αποσταλμένο πρόθεμα, μπορούν να συνεχίσουν με τα υπόλοιπα, και μαζική αποστολή άδειας ουράς απορρίπτεται ως `EmptyBatch` χωρίς να καταλήξει στον οδηγό.
- Πιστωτικές θέσεις λήψης: `UdpRecvBatch::from_net_pool` δανείζει μπλοκ από το εσωτερικό του πυρήνα `NetBufPool` κλάσης `SizeClass::K2` (2KB, ένα Ethernet frame με κεφαλίδες πρωτοκόλλου), ώστε σε σταθερό burst να ανακτώνται μόνο πιστωτικά μπλοκ χωρίς νέες 할ογές. Κάθε θέση μηδενίζεται μία φορά κατά το φόρτωμα, οπότε `try_recv_batch` μπορεί να παραδώσει ασφαλώς όλη τη χωρητικότητα στον πυρήνα.
- Ρύθμιση εκφόρτωσης: `set_gro` διακόπτει/ενεργοποιεί ενοποίηση λήψης, `gso_max_seg` αναφέρει το μέγιστο φορτίο ανά τμήμα (1 σημαίνει μη υποστήριξη), `set_tos_ecn` ρυθμίζει το byte traffic class που φέρει τα bits ECN. Μη υποστηριζόμενες πλατφόρμες δέχονται το αίτημα και διατηρούν την αρχική συμπεριφορά, ο καλούμενος δεν χρειάζεται να ελέγχει πλατφόρμα.
- Μη-μπλοκάρουσα εκκένωση: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` επιστρέφουν `None` αυστηρά μόνο σε `WouldBlock` ή `EAGAIN`, κάθε άλλο αποτέλεσμα (συμπεριλαμβανομένων σκληρών σφαλμάτων) πακετάρει σε `Some`, ώστε ο reactor να μην λαμβάνει σκληρά σφάλματα ως «προκαταβολικά δεδομένα» και να ξαναδοκιμάζει. `send_gso` και `try_send_gso` απορρίπτουν με `InvalidSegSize` και επιστρέφουν το buffer όταν το μέγεθος τμήματος είναι 0· ένα `try_send_gso` καλύπτει μέχρι `BATCH_CAP` τμήματα, μεγαλύτερα buffers συνεχίζουν κατά τα επιστρεφόμενα byte.

## Δομή μονάδας

- `src/lib.rs`: Δηλώσεις μονάδας και επίπεδη επανεκκίνηση ρίζας crate.
- `src/error.rs`: Κλάδοι σφάλματος `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` — και μετατροπή σε `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` και δύο υλοποιήσεις μαζικής ιδιοκτησίας.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, φρουρός κλεισίματος και όλες οι διαδρομές αποστολής/λήψης.
- `examples/udp_batch.rs`: Πλήρης παρουσίαση μαζικής αποστολής 64 πακέτων, μαζικής εκκένωσης και τμηματοποιημένης αποστολής.

## Παράδειγμα χρήσης

Το ακόλουθο πλήρες εκτελέσιμο παράδειγμα αντιστοιχεί στο `examples/udp_batch.rs`:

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

## Υπόβαθρο σχεδίασης

Η διαύλου πολυδιαδρομικής συσπής εξαρτάται από δύο things: πόσα πακέτα μπορεί να μεταφέρει μία ξύπνηση, και πόσα μπορεί να υποβάλει ένα system call. Διαδοχική ασύγχρονη αποστολή/λήψη σε θερμό burst πληρώνει μία ξύπνηση μηχανής κατάστασης ανά πακέτο· η μαζική διεπαφή συμπίεζει 64 πακέτα σε ένα system call, σε συνδυασμό με υλική τμηματοποίηση (GSO στο Linux, USO στο Windows, `sendmsg_x` στο macOS) και ενοποίηση λήψης (GRO/URO/`recvmsg_x`), τα byte ανά ξύπνηση πολλαπλασιάζονται.

Τα μαζικά δοχεία σχεδιάζονται με σταθερό ανώτατο όριο. `BATCH_CAP` είναι σταθερά compile-time, και τα δύο δοχεία δεν υπερβαίνουν αυτό το μήκος πίνακα, το burst scale περιορίζεται σε μία θέση. Το μαζικό αποστολής τοποθετεί φορτίο και διεύθυνση προορισμού σε δύο παράλληλους πίνακες, αναζητά διεύθυνση με δείκτη χωρίς πηδάρισμα μεταξύ δομών· το μαζικό λήψης δίνει σε κάθε θέση ένα μεταδεδομένο, διεύθυνση πηγής, μήκος φορτίου, μέγεθος τμήματος εκφόρτωσης και bits ECN επιστρέφουν μαζί.

Οι θέσεις λήψης προέρχονται απευθείας από την κλάση 2KB του πιστωτικού πυρήνα. 1500 byte MTU με κεφαλίδες πρωτοκόλλου χωρά ακριβώς σε ένα μπλοκ, τα πιστωτικά μπλοκ ανακτώνται μεταξύ burst, σε σταθερή κατάσταση η λήψη δεν παράγει heap allocation. Οι θέσεις μηδενίζονται κατά το φόρτωμα, οπότε όλη η χωρητικότητα είναι ήδη κατασκευασμένα byte, η μη-μπλοκάρουσα μαζική λήψη μπορεί να περάσει raw slice στον πυρήνα χωρίς ανεπεξέργαστη ανάγνωση.

Μη-μπλοκάρουσα και ασύγχρονη μοιράζονται το ίδιο handle batch, η διαφορά είναι μόνο στη σημασία. Η σειρά `try_` τηρεί αυστηρά «μόνο `WouldBlock`/`EAGAIN` είναι `None`», ο reactor δεν παραπλανάται σε retry όταν συναντά πραγματικό σφάλμα· η ασύγχρονη διεπαφή συνεχίζει να φέρει αναστολή και ξύπνηση. Ο καλούμενος μπορεί πρώτα να εκκενώσει και μετά να περιμένει, πιέζοντας τις ξυπνήσεις στην ίδια τάξη με τα burst.

Τα χειριστήρια είναι γραμμικά. Τα `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` παραδίδουν την αποκλειστική ιδιοκτησία, τα `close` και `into_connected` τα λαμβάνουν από τιμή. Η κατάστρωση μέσω `sock_drop` απελευθερώνει ταυτόχρονα με μηδενική κατανομή μνήμης στο νήμα κλήσης· μόνο το ρητό `close().await` αναμένει την ασύγχρονη απελευθέρωση από το οδήγιο και επιστρέφει σφάλμα. Καμία από τις δύο διαδρομές δεν διαρρέει περιγραφείς.
