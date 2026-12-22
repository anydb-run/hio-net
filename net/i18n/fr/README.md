# hio_net

La base commune de la pile réseau hio. Elle regroupe au même niveau les éléments partagés par les différents backends de transport : l'analyse en place des littéraux d'adresse, les pools de tampons créés paresseusement par cœur, le constructeur d'options de socket, ainsi que les poignées de socket linéaires non encore reprises par un cœur.

L'interface est conçue autour d'une boucle d'événements monocore. `NetCore<D>` détient un pilote et un pool de tampons, `Unbound<D>` représente un socket configuré mais non enregistré, `ToSockAddr` ne résout que les adresses numériques, sans consultation de nom de domaine.

## Évaluation des performances

${ ./bench.md }

## Caractéristiques principales

- Résolution d'adresse sans allocation : `to_sock_addr` et `first_sock_addr` de `ToSockAddr` parsent le texte in situ en `SocketAddr`, sans résolution de nom de domaine. `SingleAddrIter` conserve le résultat dans une `Option<SocketAddr>` sur pile ; `size_hint`, `count` et `ExactSizeIterator::len` en sont tous déduits à partir de ce seul champ. Les implémentations couvrent `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` et `&T` ; un texte invalide renvoie `NetError::InvalidAddr`, une source vide renvoie `NetError::EmptyAddr`.
- Pool de tampons paresseux : `NetBufPool<D>` utilise deux `OnceCell` pour stocker respectivement le pool géré par le pilote et le pool d'arènes local. `NetBufPool::new` et `NetCore::new` ne créent que des emplacements vides, sans allouer de tampons ; `driver_pool` ne sollicite `NetDriver::buf_pool_new` qu'au premier appel, l'échec n'est pas mis en cache et le prochain appel réessaie ; `local_pool` ne crée le pool via `BufPool::with_cfg` qu'au premier appel. `alloc(size)` sélectionne la plus petite `SizeClass` pouvant contenir `size`, `alloc_class(class)` prend directement la classe de taille spécifiée.
- Crochet de réclamation 1 Hz : lorsqu'un pool local est créé alors que le contexte `hio_exec::CoreContext` est déjà actif, il s'enregistre en tant que `ReclaimHook` via `hio_exec::try_register_reclaim` ; le tick de réclamation par seconde de l'exécuteur appelle ensuite `on_reclaim` pour libérer les arènes inactives. `is_reclaim_registered` renvoie le résultat de l'enregistrement ; si le contexte n'est pas entré, le pool reste non enregistré, ce qui permet de le créer avant la boucle de démarrage. `trim_idle_rss(now_ns)` déclenche manuellement le même processus de réclamation lorsque le pool existe déjà ; un pool non créé ne le sera pas pour autant ; le destructeur de `NetBufPool` désenregistre le crochet.
- Poignées de socket linéaires : `Unbound<D>` encapsule `NetDriver::UnboundSock` et se déplace par valeur entre threads ; `adopt` consomme la poignée et appelle `NetDriver::sock_adopt` sur le cœur cible, si bien qu'un même descripteur ne peut pas être enregistré deux fois. `OwnedSock<D>` est le propriétaire d'une poignée enregistrée ; il conserve la poignée dans un `ManuallyDrop` et la libère de manière synchrone à la destruction ; `close` et `into_parts` passent la poignée par valeur au callback de complétion du driver ou à un autre wrapper. `SockOpt` est un constructeur copiable de `SockCfg`, offrant `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` et `with_v6_only` ; deux de ces méthodes de configuration par lot réutilisent directement l'implémentation de `SockCfg`. `NetCore<D>` partage le driver et le pool via deux `Rc` ; `clone` n'incrémente que le compteur de référence.
- Faible couplage et absence de synchronisation de threads : la crate ne dépend, outre `thiserror`, que de `hio_trait`, `hio_buf` et `hio_exec` ; elle ne dépend ni de `hio_sync`, ni de `hio_dns`, ni des crates de protocole. `NetBufPool` utilise `PhantomData<*mut ()>` pour rester `!Send + !Sync` ; `NetCore<D>` hérite de la même contrainte via le `Rc<NetBufPool<D>>` qu'il contient ; entre threads, seule la propriété de `Unbound<D>` est déplacée. L'état interne du pool est organisé avec `Rc`, `Cell` et `RefCell` : aucune instruction atomique ni verrou.

## Organisation des fichiers

