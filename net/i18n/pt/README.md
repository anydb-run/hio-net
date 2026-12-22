# hio_net

Base comum da stack de rede hio. Reúne numa mesma camada as partes partilhadas pelos diferentes backends de transporte: resolução in-place de literais de endereço, pools de buffers criados preguiçosamente por núcleo, construtor de opções de socket e manípulos de socket lineares ainda não assumidos por nenhum núcleo.

A interface é projetada em torno de um loop de eventos de núcleo único. `NetCore<D>` detém um driver e um pool de buffers; `Unbound<D>` representa um soquete configurado, porém não registrado; `ToSockAddr` apenas resolve endereços numéricos, sem consulta de nome de domínio.

## Avaliação de desempenho

${ ./bench.md }

## Características principais

- Resolução de endereços sem alocação: `to_sock_addr` e `first_sock_addr` do `ToSockAddr` resolvem texto in situ para `SocketAddr`, sem resolução de nomes de domínio. `SingleAddrIter` armazena o resultado em um `Option<SocketAddr>` na pilha; `size_hint`, `count` e `ExactSizeIterator::len` são derivados deste único campo. Implementações disponíveis para `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` e `&T`; texto inválido retorna `NetError::InvalidAddr`, origem vazia retorna `NetError::EmptyAddr`.
- Pool de buffers preguiçoso: `NetBufPool<D>` usa dois `OnceCell` para armazenar separadamente o pool gerenciado pelo driver e o pool de arena local. `NetBufPool::new` e `NetCore::new` apenas criam slots vazios, sem alocar buffers; `driver_pool` só solicita ao `NetDriver::buf_pool_new` na primeira chamada, falhas não são em cache e a próxima chamada tenta novamente; `local_pool` só cria o pool com `BufPool::with_cfg` na primeira chamada. `alloc(size)` seleciona a menor `SizeClass` que acomode `size`; `alloc_class(class)` pega diretamente a classe de tamanho especificada.
- Gancho de reclusão a 1 Hz: se o pool local for criado quando já estiver dentro de `hio_exec::CoreContext`, será registado como `ReclaimHook` via `hio_exec::try_register_reclaim`; o tick de reclusão por segundo do executor passa a chamar `on_reclaim` para liberar arenas ociosas. `is_reclaim_registered` reporta o resultado do registo; fora de contexto, o pool permanece não registado, permitindo criá-lo antes do loop de arranco. `trim_idle_rss(now_ns)` aciona manualmente o mesmo fluxo de reclusão quando o pool já existe; pools não criados não serão criados por isso. O destrutor de `NetBufPool` cancela o registo do gancho.
- Manípulos de socket lineares: `Unbound<D>` encapsula `NetDriver::UnboundSock` e é movido por valor entre threads; `adopt` consome o manípulo e invoca `NetDriver::sock_adopt` no núcleo de destino, pelo que o mesmo descriptor não pode ser registado duas vezes. `OwnedSock<D>` é o proprietário de um manípulo já registado, guardando-o num `ManuallyDrop`; a destruição liberta de forma síncrona, enquanto `close` e `into_parts` transferem o manípulo por valor para o callback de conclusão do driver ou para outro encapsulamento. `SockOpt` é um construtor copiável de `SockCfg`, disponibilizando `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` e `with_v6_only`; dois métodos de definição em lote reutilizam diretamente a implementação de `SockCfg`. `NetCore<D>` partilha o driver e o pool através de dois `Rc`; `clone` apenas incrementa a contagem de referências.
- Baixo acoplamento e sem sincronização entre threads: o crate depende apenas de `hio_trait`, `hio_buf` e `hio_exec` (além de `thiserror`), sem depender de `hio_sync`, `hio_dns` ou de crates de protocolo. `NetBufPool` usa `PhantomData<*mut ()>` para manter `!Send + !Sync`; `NetCore<D>` herda a mesma restrição através do `Rc<NetBufPool<D>>` que o contém; entre threads apenas se move a posse de `Unbound<D>`. O estado interno do pool é organizado com `Rc`, `Cell` e `RefCell`, sem instruções atómicas nem locks.

## Estrutura de ficheiros

