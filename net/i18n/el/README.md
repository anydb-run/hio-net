# hio_net

Κοινό θεμέλιο του δικτυακού stack hio. Τοποθετεί τα κοινά στοιχεία όλων των transmission backends στο ίδιο επίπεδο: in-place ανάλυση address literals, buffer pools που δημιουργούνται lazy ανά core, builder socket options, και linear socket handles που δεν έχουν adopt from κανένα core.

Η interface σχεδιάστηκε γύρω από μονοπυρηνικό event loop. Το `NetCore<D>` κρατά έναν driver και μία δεξαμενή buffer, το `Unbound<D>` υποδηλώνει socket που έχει ρυθμιστεί αλλά δεν έχει καταχωρηθεί, το `ToSockAddr` επεξεργάζεται μόνο αριθμητικές διευθύνσεις, χωρίς DNS lookup.

## Benchmarks απόδοσης

${ ./bench.md }

## Βασικά χαρακτηριστικά

- Pareúsi διεύθυνσης χωρίς allocation: Τα `to_sock_addr` και `first_sock_addr` του `ToSockAddr` επεξεργάζονται το κείμενο in-place σε `SocketAddr`, χωρίς DNS resolution. Το `SingleAddrIter` αποθηκεύει το αποτέλεσμα σε `Option<SocketAddr>` στο stack· τα `size_hint`, `count` και `ExactSizeIterator::len` προκύπτουν όλα από αυτό το ένα πεδίο. Υλοποιημένα για `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` και `&T`· άκυρο κείμενο επιστρέφει `NetError::InvalidAddr`, άδεια πηγή επιστρέφει `NetError::EmptyAddr`.
- Λazy δεξαμενή buffer: Το `NetBufPool<D>` χρησιμοποιεί δύο `OnceCell` για να κρατήσει ξεχωριστά το driver-hosted pool και το τοπικό arena pool. Τα `NetBufPool::new` και `NetCore::new` δημιουργούν μόνο άδειες θέσεις, χωρίς allocation buffer· το `driver_pool` ζητά από `NetDriver::buf_pool_new` μόνο στη πρώτη κλήση, η αποτυχία δεν cache, η επόμενη κλήση ξαναπροσπαθεί· το `local_pool` δημιουργεί pool με `BufPool::with_cfg` μόνο στη πρώτη κλήση. Το `alloc(size)` επιλέγει το ελάχιστο `SizeClass` που χωράει το `size`, το `alloc_class(class)` παίρνει άμεσα το συγκεκριμένο size class.
- Reclaim hook 1 Hz: Αν η τοπική pool κατά τη δημιουργία της έχει ήδη εισέλθει σε `hio_exec::CoreContext`, καταχωρείται ως `ReclaimHook` μέσω `hio_exec::try_register_reclaim`, και το reclaim tick ανά δευτερόλεπτο του executor καλεί στη συνέχεια `on_reclaim` για να ελευθερώσει το idle arena. Το `is_reclaim_registered` αναφέρει το αποτέλεσμα της καταχώρισης; αν δεν υπάρχει context, η pool παραμένει μη καταχωρημένη, οπότε μπορεί να δημιουργηθεί πριν το startup loop. Το `trim_idle_rss(now_ns)` ενεργοποιεί χειροκίνητα τη ίδια reclaim διαδικασία όταν η pool υπάρχει ήδη; pool που δεν έχει δημιουργηθεί δεν θα δημιουργηθεί εξ' αιτίας αυτού; το `NetBufPool` αθεωρεί το hook κατά το drop.
- Linear socket handles: `Unbound<D>` περιτυλίγει `NetDriver::UnboundSock`, μετακινούμενο by value μεταξύ threads; το `adopt` καταναλώνει το handle και καλεί `NetDriver::sock_adopt` στον προορισμό core, ώστε το ίδιο descriptor να μην καταχωρηθεί δύο φορές. `OwnedSock<D>` είναι ο ιδιοκτήτης ενός καταχωρημένου handle; το κρατάει σε `ManuallyDrop` και το ελευθερώνει συγχρόνως κατά το drop, ενώ το `close` και το `into_parts` παραδίδουν το handle by value στην completion callback του driver ή σε ένα άλλο wrapper. `SockOpt` είναι Copy builder για `SockCfg`, προσφέροντας `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` και `with_v6_only`; δύο από τις μεθόδους batch setting επαναχρησιμοποιούν άμεσα την υλοποίηση του `SockCfg`. `NetCore<D>` μοιράζεται driver και pool μέσω δύο `Rc`, ενώ το `clone` απλά αυξάνει το reference count.
- Χαμηλή coupling και μηδενική thread synchronization: το crate, εκτός από `thiserror`, εξαρτάται μόνο από `hio_trait`, `hio_buf` και `hio_exec`, όχι από `hio_sync`, `hio_dns` ή protocol crate. `NetBufPool` χρησιμοποιεί `PhantomData<*mut ()>` για να παραμένει `!Send + !Sync`, και `NetCore<D>` κληρονομεί τον ίδιο περιορισμό μέσω του `Rc<NetBufPool<D>>`; μεταξύ threads μετακινείται μόνο η ownership του `Unbound<D>`. Η κατάσταση μέσα στο pool οργανώνεται με `Rc`, `Cell` και `RefCell` — χωρίς atomic instructions ούτε locks.

## Δομή αρχείων

