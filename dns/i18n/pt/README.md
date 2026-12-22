# hio_dns

Camada de resolução DNS do hio. Executa consultas de domínio dentro de um runtime assíncrono de núcleo único, sem mais delegar chamadas síncronas e bloqueantes como `getaddrinfo` para a pool de threads. Os sockets vêm de [hio_net](https://docs.rs/hio_net) e o contrato dos drivers de E/S vem de [hio_trait](https://docs.rs/hio_trait).

Os pacotes de consulta são escritos em um buffer de pilha fixo e as respostas são analisadas no próprio pacote; os resultados de resolução são armazenados em cache por TTL dentro do núcleo, e consultas concorrentes com o mesmo nome enviam apenas um pacote de rede. Domínios dual-stack resolvem `A` e `AAAA` em paralelo conforme a RFC 8305 e depois usam uma lista de endereços intercalados para a corrida de conexão.

Por padrão, apenas UDP é utilizado. Ao habilitar o recurso `tcp`, são adicionados `resolve_auto`, `connect_happy` e `connect_happy_with`; respostas truncadas passam automaticamente a usar consultas TCP.

## Avaliação de Desempenho

${ ./bench.md }

## Características principais

- Codec sem alocação na heap: `encode_query` escreve a consulta em um array de pilha de 1232 bytes, incluindo um registro EDNS0 OPT que declara um payload UDP de 1232 bytes; `decode_reply` lê a resposta in place e pula o OPT. Ponteiros de compressão só permitem saltos estritamente para trás, com limites no número de saltos, nas fronteiras do destino e no comprimento dos nomes; ponteiros circulares maliciosos resultam em `PointerLoop` ou `MalformedPkt`.
- Cache TTL compacto: LRU duplamente encadeado com limite fixo; slots são reutilizados de uma lista de livres e o cache não cresce mais após atingir o limite. Cada entrada registra um momento absoluto de expiração, e um gancho de reciclagem a 1 Hz remove as entradas expiradas.
- Mesclagem de consultas em andamento: consultas concorrentes com a mesma `(domínio, tipo)` compartilham um `Notify`; apenas o primeiro chamador acessa a rede e os demais leem o mesmo resultado após o despertar. Se o líder for cancelado, um resultado de tempo limite é publicado, evitando que os subsequentes fiquem suspensos indefinidamente.
- Corrida de pilha dupla: consulta `AAAA` e `A` simultaneamente. Se `A` tiver sucesso primeiro, `AAAA` recebe 50 ms de tempo de recuperação; se `AAAA` tiver sucesso primeiro, `A` continua a consulta, pois após a falha de todas as tentativas IPv6 só a lista IPv4 serve de fallback. Quando uma família falha ou fica vazia, a outra continua até o próprio tempo limite de consulta, sem desistir precocemente por falha em uma só família. Na conexão, os endereços são ordenados alternando IPv6 e IPv4, com tentativas iniciadas a 250 ms de intervalo; quando a única tentativa em curso falha, o próximo endereço é iniciado imediatamente; a primeira conexão bem-sucedida cancela todas as tarefas perdedoras e reclaima seus sockets.
- Dois caminhos, UDP e TCP: respostas normais transitam por UDP, com sockets de servidor de nomes e buffers de recepção reutilizados por servidor; com a feature `tcp` habilitada e o driver implementando `TcpDriver`, respostas com flag de truncamento são automaticamente reenviadas como consultas TCP com prefixo de comprimento de dois bytes.
- Configuração do sistema: `load_system_cfg` lê `/etc/resolv.conf` e `/etc/hosts` em Unix; no Windows, lê `%SystemRoot%\System32\drivers\etc\hosts`, e sempre acrescenta o endereço de loopback de `localhost`. Na ausência dos arquivos, recorre a `127.0.0.1:53` e a uma tabela de hosts vazia, mantendo comportamento idêntico em ambientes sandbox e Miri.

## Layout de arquivos

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` e proteção contra ponteiros compressos.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` e `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, tabela de slots LRU e mesclagem de consultas em andamento.
- `src/resolver/`: `Resolver`, responsável pela tabela de hosts, cache, consultas UDP e fallback TCP; `mod.rs` com estado compartilhado e entrada única de consulta, `future.rs` com o tipo de retorno pronto ou pendente, `udp.rs` e `tcp.rs` para os dois caminhos de transporte, respectivamente.
- `src/eyeball.rs`: intercalamento de endereços, corrida de resolução dual-stack e corrida de conexão.
- `examples/dns_resolve.rs`: demonstração completa de resolução, intercalamento de endereços e corrida.

## Uso e interface

O exemplo completo e executável a seguir corresponde a `examples/dns_resolve.rs`:

```rust
//! Resolve um domínio de pilha dupla e inicia a corrida entre os endereços obtidos.
//!
//! O programa roda em um backend de memória determinístico: uma tarefa faz o papel de servidor de nomes, o resolvido por meio de simulação
//! de rede envia e recebe datagramas reais, e o executor avança o relógio simulado. Assim, a ordem dos endereços impressos em qualquer
//! plataforma é a mesma.
//!
//! Após ativar `--features tcp`, o exemplo também resolve via [`hio_dns::connect_happy`]
//! [`hio_dns::connect_happy`] e estabelece a conexão: primeiro reenvia por TCP respostas UDP truncadas, depois aplica a mesma corrida de conexão.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  rc::Rc,
  time::Duration,
};

