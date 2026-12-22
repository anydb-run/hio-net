[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

A camada UDP do hio. Sobre a base de sockets do [hio_net](https://docs.rs/hio_net) e o contrato de driver de datagramas do [hio_trait](https://docs.rs/hio_trait), fornece pool de portos para bind, sockets conectados, envio e recepção em lote de 64 pacotes, otimização de offload de segmentação e junção, e um caminho rápido não bloqueante que não alterna co-rotinas em rajadas intensas.

A pilha de datagramas tem duas velocidades. A interface assíncrona suspende a tarefa até o kernel ter progresso e, então, a desperta; a série `try_` faz apenas uma chamada de sistema e retorna `None` imediatamente quando o socket está vazio. O mesmo conjunto de handles fornece ambos: o reactor pode disparar dezenas de `try_` consecutivos para drenar a fila e só recorrer à espera assíncrona quando ela está genuinamente vazia.

## Características principais

- Pool de portas contínuas: `UdpSock::bind_pool` vincula portas consecutivas conforme `cnt`. Ao especificar a porta `P`, vincula sequencialmente `P, P+1, …`; quando a porta é 0, primeiro vincula uma porta temporária e em seguida usa a porta escolhida pelo kernel para continuar vinculando os slots subsequentes, de modo que as portas no pool permanecem sempre contíguas. Quando as portas se esgotam ou qualquer slot falha, todos os sockets já vinculados são liberados de forma síncrona, sem deixar descritores.
- Assunção de handles e punch-through: `UdpSock::from_std` assume diretamente um socket padrão já vinculado, sem reabrir o descritor; a porta escolhida na fase de punch-through e o estado do kernel são preservados como estão; `from_unbound` assume um handle ainda não registrado. `connect` fixa o par padrão e `into_connected` entrega um `ConnectedUdp` que retém o mesmo handle; este armazena o endereço do par, e as operações de I/O subsequentes não transmitem mais o endereço.
- Processamento em lote com uma única chamada de sistema: `UdpSendBatch` armazena pares de payload e endereço de destino com limite de `BATCH_CAP` (64); `UdpRecvBatch` reserva uma buffer gravável e uma entrada de metadados por slot. Ambos implementam, respectivamente, os contratos de propriedade de `UdpBatch` e `UdpBatchMut`; enquanto o kernel detém o payload, o contêiner de lote pode retornar com segurança. O contador retornado é o número de pacotes aceitos pelo kernel, podendo ser menor que o tamanho da fila; `drain_front` remove o prefixo já enviado, permitindo o envio da porção restante; um lote de envio com fila vazia é rejeitado com `EmptyBatch` sem descer ao driver.
- Slots de recepção poolizados: `UdpRecvBatch::from_net_pool` empresta blocos da classe `SizeClass::K2` (2 KB, um quadro Ethernet mais cabeçalhos de protocolo) do `NetBufPool` interno ao kernel; em rajadas estáveis, apenas os blocos do pool são recuperados, sem nova alocação. Cada slot é zerado uma única vez ao ser carregado, de modo que `try_recv_batch` pode entregar com segurança a capacidade inteira do bloco ao kernel.
- Ajuste de offload: `set_gro` liga ou desliga a junção de recepção; `gso_max_seg` relata o payload máximo por segmento (1 indica não suportado); `set_tos_ecn` define o byte de classe de serviço que carrega os bits de ECN. Plataformas não suportadas aceitam a solicitação e mantêm o comportamento original; o chamador não precisa sondar a plataforma.
- Drenagem não bloqueante: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch` e `try_send_gso` retornam `None` estritamente apenas em caso de `WouldBlock` ou `EAGAIN`; todos os demais resultados (incluindo erros fatais) são encapsulados em `Some`, de modo que o reactor não confunde um erro fatal com 'falta temporária de dados' e não faz nova tentativa. `send_gso` e `try_send_gso` rejeitam com `InvalidSegSize` e devolvem o buffer quando o tamanho do segmento é 0; uma chamada a `try_send_gso` cobre no máximo `BATCH_CAP` segmentos, e buffers mais longos são reenviados conforme o número de bytes retornado.

## Estrutura de módulos

- `src/lib.rs`: declarações de módulos e reexportação plana na raiz da crate.
- `src/error.rs`: variantes de falha de `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` — e a conversão para `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` e as duas implementações de propriedade em lote.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, guarda de fechamento e todos os caminhos de I/O.
- `examples/udp_batch.rs`: demonstração completa de envio em lote de 64 pacotes, drenagem em lote e envio segmentado.

## Exemplo de uso

O seguinte exemplo completo e executável corresponde a `examples/udp_batch.rs`:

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

## Contexto de projeto

O throughput da agregação multipath depende de dois fatores: quantos datagramas uma única desperta consegue mover e quantos uma única chamada de sistema consegue submeter. I/O assíncrono pacote a pacote paga uma desperta da máquina de estados por pacote em rajadas intensas; a interface em lote comprime 64 datagramas numa única chamada de sistema. Combinada com segmentação por hardware (GSO no Linux, USO no Windows, `sendmsg_x` no macOS) e junção de recepção (GRO/URO/`recvmsg_x`), o número de bytes transportados por desperta multiplica-se.

Os contêineres de lote são, portanto, projetados com um teto fixo. `BATCH_CAP` é uma constante em tempo de compilação; o comprimento das tabelas dos dois contêineres não o excede, e a escala da rajada é restrita em um único ponto. O lote de envio guarda payload e endereço de destino em duas tabelas paralelas; o endereço é acessado por índice, sem saltos entre estruturas. O lote de recepção associa uma entrada de metadados a cada slot, trazendo de uma vez o endereço de origem, o comprimento do payload, o comprimento do segmento offload e os bits de ECN.

Os slots de recepção vêm diretamente da classe de 2 KB do pool interno ao kernel. O MTU de 1500 bytes mais os cabeçalhos de protocolo encaixa exatamente num bloco; os blocos do pool são reciclados entre rajadas, e em regime estável a recepção não gera alocação de heap. Cada slot é zerado no carregamento, de modo que toda a capacidade do bloco consiste em bytes inicializados; a recepção não bloqueante em lote pode entregar a fatia crua ao kernel sem leitura de dados não inicializados.

Os modos não bloqueante e assíncrono compartilham o mesmo conjunto de handles; a diferença é puramente semântica. A série `try_` obedece rigorosamente à regra de que `None` só ocorre com `WouldBlock`/`EAGAIN`; o reactor, ao encontrar um erro real, não é induzido a nova tentativa. A interface assíncrona continua responsável por suspender e despertar. O chamador pode primeiro drenar e, em seguida, aguardar, reduzindo o número de despertas à mesma ordem de magnitude do número de rajadas.

Os handles são lineares. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` e `from_unbound` transferem a propriedade única; `close` e `into_connected` assumem por valor; a destruição via `sock_drop` libera de forma síncrona com zero alocação na thread chamadora, e `close().await` explícito aguarda o fechamento assíncrono do driver e retorna erro; nenhum dos dois caminhos vaza descritores.
