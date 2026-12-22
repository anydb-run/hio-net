# hio_net

Fundația comună a stack-ului de rețea hio. Asepără componentele partajate de toate backend-urile de transport într-un singur strat: analiza în loc a literalilor de adresă, piscine de buffere create la cerere per nucleu, constructor de opțiuni de soclu și mănușe liniare de soclu încă nepreluate de niciun nucleu.

Interfața este proiectată în jurul unei bucle de evenimente pe un singur nucleu. `NetCore<D>` deține un driver și o piscină de bufferuri, `Unbound<D>` reprezintă un socket configurat, dar neînregistrat, iar `ToSockAddr` parsează doar adrese numerice, fără a efectua căutări de nume de domeniu.

## Evaluări de performanță

${ ./bench.md }

## Caracteristici principale

- Parsare de adrese fără alocare: `to_sock_addr` și `first_sock_addr` din `ToSockAddr` parsează textul în loc direct într-un `SocketAddr`, fără a efectua rezolvare de nume de domeniu. `SingleAddrIter` păstrează rezultatul într-o `Option<SocketAddr>` pe stivă, iar `size_hint`, `count` și `ExactSizeIterator::len` derivă din acest singur câmp. Sunt implementate pentru `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` și `&T`; textul nevalid returnează `NetError::InvalidAddr`, iar sursa goală returnează `NetError::EmptyAddr`.
- Piscină de bufferuri la cerere: `NetBufPool<D>` folosește două `OnceCell` pentru a stoca, respectiv, piscina gestionată de driver și piscina locală de tip arena. `NetBufPool::new` și `NetCore::new` creează doar sloturi goale, fără a aloca bufferuri; `driver_pool` solicită la prima apelare prin `NetDriver::buf_pool_new`, în caz de eșec rezultatul nu se cachează, iar următoarea apelare reîncearcă; `local_pool` creează piscina la prima apelare prin `BufPool::with_cfg`. `alloc(size)` alege cel mai mic `SizeClass` care poate găzdui `size`, iar `alloc_class(class)` ia direct clasa de mărime specificată.
- Hook de recuperare la 1 Hz: dacă la crearea piscinei locale s-a intrat deja în `hio_exec::CoreContext`, aceasta se înregistrează ca `ReclaimHook` prin `hio_exec::try_register_reclaim`; tick-ul de recuperare pe secundă al executorului invocă apoi `on_reclaim` pentru a elibera arenele libere. `is_reclaim_registered` raportează rezultatul înregistrării; când nu se intră în context, piscina rămâne neînregistrată, permițând crearea acesteia înainte de bucla de pornire. `trim_idle_rss(now_ns)` declanșează manual același flux de recuperare dacă piscina există deja; o piscă ne-creată nu va fi creată din acest motiv; la distrugerea `NetBufPool`, hook-ul este dezînregistrat.
- Mănușă liniară de soclu: `Unbound<D>` înfășoară `NetDriver::UnboundSock` și este mutat pe thread-uri prin valoare; `adopt` consumă mănușa și invocă `NetDriver::sock_adopt` pe nucleul țintă, astfel încât același descriptor nu poate fi înregistrat de două ori. `OwnedSock<D>` este proprietarul unei mănușe înregistrate, păstrând-o într-un `ManuallyDrop` și eliberând-o sincron la distrugere; `close` și `into_parts` transmit mănușa prin valoare callback-ului de finalizare al driverului sau altui învelitoare. `SockOpt` este un constructor replicabil pentru `SockCfg`, oferind `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` și `with_v6_only`; dintre ele, cele două metode de setare în lot reutilizează direct implementarea din `SockCfg`. `NetCore<D>` partajează driverul și piscina prin două `Rc`; `clone` crește doar numărul de referințe.
- Cuplaj scăzut și sincronizare interthread absentă: crate-ul depinde, în afara de `thiserror`, doar de `hio_trait`, `hio_buf` și `hio_exec`, fără dependențe de `hio_sync`, `hio_dns` sau crate-uri de protocol. `NetBufPool` folosește `PhantomData<*mut ()>` pentru a rămâne `!Send + !Sync`; `NetCore<D>` moștenește aceeași constrângere prin `Rc<NetBufPool<D>>` din interior; între thread-uri se mută doar proprietatea asupra `Unbound<D>`. Starea din piscă este organizată prin `Rc`, `Cell` și `RefCell`, fără instrucțiuni atomice sau lock-uri.

## Structura fișierelor