- `src/lib.rs` : déclarations de modules, documentation de la crate, contraintes lint globales et ré-exports à la racine de la crate.
- `src/error.rs` : branches d'échec de `NetError`, alias `Result<T>` et conversion vers `std::io::Error`.
- `src/addr.rs` : `ToSockAddr`, `SingleAddrIter` et l'ensemble des implémentations de sources d'adresse.
- `src/pool.rs` : `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` et `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs` : `SockOpt`, `Unbound<D>`, `OwnedSock<D>` et `NetCore<D>`.
- `src/split.rs` : `SockDropGuard<D>`, `ReuniteError<R, W>` générique, ainsi que les deux macros `forward_half!` et `split_io!` ; les moitiés empruntées/propriété de TCP et UDS ainsi que les implémentations des traits de lecture/écriture reprennent leur code.
- `src/serve.rs` : `Acceptor`, `serve`, `serve_with`, `serve_concurrent` et `DEFAULT_BACKLOG`, partagés par les écouteurs TCP et UDS. La boucle séquentielle ne s'interrompt que sur un échec d'acceptation ; un échec du traitement n'affecte que sa propre connexion ; `serve_with` confie chaque échec de traitement au callback.
- `examples/net_base.rs` : démonstration complète de la résolution d'adresse, du pool de tampons paresseux et des sockets non liés.

## Utilisation et interface

L'exemple complet et exécutable ci-dessous correspond à `examples/net_base.rs` :

```rust
//! Analyse en place des adresses de socket, emprunte les tampons de pool créés paresseusement et reprend un socket linéaire non lié sur un cœur unique.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Analyse les sources texte et valeur sans toucher au tas.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Analyse en place des littéraux texte : aucune requête DNS, aucun intermédiaire. IPv4 et IPv6
  // littéraux partagent la même entrée.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // L'adresse avec port existe déjà en mémoire ; la source en tuplet ne fait que l'encapsuler dans un `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// À la première utilisation, crée deux pools et reprend un socket non lié.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` encapsule un pool non initialisé : les deux pools de secours n'existent pas encore, donc la construction du noyau
  // n'alloue aucun stockage de tampon.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Le pool d'arène est créé au premier emprunt local. Étant dans un contexte de noyau déjà entré, le pool enregistre
  // son crochet de réclamation 1 Hz.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` choisit la classe de taille minimale capable d'accueillir la demande.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Le pool de réception géré par le driver est créé par le backend au premier emprunt, puis mis en cache ; un échec de création n'est pas mis en cache.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Les options sont un constructeur copiable, encapsulant le `SockCfg` du contrat.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` est une poignée linéaire : la reprise la consomme et l'enregistre sur le cœur courant, si bien qu'un même descripteur ne peut
  // pas être repris deux fois.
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

## Contexte de conception

Le `ToSocketAddrs` de la std library confie le texte à la résolution de nom de domaine, peut allouer, peut bloquer, et lie l'analyse numérique et la résolution de nom dans le même chemin. `hio_net` ne traite que les adresses numériques : le texte est analysé en place par `SocketAddr::parse`, les chaînes de domaine restent au `hio_dns` de la couche supérieure. `ToSockAddr` unifie via un trait les sources texte, `SocketAddr`, les tuplets adresse-port et les tableaux ; le code de protocole n'a pas à distinguer quelle forme l'appelant a fournie. `SingleAddrIter` permet de retourner un résultat unique sous forme d'itérateur, sans boxing ni allocation d'un `Vec`.

Le choix du pool de tampons dépend de savoir si les connexions utilisent réellement la réception gérée. Un programme qui ne fait que lire/écrire sur des sockets classiques n'a pas besoin du pool du pilote ; un programme qui effectue peu de parsing protocolaire n'a pas non plus besoin de grandes arènes. Les deux `OnceCell` reportent la création au premier emprunt ; `NetBufPool::new` ne génère aucune allocation sur le tas, `NetCore::new` n'alloue qu'un `Rc` pour la poignée partagée. L'échec de `driver_pool` n'est pas écrit dans l'emplacement, évitant qu'une erreur transitoire ne rende le pool définitivement indisponible. Le pool du pilote est alloué par le backend en blocs de taille fixe, le pool local mappe des arènes par classe de taille ; leurs usages diffèrent, donc l'un ne déclenche pas l'autre.

L'arène s'étend lors des pics de trafic ; une fois le pic passé, les blocs inactifs continuent d'occuper des pages mappées. Chaque noyau dispose déjà du tick de réclamation de l'exécuteur ; il suffit au pool de s'enregistrer comme `ReclaimHook`, sans timer ni thread de fond. Une granularité de une seconde est suffisante pour récupérer la mémoire inactive sans que la réclamation elle-même devienne une charge. La réclamation est accrochée à l'exécuteur plutôt qu'au pool : le déterminisme de l'inactivité a une source d'horloge unifiée, le pool n'a pas besoin de détenir de timer, ni de supposer qu'il se trouve dans une boucle en cours d'exécution.

Un descripteur de socket ne peut être enregistré qu'une seule fois ; `Unbound` encode cette contrainte dans le système de types via un `adopt` consommateur : la poignée est transmise par valeur, et la valeur d'origine n'existe plus après adoption. L'état du pool appartient à un seul noyau ; `!Send + !Sync` de `NetBufPool` transforme tout partage inter-thread en erreur de compilation. Entre cœurs, on ne déplace que `Unbound`, dont la poignée brute est `Send`. Ainsi, aucun comptage atomique ni verrou n'est nécessaire : la justesse est garantie par la propriété, non par des primitives de synchronisation.

## Détail de l'évaluation des performances

${ ./bench/detail.md }
