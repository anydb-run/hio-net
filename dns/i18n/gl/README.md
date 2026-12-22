# hio_dns

A capa de resolución DNS de hio. Realiza a consulta de dominios nun tempo de execución asíncrono de núcleo único, sen delegar chamadas síncronas bloqueantes como `getaddrinfo` nun pool de fíos. Os socket provén de [hio_net](https://docs.rs/hio_net), e o contrato de control de envío e recepción provén de [hio_trait](https://docs.rs/hio_trait).

A mensaxe de consulta escríbese nun búfer fixo na pila e a resposta analízase sobre a mensaxe orixinal; os resultados da análise gárdanse na caché do núcleo segundo o TTL e as consultas concurrentes do mesmo nome só envían unha mensaxe de rede. Nos dominios de dobre pila, resólvense `A` e `AAAA` en paralelo segundo a RFC 8305 e despois iníciase unha carreira de conexión cunha lista de enderezos intercalados。

Por defecto só se usa UDP. Ao activar a característica `tcp`, engádense `resolve_auto`, `connect_happy` e `connect_happy_with`; as respostas truncadas cambian automaticamente a consultas TCP.

## Avaliación de rendemento

${ ./bench.md }

## Características principais

- Codificación e decodificación sen empalmes no montón: `encode_query` escribe a consulta nun array da pilha de 1232 bytes, incluíndo un rexistro EDNS0 OPT que declara unha carga UDP de 1232 bytes; `decode_reply` le a resposta in situ e omite o OPT. Os punteiros comprimidos só permiten saltos estritamente cara atrás; o número de saltos, os límites do obxectivo e a lonxitude do nome teñen topes, e un punteiro en bucle malicioso produce `PointerLoop` ou `MalformedPkt`.
- Caché TTL compacta: unha LRU con lista dobremente enlazada e límite fixo; as posicións reutilízanse a partir da lista enlazada de espazos libres e a caché deixa de medrar cando alcanza o límite. Cada entrada rexistra o instante absoluto de caducidade e un hook de limpeza de 1 Hz elimina as entradas caducadas。
- Fusión de consultas en curso: as consultas concurrentes para o mesmo `(dominio, tipo)` comparten un `Notify`; só o primeiro chamador accede á rede e os demais len o mesmo resultado tras seren espertados. Cando se cancela o líder, tamén publica un resultado de tempo de espera esgotado, de modo que os chamadores posteriores non quedan bloqueados indefinidamente。
- Rexeita de dúas pilas: consulta simultánea de `AAAA` e `A`. Cando `A` ten éxito primeiro, `AAAA` obtén 50 milisegundos de tempo de persecución; cando `AAAA` ten éxito primeiro, `A` continúa a consulta, porque tras o fallo de todos os intentos IPv6 só queda a lista IPv4 como recurso. Cando unha familia falla ou está baleira, a outra continúa ata o seu propio tempo de espera de consulta, sen abandonar prematuramente por un fallo dunha soa familia. Ao establecer a conexión, ordénase alternando IPv6 e IPv4, con intentos iniciais separados por 250 milisegundos; cando o único intento en curso falla, actívase inmediatamente a seguinte dirección, e a primeira conexión con éxito cancela todas as tarefas perdedoras e recolla os seus socket.
- Dúas vías, UDP e TCP: as respostas normais van por UDP, e os socket dos servidores de nomes e os búferes de recepción réanse por servidor; cando se activa a característica `tcp` e o controlador implementa `TcpDriver`, as respostas coa bandeira de truncamento cámbianse automaticamente a consultas TCP con prefijo de lonxitude de dous bytes.
- Configuración do sistema: `load_system_cfg` lén en Unix `/etc/resolv.conf` e `/etc/hosts`; en Windows lén `%SystemRoot%\System32\drivers\etc\hosts`, e sempre engade a dirección de lazo pechado de `localhost`. Se falta un ficheiro, recae en `127.0.0.1:53` e nunha táboa de hóspedes baleira, cun comportamento constante en entornos de sanxa e Miri.

## Disposición de ficheiros

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` e protección contra punteiros de compresión。
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` e `load_system_cfg`。
- `src/cache.rs`: `DnsCache`, `QueryKey`, táboa de posicións LRU e fusión de consultas en curso。
- `src/resolver/`: `Resolver`, responsable da táboa de hóspedes, a caché, as consultas UDP e a volta atrás TCP; `mod.rs` con estado compartido e unha única entrada de consulta, `future.rs` co tipo de retorno listo ou pendente, `udp.rs` e `tcp.rs` como as dúas vías de transmisión respectivamente.
- `src/eyeball.rs`: intercalación de enderezos, carreira de resolución de dobre pila e carreira de establecemento de conexións。
- `examples/dns_resolve.rs`: demostración completa da resolución, da intercalación de enderezos e das carreiras。

## Uso e interface

O seguinte exemplo completo e executable corresponde a `examples/dns_resolve.rs`:

```rust
//! Resolva un dominio de dúas pilas e inicie unha rexeita cos enderezos obtidos.
//!
//! O programa execútase nun backend de memoria determinístico: unha tarefa actúa como servidor de nomes, e o resolutor, a través dunha
//! rede simulada, envía e recibe datagramas reais, mentres o executor avanza o reloxo simulado. Polo tanto, a orde dos enderezos impresos en calquera
//! plataforma é a mesma.
//!
//! Con `--features tcp` activado, o exemplo tamén resolve e establece conexión mediante [`hio_dns::connect_happy`]: primeiro reintentan
//! as respostas UDP truncadas por TCP, e despois aplican a mesma rexeita de conexión.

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

/// A porta da conexión de exemplo.
const PORT: u16 = 8080;
/// O TTL de cada resposta devolvida polo servidor de exemplo.
const TTL: u32 = 60;

/// Abrir e asumir a control dun socket de fluxo non vinculado.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Vincular un socket de datagramas nunha porta temporal de lazo pechado.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Construír a palabra de bandeiras da resposta, coa opción de activar a bandeira de truncamento.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Ecoar a consulta de `query` e incluír unha resposta cun enderezo de lazo pechado.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // O EDNS0 OPT ao final da consulta non se ecoa na resposta.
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

/// Responder `127.0.0.1` para `A` e `::1` para `AAAA`, ata que o bucle sexa descartado.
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

## Interface de resolución

`Resolver::resolve` busca por orde na táboa de hóspedes, a caché TTL, a fusión en curso e a consulta UDP, e devolve a lista de enderezos do tipo solicitado `AddrList` (`SmallVec<[IpAddr; 4]>`, os habituals un a catro enderezos non usan montón). O dominio convértese uniformemente en minúsculas e elimínase o punto final; os literais IP devólvense directamente a si mesmos.

`Resolver::resolve_one` é a sonda síncrona dun só enderezo na mesma táboa de hóspedes: cando o nome xa está normalizado e a entrada só mapea un enderezo da familia solicitada, devólvese o `IpAddr` directamente, sen construír un future, ideal para chamadores que saBen que só precisarán un enderezo; nos demais casos devólvese `None`, e `resolve` continúa consultando a caché e a rede.

Devolve un `ResolveFuture`: un hit na táboa de hóspedes dun só enderezo salta a normalización do nome, garda un so enderezo e compónse no primeiro sondeado, tanto a consulta como esta composición inlinease no chamador; un hit na caché ou na táboa de hóspedes tamén dá o resultado no primeiro sondeado; só cando realmente se inicia unha consulta se paga o custo do empaquetado e a transferencia, e o estado da rede empaquétase como trait object, de xeito que o futuro xa non transporta o seu parámetro de tipo concreto.

`Resolver::resolve_auto` está dispoñible cando a característica `tcp` está activada. Primeiro segue a mesma vía UDP, e ao recibir a bandeira de truncamento, cambia automaticamente a unha consulta TCP, escribindo o resultado completo na mesma caché; as respostas que o kernel recorta ata o seu búfer e, polo tanto, non levan a bandeira de truncamento pero que non se poden interpretar, tamén se redirixen a TCP.

`connect_happy` tamén resolve os enderezos de dobre pila mediante `Resolver::resolve_auto`, polo que as respostas UDP truncadas complétanse primeiro mediante TCP antes de iniciar a carreira de conexión。

`connect_happy_with` é a forma xeral do mesmo fluxo: ademais do resolutor, o dominio e a porta, acepta `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, onde a parte chamadora decide como establecer a conexión; o gañador devólvese xunto co seu enderezo. `connect_happy` é simplemente o `dial` integrado que abre e toma o control do fluxo TCP mediante `NetCore`.

O reloxo de `Resolver<D, C = SystemClock>` é substituíbel. `Resolver::new` emprega o reloxo do sistema e a caché por defecto; `Resolver::with_cache` acepta un `Rc<DnsCache<C>>` cun reloxo personalizado, útil para probas ou para compartir resultados existentes; `core`, `cfg` e `cache` prestan respectivamente o núcleo de rede, a configuración e a caché.

## Interface de codificación e decodificación

`QType` representa `A`, `AAAA` ou `TXT`. `encode_query` escribe nun array de 1232 bytes do chamador unha consulta recursiva con EDNS0 OPT e devolve a lonxitude; `decode_reply` valida o número de transacción, o bit de resposta e os punteiros comprimidos, e extrae a bandeira de truncamento, o TTL mínimo e os rexistros de enderezo. `decode_txt_li` interpreta os rexistros TXT da mesma mensaxe.

## Interface de configuración

`DnsCfg` garda a lista de servidores de nomes, a táboa de hosts, o tempo de espera por intento e o número de roldas de reintentos. O tempo de espera por defecto é de 2 segundos, con dúas roldas de reintentos. `with_host_map` acepta calquera valor que se poida converter en `AddrList`; tanto `HashMap<String, Vec<IpAddr>>` coma o resultado de `parse_host_file` pódense pasar directamente.

`parse_resolv_conf` e `parse_host_file` son funcións de análise de texto simple que non acceden ao sistema de ficheiros. `load_system_cfg` le os ficheiros da plataforma e carga os datos na configuración; se os ficheiros non existen, conserva o servidor de bucle local e a táboa de hosts baleira。

## Interface da caché

`DnsCache<C = SystemClock>` garda listas de enderezos con `QueryKey` como clave. `new` emprega o reloxo do sistema; `with_clock` acepta un reloxo personalizado; ambos, cando xa se atopan nun contexto de núcleo, chaman a `enable_reclaim` para rexistrar un gancho de reciclaxe a 1 Hz. O gancho sostén unha referencia débil mediante `hio_exec::WeakReclaim`, non estende a vida útil da caché, e desréxistrase ao executar `Drop`. `insert` escribe cun TTL en segundos, `get` llee e actualiza a orde LRU, `evict_expired` limpa de inmediato as entradas caducadas; `now_ns`, `len` e `is_empty` son para observación.

## Interface de carreiras

`interleave_addr_li` xera a lista de enderezos de destino alternando IPv6 e IPv4。

`race_resolve` resolve en paralelo as dúas familias de enderezos. Cando `A` chega primeiro, `AAAA` recibe 50 milisegundos para acadar; cando `AAAA` chega primeiro, `A` segue en execución e consérvase a lista de reserva IPv4. Ao activar a característica `tcp` tamén se fornece `race_resolve_auto`, que recorre automaticamente ás consultas TCP cando a resposta UDP se trunca.

`race_connect` inicia intentos de conexión un a un co intervalo indicado; ao devolver o primeiro resultado con éxito, cancela as demais tarefas。

`connect_happy_with` está dispoñible cando se activa a característica `tcp`; fusiona a resolución, o entrelazamento de enderezos e a carreira de conexións nunha sola chamada, na cal a parte chamadora fornece `dial`, e devolve a conexión gañadora xunto co enderezo remoto. `connect_happy` é a súa versión TCP integrada, que devolve directamente `D::Sock`.

## Detalles da avaliación de rendemento

${ ./bench/detail.md }
