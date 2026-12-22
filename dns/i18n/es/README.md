# hio_dns

La capa de resolución DNS de hio. Realiza la consulta de nombres de dominio en un runtime asíncrono de un solo núcleo, sin relegar llamadas bloqueantes síncronas como `getaddrinfo` a un pool de hilos. Los sockets provienen de [hio_net](https://docs.rs/hio_net) y los contratos de controladores de envío y recepción, de [hio_trait](https://docs.rs/hio_trait).

Los paquetes de consulta se escriben en un buffer fijo de pila y las respuestas se analizan in situ sobre el paquete original; los resultados se cachean por TTL dentro del núcleo, de modo que las consultas concurrentes del mismo nombre solo emiten un paquete de red. Los dominos dual-stack se resuelven en paralelo `A` y `AAAA` según RFC 8305, y luego se intercalan listas de direcciones para competir en el establecimiento de la conexión.

Por defecto solo se usa UDP. Al habilitar la función `tcp` se añaden `resolve_auto`, `connect_happy` y `connect_happy_with`; las respuestas truncadas pasan automáticamente a consulta TCP.

## Evaluación de rendimiento

${ ./bench.md }

## Características principales

- Codificación y decodificación sin concatenación en el montón: `encode_query` escribe la pregunta en un arreglo de pila de 1232 bytes e incluye un registro OPT EDNS0 que declara una carga UDP de 1232 bytes; `decode_reply` lee la respuesta in situ y omite el OPT. Los punteros de compresión solo permiten saltos estrictamente hacia atrás; el número de saltos, los límites del destino y la longitud del nombre tienen tope, y los punteros circulares maliciosos producen `PointerLoop` o `MalformedPkt`.
- Caché TTL compacta: LRU doblemente enlazada con capacidad fija; los slots se reutilizan desde una lista de libres y la caché deja de crecer al alcanzar el límite. Cada entrada registra un momento absoluto de expiración y un gancho de limpieza a 1 Hz elimina las caducadas.
- Fusión de consultas en vuelo: las consultas concurrentes de un mismo `(dominio, tipo)` comparten un `Notify`; solo el primer llamante accede a la red y los demás leen el mismo resultado al ser despertados. Si el líder se cancela, se publica un resultado de tiempo agotado para que los llegados tarde no queden colgados de forma permanente.
- Carrera dual-stack: consulta `AAAA` y `A` simultáneamente. Si `A` triunfa primero, `AAAA` recibe 50 milisegundos de gracia; si `AAAA` triunfa primero, `A` sigue consultando, porque tras el fracaso de todos los intentos IPv6 solo queda la lista IPv4 como respaldo. Si una familia falla o está vacía, la otra continúa esperando hasta su propio tiempo de espera de consulta; no se abandona prematuramente por el fracaso de una sola familia. Al establecer la conexión, los destinos se ordenan alternando IPv6 e IPv4 y se inician los intentos con un intervalo de 250 milisegundos; si el único intento en curso falla, se inicia de inmediato la siguiente dirección, y el primer intento exitoso cancela todas las tareas perdedoras y libera sus sockets.
- Dos rutas, UDP y TCP: las respuestas normales viajan por UDP; los sockets del servidor de nombres y los búferes de recepción se reutilizan por servidor. Con el feature `tcp` activado y el controlador implementando `TcpDriver`, las respuestas con la bandera de truncamiento se convierten automáticamente en consultas TCP con prefijo de longitud de dos bytes.
- Configuración del sistema: `load_system_cfg` lee `/etc/resolv.conf` y `/etc/hosts` en Unix; en Windows lee `%SystemRoot%\System32\drivers\etc\hosts` e incluye siempre la dirección de bucle inverso de `localhost`. Si falta algún archivo, se retrocede a `127.0.0.1:53` y una tabla de hosts vacía; el comportamiento es idéntico en entornos de sandbox y Miri.

## Distribución de archivos

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` y la protección contra punteros comprimidos.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` y `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, la tabla de slots LRU y la fusión de consultas en vuelo.
- `src/resolver/`: `Resolver`, encargada de la tabla de hosts, la caché, las consultas UDP y el respaldo TCP; `mod.rs` comparte el estado y expone la única entrada de consulta, `future.rs` define el tipo de retorno listo o pendiente, y `udp.rs` y `tcp.rs` son las dos rutas de transporte.
- `src/eyeball.rs`: intercalado de direcciones, carrera de resolución dual-stack y carrera de conexión.
- `examples/dns_resolve.rs`: demostración completa de resolución, intercalado de direcciones y carrera.

## Uso e interfaz

El siguiente ejemplo completo y ejecutable corresponde a `examples/dns_resolve.rs`:

```rust
//! Resuelve un nombre de dominio dual-stack y lanza una carrera con las direcciones obtenidas.
//!
//! El programa se ejecuta sobre un backend de memoria determinista: una tarea actúa como servidor de nombres y el resolutor
//! envía y recibe datagramas reales a través de una red simulada; el ejecutor avanza el reloj simulado. Por ello, el orden
//! de las direcciones impresas es consistente en cualquier plataforma.
//!
//! Con `--features tcp` activado, el ejemplo también resuelve y conecta mediante [`hio_dns::connect_happy`]:
//! primero reintenta las respuestas UDP truncadas por TCP y luego aplica la misma carrera de conexión.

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

/// Puerto de la conexión de ejemplo.
const PORT: u16 = 8080;
/// TTL de cada respuesta devuelta por el servidor de ejemplo.
const TTL: u32 = 60;

/// Abre y toma posesión de un socket de flujo sin vincular.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Vincula un socket de datagramas en un puerto temporal de bucle inverso.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Construye la palabra de banderas de respuesta, opcionalmente poniendo la bandera de truncamiento.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Reenvía la pregunta de `query` e incluye una respuesta con dirección de bucle inverso.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // El OPT EDNS0 al final de la consulta no se reenvía en la respuesta.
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

/// Responde `127.0.0.1` para `A` y `::1` para `AAAA` hasta que el bucle se descarta.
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

## Interfaz de resolución

`Resolver::resolve` obtiene valores en el siguiente orden: tabla de hosts, caché TTL, consolidación en vuelo y consulta UDP; devuelve la lista de direcciones del tipo solicitado, `AddrList` (`SmallVec<[IpAddr; 4]>`, de modo que uno a cuatro resultados típicos no ocupan el montón). El nombre de dominio se normaliza a minúsculas y se elimina el punto final; los literales IP se devuelven tal cual.

`Resolver::resolve_one` es una sonda síncrona de una sola dirección sobre la misma tabla de hosts: si el nombre ya está normalizado y la entrada solo mapea una dirección de la familia solicitada, devuelve directamente `IpAddr` sin construir un future; es ideal para llamadores que saben que solo necesitan una dirección. En cualquier otro caso devuelve `None` y deja que `resolve` continúe consultando la caché y la red.

Devuelve `ResolveFuture`: un acierto en la tabla de hosts de dirección única omite la normalización del nombre, solo almacena la dirección y la ensambla al primer polling; tanto la búsqueda como el ensamblado quedan inlineados en el llamador. Un acierto en caché o en otra entrada de la tabla de hosts también entrega el resultado directamente al primer polling. Solo al emitir una consulta real se incurre en el coste de boxing y transporte; además, el máquina de estados de red se empaqueta como trait object, de modo que el tipo futuro ya no porta su parámetro de tipo concreto.

`Resolver::resolve_auto` está disponible con el feature `tcp` activado. Primero sigue la misma ruta UDP; al recibir la bandera de truncamiento cambia automáticamente a una consulta TCP y escribe el resultado completo en la misma caché. También usa TCP para respuestas que el kernel recorta a su propio búfer y, al no llevar la bandera de truncamiento, no pueden parsearse.

`connect_happy` también resuelve direcciones dual-stack a través de `Resolver::resolve_auto`, por lo que una respuesta UDP truncada se completa primero por TCP antes de entrar en la carrera de conexión.

`connect_happy_with` es la forma genérica del mismo flujo: además del resolver, el dominio y el puerto, acepta `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, lo que permite al llamador decidir cómo establecer la conexión; el ganador se devuelve junto con su dirección. `connect_happy` es simplemente el `dial` integrado que abre y toma el control de la corriente TCP mediante `NetCore`.

El reloj de `Resolver<D, C = SystemClock>` es reemplazable. `Resolver::new` utiliza el reloj del sistema y la caché por defecto; `Resolver::with_cache` acepta un `Rc<DnsCache<C>>` con reloj personalizado, lo que facilita las pruebas o el reparto de resultados ya existentes; `core`, `cfg` y `cache` prestan respectivamente el núcleo de red, la configuración y la caché.

## Interfaz de codificación y descodificación

`QType` representa `A`, `AAAA` o `TXT`. `encode_query` escribe en el arreglo de 1232 bytes del llamador una consulta recursiva con EDNS0 OPT y devuelve la longitud; `decode_reply` valida el número de transacción, el bit de respuesta y los punteros de compresión, y extrae la bandera de truncamiento, el TTL mínimo y los registros de dirección. `decode_txt_li` parsea los registros TXT del mismo mensaje.

## Interfaz de configuración

`DnsCfg` almacena la lista de servidores de nombres, la tabla de hosts, el tiempo de espera individual y el número de rondas de reintento. El tiempo de espera predeterminado es de 2 segundos, con dos rondas de reintento. `with_host_map` acepta cualquier valor convertible a `AddrList`; tanto los valores de tipo `HashMap<String, Vec<IpAddr>>` como el resultado de `parse_host_file` pueden pasarse directamente.

`parse_resolv_conf` y `parse_host_file` son funciones de análisis de texto plano que no acceden al sistema de archivos. `load_system_cfg` lee los archivos de la plataforma y los volca en la configuración; si no existen, se conservan el servidor de bucle y la tabla de hosts vacía.

## Interfaz de caché

`DnsCache<C = SystemClock>` almacena listas de direcciones usando `QueryKey` como clave. `new` emplea el reloj del sistema; `with_clock` acepta un reloj personalizado; ambos invocan `enable_reclaim` para registrar un gancho de recolección a 1 Hz cuando ya se ha entrado en el contexto de núcleo. El gancho se mantiene mediante una referencia débil a través de `hio_exec::WeakReclaim`, lo que no prolonga la vida de la caché; se desregistra en `Drop`. `insert` escribe con TTL a nivel de segundo, `get` lee y actualiza el orden LRU, `evict_expired` limpia inmediatamente las entradas vencidas; `now_ns`, `len` y `is_empty` se usan para observación.

## Interfaz de carrera

`interleave_addr_li` genera una lista de direcciones objetivo intercalando IPv6 e IPv4.

`race_resolve` resuelve en paralelo ambas familias de direcciones. Si `A` llega primero, `AAAA` dispone de 50 milisegundos de margen; si `AAAA` llega primero, `A` continúa su ejecución y se conserva la lista de respaldo de IPv4. Al habilitar la característica `tcp` también se ofrece `race_resolve_auto`, que realiza un retroceso automático a consultas TCP cuando UDP se trunca.

`race_connect` arranca intentos de conexión uno a uno con el intervalo indicado; cuando se devuelve el primer resultado exitoso, se cancelan las demás tareas.

`connect_happy_with` está disponible al habilitar la función `tcp`, y une resolución, intercalación de direcciones y carrera de conexión en una sola llamada; el llamador proporciona `dial` y se devuelve la conexión ganadora junto con la dirección del extremo. `connect_happy` es su versión TCP integrada y devuelve directamente `D::Sock`.

## Detalle de la evaluación de rendimiento

${ ./bench/detail.md }
