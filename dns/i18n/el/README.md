# hio_dns

Το στρώμα ανάλυσης DNS του hio. Εκτελεί αναζητήσεις ονομάτων domain σε μονοπύρηνο ασύγχρονο runtime, χωρίς πλέον να ρίχνει συγχρονισμένες μπλοκάρουσες κλήσεις όπως το `getaddrinfo` σε θάλαμο νημάτων. Τα sockets προέρχονται από το [hio_net](https://docs.rs/hio_net), η σύμβαση οδηγού αποστολής-λήψης από το [hio_trait](https://docs.rs/hio_trait).

Το μήνημα ερωτήματος γράφεται σε σταθερό buffer στοίβα και η απάντηση αντισκοπιάζεται πάνω στο ίδιο το μήνημα· τα αποτελέσματα ανάλυσης αποκρυμίζονται εντός πυρήνα με βάση το TTL και παράλληλα ερωτήματα με το ίδιο όνομα στέλνουν μόνο ένα μήνημα δικτύου. Τα διπλού stack ονόματα τομέα αναλύονται παράλληλα για `A` και `AAAA` σύμφωνα με το RFC 8305 και στη συνέχεια ανταγωνίζονται για δημιουργία σύνδεσης με διασταυρωμένη λίστα διευθύνσεων.

Από προεπιλογή χρησιμοποιείται μόνο UDP. Με την ενεργοποίηση του χαρακτηριστικού `tcp`, προστίθενται τα `resolve_auto`, `connect_happy` και `connect_happy_with`, και οι περικομμένες απαντήσεις οδηγούν αυτόματα σε ερώτημα μέσω TCP.

## Αξιολόγηση απόδοσης

${ ./bench.md }

## Βασικά χαρακτηριστικά

- Κωδικοποίηση-αποκωδικοποίηση χωρίς heap: το `encode_query` γράφει το ερώτημα σε στοιβαδικό πίνακα 1232 bytes, συνυποβάλλοντας εγγραφή EDNS0 OPT που δηλώνει φορτίο UDP 1232 bytes· το `decode_reply` διαβάζει την απάντηση επί τόπου και παραλείπει το OPT. Οι συμπιεσμένοι δείκτες επιτρέπουν αποκλειστικά αυστηρά προς τα πίσω πηδητήματα, με οριακά στον αριθμό πηδητημάτων, στο όριο προορισμού και στο μήκος ονόματος· εχθρικοί κυκλικοί δείκτες αποδίδουν `PointerLoop` ή `MalformedPkt`.
- Στενός προσωρινός απορρήτιμος TTL: LRU διπλής λίστας με σταθερό όριο, τα slots επαναχρησιμοποιούνται από τη λίστα άδειων θέσεων και ο προσωρινός απορρήτιμος σταματά να μεγαλώνει όταν φτάσει το όριο. Κάθε είσοδος καταγράφει την απόλυτη στιγμή λήξης και ο-hook ανακύκλωσης 1 Hz καθαρίζει ληγμένες εισόδους.
- Συγχώνευση ερωτημάτων σε εξέλιξη: παράλληλα ερωτήματα με το ίδιο `(όνομα τομέα, τύπος)` μοιράζονται ένα `Notify`, μόνο ο πρώτος καλών προσπελάζει το δίκτυο και οι υπόλοιποι καλούντες διαβάζουν το ίδιο αποτέλεσμα μετά την ξύπνηση. Όταν ο ηγέτης ακυρωθεί, δημοσιεύεται επίσης αποτέλεσμα timeout ώστε οι μεταγενέστεροι να μην κρεμάσουν οριστικά.
- Διεκπαιδεύσιμο διπλού stack: ταυτόχρονη αναζήτηση `AAAA` και `A`. Όταν το `A` πετύχει πρώτο, το `AAAA` λαμβάνει παράθυρο εναρμόνισης 50 ms· όταν το `AAAA` πετύχει πρώτο, το `A` συνεχίζει την αναζήτηση, διότι μετά την αποτυχία όλων των προσπαθειών IPv6 μόνο η λίστα IPv4 μπορεί να χρησιμοποιηθεί ως αποδραπέτευμα. Όταν μία οικογένεια αποτύχει ή είναι κενή, η άλλη συνεχίζει μέχρι το δικό της timeout ερωτήματος — δεν παραιτείται πρόωρα λόγω αποτυχίας μίας οικογένειας. Στην έκταξη σύνδεσης, οι διευθύνσεις ταξινομούνται εναλλασσόμενες IPv6, IPv4, με εκκίνηση προσπαθειών σε διαστήματα 250 ms· όταν η μόνη εκκινούμενη προσπάθεια αποτύχει, επάγεται άμεσα η επόμενη διεύθυνση, η πρώτη επιτυχής σύνδεση ακυρώνει όλες τις ηττημένες εργασίες και ανακτά τα sockets τους.
- Δύο διαδρομές, UDP και TCP: οι κανονικές απαντήσεις περνούν από UDP, τα sockets του διαμεσολαβητή ονομάτων και τα buffer λήψης επαναχρησιμοποιούνται ανά διαμεσολαβητή· όταν είναι ενεργή η παράμετρος `tcp` και ο οδηγός υλοποιεί `TcpDriver`, οι απαντήσεις με σήμα αποκοπής αλλάζουν αυτόματα σε TCP ερωτήσεις με πρόθεμα μήκους δύο bytes.
- Ρυθμίσεις συστήματος: το `load_system_cfg` διαβάζει τα `/etc/resolv.conf` και `/etc/hosts` σε Unix· σε Windows διαβάζει το `%SystemRoot%\System32\drivers\etc\hosts` και προσθέτει πάντα τη διεύθυνση loopback του `localhost`. Όταν λείπουν αρχεία, υποχωρεί στο `127.0.0.1:53` και σε κενό πίνακα υπολογιστών, η συμπεριφορά παραμένει συνεπής σε περιβάλλοντα sandbox και Miri.

## Διάρθρωση αρχείων

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` και προστασία δείκτες συμπίεσης.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` και `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, πίνακας slots LRU και συγχώνευση ερωτημάτων σε εξέλιξη.
- `src/resolver/`: `Resolver`, υπεύθυνος για πίνακα υπολογιστών, cache, ερωτήσεις UDP και αποδραπέτευμα TCP· `mod.rs` κοινή κατάσταση και μοναδικό σημείο είσοδου ερωτήματος, `future.rs` τύπος επιστροφής έτοιμος-ή-εκκρεμής, `udp.rs` και `tcp.rs` οι δύο διαδρομές μεταφοράς αντίστοιχα.
- `src/eyeball.rs`: διασταύρωση διευθύνσεων, αγώνας ανάλυσης διπλού stack και αγώνας δημιουργίας σύνδεσης.
- `examples/dns_resolve.rs`: πλήρης επίδειξη ανάλυσης, διασταύρωσης διευθύνσεων και αγώνα.

## Χρήση και διεπαφή

Το ακόλουθο πλήρες εκτελέσιμο παράδειγμα αντιστοιχεί στο `examples/dns_resolve.rs`:

```rust
//! Ανάλυση ονόματος διπλού stack και εκκίνηση διεκπαιδεύσιμου αγώνα στις προκύπτοντες διευθύνσεις.
//!
//! Το πρόγραμμα εκτελείται σε ντετερμινιστικό backend μνήμης: ένα thread διαδραματίζει τον ρόλο διαμεσολαβητή ονομάτων, ο αναλύτης μέσω προσομοιωμένου
//! δικτύου ανταλλάσσει πραγματικά datagram, ο εκτελεστής προωθεί τον προσομοιωμένο χρόνο. Επομένως η σειρά output διευθύνσεων είναι συνεπής σε οποιοδήποτε
//! πλατφόρμα.
//!
//! Με την ενεργοποίηση `--features tcp`, το παράδειγμα εκτελεί επίσης ανάλυση και σύνδεση μέσω [`hio_dns::connect_happy`]·
//! πρώτα επαναλαμβάνει κομμένες απαντήσεις UDP μέσω TCP, στη συνέχεια εφαρμόζει τον ίδιο διεκπαιδεύσιμο αγώνα σύνδεσης.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  rc::Rc,
  time::Duration,
};

