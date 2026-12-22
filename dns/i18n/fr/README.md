# hio_dns

Couche de résolution DNS de hio. Elle effectue les requêtes de noms de domaine au sein d'un runtime asynchrone mono-noyau, sans confier les appels bloquants synchrones tels que `getaddrinfo` à un pool de threads. Les sockets proviennent de [hio_net](https://docs.rs/hio_net), et le contrat de pilote de flux provient de [hio_trait](https://docs.rs/hio_trait).

Les paquets de requête sont écrits dans un tampon pile fixe ; les réponses sont analysées in situ sur le même tampon. Les résultats d'analyse sont mis en cache par TTL au sein du noyau, et les requêtes concurrentes pour un même nom ne génèrent qu'un seul paquet réseau. Pour les hôtes bipiles, les types `A` et `AAAA` sont résolus en parallèle conformément à la RFC 8305, puis la liste d'adresses entrelacées est utilisée pour la course de connexion.

Par défaut, seul UDP est utilisé. Une fois la fonctionnalité `tcp` activée, `resolve_auto`, `connect_happy` et `connect_happy_with` sont ajoutés ; les réponses tronquées passent automatiquement en requête TCP.

## Évaluation des performances

${ ./bench.md }

## Caractéristiques principales

- Encodage/décodage sans allocation sur le tas : `encode_query` écrit la question dans un tableau de 1232 octets sur la pile et y joint un enregistrement EDNS0 OPT déclarant une charge utile UDP de 1232 octets ; `decode_reply` lit la réponse en place et saute l'enregistrement OPT. Les pointeurs de compression ne permettent que des sauts strictement rétrogrades, avec des bornes sur le nombre de sauts, les limites de destination et la longueur des noms ; un pointeur en boucle malveillant produira `PointerLoop` ou `MalformedPkt`.
- Cache TTL compact : liste double LRU à capacité fixe, les slots sont réutilisés depuis la liste de slots libres ; une fois le cache arrivé à sa limite, il ne croît plus. Chaque entrée enregistre l'instant absolu d'expiration, et un hook de récupération à 1 Hz purge les entrées expirées.
- Fusion des requêtes en cours : les requêtes concurrentes pour un même `(nom, type)` partagent un unique `Notify` ; seul le premier appelant accède au réseau, les autres lisent le même résultat après réveil. Si le leader est annulé, un résultat de dépassement de délai est publié, et les retardataires ne restent pas suspendus indéfiniment.
- Course double pile : requêtes `AAAA` et `A` simultanées. Si `A` réussit en premier, `AAAA` dispose de 50 millisecondes pour rattraper ; si `AAAA` réussit en premier, `A` continue sa requête, car après l'échec de toutes les tentatives IPv6, seule la liste IPv4 reste comme repli. Si une famille échoue ou est vide, l'autre famille continue d'attendre jusqu'à l'expiration de sa propre requête, sans abandonner prématurément à cause d'un échec d'une seule famille. Lors de l'établissement de la connexion, les adresses sont triées en alternance IPv6 puis IPv4, avec un intervalle de 250 millisecondes entre les tentatives ; si la seule tentative en cours échoue, l'adresse suivante est immédiatement lancée ; la première connexion réussie annule toutes les tâches en échec et réclame leurs sockets.
- Deux chemins, UDP et TCP : les réponses courantes transitent par UDP, les sockets de serveur de noms et les tampons de réception étant réutilisés par serveur ; lorsque la fonctionnalité `tcp` est activée et que le pilote implémente `TcpDriver`, les réponses portant le drapeau de troncature sont automatiquement converties en requêtes TCP avec préfixe de longueur sur deux octets.
- Configuration système : `load_system_cfg` lit `/etc/resolv.conf` et `/etc/hosts` sous Unix ; sous Windows, il lit `%SystemRoot%\System32\drivers\etc\hosts` et ajoute toujours l'adresse de boucle de `localhost`. En l'absence de fichier, le repli se fait sur `127.0.0.1:53` et un tableau de hôtes vide ; le comportement reste identique en environnement sandbox et sous Miri.

## Organisation des fichiers

