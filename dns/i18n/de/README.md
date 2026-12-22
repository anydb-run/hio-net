# hio_dns

Die DNS-Auflösungsschicht von hio. Sie führt Domänennamensabfragen in einer Single-Core-Async-Runtime durch und überlässt synchron blockierende Aufrufe wie `getaddrinfo` nicht mehr einem Thread-Pool. Sockets stammen aus [hio_net](https://docs.rs/hio_net), der I/O-Treibervertrag aus [hio_trait](https://docs.rs/hio_trait).

Abfrage-Pakete werden in einen festen Stackpuffer geschrieben, die Antwort im selben Puffer geparst; Auflösungsergebnisse werden nach TTL im Kern gecacht – parallel abgefragte Domains mit identischem Namen senden nur ein Netzwerkpaket. Dual-Stack-Domains werden gemäß RFC 8305 parallel für `A` und `AAAA` aufgelöst, anschließend wird mit einer verschränkten Adressliste der Verbindungsaufbau per Race durchgeführt.

Standardmäßig wird ausschließlich UDP verwendet. Mit aktiviertem Feature `tcp` stehen zusätzlich `resolve_auto`, `connect_happy` und `connect_happy_with` zur Verfügung; abgeschnittene Antworten werden automatisch über TCP abgefragt.

## Leistungsanalyse

${ ./bench.md }

## Kerneigenschaften

- Heap-freies Encoding/Decoding: `encode_query` schreibt die Frage in ein 1232-Byte-Stack-Array und hängt eine EDNS0-OPT-Einrichtung an, die eine 1232-Byte-UDP-Last deklariert; `decode_reply` liest die Antwort an Ort und Stelle aus und überspringt die OPT-Einrichtung. Kompressionszeiger erlauben ausschließlich streng rückwärtsgerichtete Sprünge; Sprunganzahl, Zielgrenzen und Namenslänge sind begrenzt – bösartige Schleifenzeiger führen zu `PointerLoop` oder `MalformedPkt`.
- Kompakter TTL-Cache: LRU mit fester Obergrenze in doppelt verketteter Struktur, Slots werden aus einer freien Liste wiederverwendet; nach Erreichen der Kapazitätsgrenze wächst der Cache nicht weiter. Jeder Eintrag speichert einen absoluten Ablaufzeitpunkt; ein 1-Hz-Reinigungs-Hook entfernt abgelaufene Einträge.
- In-Flight-Query-Koaleszenz: Parallelabfragen desselben `(Domain, Typ)`-Paares teilen sich eine gemeinsame `Notify`; nur der erste Aufrufende greift auf das Netzwerk zu, die übrigen lesen nach dem Aufwachen das identische Ergebnis. Wird der Leader abgebrochen, wird ein Timeout-Ergebnis veröffentlicht – Späteinsteiger hängen nicht dauerhaft fest.
- Dual-Stack-Racing: `AAAA`- und `A`-Abfragen laufen parallel. Erfolgt `A` zuerst, erhält `AAAA` eine 50-ms-Gnadenfrist; gelingt `AAAA` zuerst, setzt `A` die Abfrage fort, da nach dem Scheitern aller IPv6-Versuche nur noch die IPv4-Liste als Fallback bleibt. Scheitert eine Familie oder ist sie leer, wartet die andere bis zu ihrem eigenen Abfragetimeout; ein einzelnes Familenscheitern führt nicht zu einem vorzeitigen Abbruch. Bei der Verbindungsaufnahme werden Adressen abwechselnd nach IPv6, IPv4 sortiert, Versuche in 250-ms-Abständen gestartet; scheitert der einzige laufende Versuch, wird die nächste Adresse sofort gestartet; die erste erfolgreiche Verbindung hebt alle unterlegenen Aufgaben auf und stellt deren Sockets frei.
- Zwei Pfade – UDP und TCP: Regelmäßige Antworten laufen über UDP, Nameserver-Sockets und Empfangspuffer werden pro Server wiederverwendet; ist das `tcp`-Feature aktiviert und der Treiber implementiert `TcpDriver`, werden Antworten mit Truncations-Flag automatisch in TCP-Abfragen mit zweibytigem Längenvorsatz umgewandelt.
- Systemkonfiguration: `load_system_cfg` liest unter Unix `/etc/resolv.conf` und `/etc/hosts`; unter Windows liest er `%SystemRoot%\System32\drivers\etc\hosts` und ergänzt stets die Loopback-Adresse für `localhost`. Bei fehlenden Dateien wird auf `127.0.0.1:53` und eine leere Hosttabelle zurückgefallen; das Verhalten bleibt in Sandbox- und Miri-Umgebungen konsistent.

## Dateianordnung

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` und Schutz vor komprimierten Pointern.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` und `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU-Slot-Tabelle und In-Flight-Query-Koaleszenz.
- `src/resolver/`: `Resolver` – zuständig für Hosttabelle, Cache, UDP-Abfragen und TCP-Fallback; `mod.rs` – geteilter Zustand und einzelner Abfrageeingangspunkt, `future.rs` – Return-Typ für bereite oder ausstehende Ergebnisse, `udp.rs` und `tcp.rs` – die beiden Transportpfade.
- `src/eyeball.rs`: Adressen-Verschneidung, Dual-Stack-Auflösungs-Race und Verbindungs-Race.
- `examples/dns_resolve.rs`: Vollständige Demonstration von Auflösung, Adressen-Verschneidung und Race.

## Verwendung und Schnittstelle

Das folgende vollständig ausführbare Beispiel entspricht `examples/dns_resolve.rs`:

```rust
//! Löst einen Dual-Stack-Domänennamen auf und startet ein Racing der erhaltenen Adressen.
//!
//! Das Programm läuft auf einem deterministischen Speicherbackend: Eine Aufgabe spielt einen
//! Namensserver, der Resolver sendet und empfängt über ein simuliertes Netzwerk echte Datagramme,
//! der Executor schickt die simulierte Uhr vor. Daher ist die ausgegebene Adressreihenfolge auf jeder Plattform identisch.
//!
//! Ist `--features tcp` aktiviert, ruft das Beispiel zusätzlich [`hio_dns::connect_happy`] auf,
//! um zu lösen und zu verbinden: Zuerst wird eine trunkierte UDP-Antwort per TCP wiederholt, anschließend das gleiche Verbindungsracing angewendet.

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

/// Port der Beispielverbindung.
const PORT: u16 = 8080;
/// TTL jeder Antwort des Beispiel-Servers.
const TTL: u32 = 60;

/// Öffnet ein ungebundenes Stream-Socket und übernimmt es.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Bindet ein Datagram-Socket an einen temporären Loopback-Port.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Stellt das Antwort-Flagswort zusammen, optionales Setzen des Truncations-Flags.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Spielt die Frage aus `query` zurück und fügt eine Loopback-Adressen-Antwort bei.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Das EDNS0-OPT am Ende der Abfrage wird in der Antwort nicht zurückgespiegelt.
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

/// Antwortet `127.0.0.1` auf `A` und `::1` auf `AAAA`, bis die Schleife verworfen wird.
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

## Auflösungs-API

`Resolver::resolve` bezieht Werte in der Reihenfolge Hosttabelle, TTL-Cache, In-Flight-De-duplizierung, UDP-Abfrage und liefert eine Adressliste des angeforderten Typs `AddrList` (`SmallVec<[IpAddr; 4]>`; eine übliche ein- bis viertige Adressliste belegt keinen Heap). Domänennamen werden vereinheitlicht in Kleinschreibung umgewandelt und das abschließende Punktzeichen entfernt; IP-Literale werden direkt als solche zurückgegeben.

`Resolver::resolve_one` ist ein synchroner Einzeladresse-Prüfer derselben Hosttabelle: Wenn der Name bereits kanonisiert ist und der Tabelleneintrag nur eine Adresse der angeforderten Familie abbildet, wird direkt ein `IpAddr` zurückgegeben, ohne einen Future zu konstruieren – ideal für Aufrufer, die bekanntermaßen nur eine Adresse benötigen; in allen anderen Fällen wird `None` geliefert und `resolve` übernimmt die weitere Prüfung von Cache und Netzwerk.

Er liefert einen `ResolveFuture`: Bei einem Treffer in der Hosttabelle mit nur einer Adresse wird die Namenskanonisierung übersprungen, nur die einzelne Adresse gespeichert und beim ersten Pollen zusammengesetzt und zurückgegeben – sowohl der Tabelleneintrag als auch dieses Zusammensetzen werden in den Aufrufer inline ausgearbeitet; auch Cache- oder weitere Hosttabelle-Treffer liefern das Ergebnis direkt beim ersten Pollen. Erst wenn tatsächlich eine Abfrage ausgelöst wird, entstehen Boxing- und Transportkosten, und die Netzwerk-Zustandsmaschine wird als Trait-Object geboxed, sodass der Future-Typ den konkreten Typparameter nicht mehr mitführt.

`Resolver::resolve_auto` ist verfügbar, wenn das `tcp`-Feature aktiviert ist. Zuerst wird der übliche UDP-Pfad beschritten; nach Empfang eines Truncations-Flags wird automatisch auf eine TCP-Abfrage umgeschaltet und das vollständige Ergebnis in denselben Cache geschrieben. Antworten, bei denen der Kernel überlange Datagramme auf seinen eigenen Puffer zuschneidet und daher kein Truncations-Flag gesetzt ist, die aber trotzdem nicht parsbar sind, werden ebenfalls per TCP abgefragt.

`connect_happy` löst Dual-Stack-Adressen ebenfalls über `Resolver::resolve_auto` auf; getruncierte UDP-Antworten werden daher zunächst per TCP vervollständigt, bevor der Verbindungs-Race einsetzt.

`connect_happy_with` ist die generische Form desselben Ablaufs: Neben Resolver, Domain und Port akzeptiert es zusätzlich `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, sodass der Aufrufer die Verbindungsaufnahme steuert. Der Gewinner wird zusammen mit seiner Adresse zurückgegeben. `connect_happy` nutzt lediglich den eingebauten `dial`-Handler, der TCP-Ströme über `NetCore` öffnet und übernimmt.

Das Uhrwerk von `Resolver<D, C = SystemClock>` ist austauschbar. `Resolver::new` verwendet die Systemuhr und den Standardcache; `Resolver::with_cache` akzeptiert einen `Rc<DnsCache<C>>` mit benutzerdefinierter Uhr, was Tests oder die Wiederverwendung bestehender Ergebnisse erleichtert; `core`, `cfg` und `cache` entlehnen sich jeweils den Netzwerk-Kern, die Konfiguration und den Cache.

## Codec-API

`QType` steht für `A`, `AAAA` oder `TXT`. `encode_query` schreibt in das 1232-Byte-Array des Aufrufers eine rekursive Abfrage mit EDNS0-OPT-Einrichtung und liefert die Länge; `decode_reply` prüft Transaktionsnummer, Response-Bit und Kompressionszeiger und extrahiert Truncations-Flag, minimales TTL und Adressaufzeichnungen. `decode_txt_li` parst die TXT-Aufzeichnungen desselben Pakets.

## Konfigurations-API

`DnsCfg` speichert die Liste der Nameserver, die Host-Maps, die Einzel-Timeouts und die Anzahl der Wiederholungsrounds. Standardmäßig beträgt das Timeout 2 Sekunden, mit zwei Wiederholungsrounds. `with_host_map` akzeptiert jeden Wert, der in `AddrList` umgewandelt werden kann; sowohl `HashMap<String, Vec<IpAddr>>` als auch das Ergebnis von `parse_host_file` können direkt übergeben werden.

`parse_resolv_conf` und `parse_host_file` sind reine Text-Parse-Funktionen ohne Dateisystemzugriff. `load_system_cfg` liest die Plattformdateien und füllt die Konfiguration; bei nicht vorhandenen Dateien bleibt der Loopback-Server mit leerer Hostliste erhalten.

## Cache-API

`DnsCache<C = SystemClock>` speichert Adresslisten mit `QueryKey` als Schlüssel. `new` verwendet die Systemuhr, `with_clock` akzeptiert eine benutzerdefinierte Uhr; beide rufen `enable_reclaim` auf, um einen 1-Hz-Reclaim-Hook zu registrieren, sofern sie sich bereits in einem Core-Kontext befinden. Der Hook hält eine schwache Referenz über `hio_exec::WeakReclaim` und verlängert die Lebensdauer des Caches nicht; bei `Drop` wird er abgemeldet. `insert` schreibt mit sekundengenaue TTL, `get` liest und aktualisiert die LRU-Reihenfolge, `evict_expired` entfernt abgelaufene Einträge sofort; `now_ns`, `len` und `is_empty` dienen der Beobachtung.

## Race-API

`interleave_addr_li` erzeugt eine Zieladressliste, in der IPv6- und IPv4-Adressen alternierend angeordnet sind.

`race_resolve` löst Adressen beider Familien parallel auf. Trifft `A` zuerst ein, erhält `AAAA` 50 Millisekunden Aufholzeit; trifft `AAAA` zuerst ein, läuft `A` weiter und behält die IPv4-Fallback-Liste bei. Nach Aktivierung des `tcp`-Features steht zusätzlich `race_resolve_auto` zur Verfügung, das bei UDP-Truncierung automatisch auf TCP-Abfragen zurückfällt.

`race_connect` startet Verbindungsversuche in dem gegebenen Intervall nacheinander; nach Rückkehr des ersten erfolgreichen Ergebnisses werden die übrigen Tasks abgebrochen.

`connect_happy_with` ist mit aktivem `tcp`-Feature verfügbar und fasst Auflösung, Adressvermischung und Verbindungsrennen in einem Aufruf zusammen. Der Aufrufer stellt `dial` bereit; die gewonnene Verbindung wird zusammen mit der Gegenstellen-Adresse zurückgegeben. `connect_happy` ist die eingebaute TCP-Variante und gibt direkt `D::Sock` zurück.

## Details der Leistungsanalyse

${ ./bench/detail.md }