- `src/lib.rs`: Δηλώσεις modules, crate-level documentation, global lint constraints και re-exports στο root της crate.
- `src/error.rs`: Τα failure branches του `NetError`, το type alias `Result<T>` και η conversion σε `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` και όλες οι implementations address sources.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` και `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` και `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, γενικό `ReuniteError<R, W>`, και δύο macros `forward_half!`, `split_io!`; τα borrow/ownership halves και οι read/write trait implementations για TCP και UDS τα επαναχρησιμοποιούν.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` και `DEFAULT_BACKLOG`, κοινά για TCP και UDS listeners. Το serial loop τελειώνει μόνο σε αποτυχία accept; αποτυχία handler επηρεάζει μόνο τη δική της σύνδεση; το `serve_with` παραδίδει κάθε αποτυχία handler στην callback.
- `examples/net_base.rs`: Πλήρης demonstration parsing διεύθηνσεων, lazy buffer pools και unbound sockets.

## Χρήση και διεπαφή

Το εξής πλήρες runnable example αντιστοιχεί στο `examples/net_base.rs`:

```rust
//! In-place ανάλυση socket address, δανεισμός lazy pool buffers, και adoption linear unbound socket σε ένα core.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Ανάλυση text και value sources χωρίς heap allocation.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Text literals in-place: no DNS query, no intermediate string. IPv4 και IPv6
  // literals μοιράζονται το ίδιο entry point.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Address value plus port ήδη σε memory; tuple source απλά το wrap σε `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Στην πρώτη χρήση δημιουργούνται δύο pools και adopt ένα unbound socket.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` περιτυλίγει ένα uninitialized pool: ούτε fallback pool υπάρχει ακόμα, οπότε η construction του core
  // δεν κάνει buffer allocation.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Το πρώτο local borrow δημιουργεί το arena pool. Επειδή είμαστε ήδη σε core context, η pool θα καταχωρήσει
  // και το 1 Hz reclaim hook της.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // Το `alloc` επιλέγει τη μικρότερη size class που χωρά το requested size.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Το driver-managed receive pool δημιουργείται από το backend στο πρώτο borrow, και από τότε cache; αποτυχίες creation δεν cache.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Options είναι Copy builder που περιτυλίγει το `SockCfg` της interface.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` είναι linear handle: adoption το καταναλώνει και το καταχωρεί στο τρέχον core, ώστε το ίδιο descriptor
  // να μην adopt δύο φορές.
  let sock = unbound.adopt(core.driver())?;
  println!("adopted socket: {sock:?}");
  Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
  parse_demo()?;
  core_demo()?;
  Ok(())
}
```

## Πλαίσιο σχεδιασμού

Το `ToSocketAddrs` της standard library παραδίδει το text σε domain name resolution; μπορεί να allocate, μπορεί να block, και δένει numeric parsing με name resolution στην ίδια διαδρομή. `hio_net` καλύπτει μόνο numeric addresses: text in-place σε `SocketAddr::parse`, domain strings αφετέρως στην ανώτερη `hio_dns`. `ToSockAddr` χρησιμοποιεί trait για να unify text, `SocketAddr`, address-port tuples και arrays και άλλα sources; protocol code δεν χρειάζεται να διακρίνει ποιο τύπο δίνει ο caller; `SingleAddrIter` επιτρέπει ένα single result να επιστραφεί και σε iterator form χωρίς boxing ή allocation `Vec`.

Η επιλογή της δεξαμενής buffer εξαρτάται από το αν οι συνδέσεις χρησιμοποιούν πραγματικά managed receive. Προγράμματα που στέλνουν/δέχονται μόνο plain sockets δεν χρειάζονται driver pool, και προγράμματα με λίγο protocol parsing δεν χρειάζονται μεγάλα arena. Τα δύο `OnceCell` καθυστερούν τη δημιουργία στη πρώτη borrowing· το `NetBufPool::new` δεν παράγει heap allocation, το `NetCore::new` allocate μόνο ένα `Rc` για το shared handle· τα failure results του `driver_pool` δεν γράφονται στη θέση, αποτρέποντας transient error να κάνει το pool μόνιμα μη διαθέσιμο. Το driver pool alloκατάται από το backend με σταθερό αριθμό blocks, το τοπικό pool maps arena ανά size class· διαφορετική χρήση, άρα δεν trigger ο ένας τον άλλο.

Το arena επεκτείνεται σε burst traffic· μετά το burst, τα idle blocks συνεχίζουν να κρατούν mapped pages. Κάθε πυρήνας έχει ήδη reclaim tick του executor· το pool απλώς καταχωρείται ως `ReclaimHook`, χωρίς να χρειάζεται δικό του timer ή background thread· granularity ενός δευτερολέπτου αρκεί να ανακτήσει idle memory, χωρίς να γίνει ο reclaim ο ίδιος overhead. Ο reclaim είναι στον executor και όχι στο pool: η idle detection έχει ενιαία πηγή ρολογιού, το pool δεν χρειάζεται να κρατά timer, ούτε να υποθέτει ότι βρίσκεται σε κάποιο running loop.

Ο socket descriptor μπορεί να καταχωρηθεί μόνο μία φορά· το `Unbound` γράφει αυτόν τον περιορισμό στο type system μέσω consumable `adopt`: το handle μεταδίδεται by value, μετά την υιοθέτηση η αρχική τιμή δεν υπάρχει πια. Η κατάσταση του pool ανήκει σε έναν πυρήνα· το `!Send + !Sync` του `NetBufPool` κάνει την between-thread sharing compile error· between cores μετακινείται μόνο το `Unbound`, το raw handle που κρατά είναι `Send`. Έτσι δεν χρειάζεται atomic counter ή locks· η correctness εγγυάται από ownership και όχι από synchronization primitives.

## Λεπτομέρειες benchmarks απόδοσης

${ ./bench/detail.md }
