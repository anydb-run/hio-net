# hio_dns

La DNS-rezolva nivelo de hio. Ĝi plenumas domajnomrezolvon en ununukla asinka ekzeka medio, ne plu ĵetante sinkronajn blokan vokojn kiel `getaddrinfo` en fadpulin. Sosejtoj venas el [hio_net](https://docs.rs/hio_net), sendi-recevi-ŝofraj kontraktoj venas el [hio_trait](https://docs.rs/hio_trait).

Pridemandaj mesaĝoj skribiĝas en fiksan stekan bufron; respondoj analiziĝas sur la originala mesaĝo; analitaj rezultoj kaŝiĝas laŭ TTL ene de la kerno, kaj samnomaj paralelaj pridemandoj sendas nur unu retnan mesaĝon. Duŝtalan domajnon oni laŭ RFC 8305 paralele analizu `A`-n kaj `AAAA`-n, poste per interkruciĝanta adreslisto konkurad-konektu.

Per ĝentumado nur UDP estas uzata. Post la aktivigo de la karakterizaĵo `tcp`, oni aldonas `resolve_auto`, `connect_happy` kaj `connect_happy_with`; trunkitaj respondoj aŭtomate ŝanĝiĝas al TCP-demandoj.

## Rendimeca pruvtesto

${ ./bench.md }

## Esencaj trajtoj

- Sen-amasmemora kod-malkodado: `encode_query` skribas la demandon en 1232-bajan stakan arayeon, kun EDNS0 OPT-registro deklara 1232-bajtan UDP-ŝargon; `decode_reply` legas la responcon surloke kaj preterpasas OPT. Kompresitaj montraĵoj permesas nur strikte malantaŭen saltadojn; saltquantumo, celolimoj kaj nomlonegoj ĉiuj havas suprojn; malica cirkla montraĵo donos `PointerLoop` aŭ `MalformedPkt`.
- Kompakta TTL-kaŝmemo: fiksa-supera limo, duĉena LRU; lokoj reuziĝas el la libera liglisto, kaj post atingi la limon la kaŝmemo ne plu kreskas. Ĉiu eniro registras absolutan ekspiran momenton; 1 Hz rekuperta hooko forigas ekspirintajn enirojn.
- Kongruigo de en-vojaj pridemandoj: samaj `(domajno, tipo)`-aj paralelaj pridemandoj dividas unun `Notify`-n; nur la unua vokanto atentas la reton; la restaj vokantoj legas la saman rezulton post vekiĝo. Kiam la gvidanto nuligiĝas, tempolimit-rezulto ankoraŭ publikigiĝas, kaj postenuloj ne haltos perpetue.
- Du-staka kurado: samtempe demandas `AAAA` kaj `A`. Kiam `A` sukcesas unue, `AAAA` ricevas 50 ms da katchaso-tempo; kiam `AAAA` sukcesas unue, `A` daŭrigas demandon, ĉar post fiasko de ĉiuj IPv6-provoj nur IPv4-listo povas fali. Kiam unu familio malsukcesas aŭ estas malplena, la alia familio daŭrigas atendi ĝis sia propra demando-tempolimo, ne frue rezignos pro unufamilia fiasko. Konektiĝante, adresoj alterniĝas laŭ IPv6, IPv4; provoj komenciĝas per 250-ms-intervaloj; kiam la sola en-via provo malsukcesas, la sekva adreso komenciĝas tuj; la unua sukcesa konekto nuligas ĉiujn perditajn taskojn kaj elprenas iliajn sosejtojn.
- Du vojoj: UDP kaj TCP. Normalaj responcoj iras tra UDP; nomserveraj sosejtoj kaj ricevbufjoj reuseas laŭ servilo. Kiam la `tcp`-eco estas aktivigita kaj la ŝofilo implementas `TcpDriver`, responcoj kun trunkita flago aŭtomate ŝanĝiĝas al TCP-demando kun du-baja longa antaŭsufikso.
- Sistema konfiguracio: `load_system_cfg` legas `/etc/resolv.conf` kaj `/etc/hosts` en Unix; en Windows legas `%SystemRoot%\System32\drivers\etc\hosts`, kaj ĉiam aldonas la lulan adreson de `localhost`. Kiam dosiero mankas, falas al `127.0.0.1:53` kaj malplena gastaro; en sandekso kaj Miri medioj la konduto restas kohera.

## Dosiera aranĝo

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` kaj protekto kontraŭ kompreta indikilo.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` kaj `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU-loka tabelo kaj kongruigo de en-vojaj pridemandoj.
- `src/resolver/`: `Resolver`, respondeca por gastaro, kaĉo, UDP-demandoj kaj TCP-fallo; `mod.rs` komuna stato kaj ununura demanda eniro, `future.rs` tipo por rezigita aŭ penda rezulto, `udp.rs` kaj `tcp.rs` respektive la du transdona vojoj.
- `src/eyeball.rs`: adresala interkrucigo, duŝtala analiza konkurado kaj konekta konkurado.
- `examples/dns_resolve.rs`: Plena demonstrado de analizo, adresala interkrucigo kaj konkurado.

## Uzo kaj interfacoj

Jen plena rubebla ekzemplo, korespondanta al `examples/dns_resolve.rs`:

```rust
//! Rezolvas du-stakan domajnon kaj komencas kuradon por la ricevitaj adresoj.
//!
//! La programo ekzikas sur determinisma memora malsekvo: unu tasko ludas nomserveron, la rezolvaĵo tra simula
//! reto sendas-recevas verajn datogramojn, la ekzektilo antaŭenigas simulitajn horloĝon. Do la presitaj adreso-ordo estas en iu
//! platformo kohera.
//!
//! Post aktivigo de `--features tcp`, la ekzemplo ankaŭ rezolvas kaj konektas tra [`hio_dns::connect_happy`]:
//! ĝi unue per TCP riprobas trunkitan UDP-responcon, tiam aplikas saman konekta-kuradon.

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

/// Ekzempla konekta pordo.
const PORT: u16 = 8080;
/// TTL de ĉiu responco reenita de la ekzempla servilo.
const TTL: u32 = 60;

/// Malfermas kaj prenas unu nebunditan flu-sosejton.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Ligas datagraman sosejton sur lula provizora pordo.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Konstruas responcajn flagvortojn, eligeble kun trunkita flago.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Ekhoas la demandon de `query` kaj aldonas unu lulan adresan respondon.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT je la fino de la demando ne ekhos en la responco.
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

/// Por `A` respondas `127.0.0.1`, por `AAAA` respondas `::1`, ĝis la cirklo forĵetas.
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

## Analiza interfaco

`Resolver::resolve` prenas valorojn laŭ la ordo: gastaro, TTL-kaĉo, en-via kongruo, UDP-demando; revenas adresliston de la petita tipo `AddrList` (`SmallVec<[IpAddr; 4]>`, normalaj unu ĝis kvar adresoj ne okupas amasmemoron). Domajnoj konvertiĝas al malgrandaj literoj kaj forigas finpunkton; IP-literaloj revas sin mem.

`Resolver::resolve_one` estas sinkrona unu-adresa sondilo por la sama gastaro: kiam la nomo jam estas normaligita kaj la tabulero mapas nur unu petitan familian adreson, revas `IpAddr` direkte, sen konstrui futur'on, taŭga por vokantoj kiuj scias bezoni nur unu adreson; en aliaj kazoj revenas `None`, kaj `resolve` daŭrigas kaĉon kaj reton.

Ĝi revenas `ResolveFuture`: unu-adresa gastara kaĉo preterpasas nomnormaligon, konservas nur unu adreson kaj montas revenon ĉe la unua polito; tabel-ekzaminado kaj tiu montado estas interkovitaj en la vokanto. Kaĉo aŭ alia gastara kaĉo ankaŭ donas rezulton direkte ĉe la unua polito. Nur vere komencante demandon kostas kasketigo kaj transdonado; la ret-ŝtata maŝino estas kasketigita kiel trajta objekto, la futur-tipo plu ne portas ĝian konkretan tip-parametron.

`Resolver::resolve_auto` estas disponebla kiam la `tcp`-eco estas aktivigita. Ĝi unue sekvas saman UDP-vojon; ricevinte trunkitan flagon, aŭtomate ŝanĝas al TCP-demando kaj skribas plenan rezulton en la saman kaĉon. Responcoj, kiujn la kerno trunkas al sia propra bufero do sen trunkita flago sed nemalkodeblaj, ankaŭ iras per TCP.

`connect_happy` ankaŭ per `Resolver::resolve_auto` analizas duŝtalajn adresojn, do trunkenitaj UDP-respondoj unue kompletege tra TCP, antaŭ ol eniri la konektan konkuradon.

`connect_happy_with` estas la ĝenerala formo de la sama procezo: krom la solvilo, domajno kaj poŝto, ĝi ankaŭ akceptas `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, kie la vokanto decidas, kiel fari la konekton; la venkinto estas returita kune kun sia adreso. `connect_happy` simple estas la enkonstruita `dial`, kiu per `NetCore` malfermas kaj prenas la TCP-fluon.

La horloĝo de `Resolver<D, C = SystemClock>` estas anstataŭebla. `Resolver::new` uzas la sisteman horloĝon kaj la ĝentuman kaŝmemoron; `Resolver::with_cache` akceptas `Rc<DnsCache<C>>` kun propra horloĝo, taŭga por testoj aŭ por komuni jam havatajn rezultojn; `core`, `cfg` kaj `cache` respektive prenas la reteran kernon, la agordon kaj la kaŝmemoron.

## Enkoda/denkoda interfaco

`QType` reprezentas `A`, `AAAA` aŭ `TXT`. `encode_query` skribas rekursivan demandon kun EDNS0 OPT en la 1232-bajan arayeon de la vokanto kaj revenas longon; `decode_reply` kontrolas transakciombron, respondan biton kaj kompresitajn montraĵojn, ekstrajas la trunkitan flagon, minimuman TTL-n kaj adresajn registrojn. `decode_txt_li` malkodas TXT-registrojn de la sama mesaĝo.

## Agorda interfaco

`DnsCfg` konservas la liston de nomserviloj, la gastigotabelon, la unuopan tempolimon kaj la nombron de reprovaj rondoj. Defaŭlte la tempolimo estas 2 sekundoj kaj estas du reprovaj rondoj. `with_host_map` akceptas ĉiun valoron konverteblan al `AddrList`; kaj valoroj de `HashMap<String, Vec<IpAddr>>` kaj la rezulto de `parse_host_file` povas esti rekte transdonitaj.

`parse_resolv_conf` kaj `parse_host_file` estas puraj tekstanalitikaj funkcioj, kiuj ne aliras dosiersistemon. `load_system_cfg` legas plataformajn dosierojn kaj enmetas ilin en la agordon; kiam dosiero ne ekzistas, ĝi konservas la buklean servilon kaj malplenan gastigantan tablon.

## Kaŝmemora interfaco

`DnsCache<C = SystemClock>` konservas adreslistojn ŝlositajn per `QueryKey`. `new` uzas la sisteman horloĝon; `with_clock` akceptas propran horloĝon; ambaŭ vokas `enable_reclaim` por registri 1 Hz-an purigan hookon, kiam la kerna konteksto jam estas enuzata. La hooko tenas malfortan referencon tra `hio_exec::WeakReclaim` kaj ne longigas la vivdaŭron de la kaŝmemoro; ĝi estas malregistrita dum `Drop`. `insert` skribas per sekundanivela TTL; `get` legas kaj ĝisdatigas la LRU-ordon; `evict_expired` tuj purigas eksvalidigitajn enigojn; `now_ns`, `len` kaj `is_empty` servas por observo.

## Konkura interfaco

`interleave_addr_li` generas celadresliston laŭ IPv6, IPv4 alternate.。

`race_resolve` paralele resolvedas ambaŭ adresfamiliojn. Se `A` alvenas unue, `AAAA` ricevas 50 milisekundojn por rekapti; se `AAAA` alvenas unue, `A` daŭre funkcias kaj konservas la rezervan liston de IPv4. Kiam la trajto `tcp` estas ŝaltita, haveblas ankaŭ `race_resolve_auto`, kiu aŭtomate transiras al TCP-petoj okaze de UDP-stumpigo.

`race_connect` lanĉu konekt-provojn unu post unu per la donita intervalo; post reveno de la unua sukcesa rezulto, la ceteraj taskoj nuligiĝas.

`connect_happy_with` estas havebla, kiam la karakterizaĵo `tcp` estas aktivigita; ĝi kombinas solvadon, adresan intermetadon kaj konektan kuradon en unu vokon, kie la vokanto provizas `dial`, kaj la venkanta konekto kune kun la remota adreso estas returata. `connect_happy` estas ĝia enkonstruita TCP-versio, kiu rekte returas `D::Sock`.

## Detaloj de la rendimeca pruvtesto

${ ./bench/detail.md }