- `src/codec.rs` : `QType`, `encode_query`, `decode_reply`, `DnsReply` et protection contre les pointeurs de compression.
- `src/conf.rs` : `DnsCfg`, `parse_resolv_conf`, `parse_host_file` et `load_system_cfg`.
- `src/cache.rs` : `DnsCache`, `QueryKey`, table de slots LRU et fusion des requêtes en cours.
- `src/resolver/` : `Resolver`, chargé du tableau de hôtes, de la cache, des requêtes UDP et du repli TCP ; `mod.rs` pour l'état partagé et l'unique entrée de requête, `future.rs` pour le type de retour prêt ou en attente, `udp.rs` et `tcp.rs` pour les deux chemins de transport respectivement.
- `src/eyeball.rs` : entrelacement des adresses, course de résolution bipile et course de connexion.
- `examples/dns_resolve.rs` : démonstration complète de la résolution, de l'entrelacement des adresses et de la course.

## Utilisation et interfaces

L'exemple exécutable complet ci-dessous correspond à `examples/dns_resolve.rs` :

```rust
//! Résout un nom de domaine double pile et lance une course sur les adresses obtenues.
//!
//! Le programme s'exécute sur un backend mémoire déterministe : une tâche joue le rôle de serveur de noms, et le résolveur simule
//! la réception et l'envoi de datagrammes réels via un réseau simulé ; l'exécuteur fait avancer l'horloge simulée. L'ordre des adresses affichées est donc identique sur
//! toute plateforme.
//!
//! Avec `--features tcp`, l'exemple résout également via [`hio_dns::connect_happy`] et
//! établit une connexion : il réessaie d'abord par TCP les réponses UDP tronquées, puis applique la même course de connexion.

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

/// Port de la connexion d'exemple.
const PORT: u16 = 8080;
/// TTL de chaque réponse renvoyée par le serveur d'exemple.
const TTL: u32 = 60;

/// Ouvre et prend en charge un socket orienté flux non lié.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Lie un socket datagramme sur un port temporaire de boucle.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Construit le mot de drapeaux de réponse, avec le drapeau de troncature optionnel.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Écho de la question de `query`, avec une réponse d'adresse de boucle.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // L'enregistrement EDNS0 OPT en fin de requête n'est pas échoé dans la réponse.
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

/// Répond `127.0.0.1` pour `A` et `::1` pour `AAAA`, jusqu'à ce que la boucle soit abandonnée.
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

## Interface de résolution

`Resolver::resolve` résout dans l'ordre : tableau de hôtes, cache TTL, fusion des requêtes en cours, puis requête UDP, et retourne une liste d'adresses `AddrList` du type demandé (`SmallVec<[IpAddr; 4]>`, une à quatre adresses courantes sans allocation sur le tas). Les noms de domaine sont normalisés en minuscules et le point final est retiré ; les littéraux IP sont renvoyés tels quels.

`Resolver::resolve_one` est une sonde synchrone à adresse unique sur le même tableau de hôtes : si le nom est déjà normalisé et que l'entrée ne mappe qu'une seule adresse de la famille demandée, elle renvoie directement un `IpAddr` sans construire de future, ce qui convient aux appelants sachant qu'une seule adresse suffit ; sinon elle renvoie `None` et c'est `resolve` qui continue à interroger la cache et le réseau.

Elle renvoie un `ResolveFuture` : une correspondance dans le tableau de hôtes à adresse unique saute la normalisation du nom, n'enregistre qu'une seule adresse et l'assemble au premier appel de poll, la recherche et cette assemblage étant inlinées dans l'appelant ; une correspondance en cache ou dans le reste du tableau de hôtes donne également le résultat directement au premier poll ; seules les requêtes réellement lancées paient le coût de l'encapsulation et du transport, et la machine à états réseau est encapsulée en trait object, le type futur ne portant plus son paramètre de type concret.

`Resolver::resolve_auto` est disponible lorsque la fonctionnalité `tcp` est activée. Il suit d'abord le même chemin UDP, bascule automatiquement en requête TCP à réception du drapeau de troncature et écrit le résultat complet dans la même cache ; les réponses que le noyau tronque à la taille de son tampon interne, ne portant donc pas de drapeau de troncature mais ininterprétables, basculent également en TCP.

`connect_happy` résout également les adresses bipiles via `Resolver::resolve_auto` ; une réponse UDP tronquée est d'abord complétée par une requête TCP avant d'entrer dans la course de connexion.

`connect_happy_with` est la forme générique du même flux : outre le résolveur, le nom de domaine et le port, elle accepte `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, laissant à l'appelant la décision de la méthode de création de la connexion ; le gagnant est renvoyé avec son adresse. `connect_happy` n'est que le `dial` intégré utilisant `NetCore` pour ouvrir et prendre en main le flux TCP.