use hio_buf::{LocalBuf, LocalBufMut};
#[cfg(feature = "tcp")]
use hio_dns::connect_happy;
use hio_dns::{
  DnsCfg, EDNS_OPT_LEN, MAX_PKT_LEN, QType, Resolver, interleave_addr_li, race_connect,
};
use hio_exec::Executor;
use hio_mock::{MockDriver, MockSock};
use hio_net::{NetCore, SockOpt};
use hio_trait::{Domain, DriverCfg, IoResult, SockType, TcpDriver, UdpDriver};

/// Porta da conexão de exemplo.
const PORT: u16 = 8080;
/// TTL de cada resposta retornada pelo servidor de exemplo.
const TTL: u32 = 60;

/// Abre e assume a posse de um socket de stream não vinculado.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Vincula um socket de datagrama em uma porta temporária de loopback.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Constrói a palavra de flags de resposta, com a flag de truncamento opcional.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Ecoa a consulta de `query`, incluindo uma resposta com endereço de loopback.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // O registro EDNS0 OPT no final da consulta não é ecoado na resposta.
  let question = &query[..query.len() - EDNS_OPT_LEN];
  let mut out = question.to_vec();
  out[2..4].copy_from_slice(&reply_flag(false, 0).to_be_bytes());
  out[6..8].copy_from_slice(&1u16.to_be_bytes());
  out[8..12].fill(0);
  let qtype_off = question.len() - 4;
  let qtype = u16::from_be_bytes([question[qtype_off], question[qtype_off + 1]]);
  out.extend_from_slice(&[0xC0, 0x0C]);
  out.extend_from_slice(&qtype.to_be_bytes());
  out.extend_from_slice(&1u16.to_be_bytes());
  out.extend_from_slice(&TTL.to_be_bytes());
  match ip {
    IpAddr::V4(v4) => {
      out.extend_from_slice(&4u16.to_be_bytes());
      out.extend_from_slice(&v4.octets());
    }
    IpAddr::V6(v6) => {
      out.extend_from_slice(&16u16.to_be_bytes());
      out.extend_from_slice(&v6.octets());
    }
  }
  out
}