- `src/lib.rs`: declarații de module, documentație la nivel de crate, constrângeri de lint globale și reexportări de la rădăcina crate-ului.
- `src/error.rs`: ramurile de eșec ale lui `NetError`, aliasul `Result<T>` și conversia către `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` și implementări pentru toate sursele de adrese.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` și `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` și `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, genericul `ReuniteError<R, W>`, precum și macro-urile `forward_half!` și `split_io!`; jumătățile de împrumut/proprietate pentru TCP și UDS și implementările trait-urilor de citire/scriere sunt reutilizate de ele.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` și `DEFAULT_BACKLOG`, comune pentru ascultătoare TCP și UDS. Bucla serială se termină doar la eșecul acceptării; eșecul unui procesator afectează doar propria sa conexiune; `serve_with` delegă fiecare eșec de procesator callback-ului.
- `examples/net_base.rs`: demonstrație completă a parsării de adrese, a piscinei de bufferuri la cerere și a socket-urilor nelegate.

## Utilizare și interfață

Următorul exemplu complet și executabil corespunde cu `examples/net_base.rs`:

```rust
//! Analizează în loc adresele de soclu, împrumută buffere din piscine create la cerere și preia în stăpânire un soclu liniar neasumat pe un singur nucleu.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Analizează surse text și valori, fără a accesa heap-ul.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Analiza în loc a literalilor text: fără interogare DNS, fără șiruri intermediare. IPv4 și IPv6
  // literaluri folosesc aceeași intrare.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Valoarea adresă plus port există deja în memorie; sursa tuplu o înfășoară doar în `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// La prima utilizare creează două piscine și preia un soclu neasumat.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` înfășoară o piscă neinițializată: niciuna dintre cele două piscine de rezervă nu
  // există încă, deci construirea nucleului nu alocă niciun spațiu de buffer.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // La primul împrumut local se creează piscina de arene. Deoarece în acest punct suntem într-un context
  // de nucleu deja intrat, piscina înregistrează și hook-ul său de recuperare la 1 Hz.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` selectează clasa de dimensiune minimă care poate aloca mărimea cerută.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Piscina de receptare deținută de driver este creată de backend la primul împrumut și apoi cache-uită; rezultatul unui eșec de creare nu este cache-uit.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Opțiunile sunt un constructor replicabil care înfășoară `SockCfg` din contract.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` este o mănușă liniară: preluarea o consumă și o înregistrează pe nucleul curent, deci același descriptor nu poate fi
  // preluat de două ori.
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

## Contextul de proiectare

`ToSocketAddrs` din biblioteca standard trimite textul la rezolvarea numelui de domeniu, poate aloca, poate bloca și leagă analizarea numerică de cea pe nume pe aceeași cale. `hio_net` se ocupă doar de adresele numerice: textul este analizat în loc de `SocketAddr::parse`, iar șirurile de nume de domeniu rămân la stratul superior, `hio_dns`. `ToSockAddr` unifică prin trait sursele text, `SocketAddr`, tupluri adresă-port și array-uri; codul de protocol nu trebuie să distingă ce tip a furnizat apelantul. `SingleAddrIter` permite ca un singur rezultat să fie returnat ca iterator, fără a fi nevoie de box-are sau alocare de `Vec`.

Alegerea piscinei de bufferuri depinde de faptul că conexiunea folosește sau nu efectiv primirea gestionată de driver. Programele care doar transmit și primesc prin socket-uri obișnuite nu au nevoie de piscina de driver, iar cele care efectuează doar o cantitate redusă de parsare de protocol nu au nevoie de o arena de mari dimensiuni. Cele două `OnceCell` amână momentul creării până la prima utilizare; `NetBufPool::new` nu produce în sine alocări pe heap, iar `NetCore::new` alocă doar un `Rc` pentru mânerul partajat; rezultatul de eșec al lui `driver_pool` nu se scrie în slot, evitând ca o eroare tranzitorie să facă piscina permanent indisponibilă. Piscina de driver este alocată de back-end în blocuri fixe, iar piscina locală mapează arena după clase de mărime; cele două au destinații diferite și, prin urmare, nu se declanșează reciproc.

Arena se extinde în timpul vârfurilor de trafic, iar după finalizarea acestora, blocurile libere continuă să ocupe pagini mapate. Fiecare nucleu are deja tick-ul de reclaimer al executorului; piscina doar se înregistrează ca `ReclaimHook`, fără a necesita propriile sale cronometre sau fire de fundal; o granularitate de o secundă este suficientă pentru a elibera memoria liberă, fără a face ca reclaim-ul în sine să devină o povară. Reclaim-ul este atașat la executor, nu la piscină: identificarea memoriei libere are o sursă de ceas unitară, iar piscina nu trebuie să dețină un cronometru și nu trebuie să presupună că se află într-o buclă în execuție.

Descriptorul de socket poate fi înregistrat o singură dată; `Unbound` codifică această constrângere în sistemul de tipuri prin `adopt` de tip consumativ: mânerul se transmite prin valoare, iar după preluare, valoarea originală nu mai există. Starea piscinei aparține unui singur nucleu; `!Send + !Sync` al lui `NetBufPool` transformă partajarea între fire într-o eroare de compilare; între nuclee se mută doar `Unbound`, a cărui mâner original este `Send`. Astfel, nu sunt necesare numărători atomice sau lock-uri; corectitudinea este garantată de proprietate, nu de primitive de sincronizare.

## Detalii evaluări de performanță

${ ./bench/detail.md }
