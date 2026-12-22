[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Η στρώση TCP του hio. Επάνω στο θεμέλιο των σόκετ του [hio_net](https://docs.rs/hio_net) παρέχει γραμμικό κατασκευαστή σόκετ, ακροατή, συνδεδεμένη ροή και διασπασμένα ημίκοιλα, συγκεντρώνοντας δέσμευση, σύνδεση, λήψη και αποστολή σε μονοπύρη βρόχο συμβάντων.

Η διεπαφή σχεδιάζεται γύρω από την ιδιοκτησία: οι μέθοδοι ρύθμισης καταναλώνουν και επιστρέφουν τον κατασκευαστή, τα `bind`, `listen`, `connect` μεταδίδουν τη χερούλα με τιμή, τα δύο διασπασμένα ημίκοιλα μοιράζονται τον ίδιο deskriptor και κλείνουν τη σύνδεση κατά τη διάλυση του τελευταίου ημικοίλου. Έτσι το ίδιο σόκετ δεν εγγράφεται ποτέ δύο φορές και ανάμεσα στα ημίκοιλα δεν απαιτούνται ατομικοί μετρητές ούτε κλειδαριές.

Το κλείσιμο ακολουθεί δύο διαδρομές: το ρητό `close().await` περιμένει την ολοκλήρωση του οδηγού και επιστρέφει σφάλμα κλεισίματος· η καταστροφή, μέσω `sock_drop`, ελευθερώνει συγχρονικά τον φορέα στον κύριο νήμα με μηδενική καταχώρηση μνήμης, χωρίς να εμποδίζει τον κύκλο γεγονότων.

## Βασικά χαρακτηριστικά

- Δέσμευση επανάχρησης τύπου hole-punching: το `TcpSock` ρυθμίζει τις επιλογές επανάχρησης μέσω `set_reuse_addr` και `set_reuse_port`. Το `bind` ανοίγει και δεσμεύει την τοπική διεύθυνση· το `connect` επιτελεί τη σύνδεση απευθείας στο ήδη δεσμευμένο φορέα, με το τοπικό θύρα να παραμένει σταθερό πριν και μετά τη σύνδεση. Σε περίπτωση μη δέσμευσης, το `connect` ανοίγει νέους φορείς διαδοχικά με βάση τις υποψήφιες διευθύνσεις· η αποτυχημένη προσπάθεια ελευθερώνεται συγχρονικά πριν δοκιμαστεί η επόμενη· το `connect_with` μεταφέρει το πρώτο φορτίο παράλληλα με το handshake και επιστρέφει τον buffer σε όλες τις διαδρομές αποτυχίας.
- Διπλή λειτουργία ακρόασης: το `TcpListener::bind_reused` ενεργοποιεί ταυτόχρονα επαναχρησιμοποίηση διεύθυνσης και θύρας, ώστε πολλοί πυρήνες να δεσμεύουν την ίδια διεύθυνση και το kernel να κατανέμει τις νέες συνδέσεις στις αντίστοιχες ουρές. Το `TcpListener::bind` ενεργοποιεί μόνο επαναχρησιμοποίηση διεύθυνσης, επιτρέποντας σε επανεκκινούμενο διακομιστή να ανακτήσει άμεσα την αρχική θύρα. Το `accept_unbound` επιστρέφει χερούλα που δεν έχει εγγραφεί ακόμα, το `accept` αναλαμβάνει στον τοπικό πυρήνα, το `serve` επεξεργάζεται ακολουθιακά επί τοποθε, και το `serve_concurrent` δημιουργεί μια εργασία τοπικού πυρήνα για κάθε σύνδεση. Με ενεργοποιημένο το χαρακτηριστικό `mesh`, το `serve_dispatch` παραδίδει τον άδεσμο χερούλα στο `SockCorePort`, και μια στρατηγική τοποθέτησης τον στέλνει στον πυρήνα εργασίας με ελάχιστο φορτίο.
- Συμπυκνωμένη ροή και χειρισμένη λήψη: το `TcpStream` δεν κατέχει buffer του kernel όταν είναι σε ρηξογώνιο. Η χερούλα, ο κοινός οδήγος και ιδιοκτήτης δεξαμενής και ένα προαιρετικό παράθυρο λήψης χωράνε σε κατάσταση λιγότερη από 128 byte. Το `recv_managed` ενοικάζει μπλοκ από τη δεξαμενή του οδηγού, τα `AsyncReadManaged::fill_buf` και `consume` διαβάζουν απευθείας σε αυτό το μπλοκ και το επιστρέφουν μόλις το παράθυρο αδειάσει.
- Γραφή zero-copy κατόπιν αιτήματος: το `AsyncWriteRent::write` ακολουθεί πάντα τη συνήθη διαδρομή αποστολής· το `write_zc` επιλέγει ρητά zero-copy και, όταν το φορτίο φτάσει στο `SEND_ZC_THRESHOLD` (4096 bytes), παραπέμπεται στην zero-copy αποστολή του οδηγού. Τα μικρότερα φορτία συνεχίζουν να αντιγράφονται στο kernel, αποφύγοντας το κόστος εγγραφής και callback ολοκλήρωσης για μικρά frames.
- Μη-ατομικό διπλής κατεύθυνσης με δύο ημίκοιλα: το `split` δανείζει `ReadHalf` και `WriteHalf`, χωρίς απομόρφωση και χωρίς αύξηση μετρητή αναφοράς. Το `into_split` παραδίδει δύο ημίκοιλα ιδιοκτησίας, καθένα κατέχον κοινό φύλακα, ώστε ανάγνωση και γραφή να γίνονται ταυτόχρονα, και η χερούλα να κλείνει κατά τη διάλυση του τελευταίου ημικοίλου. Το `OwnedReadHalf::reunite` ενώνει τα δύο ημίκοιλα της ίδιας ροής ξανά σε `TcpStream`, μεταφέροντας το ανεκφράστω παράθυρο λήψης. Ζευγάρισμα διασταύρωσης ροών επιστρέφει `ReuniteError` με τα δύο ημίκοιλα.

## Πύλη χαρακτηριστικών

| Χαρακτηριστικό | Κατάσταση | Λειτουργία                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Προεπιλεγμένη δομή | Χωρίς χαρακτηριστικά | Τοπική δέσμευση, σύνδεση, ακρόαση, διάσπαση και αποστολή/λήψη, χωρίς εξάρτηση από [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Μη προεπιλεγμένο | Προσθέτει `TcpListener::serve_dispatch` και `TcpError::Mesh`, εισάγοντας εξάρτηση από [hio_mesh](https://docs.rs/hio_mesh) |

## Δομή μονάδων

- `src/lib.rs`: Δηλώσεις μονάδων και επανεξαγωγές από τη ρίζα του crate.
- `src/error.rs`: Οι κλάδοι αποτυχίας του `TcpError` — `Net`, `Io`, `Closed`, `ManagedPending` και `Mesh` — και η μετατροπή προς `std::io::Error`.
- `src/sock.rs`: Κατασκευαστής `TcpSock` και διαδρομές δέσμευσης και σύνδεσης.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` και τρεις βρόχοι αποδοχής.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, χειρισμένο παράθυρο λήψης και προσαρμοστική αποστολή.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, εσωτερικός κοινός φύλακας και `ReuniteError`.
- `examples/tcp_echo.rs`: Πλήρης επίδειξη επαναχρησιμοποιημένης ακρόασης, διάτρησης δέσμευσης, ημικοίλου αντανακλαστικής απάντησης και χειρισμένης ανάγνωσης.

## Παραδείγματα χρήσης

Το ακόλουθο πλήρες εκτελέσιμο παράδειγμα αντιστοιχεί στο `examples/tcp_echo.rs`:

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

## Σχεδιαστικό υπόβαθρο

Ο deskriptor μπορεί να εγγραφεί μόνο μία φορά· αυτός ο περιορισμός καθορίζει το σχήμα της διεπαφής. Το `bind` του `TcpSock` καταναλώνει και επιστρέφει τον εαυτό του. Απέναντι σε ήδη δεσμευμένη τιμή, η επανα-δέσμευση επιστρέφει `InvalidInput`. Τα `listen` και `connect` αποσύρουν τη χερούλα με τιμή, ώστε ο κληθείς να μην μπορεί να συνεχίσει τη χρήση μετά τη μεταβιβάση. Τα τρία βήματα της διάτρησης έχουν κατασταλεί σε: επιλογή επαναχρησιμοποίησης, δέσμευση τοπικής διεύθυνσης, σύνδεση στο αντίπαλο.

Όταν οι ακροατές δεσμεύουν την ίδια διεύθυνση, το kernel φροντίζει να κατανέμει τις νέες συνδέσεις σε διαφορετικές ουρές, ώστε η κατανομή μεταξύ πυρήνων να μην παράγει ούτε μία μετακίνηση δεδομένων. Το `accept_unbound` επιστρέφει χερούλα που δεν έχει εγγραφεί, ώστε η στρατηγική τοποθέτησης να βλέπει τον προορισμό πριν κανένας πυρήνας αναλάβει. Το `serve_dispatch` παραδίδει τη χερούλα απευθείας στον πυρήνα εργασίας, εξοικονομώντας την εγγραφή πρώτα στον πυρήνα λήψης και στη συνέχεια μετακίνησης.

Η ροή οφείλει τον buffer του kernel μέχρι να χρειαστεί πραγματικά. Ο διαχειριζόμενος λάμβανα χρησιμοποιεί μπλοκ από την πισίνα για μία ανάγνωση· όταν καταναλωθεί το παράθυρο, επιστρέφεται αμέσως· τα αδρανή συνδέσεις δεν καταλαμβάνουν μπλοκ. Η συνηθισμένη ανάγνωση συνεχίζει να δανείζεται τον buffer του κλητή. Η zero-copy αποστολή απαιτεί εγγραφή μνήμης και αναμονή ολοκλήρωσης· ο σταθερός κόστος σε μικρά φορτία δεν συμφέρει, οπότε το `write_zc` εναλλάσσεται μεταξύ zero-copy και αντίγραφου βάσει `SEND_ZC_THRESHOLD`. Το `AsyncWriteRent::write` δεν συμμετέχει σε αυτήν την εναλλαγή και ακολουθεί πάντα τη συνήθη αποστολή.

Ο διαχωρισμός συμβαίνει αποκλειστικά εντός μονοπύρηνου. Το δανεισμένο μισό δεν διατηρεί αριθμό αναφοράς· το ιδιοκτήσιμο μισό μοιράζεται έναν φύλακα μέσω `Rc` και, όταν καταστραφεί το τελευταίο μισό, ο φύλακας ελευθερώνεται συγχρονικά. Οι κατευθύνσεις ανάγνωσης και γραφής είναι ανεξάρτητες, αλλά το επίπεδο ετοιμότητας διατηρεί μόνο έναν αναμενόμενο ανά κατεύθυνση· δύο εργασίες δεν μπορούν να περιμένουν ταυτόχρονα την ίδια κατεύθυνση. Ο φύλακας ελευθερώνει συγχρονικά τον φορέα μέσω `sock_drop` στο νήμα κλήσης, χωρίς καταχώρηση εργασίας, χωρίς εξάρτηση από executor και χωρίς διαρροή.