- `src/lib.rs`: declarações de módulos, documentação de nível de crate, restrições de lint globais e reexportações na raiz do crate.
- `src/error.rs`: variantes de falha de `NetError`, alias `Result<T>` e conversão para `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` e todas as implementações de origem de endereço.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` e `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` e `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, o genérico `ReuniteError<R, W>` e as macros `forward_half!` e `split_io!`; as metades de empréstimo e posse de TCP e UDS, bem como as implementações de traits de leitura/escrita, reutilizam-nas.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` e `DEFAULT_BACKLOG`, partilhados pelos listeners de TCP e UDS. O loop síncrono termina apenas em caso de falha na aceitação; uma falha no handler afeta somente a ligação correspondente; `serve_with` encaminha cada falha de handler para o callback.
- `examples/net_base.rs`: demonstração completa de resolução de endereços, pool de buffers preguiçoso e soquetes não vinculados.

## Utilização e interface

O exemplo completo e executável abaixo corresponde a `examples/net_base.rs`:

```rust
//! Resolve endereços de socket in-place, empresta buffers de pool criados preguiçosamente e assume um socket linear não vinculado num único núcleo.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Resolve origens de texto e valor, sem tocar na heap.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Resolução in-place de literais de texto: não faz consultas DNS nem produz strings intermédias. IPv4 e IPv6
  // literais partilham a mesma entrada.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Um valor de endereço com porta já existe em memória; a origem por tuplo apenas o encapsula em `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Na primeira utilização cria dois pools e assume um socket não vinculado.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` encapsula um pool não inicializado: os dois pools de recurso ainda não existem, pelo que a construção do núcleo
  // não alocam qualquer armazenamento de buffers.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // A primeira emprestagem local cria o pool de arenas. Como a este ponto já estamos dentro de um contexto de núcleo, o pool ainda regista
  // o seu gancho de reclusão a 1 Hz.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` seleciona a menor classe de tamanho capaz de acolher o tamanho pedido.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // O pool de receção gerido pelo driver é criado pelo backend na primeira emprestagem e depois em cache; resultados de falha de criação não ficam em cache.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // As opções são um construtor copiável que encapsula o `SockCfg` do contrato.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` é um manípulo linear: a assunção o consome e regista-o no núcleo atual, pelo que o mesmo descriptor não pode ser
  // assumido duas vezes.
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

## Contexto de projeto

O `ToSocketAddrs` da biblioteca padrão encaminha texto para resolução de nomes de domínio, podendo alocar e bloquear, e acopla a resolução numérica à de nomes no mesmo caminho. `hio_net` trata apenas de endereços numéricos: o texto é resolvido in-place via `SocketAddr::parse`, e as strings de domínio ficam por conta de `hio_dns` a montante. `ToSockAddr` unifica, por meio de trait, origens como texto, `SocketAddr`, tuplos de endereço e porta e arrays, de modo que o código de protocolo não precisa distinguir o tipo fornecido pelo chamador; `SingleAddrIter` permite devolver um único resultado na forma de iterador, sem caixas nem alocar um `Vec`.

A escolha do pool de buffers depende se as conexões realmente utilizam recepção gerenciada. Programas que apenas enviam e recebem em soquetes convencionais não necessitam do pool do driver; programas que fazem pouco parsing de protocolo também não exigem grandes arenas. Os dois `OnceCell` adiam a criação até o primeiro empréstimo; `NetBufPool::new` em si não produz alocação em heap, e `NetCore::new` apenas aloca um `Rc` para o handle compartilhado. Resultados de falha de `driver_pool` não são gravados no slot, evitando que um erro transitório torne o pool permanentemente indisponível. O pool do driver é alocado pelo backend em blocos fixos; o pool local mapeia arenas por classe de tamanho. Como seus propósitos diferem, um não dispara o outro.

A arena expande durante picos de tráfego, mas após a rajada os blocos ociosos continuam ocupando páginas mapeadas. Cada núcleo já possui o tick de reclaims do executor; o pool só precisa se registrar como `ReclaimHook`, sem precisar de timer próprio nem thread em segundo plano. A granularidade de um segundo é suficiente para recuperar memória ociosa sem que a coleta em si vire sobrecarga. O reclaims está acoplado ao executor, não ao pool: o critério de ociosidade tem uma fonte de relógio unificada, e o pool não precisa deter um timer nem presumir que está dentro de um loop em execução.

Um descritor de soquete só pode ser registrado uma vez; `Unbound` incorpora essa restrição ao sistema de tipos via `adopt` consumível: o handle é passado por valor e, após a adoção, o valor original deixa de existir. O estado do pool pertence a um único núcleo; `!Send + !Sync` de `NetBufPool` torna o compartilhamento entre threads um erro de compilação. Entre núcleos apenas se move `Unbound`, cujo handle subjacente é `Send`. Assim, sem contadores atômicos nem locks, a corretude é garantida por propriedade e não por primitivas de sincronização.

## Detalhe da avaliação de desempenho

${ ./bench/detail.md }
