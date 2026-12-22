[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Couche de sockets de domaine Unix pour hio. Elle fournit des flux connectés, des écouteurs et des moitiés de lecture/écriture au-dessus de l'interface de chemin `UdsDriver` de [hio_trait](https://docs.rs/hio_trait), regroupant les communications intra-machine — IPC local, SSH Agent, etc. — dans une boucle événementielle mono-noyau.

L'interface ne reconnaît que `Path`, sans exposer de type de descripteur, de structure d'adresse ou de constantes de plateforme ; les capacités sous-jacentes sont entièrement déléguées au driver. Il n'existe aucune ligne de compilation conditionnelle par plateforme dans le crate, ni de dépendance à TCP, UDP, DNS, fichiers ou paquets de synchronisation.

Les handles sont gérées par propriété : `connect`, `accept` et `accept_unbound` transmettent un handle enregistré ou non encore enregistré ; `close().await` attend que le pilote finalise la fermeture et renvoie l'erreur ; la destruction libère de manière synchrone, sans allocation, sur le thread appelant, via `sock_drop`. Les deux moitiés issues du clonage partagent la même garde, et la connexion ne se ferme que lorsque la dernière moitié est détruite — il n'est donc pas nécessaire de recourir à un compteur atomique ni à un verrou.

## Caractéristiques principales

- Liaison de chemin et chemins obsolètes : `UnixListener::bind` et `bind_with_backlog` ne transmettent que le chemin à `UdsDriver::uds_bind`. C'est le driver qui détermine si une entrée obsolète est réutilisable ; ce paquet ne supprime jamais de fichier à l'aveugle, évitant ainsi d'écraser un socket en écoute ou un fichier sans rapport.
- Deux boucles d'acceptation : `accept_unbound` renvoie une poignée non enregistrée, que l'appelant peut reprendre sur le noyau courant ou d'abord confier à une stratégie de placement ; `accept` reprend sur le noyau courant ; `serve` traite les connexions de manière sérielle sur place ; `serve_concurrent` dérive une tâche sur le noyau courant pour chaque connexion, de sorte qu'un lent processeur n'accroche pas la boucle d'acceptation.
- Découpage par emprunt et par propriété : `split` emprunte `ReadHalf` et `WriteHalf` sans allocation ni incrémentation de compteur de références ; `into_split` restitue deux moitiés de propriété tenant chacune un garde partagé, permettant à la lecture et à l'écriture de se dérouler simultanément dans deux tâches, la poignée étant fermée à la destruction de la dernière moitié. `OwnedReadHalf::reunite` recolle les deux moitiés d'un même flux en un `UnixStream` ; un appariement inter-flux renvoie un `ReuniteError` portant les deux moitiés.
- Passage de poignées optionnel : lorsque le driver implémente `UdsHandlePassDriver`, `send_with_handle` et `recv_with_handle` émettent et reçoivent des descripteurs natifs de façon atomique dans un unique message, permettant de transmettre un fichier ou un socket déjà ouvert à un autre processus de la même machine.

## Structure des modules

- `src/lib.rs` : déclarations de modules et ré-exports racine du crate.
- `src/error.rs` : branches d'échec de `UdsError` — `Net`, `Io`, `Closed` — et conversion vers `std::io::Error`.
- `src/stream.rs` : `UnixStream`, connexion et prise en main, fermeture, transmission de handle, et libération synchrone du handle lors de la destruction.
- `src/listener.rs` : `UnixListener`, `DEFAULT_BACKLOG` et les deux boucles d'acceptation.
- `src/split.rs` : `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, garde interne partagé et `ReuniteError`.
- `examples/uds_agent.rs` : démonstration d'un agent SSH simulé avec trames à préfixe de longueur, en mode requête-réponse.

## Exemple d'utilisation

L'exemple complet et exécutable ci-dessous correspond à `examples/uds_agent.rs` ; il s'exécute sur un backend mémoire déterministe et se comporte de manière identique sur toutes les plateformes :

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

## Contexte de conception

Un flux local n'a pas d'adresse réseau, mais un simple chemin. Une fois l'adresse unifiée en `Path`, l'appelant n'a besoin ni de connaître le type de descripteur, le codage de `sockaddr_un` ni les constantes de plateforme ; la liaison, l'écoute, l'acceptation et la connexion reposent toutes sur `UdsDriver`, ce qui supprime toute compilation conditionnelle par plateforme dans le crate.

La sémantique des chemins obsolètes est laissée au driver, car seul celui-ci connaît les causes d'échec de liaison sur la plateforme en question. macOS et Linux peuvent d'abord distinguer « personne n'écoute » d'« le fichier est toujours utilisé » par une connexion de sonde ; les règles `AF_UNIX` de Windows diffèrent. Si `hio_uds` effectuait lui-même un `remove_file`, il risquerait de supprimer un chemin en écoute ou un fichier sans rapport.

La fermeture est linéaire. Un `close().await` explicite attend que le pilote finalise et renvoie l'erreur ; la destruction libère le handle de manière synchrone, sans allocation, sur le thread appelant via `sock_drop`, sans dépendre de l'exécuteur — aucune des deux chemins ne fuit de descripteur. Le clonage n'intervient qu'au sein d'un seul cœur : la moitié empruntée n'est que deux références partagées ; la moitié possédée utilise `Rc` pour partager une garde, libérée de façon synchrone lors de la destruction de la dernière moitié. Les directions lecture et écriture sont indépendantes, mais la couche de disponibilité ne conserve qu'un seul demandeur par direction ; deux tâches ne peuvent pas attendre simultanément la même direction.