use hio_buf::{LocalBuf, LocalBufMut};
#[cfg(feature = "tcp")]
use hio_dns::connect_happy;
use hio_dns::{
  DnsCfg, EDNS_OPT_LEN, MAX_PKT_LEN, QType, Resolver, interleave_addr_li, race_connect,
};
use hio_exec::Executor;
use hio_mock::{MockDriver, MockSock};
use hio_net::{NetCore, SockOpt};
use hio_trait::{Domain, DriverCfg, IoResult, SockType, TcpDriver, UdpDriver};

/// Θύρα της παραδειμικής σύνδεσης.
const PORT: u16 = 8080;
/// TTL κάθε απάνσης που επιστρέφει ο παραδειμικός διακομιστής.
const TTL: u32 = 60;

/// Άνοιγμα και αναλαβή μη δεσμευμένου stream socket.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Δέσμευση datagram socket σε ephemeral θύρα loopback.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Συγκομιδή λέξης σημαδιών απάνσης, με προαιρετική θέση σημαδιού αποκοπής.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Επαναφορά ερωτήματος από `query`, μαζί με απάντηση διεύθυνσης loopback.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Το EDNS0 OPT στο τέλος του ερωτήματος δεν επαναφέρεται στην απάντηση.
  let question = &query[..query.len() - EDNS_OPT_LEN];
  let mut out = question.to_vec();
  out[2..4].copy_from_slice(&reply_flag(false, 0).to_be_bytes());
  out[6..8].copy_from_slice(&1u16.to_be_bytes());
  out[8..12].fill(0);
  let qtype_off = question.len() - 4;
  let qtype = u16::from_be_bytes([question[qtype_off], question[qtype_off + 1]]);
  out.extend_from_slice(&[0xC0, 0x0C]);
  out.extend_from_slice(&qtype.to_be_bytes());
  out.extend_from_slice(&1u16.to_be_bytes());
  out.extend_from_slice(&TTL.to_be_bytes());
  match ip {
    IpAddr::V4(v4) => {
      out.extend_from_slice(&4u16.to_be_bytes());
      out.extend_from_slice(&v4.octets());
    }
    IpAddr::V6(v6) => {
      out.extend_from_slice(&16u16.to_be_bytes());
      out.extend_from_slice(&v6.octets());
    }
  }
  out
}

