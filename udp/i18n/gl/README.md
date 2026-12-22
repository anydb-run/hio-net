[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

A capa UDP de hio. Constrúese sobre a base de sockets de [hio_net](https://docs.rs/hio_net) e o contrato de controlador de datagramas de [hio_trait](https://docs.rs/hio_trait), e ofrece vinculación de pools de portos, sockets conectados, envío e recepción por lotes de 64 paquetes, optimización da descarga de segmentación e coalescencia, así como un camiño rápido non bloqueante que evita a conmutación de corutinas durante ráfagas quentes.

O pilón de datagramas ten dous ritmos. A interfase asíncrona suspende a tarefa ata que o núcleo avanza e a desperta de novo; a serie `try_` emite unha única chamada de sistema e devolve `None` inmediatamente cando o socket está baleiro. O mesmo conxunto de manexes proporciona ambas; o reactor pode disparar media ducia de chamadas `try_` para baleirar a cola, e só rescatar á espera asíncrona cando está de facto baleiro.

## Características principais

- Poza de portos contiguos: `UdpSock::bind_pool` vincula portos contiguos segundo `cnt`. Ao especificar o porto `P`, vúlcanse secuencialmente `P, P+1, …`; cando o porto é 0, primeiro vúlcase un porto temporal e despois o porto seleccionado polo núcleo vúlcase nas posicións seguintes, polo que os portos da poza son sempre contiguos. Cando os portos se agotan ou calquera posición falla, todos os sockets vinculados libéranse de forma síncrona, sen deixar descricionadores.
- Tomar posesión da manexa e perforamento: `UdpSock::from_std` toma directamente o socket estándar xa vinculado, sen reabrir o descritor; o porto escollido durante a fase de perforamento e o estado do núcleo consérvanse intactos. `from_unbound` toma posesión de manexes aínda non rexistrados. `connect` fixa o extremo predeterminado; `into_connected` entrega un `ConnectedUdp` que posúe a mesma manexa, o cal almacena o enderezo do extremo oposto, polo que os seguintes envíos e recepcións xa non necesitan transmitir o enderezo.
- Procesamento por lotes cunha única chamada de sistema: `UdpSendBatch` garda en parella a carga e o enderezo de destino cun tope de `BATCH_CAP` (64); `UdpRecvBatch` prepara para cada slot un búfer escribible e un rexistro de metadatos. Ambos implementan respectivamente os contratos de posesión de `UdpBatch` e `UdpBatchMut`; mentres o núcleo retén a carga, o contedor por lotes pode devolverse en seguridade. A contaxe devolta é o número de paquetes aceptados polo núcleo, que pode ser menor que a lonxitude da cola; `drain_front` elimina ese prefijo xa enviado e permite continuar co envío da parte restante. Un envío por lotes cunha cola baleira réxase por `EmptyBatch` sen descender ao controlador.
- Slots de recepción por pool: `UdpRecvBatch::from_net_pool` presta bloques do nivel `SizeClass::K2` (2 KB, un cadro de Ethernet máis a cabecera de protocolo) do `NetBufPool` interno do núcleo; en ráfagas estables só se recuperan bloques do pool, sen asignacións novas. Cada slot ponse a cero unha única vez cando se carga, polo que `try_recv_batch` pode entregar en seguridade a capacidade completa do bloque ao núcleo.
- Optimización de descarga: `set_gro` activa ou desactiva a coalescencia de recepción; `gso_max_seg` informa da carga máxima por segmento (1 indica non suportado); `set_tos_ecn` define o byte de clase de servizo que porta os bits de ECN. As plataformas non compatíbeis aceptan a solicitude e manteñen o comportamento orixinal; o chamador non necesita detectar a plataforma.
- Baleirado non bloqueante: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` devolven `None` estritamente só en `WouldBlock` ou `EAGAIN`; os demais resultados (incluídos erros duros) están encapsulados en `Some`, polo que o reactor non interpretará un erro duro como «sen datos aínda» nin o retryará. `send_gso` e `try_send_gso` rexeitan cunha lonxitude de segmento de 0 mediante `InvalidSegSize` e devolven o búfer; unha chamada a `try_send_gso` cobre como máximo `BATCH_CAP` segmentos, e búfers máis longos continúan enviándose segundo os bytes devoltos.

## Estrutura dos módulos

- `src/lib.rs`: declaracións de módulos e reexportacións achachas na raíz do crate.
- `src/error.rs`: as ramas de fracaso de `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` — así como a conversión a `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` e as dúas implementacións de posesión por lotes.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, a garda de peche e todos os camiños de envío e recepción.
- `examples/udp_batch.rs`: demostración completa de envío por lotes de 64 paquetes, baleirado por lotes e envío segmentado.

## Exemplos de uso

O seguinte exemplo completo e executable corresponde a `examples/udp_batch.rs`:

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

## Contexto de deseño

O ancho de banda da agregación multipista depende de dous factores: cantos datagramas se poden levar nunha única activación e cantos se poden presentar nunha única chamada de sistema. O envío e recepción asíncronos paquete a paquete pagan unha activación da máquina de estados por cada paquete durante ráfagas quentes; a interfase por lotes comprime 64 datagramas nunha única chamada de sistema, e xunto coa segmentación por hardware (GSO en Linux, USO en Windows, `sendmsg_x` en macOS) e a coalescencia de recepción (GRO/URO/`recvmsg_x`), os bytes transportados por activación multiplican.

Os contedores por lotes deseñanse así cun tope fixo. `BATCH_CAP` é unha constante en tempo de compilación; as lonxitudes das táboas dos dous contedores non a exceden, de modo que a escala da ráfaga só se limita nun único punto. O lote de envío garda a carga e o enderezo de destino en dúas táboas paralelas; o enderezo obtense por índice, sen saltos entre estruturas. O lote de recepción asigna un rexistro de metadatos a cada slot, devolvendo de contado o enderezo de orixe, a lonxitude da carga, a lonxitude do segmento de descarga e os bits de ECN.

Os slots de recepción provén directamente do nivel de 2 KB do pool interno do núcleo. Un MTU de 1500 bytes máis a cabecera de protocolo cabe xusto nun bloque; os bloques do pool recólense repetidamente entre ráfagas, e en réxime estable a recepción non xera asignacións de montón. Cada slot ponse a cero na carga, polo que a capacidade total do bloque son bytes xa inicializados; a recepción por lotes non bloqueante pode entregar a lonxitude completa ao núcleo sen lecturas non inicializadas.

O non bloqueante e o asíncrono comparten o mesmo conxunto de manexes; a diferenza é puramente semántica. A serie `try_` cumpre estritamente que «só `WouldBlock`/`EAGAIN` xera `None`»; o reactor non se engana en reintentar cando atopa un erro real. A interfase asíncrona segue a encargarse da suspensión e da activación. O chamador pode baleirar primeiro e despois esperar, reducindo o número de activacións á orde do número de ráfagas.

Os manipulos son lineais. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` e `from_unbound` transfiran a propiedade única; `close` e `into_connected` recíben a por valor; a destrución mediante `sock_drop` libera de forma síncrona no fío chamador sen asignacións, e só o explícito `close().await` agarda polo peche asíncrono do controlador e devolve un erro; ningunha das dúas traxectorias perde descricionadores.
