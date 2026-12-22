[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

A camada de sockets de domínio Unix do hio. Sobre a interface de caminho `UdsDriver` do [hio_trait](https://docs.rs/hio_trait), fornece streams conectados, listeners e metades de leitura/escrita, confinando comunicação intra-máquina como IPC local e SSH Agent a um event loop de núcleo único.

A interface só aceita `Path`, sem expor tipos de descritor, estruturas de endereço nem constantes de plataforma; todas as capacidades de baixo nível são delegadas ao driver, a crate não contém uma única linha de compilação condicional de plataforma e não depende de TCP, UDP, DNS, arquivos nem pacotes síncronos.

Os handles são gerenciados por propriedade: `connect`, `accept` e `accept_unbound` entregam handles já registrados ou ainda não registrados; `close().await` aguarda a conclusão do fechamento pelo driver e retorna o erro; a destruição, via `sock_drop`, libera o handle de forma síncrona e sem alocação na thread de chamada. As duas metades resultantes da divisão compartilham a mesma guarda; a conexão só é fechada quando a última metade é destruída, de modo que não é necessário um contador atômico nem um mutex.

## Principais características

- Binding de caminho e caminhos obsoletos: `UnixListener::bind` e `bind_with_backlog` apenas encaminham o caminho a `UdsDriver::uds_bind`. Se uma entrada obsoleta pode ser reutilizada é decisão do driver; este pacote nunca remove arquivos cegamente, por isso não sobrescreve um socket em escuta nem um arquivo não relacionado.
- Dois loops de accept: `accept_unbound` retorna um handle ainda não registrado; o chamador pode assumi-lo no núcleo atual ou entregá-lo primeiro a uma estratégia de placement; `accept` assume no núcleo atual; `serve` trata conexões em série no próprio local; `serve_concurrent` spawna uma tarefa local por conexão, de modo que um handler lento não bloqueia o loop de accept.
- Split por borrow e por ownership: `split` empresta `ReadHalf` e `WriteHalf` sem alocar nem incrementar referência; `into_split` entrega duas metades com ownership, cada uma segurando um guard compartilhado, permitindo leitura e escrita simultâneas em duas tarefas; o handle é encerrado quando a última metade sofre drop. `OwnedReadHalf::reunite` reune as duas metades do mesmo stream numa `UnixStream`; emparelhamento entre streams distintos retorna `ReuniteError` contendo as duas metades.
- Passagem opcional de handles: quando o driver implementa `UdsHandlePassDriver`, `send_with_handle` e `recv_with_handle` enviam/recebem descritores nativos atomicamente em uma única mensagem, permitindo transferir arquivos ou sockets abertos a processos na mesma máquina.

## Estrutura dos módulos

- `src/lib.rs`: declarações de módulos e reexportações da raiz da crate.
- `src/error.rs`: as variantes de falha `Net`, `Io` e `Closed` de `UdsError`, além da conversão para `std::io::Error`.
- `src/stream.rs`: `UnixStream`, conexão e tomada de posse, fechamento, passagem de handles e liberação síncrona do handle na destruição.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` e os dois loops de accept.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, o guard compartilhado interno e `ReuniteError`.
- `examples/uds_agent.rs`: demonstração de request/response de um SSH Agent simulado com emolduramento por prefixo de comprimento.

## Exemplo de uso

O exemplo completo e executável a seguir corresponde a `examples/uds_agent.rs`; roda sobre um backend em memória determinístico e comporta-se de forma idêntica em todas as plataformas:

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

## Fundamentação de design

Streams locais não têm endereço de rede, apenas um caminho. Depois de unificar o endereço em `Path`, o chamador não precisa conhecer tipos de descritor, o encodamento de `sockaddr_un` nem constantes de plataforma; binding, listening, accept e connect repousam todos sobre `UdsDriver`, razão pela qual a crate não possui compilação condicional de plataforma.

A semântica de caminhos obsoletos é delegada ao driver porque somente ele conhece as causas de falha de binding na plataforma. macOS e Linux podem usar uma conexão de sondagem para distinguir "ninguém está ouvindo" de "o arquivo ainda está em uso"; as regras de `AF_UNIX` do Windows são diferentes; se `hio_uds` executasse `remove_file` por conta própria, poderia apagar um caminho em escuta ou um arquivo não relacionado.

O fechamento é linear. Um `close().await` explícito aguarda a conclusão pelo driver e retorna o erro; a destruição, via `sock_drop`, libera o handle de forma síncrona e sem alocação na thread de chamada, sem depender do executor, e nenhum dos dois caminhos vaza o descritor. A divisão ocorre apenas em uma única thread: as metades emprestadas são apenas duas referências compartilhadas; as metades de propriedade usam `Rc` para compartilhar uma guarda, e a liberação síncrona acontece quando a última metade é destruída. As direções de leitura e de escrita são independentes entre si, mas a camada de prontidão mantém apenas um esperado por direção; duas tarefas não podem aguardar a mesma direção simultaneamente.