/// Για `A` απάντηση `127.0.0.1`, για `AAAA` απάντηση `::1`, μέχρι να ριφεί ο βρόχος.
async fn serve(driver: Rc<MockDriver>, sock: MockSock) {
  loop {
    let (res, buf) = driver
      .udp_recv_from(&sock, LocalBufMut::with_cap(MAX_PKT_LEN))
      .await;
    let Ok((n, src)) = res else {
      continue;
    };
    let query = &buf.as_slice()[..n];
    let qtype_off = query.len() - 4 - EDNS_OPT_LEN;
    let qtype = u16::from_be_bytes([query[qtype_off], query[qtype_off + 1]]);
    let ip = if qtype == QType::Aaaa.code() {
      IpAddr::V6(Ipv6Addr::LOCALHOST)
    } else {
      IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let pkt = reply_pkt(query, ip);
    let _ = driver
      .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
      .await;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let (server, nameserver) = bind_udp(&core)?;
  let _server_task = exec.spawn(serve(Rc::clone(&driver), server));

  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(1);
  let resolver = Resolver::new(core.clone(), cfg);

  let listener = open_stream(&core)?;
  core
    .driver()
    .tcp_bind(&listener, SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)))?;
  core.driver().tcp_listen(&listener, 16)?;

  exec.block_on(async {
    let v4_li = resolver.resolve("example.com", QType::A).await?;
    let v6_li = resolver.resolve("example.com", QType::Aaaa).await?;
    println!("A    {v4_li:?}");
    println!("AAAA {v6_li:?}");

    let addr_li = interleave_addr_li(&v6_li, &v4_li, PORT);
    println!("race {addr_li:?}");
    let dial_core = core.clone();
    let sock = race_connect(addr_li, Duration::from_millis(250), move |addr| {
      let core = dial_core.clone();
      async move {
        let unbound =
          core.open_unbound(Domain::from_addr(addr), SockType::Stream, &SockOpt::new())?;
        let sock = unbound.adopt(core.driver())?;
        core.driver().tcp_connect(&sock, addr).await?;
        Ok(sock)
      }
    })
    .await?;
    println!("connected {:?}", core.driver().tcp_peer_addr(&sock)?);
    drop(sock);

    #[cfg(feature = "tcp")]
    {
      let (sock, peer) = connect_happy(&resolver, "example.com", PORT).await?;
      println!("happy {peer:?}");
      drop(sock);
    }
    Ok::<(), Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## Διεπαφή ανάλυσης

Το `Resolver::resolve` λαμβάνει τιμές με τη σειρά: πίνακας υπολογιστών, cache TTL, ενοποίηση εκκινούμενων, ερώτηση UDP, επιστρέφοντας λίστα διευθύνσεων `AddrList` του ζητούμενου τύπου (`SmallVec<[IpAddr; 4]>`, τυπικά μία έως τέσσερις διευθύνσεις χωρίς κατανομή heap). Τα ονόματα domain κανονικοποιούνται σε πεζά με αφαίρεση τελικού στίγματος· τα IP literals επιστρέφουν τον εαυτό τους απευθείας.

Το `Resolver::resolve_one` είναι συγχρονισμένη διερεύνηση μίας διεύθυνσης του ίδιου πίνακα υπολογιστών: όταν το όνομα έχει ήδη κανονικοποιηθεί και η εγγραφή αντιστοιχεί σε μία μόνο διεύθυνση της ζητούμενης οικογένειας, επιστρέφει `IpAddr` απευθείας χωρίς κατασκευή future, κατάλληλο για κλητήρες που γνωρίζουν ότι χρειάζονται μόνο μία διεύθυνση· σε κάθε άλλη περίπτωση επιστρέφει `None` και το `resolve` συνεχίζει να ελέγχει cache και δίκτυο.

Επιστρέφει `ResolveFuture`: hit στον πίνακα υπολογιστών μίας διεύθυνσης παραλείπει κανονικοποίηση ονόματος, αποθηκεύει μόνο τη μία διεύθυνση και συναρμολογεί την επιστροφή στον πρώτο poll, τόσο η αναζήτηση όσο και αυτή η συναρμολόγηση είναι inline στον κλητήρα· hit σε cache ή άλλες εγγραφές πίνακα υπολογιστών παράγουν επίσης το αποτέλεσμα άμεσα στον πρώτο poll· μόνο η πραγματική εκκίνηση ερωτήματος επιβαρύνει με κόστος boxing και μεταφοράς, και ο μηχανήτης κατάστασης δικτύου είναι εσφενδονισμένος ως trait object, ο τύπος future δεν φέρει πλέον το συγκεκριμένο type parameter του.

Το `Resolver::resolve_auto` είναι διαθέσιμο με την παράμετρο `tcp` ενεργή. Παρακολουθεί πρώτα την ίδια διαδρομή UDP, με λήψη σημαδιού αποκοπής αλλάζει αυτόματα σε ερώτηση TCP και γράφει το πλήρες αποτέλεσμα στον ίδιο cache· απαντήσεις όπου το kernel αποκόπτει υπέρμετρο datagram στον δικό του buffer (άρα χωρίς σήμα αποκοπής) αλλά δεν αναλύονται, επίσης διαβαίνουν σε TCP.

Το `connect_happy` αναλύει επίσης διπλού stack διευθύνσεις μέσω του `Resolver::resolve_auto`, οπότε οι περικομμένες απαντήσεις UDP συμπληρώνονται πρώτα μέσω TCP πριν εισέλθουν στο αγώνα δημιουργίας σύνδεσης.

Το `connect_happy_with` είναι η γενική μορφή της ίδιας διαδικασίας: εκτός από τον μηχανισμό επίλυσης, το όνομα τομέα και τη θύρα, δέχεται επίσης `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, με τον καλούντα να αποφασίζει πώς θα εγκαθιδρύεται η σύνδεση· η νικήτρια σύνδεση επιστρέφεται μαζί με τη διεύθυνσή της. Το `connect_happy` είναι απλώς μια ενσωματωμένη `dial` που χρησιμοποιεί το `NetCore` για να ανοίξει και να αναλάβει μια ροή TCP.

Το ρολόι του `Resolver<D, C = SystemClock>` μπορεί να αντικατασταθεί. Το `Resolver::new` χρησιμοποιεί το ρολόι συστήματος και την προεπιλεγμένη κρυφή μνήμη· το `Resolver::with_cache` δέχεται ένα `Rc<DnsCache<C>>` με προσαρμοσμένο ρολόι, διευκολύνοντας τις δοκιμές ή την κοινή χρήση υπαρχόντων αποτελεσμάτων· τα `core`, `cfg` και `cache` δανείζονται αντίστοιχα τον πυρήνα δικτύου, τις παραμέτρους διαμόρφωσης και την κρυφή μνήμη.

## Διεπαφή κωδικοποίησης-αποκωδικοποίησης

Το `QType` εκφράζει `A`, `AAAA` ή `TXT`. Το `encode_query` γράφει αναкурιαστικό ερώτημα με EDNS0 OPT στον πίνακα 1232 bytes του κλητήρα και επιστρέφει το μήκος· το `decode_reply` επιβεβαιώνει αριθμό συναλλαγής, bit απάνσης και συμπιεσμένους δείκτες, εξάγοντας σήμα αποκοπής, ελάχιστο TTL και εγγραφές διευθύνσεων. Το `decode_txt_li` αναλύει τις TXT εγγραφές του ίδιου μηνύματος.

## Διεπαφή διαμόρφωσης

Το `DnsCfg` αποθηκεύει τη λίστα διακομιστών ονομάτων, τον πίνακα φιλοξενίων, το όριο χρόνου ανά ζήτηση και τον αριθμό γυρίδων επαναφοράς. Προεπιλεγμένο όριο χρόνου 2 δευτερόλεπτα, δύο γυρίδια επαναφοράς. Το `with_host_map` δέχεται οποιαδήποτε τιμή που μετατρέπεται σε `AddrList`. Τα `HashMap<String, Vec<IpAddr>>` και το αποτέλεσμα του `parse_host_file` μπορούν να περαστούν απευθείας.

Τα `parse_resolv_conf` και `parse_host_file` είναι καθαρές συναρτήσεις ανάλυσης κειμένου που δεν προσεγγίζουν το σύστημα αρχείων. Το `load_system_cfg` διαβάζει τα αρχεία πλατφόρμας και γεμίζει τη διαμόρφωση· όταν τα αρχεία δεν υπάρχουν, διατηρείται ο server loopback και άδειος πίνακας ονομάτων.

## Διεπαφή προσωρινού απορρήτου

Το `DnsCache<C = SystemClock>` αποθηκεύει λίστες διευθύνσεων με κλειδί το `QueryKey`. Το `new` χρησιμοποιεί το ρολόι συστήματος, ενώ το `with_clock` δέχεται προσαρμοσμένο ρολόι· και τα δύο, όταν βρίσκονται ήδη εντός του πλαισίου του πυρήνα, καλούν το `enable_reclaim` για να καταχωρίσουν ένα άγκιστρο ανάκτησης 1 Hz. Το άγκιστρο διατηρεί μια ασθενή αναφορά μέσω του `hio_exec::WeakReclaim`, δεν παρατείνει τη διάρκεια ζωής της κρυφής μνήμης και απεγγράφεται κατά την εκτέλεση του `Drop`. Το `insert` πραγματοποιεί εγγραφή με TTL μετρημένο σε δευτερόλεπτα, το `get` διαβάζει και ανανεώνει τη σειρά LRU, ενώ το `evict_expired` καθαρίζει αμέσως τις ληγμένες εγγραφές· τα `now_ns`, `len` και `is_empty` χρησιμοποιούνται για παρακολούθηση.

## Διεπαφή αγώνα

Το `interleave_addr_li` παράγει εναλλακτική λίστα διευθύνσεων στόχου κατά IPv6 και IPv4.

Το `race_resolve` λύνει παράλληλα διευθύνσεις και των δύο οικογενειών. Όταν το `A` φθάσει πρώτο, το `AAAA` λαμβάνει χρόνο συμπλήρωσης 50 χιλιοστών του δευτερολέπτου. Όταν το `AAAA` φθάσει πρώτο, το `A` συνεχίζει να εκτελείται, διατηρώντας τη λίστα εναλλακτικής IPv4. Με ενεργοποιημένο το χαρακτηριστικό `tcp`, προσφέρεται επίσης το `race_resolve_auto`, που γίνεται αυτόματα εναλλακτική σε ζήτηση TCP όταν υπάρχει αποκοπή UDP.

Το `race_connect` ξεκινά διαδοχικά προσπάθειες σύνδεσης με τη δεδομένη διακοπή και ακυρώνει τα υπόλοιπα tasks μετά την επιστροφή του πρώτου επιτυχούς αποτελέσματος.

Το `connect_happy_with` είναι διαθέσιμο όταν είναι ενεργοποιημένο το χαρακτηριστικό `tcp` και συνδυάζει την επίλυση, την εναλλαγή διευθύνσεων και τον αγώνα ταχύτητας για την εγκαθίδρυση συνδέσεων σε μία κλήση· ο καλών παρέχει το `dial` και επιστρέφονται η νικήτρια σύνδεση και η διεύθυνση του απομακρυσμένου άκρου. Το `connect_happy` είναι η ενσωματωμένη έκδοσή του για TCP και επιστρέφει απευθείας το `D::Sock`.

## Λεπτομέρειες αξιολόγησης απόδοσης

${ ./bench/detail.md }
