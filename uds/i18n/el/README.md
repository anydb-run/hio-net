[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Το στρώμα Unix Domain Sockets της hio. Πάνω από τη διασύνθεση μονοπατιού `UdsDriver` της [hio_trait](https://docs.rs/hio_trait) παρέχει συνδεδεμένες ροές, ακουστές και μισά αναγνώσης/εγγραφής, ενοποιώντας επικοινωνίες εντός μηχανής, όπως τοπικό IPC και SSH Agent, σε έναν βρόχο εκδήλωσης μονού πυρήνα.

Η διασύνθεση αναγνωρίζει μόνο `Path`, χωρίς να αποκαλύπτει τύπους περιγραφóricos, δομές διευθύνσεων ή σταθερές πλατφόρμας· οι ικανότητες χαμηλού επιπέδου αναθέτονται εξ ολοκλήρου στον οδηγό, μέσα στο crate δεν υπάρχει ούτε μία γραμμή συνθήκης ορισμού πλατφόρμας και δεν υπάρχουν εξαρτήσεις από TCP, UDP, DNS, αρχεία ή πακέτα συγχρονισμού.

Η διαχείριση των handles βασίζεται στην κυριότητα: τα `connect`, `accept` και `accept_unbound` παραδίδουν handles που έχουν καταχωριστεί ή δεν έχουν ακόμη καταχωριστεί, το `close().await` αναμένει από το πρόγραμμα οδήγησης να ολοκληρώσει το κλείσιμο και επιστρέφει σφάλματα, ενώ η καταστροφή απελευθερώνει συγχρονικά το handle μέσω `sock_drop`, στο νήμα κλήσης και χωρίς καμία δέσμευση μνήμης. Τα δύο μισά που προκύπτουν από τον διαχωρισμό μοιράζονται τον ίδιο φύλακα και η σύνδεση κλείνει μόνο όταν καταστραφεί το τελευταίο μισό, οπότε δεν απαιτούνται ατομική καταμέτρηση ή κλειδώματα.

## Βασικά χαρακτηριστικά

- Δέσμευση μονοπατιού και παλιά μονοπάτια: τα `UnixListener::bind` και `bind_with_backlog` παραδίδουν απλώς το μονοπάτι στο `UdsDriver::uds_bind`. Αν μια παλιά εγγραφή μπορεί να επανακτηθεί το κρίνει ο οδηγός· αυτό το πακέτο δεν διαγράφει ποτέ τυφλά αρχεία, οπότε δεν υπερκαλύπτει σεζόκετ που ακούει ή άσχετο αρχείο.
- Δύο βρόχοι αποδοχής: το `accept_unbound` επιστρέφει χειριστήριο που δεν έχει ακόμα εγγραφεί, ο καλέσων μπορεί να το αναλάβει στον τρέχοντα πυρήνα ή πρώτα να το παραδώσει σε στρατηγική τοποθέτησης· το `accept` το αναλαμβάνει στον τρέχοντα πυρήνα· το `serve` επεξεργάζεται τις συνδέσεις σειριακά στην ίδια θέση· το `serve_concurrent` παράγει ένα καθήν στον τρέχοντα πυρήνα για κάθε σύνδεση, ώστε αργός επεξεργαστής να μην κρατάει πίσω τον βρόχο αποδοχής.
- Δανεισμός και διαχωρισμός διατήρησης: το `split` δανείζει `ReadHalf` και `WriteHalf` χωρίς να εκχωρεί μνήμη ή να αυξάνει αριθμό αναφορών· το `into_split` παραδίδει δύο μισά με δικαίωμα διατήρησης, καθένα κρατώντας τον κοινό φύλακα, ώστε ανάγνωση και εγγραφή να μπορούν να γίνονται ταυτόχρονα σε δύο καθήν και το χειριστήριο να κλείνει όταν αποσυνθεί το τελευταίο μισό. Το `OwnedReadHalf::reunite` ενώνει τα δύο μισά της ίδιας ροής πίσω σε `UnixStream`, ενώ ανάμιξη μεταξύ διαφορετικών ροών επιστρέφει `ReuniteError` με τα δύο μισά.
- Προαιρετική διέλευση χειριστήριων: όταν ο οδηγός υλοποιεί το `UdsHandlePassDriver`, τα `send_with_handle` και `recv_with_handle` μετακινούν ατομικά εγγενείς περιγραφóricos σε ένα μήνυμα, ώστε να παραδίδουν ανοιχτό αρχείο ή σεζόκετ σε διεργασία της ίδιας μηχανής.

## Δομή μονάδων

- `src/lib.rs`: Διαclarations μονάδων και ξαναεξαγωγές από τη ρίζα του crate.
- `src/error.rs`: Τα κλάδη αποτυχίας `Net`, `Io`, `Closed` του `UdsError`, καθώς και η μετατροπή σε `std::io::Error`.
- `src/stream.rs`: `UnixStream`, σύνδεση και ανάληψη ελέγχου, κλείσιμο, μεταβίβαση handles, καθώς και σύγχρονη απελευθέρωση handles κατά την καταστροφή.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` και οι δύο βρόχοι αποδοχής.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ο εσωτερικός κοινός φύλακας και `ReuniteError`.
- `examples/uds_agent.rs`: Απομίμηση αλληλεπίδρασης αίτημα-απόκριση SSH Agent με πλαίσια προθέματος μήκους.

## Παραδείγματα χρήσης

Το παρακάτω πλήρες και εκτελέσιμο παράδειγμα αντιστοιχεί στο `examples/uds_agent.rs`, εκτελείται σε καθοριστικό backend μνήμης και παρουσιάζει ταυτότητα συμπεριφοράς σε όλες τις πλατφόρμες:

```rust
//! Simulated SSH agent request and response over a Unix domain socket.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform. Every message is a `u32` big-endian length followed by
//! that many payload bytes, the framing a real agent uses.

use std::{error::Error, io, path::Path, rc::Rc};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{AsyncReadRent, AsyncWriteRent, DriverCfg};
use hio_uds::{UnixListener, UnixStream};

/// Length of the big-endian frame prefix.
const HEAD_LEN: usize = 4;

/// Payload of one simulated `SSH_AGENTC_SIGN_REQUEST`.
const REQUEST: &[u8] = b"sign this payload";

/// Local path of the simulated agent socket.
const AGENT_PATH: &str = "/tmp/hio_uds_agent_demo.sock";

/// Writes one length-prefixed frame.
async fn write_frame<S: AsyncWriteRent>(sink: &mut S, payload: &[u8]) -> io::Result<()> {
  let len = u32::try_from(payload.len()).expect("frame length fits u32");
  let mut framed = Vec::with_capacity(HEAD_LEN + payload.len());
  framed.extend_from_slice(&len.to_be_bytes());
  framed.extend_from_slice(payload);
  let (res, _buf) = sink.write_all(framed).await;
  res
}

/// Reads one length-prefixed frame.
async fn read_frame<S: AsyncReadRent>(src: &mut S) -> io::Result<Vec<u8>> {
  let (res, head) = src.read_exact(vec![0u8; HEAD_LEN]).await;
  res?;
  let len = usize::try_from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]))
    .expect("frame length fits usize");
  let (res, body) = src.read_exact(vec![0u8; len]).await;
  res?;
  Ok(body)
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // The path is bound once; the driver decides whether a stale entry may be
  // reclaimed, so a live agent is never replaced.
  let listener = UnixListener::bind(core.clone(), Path::new(AGENT_PATH))?;

  exec.block_on(async move {
    // The agent accepts one connection, answers the request and closes.
    let agent_task = spawn_local(async move {
      let mut agent = listener.accept().await?;
      let request = read_frame(&mut agent).await?;
      let mut response = vec![0x0e];
      response.extend_from_slice(&[0x42; 256]);
      write_frame(&mut agent, &response).await?;
      Ok::<_, io::Error>(request)
    });

    // The client connects and splits, so one direction writes while the other
    // reads the reply through the shared half.
    let client = UnixStream::connect(core, Path::new(AGENT_PATH)).await?;
    let (rd, wr) = client.into_split();
    let mut out = &wr;
    write_frame(&mut out, REQUEST).await?;
    let mut src = &rd;
    let response = read_frame(&mut src).await?;

    let request = agent_task.await??;
    assert_eq!(request, REQUEST);
    assert_eq!(response.len(), 257);
    println!("agent answered {} bytes", response.len());
    Ok::<(), io::Error>(())
  })?;
  Ok(())
}
```

## Φόντο σχεδιασμού

Οι τοπικές ροές δεν έχουν δικτυακή διεύθυνση, μόνο ένα μονοπάτι. Μετά την ενοποίηση της διεύθυνσης σε `Path`, ο καλέσων δεν χρειάζεται να γνωρίζει τύπους περιγραφóricos, τον τρόπο κωδικοποίησης του `sockaddr_un` ή σταθερές πλατφόρμας· δέσμευση, ακρόαση, αποδοχή και σύνδεση ανατίθενται όλα στο `UdsDriver`, οπότε μέσα στο crate δεν υπάρχει συνθήκη ορισμού πλατφόρμας.

Η σημασιολογία των παλιών μονοπατιών αφήνεται στον οδηγό, αφού μόνο αυτός γνωρίζει τους λόγους αποτυχίας δέσμευσης στην συγκεκριμένη πλατφόρμα. Το macOS και το Linux μπορούν πρώτα να διαχωρίσουν «κανείς δεν ακούει» από «το αρχείο εξακολουθεί να χρησιμοποιείται» μέσω μιας σύνδεσης ανίχνευσης, ενώ οι κανόνες του `AF_UNIX` στο Windows διαφέρουν· αν το `hio_uds` εκτέλεζε μόνο του `remove_file`, θα μπορούσε να διαγράψει ένα μονοπάτι που ακούει ή ένα άσχετο αρχείο.

Το κλείσιμο είναι γραμμικό. Το ρητό `close().await` αναμένει την ολοκλήρωση από το πρόγραμμα οδήγησης και επιστρέφει σφάλματα· η καταστροφή απελευθερώνει συγχρονικά το handle μέσω `sock_drop`, στο νήμα κλήσης και χωρίς καμία δέσμευση μνήμης, χωρίς να εξαρτάται από τον εκτελεστή, και καμία από τις δύο διαδρομές δεν προκαλεί διαρροή περιγραφέων. Ο διαχωρισμός πραγματοποιείται μόνο εντός ενός πυρήνα: τα δανεισμένα μισά είναι απλώς δύο κοινόχρηστες αναφορές· τα μισά κυριότητας μοιράζονται έναν φύλακα μέσω `Rc` και η απελευθέρωση γίνεται συγχρονικά κατά την καταστροφή του τελευταίου μισού. Οι κατευθύνσεις ανάγνωσης και εγγραφής είναι ανεξάρτητες μεταξύ τους, αλλά το επίπεδο ετοιμότητας διατηρεί μόνο έναν αναμένοντα ανά κατεύθυνση, επομένως δύο εργασίες δεν μπορούν να αναμένουν ταυτόχρονα την ίδια κατεύθυνση.