/// Responde `127.0.0.1` para `A` e `::1` para `AAAA`, até o loop ser descartado.
async fn serve(driver: Rc<MockDriver>, sock: MockSock) {
  loop {
    let (res, buf) = driver
      .udp_recv_from(&sock, LocalBufMut::with_cap(MAX_PKT_LEN))
      .await;
    let Ok((n, src)) = res else {
      continue;
    };
    let query = &buf.as_slice()[..n];
    let qtype_off = query.len() - 4 - EDNS_OPT_LEN;
    let qtype = u16::from_be_bytes([query[qtype_off], query[qtype_off + 1]]);
    let ip = if qtype == QType::Aaaa.code() {
      IpAddr::V6(Ipv6Addr::LOCALHOST)
    } else {
      IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let pkt = reply_pkt(query, ip);
    let _ = driver
      .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
      .await;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let (server, nameserver) = bind_udp(&core)?;
  let _server_task = exec.spawn(serve(Rc::clone(&driver), server));

  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(1);
  let resolver = Resolver::new(core.clone(), cfg);

  let listener = open_stream(&core)?;
  core
    .driver()
    .tcp_bind(&listener, SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)))?;
  core.driver().tcp_listen(&listener, 16)?;

  exec.block_on(async {
    let v4_li = resolver.resolve("example.com", QType::A).await?;
    let v6_li = resolver.resolve("example.com", QType::Aaaa).await?;
    println!("A    {v4_li:?}");
    println!("AAAA {v6_li:?}");

    let addr_li = interleave_addr_li(&v6_li, &v4_li, PORT);
    println!("race {addr_li:?}");
    let dial_core = core.clone();
    let sock = race_connect(addr_li, Duration::from_millis(250), move |addr| {
      let core = dial_core.clone();
      async move {
        let unbound =
          core.open_unbound(Domain::from_addr(addr), SockType::Stream, &SockOpt::new())?;
        let sock = unbound.adopt(core.driver())?;
        core.driver().tcp_connect(&sock, addr).await?;
        Ok(sock)
      }
    })
    .await?;
    println!("connected {:?}", core.driver().tcp_peer_addr(&sock)?);
    drop(sock);

    #[cfg(feature = "tcp")]
    {
      let (sock, peer) = connect_happy(&resolver, "example.com", PORT).await?;
      println!("happy {peer:?}");
      drop(sock);
    }
    Ok::<(), Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## Interface de resolução

`Resolver::resolve` consulta, nesta ordem, a tabela de hosts, o cache TTL, a deduplicação de consultas em curso e a consulta UDP, retornando a lista de endereços do tipo solicitado `AddrList` (`SmallVec<[IpAddr; 4]>`, onde de um a quatro endereços não alocam na heap). Domínios são normalizados para minúsculas e têm o ponto final removido; literais de IP são retornados como estão.

`Resolver::resolve_one` é um probe síncrono de endereço único sobre a mesma tabela de hosts: quando o nome já está normalizado e a entrada mapeia para um único endereço da família solicitada, retorna `IpAddr` diretamente, sem construir future, adequado a chamadores que sabem precisar de apenas um endereço; nos demais casos retorna `None` e deixa `resolve` continuar consultando cache e rede.

Retorna `ResolveFuture`: em acerto na tabela de hosts de endereço único, o nome não é normalizado, apenas o endereço é armazenado e montado no primeiro poll, com a consulta e a montagem ambas inlineadas no chamador; acerto em cache ou em outra entrada da tabela de hosts também entrega o resultado no primeiro poll; só a consulta real incorre em custo de boxing e transporte, e a máquina de estados de rede é empacotada como trait object, de modo que o tipo futuro não carrega mais o parâmetro concreto dela.

`Resolver::resolve_auto` está disponível com a feature `tcp` habilitada. Primeiramente segue o mesmo caminho UDP; ao receber a flag de truncamento, alterna automaticamente para consulta TCP e grava o resultado completo no mesmo cache; respostas cujo datagrama foi truncado pelo kernel ao tamanho do buffer próprio — sem flag de truncamento, mas impossíveis de analisar — também passam por TCP.

`connect_happy` também resolve endereços dual-stack via `Resolver::resolve_auto`, portanto respostas UDP truncadas primeiro passam por TCP antes de entrar na corrida de conexão.

`connect_happy_with` é a forma genérica do mesmo fluxo: além do resolvedor, domínio e porta, aceita `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, cabendo ao chamador decidir como estabelecer a conexão; o vencedor é retornado juntamente com seu endereço. `connect_happy` é apenas o `dial` embutido que abre e assume o fluxo TCP usando `NetCore`.

O relógio em `Resolver<D, C = SystemClock>` é substituível. `Resolver::new` usa o relógio do sistema e o cache padrão; `Resolver::with_cache` aceita `Rc<DnsCache<C>>` com relógio personalizado, útil para testes ou para compartilhar resultados existentes; `core`, `cfg` e `cache` emprestam o núcleo de rede, a configuração e o cache, respectivamente.

## Interface de codificação

`QType` representa `A`, `AAAA` ou `TXT`. `encode_query` escreve uma consulta recursiva com EDNS0 OPT no array de 1232 bytes do chamador e retorna o comprimento; `decode_reply` valida o ID de transação, os bits de resposta e os ponteiros de compressão, extraindo a flag de truncamento, o TTL mínimo e os registros de endereço. `decode_txt_li` analisa os registros TXT do mesmo datagrama.

## Interface de configuração

`DnsCfg` armazena a lista de servidores de nomes, a tabela de hosts, o timeout por consulta e o número de rodadas de repetição. O timeout padrão é de 2 segundos, com 2 rodadas de repetição. `with_host_map` aceita qualquer valor que possa ser convertido em `AddrList`; os resultados de `HashMap<String, Vec<IpAddr>>` e `parse_host_file` podem ser passados diretamente.

`parse_resolv_conf` e `parse_host_file` são funções de análise de texto puro, sem acesso ao sistema de arquivos. `load_system_cfg` lê os arquivos da plataforma e preenche a configuração; na ausência de arquivos, mantém o servidor de loopback e a tabela de hosts vazia.

## Interface de cache

`DnsCache<C = SystemClock>` armazena listas de endereços com `QueryKey` como chave. `new` usa o relógio do sistema, `with_clock` aceita um relógio personalizado; ambos chamam `enable_reclaim` para registrar um hook de reutilização de 1 Hz quando já estão em contexto de núcleo. O hook detém uma referência fraca via `hio_exec::WeakReclaim`, não estende a vida útil do cache e é desregistrado em `Drop`. `insert` grava com TTL em segundos, `get` lê e atualiza a ordem LRU, `evict_expired` remove imediatamente entradas expiradas; `now_ns`, `len` e `is_empty` servem para observação.

## Interface de corrida

`interleave_addr_li` gera a lista de endereços-alvo alternando IPv6 e IPv4.

`race_resolve` resolve ambas as famílias de endereços em paralelo. Se `A` chegar primeiro, `AAAA` recebe 50 milissegundos de tempo de recuperação; se `AAAA` chegar primeiro, `A` continua a execução, preservando a lista de fallback IPv4. Com o recurso `tcp` ativado, também é fornecido `race_resolve_auto`, que faz fallback automático para consultas TCP em caso de truncamento UDP.

`race_connect` inicia tentativas de conexão uma a um com o intervalo dado; após o primeiro resultado bem-sucedido, as demais tarefas são canceladas.

`connect_happy_with` está disponível com o recurso `tcp` habilitado, sintetizando resolução, intercalação de endereços e disputa de conexão em uma única chamada; o chamador fornece o `dial` e a conexão vencedora junto com o endereço do par é retornada. `connect_happy` é a variante TCP embutida, retornando `D::Sock` diretamente.

## Detalhes da Avaliação de Desempenho

${ ./bench/detail.md }
