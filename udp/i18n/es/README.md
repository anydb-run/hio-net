[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Capa UDP de hio. Sobre la base de sockets de [hio_net](https://docs.rs/hio_net) y el contrato de controlador de datagramas de [hio_trait](https://docs.rs/hio_trait), ofrece asociación de pools de puertos, sockets conectados, envío y recepción por lotes de 64 paquetes, ajuste de offload de segmentación y agrupación, y una ruta rápida no bloqueante que no alterna corutinas durante ráfagas calientes.

La pila de datagramas tiene dos velocidades. La interfaz asíncrona suspende la tarea y espera a que el núcleo haga avance antes de despertar; la serie `try_` emite una sola syscall y devuelve `None` de inmediato cuando el socket está vacío. El mismo conjunto de handles proporciona ambas, de modo que el reactor puede disparar decenas de `try_` consecutivos para drenar la cola y solo recurrir a la espera asíncrona cuando realmente está vacía.

## Características principales

- Pila de puertos consecutivos: `UdpSock::bind_pool` vincula puertos consecutivos según `cnt`. Al especificar el puerto `P`, se vinculan secuencialmente `P, P+1, …`; si el puerto es 0, primero se vincula un puerto temporal y luego se continúan los slots posteriores con el puerto asignado por el kernel, de modo que los puertos dentro de la pila son siempre consecutivos. Al agotarse los puertos o fallar cualquier slot, todos los sockets ya vinculados se liberan de forma síncrona, sin dejar descriptores.
- Toma de posesión de handles y perforación de NAT: `UdpSock::from_std` toma directamente un socket estándar ya asociado sin reabrir el descriptor; los puertos y el estado del kernel seleccionados durante la fase de perforación se conservan tal cual. `from_unbound` toma posesión de un handle aún no registrado. `connect` fija el par predeterminado y `into_connected` entrega un `ConnectedUdp` que retiene el mismo handle; este último guarda la dirección del par, de modo que los envíos y recepciones posteriores ya no requieren pasar la dirección.
- Lote en una sola syscall: `UdpSendBatch` guarda pares de carga y dirección de destino con `BATCH_CAP` (64) como tope; `UdpRecvBatch` reserva un búfer escribible y una entrada de metadatos por ranura. Ambos implementan los contratos de propiedad de `UdpBatch` y `UdpBatchMut` respectivamente, de modo que el contenedor de lote puede devolver de forma segura mientras el kernel retenga la carga. El conteo devuelto es el número de paquetes aceptados por el kernel, que puede ser menor que la longitud de la cola; `drain_front` elimina este prefijo ya enviado y permite continuar con el resto. Un envío por lote sobre cola vacía se rechaza con `EmptyBatch` sin propagarse al controlador.
- Ranuras de recepción en pool: `UdpRecvBatch::from_net_pool` pide prestados bloques de `NetBufPool` del kernel en la categoría `SizeClass::K2` (2 KB, un tramo Ethernet más encabezados de protocolo); en ráfagas estables solo se reciclan bloques del pool sin nueva asignación. Cada ranura se pone a cero una vez al cargarla, por lo que `try_recv_batch` puede entregar con seguridad la capacidad total del bloque al kernel.
- Ajuste de offload: `set_gro` conmuta la agrupación de recepción, `gso_max_seg` informa la carga máxima por segmento (1 indica no compatible) y `set_tos_ecn` establece el byte de clase de servicio que porta los bits ECN. Las plataformas no compatibles aceptan la solicitud y mantienen el comportamiento original; el llamante no necesita sondar la plataforma.
- Drenado no bloqueante: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch` y `try_send_gso` devuelven estrictamente `None` solo ante `WouldBlock` o `EAGAIN`; cualquier otro resultado (incluidos errores duros) queda envuelto en `Some`, de modo que el reactor no interpreta un error duro como «no hay datos por ahora» y reintenta. `send_gso` y `try_send_gso` rechazan con `InvalidSegSize` y devuelven el búfer cuando la longitud del segmento es 0; una llamada a `try_send_gso` cubre como máximo `BATCH_CAP` segmentos, y un búfer más largo se reenvía según el número de bytes devueltos.

## Estructura de módulos

- `src/lib.rs`: declaración de módulos y reexportación plana en la raíz del crate.
- `src/error.rs`: ramas de fallo de `UdpError` (`Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`) y la conversión a `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` y las dos implementaciones de propiedad para lotes.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, el guardián de cierre y todas las rutas de envío y recepción.
- `examples/udp_batch.rs`: demostración completa de envío por lote de 64 paquetes, drenado por lotes y envío segmentado.

## Ejemplo de uso

El siguiente ejemplo completo y ejecutable corresponde a `examples/udp_batch.rs`:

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

## Contexto de diseño

El throughput de la agregación multipath depende de dos cosas: cuántos datagramas se retiran en un solo despertar y cuántos se envían en una sola syscall. El envío y recepción asíncrono paquete a paquete paga un despertar del mecanismo de estados por cada paquete durante ráfagas calientes; la interfaz por lotes empaqueta 64 datagramas en una sola syscall y, combinada con segmentación por hardware (GSO en Linux, USO en Windows, `sendmsg_x` en macOS) y agrupación de recepción (GRO/URO/`recvmsg_x`), multiplica los bytes transportados por unidad de despertar.

Los contenedores de lote se diseñan por tanto con tope fijo. `BATCH_CAP` es una constante en tiempo de compilación; la longitud de las tablas de ambos contenedores no la supera, de modo que la escala de ráfaga se约束 en un único punto. El lote de envío guarda carga y dirección de destino en dos tablas paralelas y accede a la dirección por índice, sin saltar entre estructuras; el lote de recepción asocia una entrada de metadatos a cada ranura y trae de una vez la dirección de origen, longitud de carga, longitud de segmento offload y los bits ECN.

Las ranuras de recepción provienen directamente de la categoría de 2 KB del pool del kernel. El MTU de 1500 bytes más los encabezados de protocolo cabe justo en un bloque; los bloques del pool se reciclan repetidamente entre ráfagas y, en régimen estable, la recepción no produce asignaciones en pila. Al cargar la ranura se pone a cero, de modo que toda la capacidad del bloque está compuesta por bytes inicializados y la recepción no bloqueante por lotes puede entregar la rebanada cruda al kernel sin lecturas no inicializadas.

No bloqueante y asíncrono comparten el mismo conjunto de handles; la diferencia es puramente semántica. La serie `try_` cumple estrictamente la regla de que «solo `WouldBlock`/`EAGAIN` devuelve `None`», de modo que el reactor no se ve inducido a reintentar ante un error real; la interfaz asíncrona sigue encargándose de suspender y despertar. El llamante puede drenar primero y esperar después, reduciendo el número de despertares al mismo orden que el de ráfagas.

Los manejadores son lineales. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` y `from_unbound` ceden la propiedad única; `close` e `into_connected` toman por valor. La destrucción, mediante `sock_drop`, libera de forma síncrona en el hilo llamador sin asignaciones; solo el `close().await` explícito espera el cierre asíncrono del controlador y devuelve errores. Ninguna de las dos rutas fuga descriptores.
