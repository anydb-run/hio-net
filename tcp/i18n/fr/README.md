[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

La couche TCP de hio. Elle fournit, au-dessus de la base de sockets de [hio_net](https://docs.rs/hio_net), un constructeur de sockets linéaire, des listeners, des flux connectés et des moitiés scindées, et regroupe la liaison, la connexion, la réception et l'envoi dans une boucle d'événements mono-noyau.

L'interface est conçue autour de la propriété : les méthodes de configuration consomment et retournent le constructeur ; `bind`, `listen` et `connect` passent les poignées par valeur ; les deux moitiés scindées partagent le même descripteur et ferment la connexion à la destruction de la dernière moitié. Un même socket n'est donc jamais enregistré deux fois, et aucun compteur atomique ni verrou n'est nécessaire entre les moitiés.

La fermeture suit deux chemins : l'appel explicite `close().await` attend la fin du pilote et retourne l'erreur de fermeture ; la déstructuration libère le descripteur de manière synchrone via `sock_drop`, sans allocation, sur le thread principal, sans bloquer la boucle d'événements.

## Caractéristiques principales

- Réutilisation de binding de type hole-punching : `TcpSock` configure les options de réutilisation via `set_reuse_addr` et `set_reuse_port` ; `bind` ouvre et associe l'adresse locale ; `connect` établit directement la connexion sur le descripteur déjà associé, le port local restant inchangé avant et après la connexion. En l'absence de binding préalable, `connect` ouvre un nouveau descripteur pour chaque adresse candidate, dans l'ordre ; en cas d'échec, le descripteur est libéré de manière synchrone avant de passer au suivant. `connect_with` transmet la première charge utile lors de la poignée de main et restitue le tampon sur toutes les voies d'échec.
- Écoute bimodale : `TcpListener::bind_reused` active à la fois la réutilisation d'adresse et de port, permettant à plusieurs noyaux de lier la même adresse, le noyau distribuant les nouvelles connexions vers leurs files respectives ; `TcpListener::bind` n'active que la réutilisation d'adresse, permettant à un serveur redémarré de récupérer directement son port d'origine. `accept_unbound` renvoie une poignée non encore enregistrée ; `accept` prend le relais sur le noyau courant ; `serve` traite sériellement sur place ; `serve_concurrent` dérive une tâche par connexion sur le noyau courant. Avec la fonctionnalité `mesh` activée, `serve_dispatch` remet la poignée non liée à `SockCorePort`, qui la transmet via la stratégie de placement au noyau de travail le moins sollicité.
- Flux compact et réception gérée : `TcpStream` ne détient aucun tampon noyau en état inactif ; la poignée, le pilote partagé et le propriétaire du pool, ainsi qu'une fenêtre de réception optionnelle, tiennent dans un état de moins de 128 octets. `recv_managed` emprunte un bloc au pool du pilote ; `AsyncReadManaged::fill_buf` et `consume` lisent directement sur ce bloc, et la fenêtre est rendue dès qu'elle est entièrement consommée.
- Écriture sans copie de mémoire à la demande : `AsyncWriteRent::write` suit toujours le chemin d'envoi classique ; `write_zc` choisit explicitement le mode sans copie — lorsque la charge utile atteint `SEND_ZC_THRESHOLD` (4096 octets), elle est confiée à l'envoi sans copie du pilote ; les charges plus petites restent copiées dans le noyau, afin d'éviter le coût d'inscription et de callback de complétion pour les petites trames.
- Full duplex sans atomique, moitiés doubles : `split` emprunte `ReadHalf` et `WriteHalf` sans allocation ni incrémentation du comptage de référence ; `into_split` rend deux moitiés de propriété, chacune détenant un gardien partagé, de sorte que la lecture et l'écriture peuvent se dérouler simultanément, la poignée étant fermée à la destruction de la dernière moitié. `OwnedReadHalf::reunite` rassemble les deux moitiés d'un même flux en `TcpStream` et récupère la fenêtre de réception non consommée ; un appariement inter-flux renvoie un `ReuniteError` portant les deux moitiés.

## Pilotage par fonctionnalités

| Fonctionnalité | État   | Rôle                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Construction par défaut | Sans fonctionnalité | Liaison, connexion, écoute, scission et E/S locales, sans dépendance à [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Non par défaut | Ajoute `TcpListener::serve_dispatch` et `TcpError::Mesh`, introduit la dépendance [hio_mesh](https://docs.rs/hio_mesh) |

## Structure des modules

- `src/lib.rs` : déclaration des modules et réexport à la racine du crate.
- `src/error.rs` : les branches d'échec `Net`, `Io`, `Closed`, `ManagedPending` et `Mesh` de `TcpError`, ainsi que la conversion vers `std::io::Error`.
- `src/sock.rs` : le constructeur `TcpSock` et les flux de liaison et de connexion.
- `src/listener.rs` : `TcpListener`, `DEFAULT_BACKLOG` et les trois boucles d'acceptation.
- `src/stream.rs` : `TcpStream`, `SEND_ZC_THRESHOLD`, la fenêtre de réception gérée et l'envoi adaptatif.
- `src/split.rs` : `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, le gardien partagé interne et `ReuniteError`.
- `examples/tcp_echo.rs` : démonstration complète couvrant l'écoute en réutilisation, la liaison de type traversée de NAT, l'écho par moitiés scindées et la lecture gérée.

## Exemples d'utilisation

L'exemple complet et exécutable ci-dessous correspond à `examples/tcp_echo.rs` :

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

## Contexte de conception

Un descripteur ne peut être enregistré qu'une seule fois ; cette contrainte détermine la forme de l'interface. `bind` de `TcpSock` consomme et renvoie lui-même ; lier à nouveau une valeur déjà liée renvoie `InvalidInput` ; `listen` et `connect` prennent la poignée par valeur, de sorte que l'appelant ne peut plus l'utiliser après la cession. Les trois étapes nécessaires à la traversée de NAT sont figées : options de réutilisation, liaison de l'adresse locale, connexion à l'autre extrémité.

Lorsque les listeners sont liés à la même adresse, le noyau répartit les nouvelles connexions vers des files distinctes ; le partage inter-noyaux n'engendre aucun transfert de données. `accept_unbound` renvoie une poignée non encore enregistrée, permettant à la stratégie de placement de voir l'adresse cible avant que tout noyau ne prenne le relais ; `serve_dispatch` remet directement la poignée au noyau de travail, évitant l'aller-retour de l'enregistrement préalable sur le noyau de réception puis de la migration.

Le flux diffère l'allocation des tampons noyau jusqu'au moment où ils sont réellement nécessaires. La réception gérée utilise des blocs du pool pour porter une lecture ; une fois la fenêtre consommée, le bloc est immédiatement restitué, et une connexion inoccupée ne consomme aucun bloc. Les lectures classiques continuent d'emprunter le tampon de l'appelant. L'envoi sans copie nécessite l'enregistrement de la mémoire et l'attente de la complétion ; les frais fixes ne sont pas rentables pour les petites charges, `write_zc` bascule donc entre le mode sans copie et la copie en fonction de `SEND_ZC_THRESHOLD`. `AsyncWriteRent::write` n'intervient pas dans cette bascule et suit toujours le chemin d'envoi classique.

La séparation ne se produit qu'à l'intérieur d'un seul cœur. La moitié empruntée ne détient pas de compteur de référence ; la moitié propriétaire partage un garde via `Rc`, et le dernier à être déstructuré libère le descripteur de manière synchrone. Les directions lecture et écriture sont indépendantes, mais la couche de disponibilité ne conserve qu'un seul attenteur par direction : deux tâches ne peuvent pas attendre simultanément sur la même direction. Le garde libère le descripteur de manière synchrone via `sock_drop`, sur le thread appelant, sans allouer de tâche, sans dépendre d'un exécuteur, et sans fuite de ressource.
