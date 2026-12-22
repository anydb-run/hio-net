# hio_dns

Capa de resolució DNS de hio. Completa les consultes de noms de domini en un runtime asíncric de nucli únic, sense tornar a llençar crides síncrones i bloquejants com `getaddrinfo` a un pool de fils. Els sockets provenen de [hio_net](https://docs.rs/hio_net) i el contracte del controlador d'enviament i rebuda prové de [hio_trait](https://docs.rs/hio_trait).

Els missatges de consulta s'escriuen en un tampó de pila fix, i les respostes es desxifren sobre el missatge original; els resultats es guarden en memòria cau dins del nucli segons el TTL, i les consultes simultànies amb el mateix nom només generen un missatge de xarxa. Els dominis de doble pila es resolten en paral·lel per a `A` i `AAAA` segons el RFC 8305, i després es fa una cursa de connexió amb una llista d'adreces entrellaçada.

Per defecte només es fa servir UDP. En activar la característica `tcp`, s'hi afegeixen `resolve_auto`, `connect_happy` i `connect_happy_with`, i les respostes truncades es canvien automàticament a consultes TCP.

## Avaluació del rendiment

${ ./bench.md }

## Característiques principals

- Codificació i descodificació sense apilament al munt: `encode_query` escriu les preguntes en una matriu de pila de 1232 bytes i inclou un registre EDNS0 OPT que declara una càrrega UDP de 1232 bytes; `decode_reply` llegeix la resposta in situ i salta l'OPT. Els punteros de compressió només permeten salts estrictament cap enrere; el nombre de salts, les fronteres de destí i la longitud dels noms tenen límits, i un puntero cíclic maliciós produirà `PointerLoop` o `MalformedPkt`.
- Memòria cau TTL compacta: LRU de doble llista amb límit fix; les esquitxes es reutilitzen d'una llista de lliures, i la memòria cau no creix un cop arriba al límit. Cada entrada registra el moment absolut de caducitat, i un ganxó de recollida a 1 Hz neteja les entrades caduques.
- Fusion de consultes en curs: les consultes simultànies amb el mateix `(domini, tipus)` comparteixen un `Notify`; només el primer cridador accedeix a la xarxa, i els altres cridadors, un cop desperts, llegeixen el mateix resultat. Quan el líder s'interromp, també es publica un resultat de temps d'espera excedit, de manera que els arribats posteriorment no queden suspesos indefinidament.
- Carrera dual de piles: consulta `AAAA` i `A` simultàniament. Si `A` té èxit primer, `AAAA` rep 50 mil·lisegons de marge; si `AAAA` té èxit primer, `A` continua la consulta, ja que si tots els assaigs d'IPv6 fallen, només queda la llista d'IPv4 com a recurs. Quan una família falla o és buida, l'altra continua esperant fins al seu propi temporitzador de consulta; no s'abandonarà prematurament per una sola fallada de família. En establir la connexió, s'ordena alternant IPv6 i IPv4, i s'inicien els assaigs amb intervals de 250 mil·lisegons; si l'únic assaig en curs falla, s'inicia immediatament la següent adreça; la primera connexió reeixida cancel·larà totes les tasques perdudes i recuperarà els seus sockets.
- Dues vies, UDP i TCP: les respostes normals van per UDP, i els sockets dels servidors de noms i els búfers de rebuda es reutilitzen per servidor; quan s'activa el trest `tcp` i el controlador implementa `TcpDriver`, les respostes amb la bandera de truncament es converteixen automàticament en consultes TCP amb un prefix de longitud de dos bytes.
- Configuració del sistema: `load_system_cfg` llegeix `/etc/resolv.conf` i `/etc/hosts` en Unix; en Windows llegeix `%SystemRoot%\System32\drivers\etc\hosts` i sempre afegeix l'adreça de bucle invers de `localhost`. Si els fitxers no existeixen, es torna a `127.0.0.1:53` i una taula de hosts buida; el comportament es manté consistent en entorns sandbox i Miri.

## Disposició de fitxers

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` i protecció davant punters comprimits.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` i `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, taula d'esquitxes LRU i fusion de consultes en curs.
- `src/resolver/`: `Resolver`, responsable de la taula de hosts, la memòria cau, les consultes UDP i el recurs TCP; `mod.rs` estat compartit i punt d'entrada únic de consulta, `future.rs` tipus de retorn per a estats preparats o pendents, `udp.rs` i `tcp.rs` per a les dues vies de transport respectivament.
- `src/eyeball.rs`: entrellaçament d'adreces, cursa de resolució de doble pila i cursa de connexió.
- `examples/dns_resolve.rs`: demostració completa de resolució, entrellaçament d'adreces i cursa.

## Ús i interfície

L'exemple complet i executable que segueix correspon a `examples/dns_resolve.rs`:

```rust
//! Es resol un nom de domini de pila dual i s'inicia la carrera amb les adreces obtingudes.
//!
//! El programa s'executa en un backend de memòria determinista: una tasca actua com a servidor de noms i el resolutor, mitjançant la simulació
//! de xarxa, envia i rep datagrames reals; l'executor avança el rellotge simulat. Per tant, l'ordre de les adreces impreses en qualsevol
//! plataforma és el mateix.
//!
//! Quan s'activa `--features tcp`, l'exemple també resol i connecta a través de [`hio_dns::connect_happy`]: primer
//! reintenta per TCP les respostes UDP truncades i aplica la mateixa carrera de connexió.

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

/// Port de la connexió d'exemple.
const PORT: u16 = 8080;
/// TTL de cada resposta retornada pel servidor d'exemple.
const TTL: u32 = 60;

/// Obre i assumeix un socket de flux sense enllaçar.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Enllaça un socket de datagrama a un port temporal de bucle invers.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Construeix la paraula de banderes de resposta, amb l'opció de posar la bandera de truncament.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Reemeteix la pregunta de `query` amb una resposta d'adreça de bucle invers.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // L'OPT EDNS0 al final de la consulta no es reemet a la resposta.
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

/// Respon `127.0.0.1` a `A` i `::1` a `AAAA`, fins que el bucle es descarti.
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

## Interfície de resolució

`Resolver::resolve` recupera els valors per ordre: taula de hosts, memòria cau TTL, fusió de peticions en curs, consulta UDP; retorna la llista d'adreces del tipus sol·licitat `AddrList` (`SmallVec<[IpAddr; 4]>`, de normal un a quatre adreces no ocupen el munt). Els noms de domini es normalitzen a minúscules i se'ls elimina el punt final; els literals IP es retornen tal qual.

`Resolver::resolve_one` és un sondeig síncron d'adreça única sobre la mateixa taula de hosts: si el nom ja està normalitzat i l'apartat només mapeja una adreça de la família sol·licitada, retorna `IpAddr` directament sense construir un future, adequat per a cridanys que saben que només cal una adreça; en cas contrari retorna `None` i deixa que `resolve` continuï consultant la memòria cau i la xarxa.

Retorna `ResolveFuture`: un encert de la taula de hosts d'adreça única salta la normalització del nom, emmagazena només una adreça i la munta al primer intercanvi; tant la consulta de taula com aquest muntatge s'inlinen al cridant; un encert de memòria cau o d'una altra taula de hosts també dona el resultat directament al primer intercanvi; només quan es llança realment una consulta es paga el cost de l'empaquetat i el transport, i el maquinari d'estat de xarxa s'embala com a objecte de trest, de manera que el tipus futur ja no porta el seu paràmetre de tipus concret.

`Resolver::resolve_auto` està disponible quan s'activa el trest `tcp`. Primer segueix la mateixa via UDP; en rebre la bandera de truncament, canvia automàticament a una consulta TCP i escriu el resultat complet a la mateixa memòria cau; les respostes que el nucli ha truncat al seu propi búfer i per tant no porten la bandera de truncament però no es poden analitzar, també canvien a TCP.

`connect_happy` també resol adreces de doble pila mitjançant `Resolver::resolve_auto`, de manera que les respostes UDP truncades primer es complementen per TCP abans d'entrar a la cursa de connexió.

`connect_happy_with` és la forma genèrica del mateix flux: a més del resolutor, el domini i el port, accepta `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, de manera que el cridador decideix com establir la connexió, i el guanyador es retorna juntament amb la seva adreça. `connect_happy` és simplement el `dial` integrat que obre i assumeix el flux TCP mitjançant `NetCore`.

El rellotge de `Resolver<D, C = SystemClock>` és substituïble. `Resolver::new` utilitza el rellotge del sistema i la memòria cau per defecte; `Resolver::with_cache` accepta un `Rc<DnsCache<C>>` amb un rellotge personalitzat, útil per a proves o per compartir resultats existents; `core`, `cfg` i `cache` presten per referència el nucli de xarxa, la configuració i la memòria cau, respectivament.

## Interfície de codificació i decodificació

`QType` representa `A`, `AAAA` o `TXT`. `encode_query` escriu una consulta recursiva amb EDNS0 OPT a la matriu de 1232 bytes del cridant i retorna la longitud; `decode_reply` valida el número de transacció, el bit de resposta i els punteros de compressió, i extreu la bandera de truncament, el TTL mínim i els registres d'adreça. `decode_txt_li` analitza els registres TXT del mateix missatge.

## Interfície de configuració

`DnsCfg` desa la llista de servidors de noms, la taula d'hosts, el temps d'espera individual i el nombre de rondes de reintent. El temps d'espera per defecte és de 2 segons, amb dues rondes de reintent. `with_host_map` accepta qualsevol valor que es pugui convertir en `AddrList`; tant `HashMap<String, Vec<IpAddr>>` com el resultat de `parse_host_file` es poden passar directament.

`parse_resolv_conf` i `parse_host_file` són funcions de desxifratge de text pur que no accedeixen al sistema de fitxers. `load_system_cfg` llegeix els fitxers de la plataforma i omple la configuració; quan els fitxers no existeixen, es manté el servidor de bucle i una taula de hosts buida.

## Interfície de memòria cau

`DnsCache<C = SystemClock>` emmagatzema llistes d'adreces amb `QueryKey` com a clau. `new` utilitza el rellotge del sistema i `with_clock` accepta un rellotge personalitzat; tots dos criden `enable_reclaim` per registrar un ganxo de recuperació de 1 Hz quan ja s'ha entrat en un context de nucli. El ganxo es manté com a referència feble mitjançant `hio_exec::WeakReclaim` i no allarga la vida útil de la memòria cau; es desregistra en `Drop`. `insert` escriu amb TTL en segons, `get` llegeix i actualitza l'ordre LRU, i `evict_expired` neteja immediatament les entrades caducades; `now_ns`, `len` i `is_empty` serveixen per a l'observació.

## Interfície de cursa

`interleave_addr_li` genera la llista d'adreces de destí alternant IPv6 i IPv4.

`race_resolve` resol en paral·lel les dues famílies d'adreces. Quan `A` arriba primer, `AAAA` rep 50 mil·lisegons de temps de recobrament; quan `AAAA` arriba primer, `A` continua executant-se i es manté la llista de retorn d'IPv4. En activar la característica `tcp`, també s'ofereix `race_resolve_auto`, que fa retrocessió automàtica a consulta TCP quan es produeix un tall de UDP.

`race_connect` inicia les proves de connexió una a una amb l'interval donat; un cop es retorna el primer resultat exitos, es cancel·len les tasques restants.

`connect_happy_with` està disponible en activar la característica `tcp` i combina la resolució, la intercalació d'adreces i la cursa d'establiment de connexió en una única crida, on el cridador proporciona `dial` i es retorna la connexió guanyadora juntament amb l'adreça de l'extrem remot. `connect_happy` és la seva versió TCP integrada, que retorna directament `D::Sock`.

## Detalls de l'avaluació del rendiment

${ ./bench/detail.md }
