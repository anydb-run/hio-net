[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

La capa UDP de hio. Sobre el fonament de sockets de [hio_net](https://docs.rs/hio_net) i el contracte de controlador de datagrames de [hio_trait](https://docs.rs/hio_trait), ofereix enllaçament de pools de ports, sockets connectats, enviament i rebuda en lotes de 64 paquets, ajust de des càrrega de segmentació i combinació, i un camí ràpid no bloquejant sense commutació de corrutines en pics calents.

La pila de datagrames té dues velocitats. La interfície asíncrona suspend la tasca i espera que el nucli progressi abans de despertar-la; la sèrie `try_` només emet una crida al sistema i retorna `None` immediatament quan el socket és buit. El mateix conjunt de manulls ofereix tots dos: el reactor pot disparar desenes de crides `try_` per buidar la cua i només recórrer a l'espera asíncrona quan realment està buida.

## Característiques principals

- Pool de ports contigus: `UdpSock::bind_pool` associa ports contigus segons el valor de `cnt`. Si s'especifica el port `P`, s'associen en ordre `P, P+1, …`; quan el port és 0, primer s'associa un port temporal i després el port triat pel nucli s'utilitza per associar els llocs restants, de manera que els ports del pool sempre queden contigus. Quan s'agoten els ports o falla qualsevol lloc, tots els sockets ja associats es desenllaçen de manera síncrona, sense deixar descriptors.
- Prendrà de manells i perforació: `UdpSock::from_std` rep directament un socket estàndard ja associat, sense reobrir el descriptor; el port triat durant la fase de perforació i l'estat del nucli es mantenen intactes; `from_unbound` rep un manell encara no registrat. `connect` fixa el contrapartit per defecte i `into_connected` lliura un `ConnectedUdp` que comparteix el mateix manell; aquest darrer emmagatzema l'adreça del contrapartit, de modo que les operacions de rebuda i enviament posteriors ja no necessiten passar-la.
- Processament en lot amb una sola crida al sistema: `UdpSendBatch` emmagatzema en parelles la càrrega i l'adreça de destí amb `BATCH_CAP` (64) com a límit; `UdpRecvBatch` prepara un buffer escriturable i una entrada de metadades per a cada solament. Cadascun implementa els contractes de propietat de `UdpBatch` i `UdpBatchMut`, de modo que el contenidor en lot pot tornar de manera segura mentre el nucli reté la càrrega. El compte retornat és el nombre de paquets acceptats pel nucli, que pot ser menor que la longitud de la cua; `drain_front` elimina el prefix ja enviat per permetre continuar amb la part restant; l'enviament en lot d'una cua buida es rebutja amb `EmptyBatch` sense passar-lo al controlador.
- Solaments de rebuda amb pool: `UdpRecvBatch::from_net_pool` pren del `NetBufPool` intern al nucli blocs de la classificació `SizeClass::K2` (2 KB, un quadre Ethernet més les capçaleres de protocol); en pics estables només es reassignen blocs del pool sense cap nova assignació. Cada solament es posa a zero un cop en muntar-lo, de modo que `try_recv_batch` pot lliurar tota la capacitat del bloc al nucli de manera segura.
- Ajust de des càrrega: `set_gro` activa o desactiva la combinació de rebuda, `gso_max_seg` informe la càrrega màxima per segment (1 indica no suportat) i `set_tos_ecn` estableix el byte de classe de trànsit que porta el bit ECN. Les plataformes no suportades accepten la petició i mantenen el comportament original; el cridanent no necessita sondejar la plataforma.
- Buidatge no bloquejant: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch` i `try_send_gso` només retornen `None` estrictament en cas de `WouldBlock` o `EAGAIN`; qualsevol altre resultat (inclosos errors durs) s'encapsula en `Some`, de modo que el reactor no confondrà un error dur amb «sense dades per ara» i no el reintentarà. `send_gso` i `try_send_gso` rebutgen amb `InvalidSegSize` i restitueixen el buffer quan la longitud del segment és 0; una crida a `try_send_gso` cobreix com a màxim `BATCH_CAP` segments i buffers més llargs es continuen enviant segons el nombre de bytes retornats.

## Estructura de mòduls

- `src/lib.rs`: declaracions de mòduls i reexportació aplanada a l'arrel del crate.
- `src/error.rs`: branques d'error de `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` — i la conversió a `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` i les dues implementacions de propietat en lot.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, el guardià de tancament i totes les vies de rebuda i enviament.
- `examples/udp_batch.rs`: demostració completa d'enviament en lot de 64 paquets, buidatge en lot i enviament segmentat.

## Exemples d'ús

L'exemple complet i executable següent correspon a `examples/udp_batch.rs`:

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

## Context de disseny

El rendiment de la agregació multipas depèn de dues coses: quants datagrames es poden transportar en un despertar i quants es poden presentar en una crida al sistema. El rebuda i enviament asíncron paquet per paquet, en pics calents, costa un despertar de màquina d'estats per paquet; la interfície en lot comprimeix 64 datagrames en una sola crida al sistema i, combinada amb segmentació per maquinari (GSO a Linux, USO a Windows, `sendmsg_x` a macOS) i combinació de rebuda (GRO/URO/`recvmsg_x`), multiplica els bytes transportats per despertar.

Els contenidors en lot es dissenyen per tant amb un límit fix. `BATCH_CAP` és una constant en temps de compilació; la longitud de les taules dels dos contenidors mai no el supera i l'escala del pic queda acotada en un sol punt. El lot d'enviament col·loca la càrrega i l'adreça de destí en dues taules paral·leles i recupera l'adreça per index, sense saltar entre estructures; el lot de rebuda assigna a cada solament una entrada de metadades que retorna d'un cop l'adreça d'origen, la longitud de la càrrega, la longitud del segment de des càrrega i el bit ECN.

Els solaments de rebuda provenen directament de la classificació de 2 KB del pool intern al nucli. El MTU de 1500 bytes més les capçaleres de protocol encaixa exactament en un bloc; els blocs del pool es reassignen entre pics i, en règim estacionari, la rebuda no genera cap assignació de pila. Com que el solament es posa a zero en muntar-lo, tota la capacitat del bloc conté bytes inicialitzats i la rebuda no bloquejant en lot pot lliurar un talls brut al nucli sense lectures no inicialitzades.

Els modes no bloquejant i asíncron comparteixen el mateix lot de manells; la diferència rau només en la semàntica. La sèrie `try_` respecta estrictament que «només `WouldBlock`/`EAGAIN` retorna `None`», de modo que el reactor no es deixarà enganyar cap a reintentar davant d'un error real; la interfície asíncrona continua carregant-se de la suspensió i el despertar. El cridanent pot buidar primer i esperar després, reduint els desperts a l'ordre dels pics.

El manejador és lineal. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` i `from_unbound` lliuren un únic propietari; `close` i `into_connected` el prenen per valor. La destrucció, mitjançant `sock_drop`, allibera de manera síncrona i sense cap assignació al fil d'execució que fa la trucada; només `close().await` explícit espera el tancament asíncron del controlador i retorna l'error. Cap de les dues vies no fuig descriptors.
