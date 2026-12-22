[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

La couche UDP de hio. Au-dessus du socle de sockets de [hio_net](https://docs.rs/hio_net) et du contrat de pilote de datagrammes de [hio_trait](https://docs.rs/hio_trait), elle fournit le bindage de pools de ports, les sockets connectés, l'envoi et la réception par lots de 64 paquets, l'ajustement de l'offload de segmentation et de regroupement, ainsi qu'un chemin rapide non bloquant sans bascule de coroutines en cas de rafales intenses.

La pile de datagrammes offre deux vitesses. L'interface asynchrone suspend la tâche et n'en reprend le réveil que lorsque le noyau a fait des progrès ; la série `try_` n'émet qu'un seul appel système et renvoie immédiatement `None` quand le socket est vide. Les mêmes poignées fournissent les deux régimes, ce qui permet au réacteur d'enchaîner des dizaines d'appels `try_` pour vidanger la file, ne recourant à l'attente asynchrone que lorsque le socket est réellement vide.

## Caractéristiques principales

- Pool de ports contigus : `UdpSock::bind_pool` lie `cnt` ports consécutifs. Si le port `P` est spécifié, les liaisons se font dans l'ordre `P, P+1, …` ; si le port est 0, un port temporaire est d'abord lié, puis les emplacements suivants sont liés à partir du port attribué par le noyau, ce qui garantit la contiguïté des ports au sein du pool. En cas d'épuisement des ports ou d'échec sur un emplacement quelconque, tous les sockets déjà liés sont libérés de manière synchrone, sans laisser de descripteur.
- Prise en main des poignées et punch-through : `UdpSock::from_std` reprend directement un socket standard déjà lié, sans rouvrir le descripteur ; le port choisi pendant le punch-through et l'état noyau sont conservés tels quels ; `from_unbound` reprend une poignée non encore enregistrée. `connect` fige le pair par défaut, `into_connected` remplit un `ConnectedUdp` détenant la même poignée, lequel mémorise l'adresse du pair, si bien que les envois et réceptions ultérieurs n'ont plus à transmettre l'adresse.
- Traitement par lots en un seul appel système : `UdpSendBatch` stocke par paires, plafonné à `BATCH_CAP` (64), les charges utiles et les adresses de destination ; `UdpRecvBatch` prépare pour chaque slot un tampon écrivable et une entrée de métadonnées. Chacun implémente respectivement le contrat de propriété `UdpBatch` et `UdpBatchMut` ; pendant que le noyau détient la charge utile, le conteneur de lot peut être renvoyé en toute sécurité. Le compteur renvoyé correspond au nombre de paquets acceptés par le noyau, potentiellement inférieur à la longueur de la file ; `drain_front` retire ce préfixe déjà émis afin de poursuivre l'envoi du reste ; un lot sur file vide est refusé par `EmptyBatch` sans être transmis au pilote.
- Slots de réception par pool : `UdpRecvBatch::from_net_pool` emprunte au pool interne `NetBufPool` des blocs de classe `SizeClass::K2` (2 Ko, une trame Ethernet avec en-têtes protocolaires) ; en rafales stables, seuls des blocs du pool sont recyclés, sans nouvelle allocation. Chaque slot est remis à zéro une fois à l'insertion, ce qui permet à `try_recv_batch` de confier en toute sécurité la capacité entière du bloc au noyau.
- Ajustement de l'offload : `set_gro` active ou désactive le regroupement à la réception, `gso_max_seg` rapporte la charge utile maximale par segment (1 signifie non pris en charge), `set_tos_ecn` configure l'octet de classe de service portant les bits ECN. Les plateformes non prises en charge acceptent la demande et conservent le comportement d'origine ; l'appelant n'a pas à détecter la plateforme.
- Vidange non bloquante : `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch` et `try_send_gso` renvoient strictement `None` uniquement en cas de `WouldBlock` ou `EAGAIN` ; tout autre résultat (y compris les erreurs définitives) est encapsulé dans `Some`, si bien que le réacteur ne confond pas une erreur définitive avec « pas de données pour l'instant » et ne relance pas. `send_gso` et `try_send_gso` refusent avec `InvalidSegSize` et restituent le tampon lorsque la longueur de segment vaut 0 ; un appel `try_send_gso` couvre au plus `BATCH_CAP` segments, un tampon plus long étant réémis sur la base du nombre d'octets retourné.

## Structure des modules

- `src/lib.rs` : déclarations de modules et réexportation plate à la racine du crate.
- `src/error.rs` : branches d'échec de `UdpError` (`Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`) et conversion vers `std::io::Error`.
- `src/batch.rs` : `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` et les deux implémentations de propriété par lot.
- `src/sock.rs` : `UdpSock`, `ConnectedUdp`, la garde de fermeture et tous les chemins d'envoi/réception.
- `examples/udp_batch.rs` : démonstration complète de l'envoi par lot de 64 paquets, de la vidange par lot et de l'envoi segmenté.

## Exemples d'utilisation

Le suivant exemple complet et exécutable correspond à `examples/udp_batch.rs` :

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

## Contexte de conception

Le débit de l'agrégation multipiste dépend de deux choses : le nombre de datagrammes qu'un seul réveil peut emporter, et le nombre qu'un seul appel système peut soumettre. L'envoi/réception asynchrone paquet à paquet paie une activation de la machine à états par paquet en rafale intense ; l'interface par lot compresse 64 datagrammes dans un unique appel système et, combinée à la segmentation matérielle (GSO sur Linux, USO sur Windows, `sendmsg_x` sur macOS) et au regroupement à la réception (GRO/URO/`recvmsg_x`), le nombre d'octets transportés par réveil est multiplié.

Les conteneurs de lot sont donc conçus avec une limite fixe. `BATCH_CAP` est une constante de temps de compilation ; les tableaux des deux conteneurs ne la dépassent pas, la taille de la rafale n'étant contrainte qu'à un seul endroit. Le lot d'envoi place charges utiles et adresses de destination dans deux tableaux parallèles, l'adresse étant récupérée par index sans saut entre structures ; le lot de réception associe à chaque slot une entrée de métadonnées, rapportant d'un coup adresse source, longueur de charge utile, longueur de segment offload et bits ECN.

Les slots de réception proviennent directement de la classe 2 Ko du pool interne au noyau. Un MTU de 1500 octets plus les en-têtes protocolaires tient exactement dans un bloc ; les blocs du pool sont recyclés en boucle entre les rafales, si bien qu'en régime établi la réception n'effectue aucune allocation sur le tas. Les slots sont remis à zéro à l'insertion, toute la capacité du bloc est donc constituée d'octets initialisés, et la réception par lot non bloquante peut remettre une tranche brute au noyau sans lecture non initialisée.

Non bloquant et asynchrone partagent le même jeu de poignées, seule la sémantique diffère. La série `try_` respecte scrupuleusement le principe « seul `WouldBlock`/`EAGAIN` produit `None` » ; le réacteur confronté à une vraie erreur n'est pas induit à relancer. L'interface asynchrone continue de gérer suspension et réveil. L'appelant peut d'abord vidanger puis attendre, réduisant le nombre de réveils à l'ordre du nombre de rafales.

Les handles sont linéaires. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` et `from_unbound` transfèrent la propriété unique ; `close` et `into_connected` consomment par valeur. La destruction passe par `sock_drop`, qui libère de façon synchrone et sans allocation dans le thread appelant ; seul un `close().await` explicite attend la fermeture asynchrone du driver et renvoie l'erreur. Les deux chemins ne fuient aucun descripteur.