L'horloge de `Resolver<D, C = SystemClock>` est remplaçable. `Resolver::new` utilise l'horloge système et le cache par défaut ; `Resolver::with_cache` accepte un `Rc<DnsCache<C>>` avec une horloge personnalisée, pratique pour les tests ou le partage de résultats existants ; `core`, `cfg` et `cache` empruntent respectivement le noyau réseau, la configuration et le cache.

## Interface d'encodage/décodage

`QType` représente `A`, `AAAA` ou `TXT`. `encode_query` écrit dans le tableau de 1232 octets de l'appelant une requête récursive avec EDNS0 OPT et retourne la longueur ; `decode_reply` vérifie le numéro de transaction, le bit de réponse et les pointeurs de compression, extrait le drapeau de troncature, le TTL minimal et les enregistrements d'adresse. `decode_txt_li` analyse les enregistrements TXT de ce même paquet.

## Interface de configuration

`DnsCfg` conserve la liste des serveurs de noms, la table d'hôtes, le délai d'attente unitaire et le nombre de cycles de reprise. Le délai par défaut est de 2 secondes, avec deux cycles de reprise. `with_host_map` accepte toute valeur convertissable en `AddrList` ; `HashMap<String, Vec<IpAddr>>` et le résultat de `parse_host_file` peuvent être transmis directement.

`parse_resolv_conf` et `parse_host_file` sont des fonctions de parsing de texte pur, sans accès au système de fichiers. `load_system_cfg` lit les fichiers de la plateforme et remplit la configuration ; en l'absence de fichiers, le serveur de boucle et la table d'hôtes vide sont conservés.

## Interface de cache

`DnsCache<C = SystemClock>` conserve des listes d'adresses indexées par `QueryKey`. `new` utilise l'horloge système, `with_clock` accepte une horloge personnalisée ; les deux appellent `enable_reclaim` pour enregistrer un hook de réclamation à 1 Hz lorsqu'un contexte de noyau est déjà établi. Le hook détient une référence faible via `hio_exec::WeakReclaim`, ne prolonge pas la durée de vie du cache, et est désenregistré lors de `Drop`. `insert` écrit avec un TTL en secondes, `get` lit et actualise l'ordre LRU, `evict_expired` purge immédiatement les entrées expirées ; `now_ns`, `len` et `is_empty` servent à l'observation.

## Interface de course

`interleave_addr_li` génère une liste d'adresses cibles en alternance IPv6/IPv4.

`race_resolve` résout en parallèle les deux familles d'adresses. Si `A` arrive en premier, `AAAA` bénéficie d'un délai de rattrapage de 50 millisecondes ; si `AAAA` arrive en premier, `A` continue de s'exécuter et conserve la liste de secours IPv4. Lorsque la fonctionnalité `tcp` est activée, `race_resolve_auto` est également proposée, avec bascule automatique vers une requête TCP en cas de troncature UDP.

`race_connect` lance les tentatives de connexion une à une à l'intervalle indiqué ; dès que le premier résultat réussi est renvoyé, les autres tâches sont annulées.

`connect_happy_with` est disponible lorsque la fonctionnalité `tcp` est activée ; elle regroupe la résolution, l'entrelacement des adresses et la course de connexion en un seul appel, l'appelant fournissant `dial`, et renvoie la connexion gagnante ainsi que l'adresse de l'autre côté. `connect_happy` est sa version TCP intégrée, renvoyant directement `D::Sock`.

## Détails de l'évaluation des performances

${ ./bench/detail.md }
