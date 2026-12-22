[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Camada TCP de hio. Sobre a base de soquetes de [hio_net](https://docs.rs/hio_net), fornece um construtor linear de soquetes, listeners, streams conectados e metades divididas, reunindo bind, connect, receive e send num event loop de núcleo único.

A interface é desenhada em torno de ownership: os métodos de configuração consomem e retornam o construtor; `bind`, `listen` e `connect` transferem o handle por valor; as duas metades resultantes de um split compartilham o mesmo descritor e fecham a conexão quando a última metade é descartada. Um soquete, portanto, nunca é registrado duas vezes, e não há necessidade de contadores atômicos nem de locks entre as metades.

O encerramento tem dois caminhos: o explícito `close().await` aguarda a conclusão do driver e retorna o erro de encerramento; a destruição, via `sock_drop`, libera o handle de forma síncrona com zero alocação na thread principal, sem bloquear o loop de eventos.

## Características principais

- Reuso de bind estilo hole-punching: `TcpSock` usa `set_reuse_addr` e `set_reuse_port` para definir as opções de reuso; `bind` abre e vincula o endereço local; `connect` conecta diretamente sobre o handle já vinculado, e a porta local permanece inalterada antes e depois da conexão. Sem vínculo prévio, `connect` abre handles novos um a um conforme os endereços candidatos; a tentativa que falha é liberada de forma síncrona antes de tentar a próxima; `connect_with` faz o primeiro payload sair junto com a negociação e devolve o buffer em todos os caminhos de falha.
- Escuta bimodal: `TcpListener::bind_reused` habilita reuso de endereço e de porta simultaneamente, permitindo que múltiplos núcleos vinculem o mesmo endereço enquanto o kernel roteia novas conexões para as respectivas filas; `TcpListener::bind` habilita apenas reuso de endereço, para que um servidor reiniciado recupere diretamente a porta original. `accept_unbound` retorna um handle ainda não registrado; `accept` assume no núcleo atual; `serve` processa em serial no lugar; `serve_concurrent` desdobra uma task por conexão no núcleo atual. Com a feature `mesh` habilitada, `serve_dispatch` entrega o handle não vinculado a `SockCorePort`, e a política de colocação o encaminha ao núcleo de trabalho com menor carga.
- Streams compactos e recepção gerenciada: `TcpStream` não retém buffer do kernel quando ocioso; o handle, o driver e o proprietário do pool compartilhados, além de uma janela de recepção opcional, cabem num estado inferior a 128 bytes. `recv_managed` aluga um bloco do pool do driver; `AsyncReadManaged::fill_buf` e `consume` leem diretamente nesse bloco, que é devolto assim que a janela é esgotada.
- Escrita zero-copy sob demanda: `AsyncWriteRent::write` sempre segue o caminho de envio regular; `write_zc` seleciona explicitamente o zero-copy e, ao atingir `SEND_ZC_THRESHOLD` (4096 bytes), delega ao envio zero-copy do driver; payloads menores continuam sendo copiados para o kernel, evitando o custo de registro e callbacks de conclusão para frames pequenos.
- Full duplex com duas metades e zero atômicos: `split` empresta `ReadHalf` e `WriteHalf` sem alocar nem incrementar contagem de referência; `into_split` entrega duas metades com ownership, cada uma portando um guard compartilhado, permitindo leitura e escrita simultâneas; o handle é fechado quando a última metade é descartada. `OwnedReadHalf::reunite` reune as duas metades do mesmo stream num `TcpStream`, levando junto a janela de recepção ainda não consumida; emparelhamento entre streams distintos retorna um `ReuniteError` contendo as duas metades.

## Controle de features

| Feature     | Estado   | Função                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Build padrão | Sem features | Bind, connect, listen, split e I/O locais, sem dependência de [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Não padrão | Adiciona `TcpListener::serve_dispatch` e `TcpError::Mesh`, introduzindo dependência de [hio_mesh](https://docs.rs/hio_mesh) |

## Estrutura de módulos

- `src/lib.rs`: declarações de módulos e reexportações na raiz da crate.
- `src/error.rs`: variantes de falha de `TcpError` — `Net`, `Io`, `Closed`, `ManagedPending` e `Mesh` — além da conversão para `std::io::Error`.
- `src/sock.rs`: construtor `TcpSock` e fluxos de bind e connect.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` e os três loops de aceitação.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, janela de recepção gerenciada e envio adaptativo.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, guard interno compartilhado e `ReuniteError`.
- `examples/tcp_echo.rs`: demonstração completa com listen reutilizado, bind de punch-through, eco das metades divididas e leitura gerenciada.

## Exemplos de uso

O exemplo completo e executável a seguir corresponde a `examples/tcp_echo.rs`:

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

## Contexto de design

Um descritor só pode ser registrado uma vez; essa restrição define a forma da interface. O `bind` de `TcpSock` consome e retorna a si mesmo; um valor já vinculado ao ser vinculado novamente retorna `InvalidInput`; `listen` e `connect` tomam o handle por valor, impedindo o chamador de reutilizá-lo após a transferência. Os três passos do punch-through são fixados em: opções de reuso, vínculo do endereço local e conexão ao par.

Quando listeners vinculam o mesmo endereço, o kernel distribui novas conexões a filas distintas; a partição entre núcleos não gera nenhuma cópia de dados. `accept_unbound` retorna um handle ainda não registrado, de modo que a política de colocação já pode ver o endereço de destino antes que qualquer núcleo assuma; `serve_dispatch` entrega o handle diretamente ao núcleo de trabalho, eliminando a ida-e-volta de primeiro registrar no núcleo receptor e depois migrar.

O stream adia buffers do kernel até serem realmente necessários. A recepção gerenciada usa blocos do pool para uma única leitura; ao consumirem a janela, são devolvidos imediatamente; conexões ociosas não ocupam blocos. Leituras regulares continuam emprestando o buffer do chamador. O envio zero-copy requer registro de memória e espera de conclusão; o custo fixo sobre payloads pequenos não compensa, por isso `write_zc` alterna entre zero-copy e cópia conforme `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` não participa dessa alternância e sempre segue o envio regular.

A divisão ocorre apenas dentro de um único núcleo. A metade emprestada não detém contagem de referência; a metade com propriedade compartilha um guard via `Rc`, e quando a última metade é destruída, a liberação é síncrona. As direções de leitura e escrita são independentes, mas a camada de prontidão mantém apenas um awaiter por direção; dois tasks não podem aguardar a mesma direção simultaneamente. O guard libera o handle de forma síncrona na thread chamadora via `sock_drop`, sem alocar tasks, sem depender de um executor e sem vazamentos.
