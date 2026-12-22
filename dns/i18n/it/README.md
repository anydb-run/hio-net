# hio_dns

Lo strato di risoluzione DNS di hio. Effettua le interrogazioni di dominio in un runtime asincrono a singolo core, senza più delegare chiamate sincrone bloccanti come `getaddrinfo` a un thread pool. I socket provengono da [hio_net](https://docs.rs/hio_net), il contratto dei driver di I/O da [hio_trait](https://docs.rs/hio_trait).

Le query vengono scritte in un buffer fisso sulla pila; le risposte vengono parseate in-place sul pacchetto originale. I risultati vengono memorizzati in cache in base al TTL nel contesto di core, e query concorrenti per lo stesso dominio generano un solo pacchetto di rete. I domini dual-stack vengono risolti in parallelo come `A` e `AAAA` in conformità a RFC 8305, poi si effettua una corsa per la connessione con un elenco di indirizzi intercalato.

Per impostazione predefinita si usa solo UDP. Abilitando la feature `tcp` vengono aggiunti `resolve_auto`, `connect_happy` e `connect_happy_with`; le risposte troncate passano automaticamente a query TCP.

## Valutazione delle prestazioni

${ ./bench.md }

## Caratteristiche principali

- Codifica/decodifica senza allocazioni in heap: `encode_query` scrive la domanda in un array su stack da 1232 byte, con un record EDNS0 OPT che dichiara un payload UDP di 1232 byte; `decode_reply` legge la risposta in-place e salta il record OPT. I puntatori di compressione sono ammessi solo verso il basso; numero di salti, confini dell'obiettivo e lunghezza del nome hanno limiti espliciti; puntatori ciclici malevoli restituiscono `PointerLoop` o `MalformedPkt`.
- Cache TTL compatta: LRU a doppio elenco con limite fisso; i slot vengono recuperati da un elenco di slot liberi e la cache non cresce oltre il limite. Ogni voce registra un momento di scadenza assoluto; un hook di reclamation a 1 Hz rimuove le voci scadute.
- Aggregazione delle query in-flight: query concorrenti con lo stesso `(dominio, tipo)` condividono una `Notify`; solo il primo chiamante accede alla rete, gli altri, una volta svegliati, leggono lo stesso risultato. Se il leader viene annullato, viene comunque pubblicato un risultato di timeout, evitando che i ritardatari restino in sospeso indefinitamente.
- Corse dual-stack: interrogazione simultanea di `AAAA` e `A`. Se `A` ha successo per primo, `AAAA` riceve 50 millisecondi di tempo di recupero; se `AAAA` ha successo per primo, `A` continua a interrogare, poiché dopo il fallimento di tutti i tentativi IPv6 rimarrebbe solo la lista IPv4 come fallback. Se una famiglia fallisce o è vuota, l'altra continua a attendere il proprio timeout di interrogazione, senza arrendersi prematuramente per il fallimento di una sola famiglia. Per la connessione gli indirizzi sono ordinati in alternanza IPv6/IPv4 e i tentativi avviati a intervalli di 250 millisecondi; se l'unico tentativo in corso fallisce, si avvia immediatamente l'indirizzo successivo; il primo collegamento di successo annulla tutti i task in perdita e recupera i relativi socket.
- Due percorsi: UDP e TCP. Le risposte ordinarie viaggiano su UDP, con i socket dei server di nome e i buffer di ricezione riutilizzati per server; con la feature `tcp` abilitata e un driver che implementa `TcpDriver`, le risposte con flag di troncamento vengono automaticamente reimpostate come interrogazioni TCP con prefisso di lunghezza su due byte.
- Configurazione di sistema: `load_system_cfg` su Unix legge `/etc/resolv.conf` e `/etc/hosts`; su Windows legge `%SystemRoot%\System32\drivers\etc\hosts` e aggiunge sempre l'indirizzo loopback di `localhost`. In assenza di file, si ricade su `127.0.0.1:53` e una tabella host vuota; il comportamento resta coerente in ambienti sandbox e Miri.

## Layout dei file

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` e protezione dai puntatori compressi.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` e `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, tabella dei slot LRU e aggregazione delle query in-flight.
- `src/resolver/`: `Resolver`, responsabile della tabella host, della cache, delle interrogazioni UDP e del fallback TCP; `mod.rs` per lo stato condiviso e l'unico punto di ingresso per le interrogazioni, `future.rs` per il tipo di ritorno già pronto o in sospeso, `udp.rs` e `tcp.rs` per i due percorsi di trasporto.
- `src/eyeball.rs`: intercalazione degli indirizzi, corsa di risoluzione dual-stack e corsa di connessione.
- `examples/dns_resolve.rs`: demo completa di risoluzione, intercalazione degli indirizzi e corsa.

## Uso e interfaccia

Il seguente esempio completo ed eseguibile corrisponde a `examples/dns_resolve.rs`:

```rust
//! Interroga un dominio dual-stack e avvia una corsa sugli indirizzi ottenuti.
//!
//! Il programma gira su un backend di memoria deterministico: un task interpreta un server di nome, il resolver tramite simulazione
//! invia/riceve veri datagrammi sulla rete, l'esecutore avanza l'orologio simulato. L'ordine degli indirizzi stampati è quindi identico
//! su ogni piattaforma.
//!
//! Con `--features tcp` abilitato, l'esempio usa anche [`hio_dns::connect_happy`] per
//! risolvere e stabilire la connessione: ritenta in TCP le risposte UDP troncate, poi applica la stessa corsa di connessione.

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

/// Porta della connessione di esempio.
const PORT: u16 = 8080;
/// TTL di ciascuna risposta restituita dal server di esempio.
const TTL: u32 = 60;

/// Apre e prende in gestione un socket di streaming non ancora vincolato.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Vincola un socket datagramma su una porta loopback temporanea.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Costruisce la parola dei flag di risposta, con opzionale flag di troncamento.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Rimanda la domanda di `query` con una risposta indirizzata al loopback.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Il record EDNS0 OPT in coda all'interrogazione non viene rispedito nella risposta.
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

/// Risponde `127.0.0.1` per `A` e `::1` per `AAAA`, finché il ciclo non viene scartato.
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

## Interfaccia di risoluzione

`Resolver::resolve` risolve nell'ordine: tabella host, cache TTL, merge di interrogazioni in corso, interrogazione UDP. Restituisce una lista di indirizzi `AddrList` del tipo richiesto (`SmallVec<[IpAddr; 4]>`, uno o quattro indirizzi comuni non occupano heap). I nomi di dominio vengono uniformemente convertiti in minuscolo e privati del punto finale; i literal IP sono restituiti così come sono.

`Resolver::resolve_one` è una sonda sincrna per un singolo indirizzo sulla stessa tabella host: se il nome è già normalizzato e la voce mappata corrisponde a un solo indirizzo della famiglia richiesta, restituisce direttamente un `IpAddr` senza creare un future, ideale per chi sa di averne bisogno di uno solo; negli altri casi restituisce `None` e la ricerca prosegue con `resolve` su cache e rete.

Restituisce un `ResolveFuture`: un hit nella tabella host a indirizzo singolo salta la normalizzazione del nome, salva l'indirizzo e lo assembla al primo poll; sia la consultazione della tabella che questo assemblaggio sono inlinati nel chiamante. Un hit in cache o nella tabella host (altri casi) restituisce il risultato direttamente al primo poll. Solo quando si effettua realmente un'interrogazione si paga il costo di boxing e trasporto; la macchina a stati di rete è incapsulata in un trait object, in modo che il tipo future non ne più contenere i suoi parametri concreti.

`Resolver::resolve_auto` è disponibile con la feature `tcp` abilitata. Percorre prima lo stesso percorso UDP; in caso di flag di troncamento, passa automaticamente a un'interrogazione TCP e scrive il risultato completo nella stessa cache. Anche le risposte che il kernel ha troncato al proprio buffer — prive quindi del flag di troncamento ma non analizzabili — vengono gestite passando a TCP.

`connect_happy` risolve anch'esso gli indirizzi dual-stack tramite `Resolver::resolve_auto`; pertanto una risposta UDP troncata viene prima completata via TCP, poi si entra nella corsa di connessione.

`connect_happy_with` è la forma generica dello stesso flusso: oltre a resolver, dominio e porta, accetta `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, lasciando al chiamante la decisione di come stabilire la connessione; il vincente viene restituito insieme al suo indirizzo. `connect_happy` è semplicemente il `dial` integrato che apre e prende in carico il flusso TCP tramite `NetCore`.

Il clock di `Resolver<D, C = SystemClock>` è sostituibile. `Resolver::new` usa il clock di sistema e la cache predefinita; `Resolver::with_cache` accetta una `Rc<DnsCache<C>>` con clock personalizzato, utile per test o per condividere risultati esistenti; `core`, `cfg` e `cache` sono rispettivamente i riferimenti al core di rete, alla configurazione e alla cache.

## Interfaccia di codifica/decodifica

`QType` rappresenta `A`, `AAAA` o `TXT`. `encode_query` scrive nell'array da 1232 byte del chiamante un'interrogazione ricorsiva con EDNS0 OPT e restituisce la lunghezza; `decode_reply` verifica il numero di transazione, il bit di risposta e i puntatori di compressione, estrae il flag di troncamento, il TTL minimo e i record di indirizzo. `decode_txt_li` analizza i record TXT nello stesso pacchetto.

## Interfaccia di configurazione

`DnsCfg` conserva l'elenco dei server di nomi, la tabella degli host, il timeout per singola richiesta e il numero di cicli di retry. Il timeout predefinito è di 2 secondi, con due cicli di retry. `with_host_map` accetta qualsiasi valore convertibile in `AddrList`; sia `HashMap<String, Vec<IpAddr>>` sia il risultato di `parse_host_file` possono essere passati direttamente.

`parse_resolv_conf` e `parse_host_file` sono funzioni di parsing puramente testuale, non accedono al filesystem. `load_system_cfg` legge i file di piattaforma e popola la configurazione; in assenza dei file mantiene il server di loopback e una tabella host vuota.

## Interfaccia cache

`DnsCache<C = SystemClock>` conserva liste di indirizzi con chiave `QueryKey`. `new` usa il clock di sistema, `with_clock` accetta un clock personalizzato; entrambi, quando il contesto core è già attivo, chiamano `enable_reclaim` per registrare un hook di reclamation a 1 Hz. L'hook detiene un riferimento debole tramite `hio_exec::WeakReclaim`, non estende la durata della cache e viene disiscritto al `Drop`. `insert` scrive con TTL in secondi, `get` legge e aggiorna l'ordine LRU, `evict_expired` rimuove immediatamente le voci scadute; `now_ns`, `len` e `is_empty` sono a scopo di osservazione.

## Interfaccia di corsa

`interleave_addr_li` genera l'elenco degli indirizzi di destinazione in modo alternato IPv6/IPv4.

`race_resolve` risolve in parallelo le due famiglie di indirizzi. Quando `A` arriva per primo, `AAAA` riceve 50 millisecondi di tempo di rincorsa; quando `AAAA` arriva per primo, `A` continua a essere eseguito, mantenendo l'elenco di fallback IPv4. Con la feature `tcp` abilitata è messo a disposizione anche `race_resolve_auto`, che passa automaticamente alle query TCP in caso di troncamento UDP.

`race_connect` avvia i tentativi di connessione uno per uno con l'intervallo dato; al ritorno del primo risultato di successo, tutte le attività rimanenti vengono annullate.

`connect_happy_with` è disponibile con la feature `tcp` abilitata: sintetizza risoluzione, interscambio di indirizzi e race di connessione in un'unica chiamata, il chiamante fornisce `dial` e viene restituita la connessione vincente insieme all'indirizzo del peer. `connect_happy` ne è la versione TCP integrata e restituisce direttamente `D::Sock`.

## Dettagli valutazione delle prestazioni

${ ./bench/detail.md }
