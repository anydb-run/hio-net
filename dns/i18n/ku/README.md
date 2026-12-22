# hio_dns

Qata çareserkirina DNS a hio. Li nav rewşa asînkron a tenê-karker pirsên navên xwedo temam dike, êdî bixêkirina sync-bloke wek `getaddrinfo` berdan nav komê jêre nake. Socket' ji [hio_net](https://docs.rs/hio_net) tê, mîhengiya serûşeviya derxistin-baskirinê jî ji [hio_trait](https://docs.rs/hio_trait) tê.

Peyama lêpirsînê di tampona stack a fixed de tê nivîsîn, bersiv li ser heman peyamê tê şîrovekirin; encamên şîrovekirinê li gorî TTL di navaqê de têne cachekirin û ji bo lêpirsînên hevpar ên heman navê tenê yek peyama torê tê şandin. Ji bo navdomanên dual-stack, `A` û `AAAA` li gorî RFC 8305 bi awayekî paralel têne çareserkirin û paşê bi lîsteya navnîşanên têkilhevkî re pêşbaziya avakirina girêdanê tê kirin。

Bi serê xwe tenê UDP ye. Piştî vekekirina taybetmendiya `tcp`, `resolve_auto`, `connect_happy` û `connect_happy_with` tênê zêdekirin, bersivên qutkirî bi xweber wek pirsên TCP tênê guhertin.

## Nirxandina Karûdengiyê

${ ./bench.md }

## Taybetmendiyên bingehîn

- Hemû-bûna bê-heap: `encode_query` pirs dikeve nav rêze-çaryeka stack a 1232 byte, bi tomarê EDNS0 OPT a ku barê UDP ya 1232 byte rave dike; `decode_reply` bersiva li cihê xwe dixwîne û OPT derbas dike. Nîşandeyên pêçandî tenê guherîna paşbera qatdar dihêlin, hejmara guherîn, sînorê armanc û dirêjahiya nav hemû sînor hene, nîşandeke dorhêl a dijmin `PointerLoop` an `MalformedPkt` dide.
- Cacheya TTL ya kompakt: LRUyeke zincîra du-alî bi sînorekî fixed, slot ji zincîra valahiyê dîsa têne bikaranîn û piştî ku cache digihêje sînorê xwe êdî mezin nabe. Her tomar dema qedandina mutleq tomar dike û çenga vegerandinê ya 1 Hz tomarên qediyayî paqij dike。
- Yekkirina lêpirsînên di rê de: lêpirsînên hevpar ên heman `(navdoman, cure)` `Notify`yekê parve dikin, tenê bangera yekem diçe ser torê û bangerên din piştî hişyarbûnê heman encamê dixwînin. Dema ku rêber jî were betalkirin, encama timeout tê weşandin, da ku yên paşê hatî bêdawî neyên rawestandin。
- Pêşveketina dual-stack: `AAAA` û `A` bi heman demî tên pirsîn. Dema `A` berê serkeft, `AAAA` 50 mîlîsaniye wexta dûrandinê distîne; dema `AAAA` berê serkeft, `A` berdewam dike pirsîn, ji ber ku piştî hemû hewldanên IPv6 sernekevin, tenê lîsteya IPv4 ji bo veguhestinê ma ye. Dema yeke ji malbatan sernekeve an vala be, ya din heta wexta qedîna pirsiyê xwe berdewam dike, ji ber sernekeveya malbatekê bêyî berawirdkirinê ji ber xerabûnê rawest nake. Dema girêdanê, bi rêza IPv6, IPv4 bi navbera 250 mîlîsaniye hewldan destpê dike; dema hewldana tena lêş sernekeve, berdan adresa din derdike, yekem girêdana serkeftû hemû karê xerab bexşîne û socket'ên wan vedigire.
- Du rêyên UDP û TCP: bersivên asayî li ser UDP diçin, socketê serverê navdêr û bufferê wergirtinê bi serverê têne serbixwekirin; dema taybetmendiya `tcp` vekirî be û driver `TcpDriver` bicihbîne, bersivê bi nîşana qutbûyî otomatîk veguherîne pirsê TCP bi pêşandeya dirêjahiya du-byte.
- Arasteyandina sîstemê: `load_system_cfg` li Unix `/etc/resolv.conf` û `/etc/hosts` dixwîne; li Windows `%SystemRoot%\System32\drivers\etc\hosts` dixwîne, û her tim adresa loopback a `localhost` zêde dike. Dema pel tune be, vegeriya `127.0.0.1:53` û nexşeya xwedo ya vala, di hawirdora sandboks û Miri de tevger hevseng dimîne.

## Avahîya pelan

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` û parastina pointerên kompresyonê。
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` û `load_system_cfg`。
- `src/cache.rs`: `DnsCache`, `QueryKey`, tabloya slotên LRU û yekkirina lêpirsînên di rê de。
- `src/resolver/`: `Resolver`, berpirsiyarê nexşeya xwedo, kaxe, pirsên UDP û veguhestina TCP; `mod.rs` rewşa parvekirî û destpêka pirsê yekane, `future.rs` awayê vegerandina amade an bêçare, `udp.rs` û `tcp.rs` bi têra du rêyên veguhestinê.
- `src/eyeball.rs`: têkilhevkirina navnîşanan, pêşbaziya çareserkirina dual-stack û pêşbaziya avakirina girêdanê。
- `examples/dns_resolve.rs`: nîşandana temam a çareserkirinê, têkilhevkirina navnîşanan û pêşbaziyê。

## Bikaranîn û rûber

Mînaka temam a jêrîn a ku dikare bê xebitandin li hev `examples/dns_resolve.rs` ye:

```rust
//! Navên xwedo dual-stack çareser bike û li ser navgohiyên wergirtî pêşveketinê dest pê bike.
//!
//! Bername li ser paşxana bîrî bêguherîn çalîk dibe: carek role serverê navdêr dilîze, çareserkerek bi sîmulasyona
//! tora derxistin-baskirina datagramên rastîn, executor dema sîmulasyonê pêşdixşîne. Ji ber vê, rêza navgohiyên hatî çapkirin li ser her
//! platformê wekhev e.
//!
//! Piştî vekirina `--features tcp`, nûmun hê jî bi [`hio_dns::connect_happy`] çareser
//! û girêdanê dike: berê bi TCP bersiva qutbûyî ya UDP dubare dike, paşê heman pêşveketina girêdanê bi kar tîne.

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

/// Portê girêdana nûmunê.
const PORT: u16 = 8080;
/// TTL a her bersivê ku aliyê xizmetkarê nûmunê vedigere.
const TTL: u32 = 60;

/// Socketa herikîn a nebendkirî vedike û digire.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Socketa datagramê li ser porta loopback a demkî dibinde.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Qata nîşana bersivê avakirîn, bi vebijêrkî nîşana qutbûyî dayînin.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Pirsê `query` paşde bide, bi bersiva yek adresa loopback.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT a dawiya pirsê di bersivê de paşde nayê dayîn.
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

/// Ji bo `A` bi `127.0.0.1` bersiv bike, ji bo `AAAA` bi `::1`, heta ku dorhêl bê xwarin.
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

## APIya çareserkirinê

`Resolver::resolve` bi rêza nexşeya xwedo, kaxe TTL, hevwegirtina lêş, pirsê UDP nirx digire, lîsteya navgohiyên awayê xwestî vedigerîne `AddrList` (`SmallVec<[IpAddr; 4]>`, yek heta çar navgohiyên asayî heap nadişopînin). Navên xwedo wekhev dike biçûk û xala dawî derdibe; navgohiya IP rasterast xwe vedigerîne.

`Resolver::resolve_one` lêgerîna yek-adres a hevbûyî ya heman nexşeya xwedo ye: dema nav normalîze bûye û tomarkirina li ser tenê yek adresa malbatê xwestî nîşan dide, rasterast `IpAddr` vedigerîne, future nayê avakirin, ji bo aliyên xwestokê ku tenê yek adres lazim e guncav e; rewşên din `None` vedigerîne, `resolve` berdewam dike kaxe û torê bersive.

Ew `ResolveFuture` vedigerîne: lêdana nexşeya xwedo ya yek-adres normalîzasyona navê derbas dike, tenê yek adres diparêze û di yekem polînê de komkirî vedigerîne, lêgerîna nexşeyê û vê komkirinê her du inline dibin aliyê xwestokê; lêdana kaxe an din ji nexşeya xwedo jî heman di yekem polînê de rasterast encamê dide; tenê dema pirsê rastî dest pê bike, lêgerîna boxkirinê û veguhestinê çêdibe, û rewşa tora wekî objektê trait tê boxkirin, awayê pêşde parameterê taybetmendiya wê naxe.

`Resolver::resolve_auto` dema taybetmendiya `tcp` vekirî be guncav e. Berê heman rêya UDP dike, piştî wergirtina nîşana qutbûyî otomatîk veguherîne pirsê TCP, û encamê tevahî dikeve heman kaxe; dema kernel datagrama zêde dirêj qut dike bo bufferê xwe, ji ber vê nîşana qutbûyî nîne lê nabe ku were çareserkirin, her wekî veguherîne TCP.

`connect_happy` her wiha navnîşanên dual-stack bi rêya `Resolver::resolve_auto` çareser dike, ji ber vê yekê bersivên UDP yên qutbûyî pêşî bi TCP têne temamkirin û paşê dikevin pêşbaziya avakirina girêdanê。

`connect_happy_with` şêweya giştî ya heman rêvîyê ye: ji ber çareserker, navê dîmenê û portê, wêrek `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` jî qebûl dike, kiryar diyar dike ka çawa girêdan tênê avakirin, serketî û nawîşa wî bi hev re tênê vegerandin. `connect_happy` tenê `dial` a navxweyî ye ku bi `NetCore` rêya TCP vedike û wê digire.

Saeta `Resolver<D, C = SystemClock>` tênê guhertin. `Resolver::new` saeta sîstemê û depoya bi serê xwe bikar tîne; `Resolver::with_cache` `Rc<DnsCache<C>>` ya bi saeta xweser qebûl dike, ji bo ceribandin an parvekirina encamên hevinî; `core`, `cfg` û `cache` bi rêzê navenda torê, rêkxistina û depoya tênê birîndarkirin.

## APIya kodkirin û dekodkirinê

`QType` nîşan dide `A`, `AAAA` an `TXT`. `encode_query` li ser rêze-çaryeka 1232 byte a xwestokê pirsê recursive bi EDNS0 OPT dinivîse û dirêjahiyê vedigerîne; `decode_reply` hejmara kar, bita bersivê û nîşandeja pêçandî kontrol dike, nîşana qutbûyî, TTL ya herî kêm û tomarkirina adresê derdixîne. `decode_txt_li` tomarkirina TXT a heman datagramê çareser dike.

## APIya veavakirinê

`DnsCfg` lîsteya serverên navgiran, tabloya hostan, timeouta yekserîn û hejmara giringên dubarekirinê diparêze. Timeouta bingehîn 2 çirkeyî ye, dubarekirin du caran tê kirin. `with_host_map` her nirxê ku dikare bibe `AddrList` qebûl dike; encama `HashMap<String, Vec<IpAddr>>` û ya `parse_host_file` her du rasterast tên danîn.

`parse_resolv_conf` û `parse_host_file` fonksiyonên şîrovekirina nivîsa paqij in û ser pergala pelan naçin. `load_system_cfg` pelên platformê dixwîne û veavakirinê dagire; dema ku pel tunebin, servera loopback û tabloya host a vala têne parastin。

## APIya cacheyê

`DnsCache<C = SystemClock>` bi `QueryKey` wek kîlîsk lişta addressan hildigire. `new` saeta sîstemê bikar tîne, `with_clock` saeta xweser qebûl dike; her du gava di nav koka bingehîn de bin, `enable_reclaim` dipirsin da ku xêzka bexşandina 1 Hz qeydkirin. Xêzka bi `hio_exec::WeakReclaim` referansa zêf dihewîne, jiyanê depoyê nayê dirêj kirin, di `Drop` de tênê betal kirin. `insert` bi TTL ya saniyeyî dinivîse, `get` dixwîne û rêza LRU nûjen dike, `evict_expired` bandorên derbasbûyî bi zû paqij dike; `now_ns`, `len` û `is_empty` ji bo çavdêriyê tên bikaranîn.

## APIya pêşbaziyê

`interleave_addr_li` bi awayekî IPv6, IPv4 yek bi yek lîsteya navnîşanên hedef çêdike。

`race_resolve` du malbata adresan paralel analîz dike. Gava `A` pêş dikeve, `AAAA` 50 milîsaniye wextê bigihîştinê distîne; gava `AAAA` pêş dikeve, `A` ji ber xwe didome û lîsteya vegerandina IPv4 tê parastin. Piştî vekirina taybetmendiya `tcp`, `race_resolve_auto` jî tê pêşkêşkirin, ku dema UDP qut bibû bi xweber vegerîne pirsên TCP.

`race_connect` hewilên girêdanê bi navbera dayî yek bi yek dest pê dike û piştî vegere encama yekem a serketî, peywirên mayî betal dike。

`connect_happy_with` dema taybetmendiya `tcp` vekirî be bi kar e, çareserkirin, têkelkirina nawîşan û pêşbexşandina girêdanê di yek bixweber de tênê hevbirîn; kiryar `dial` pêşkêş dike, girêdana serketî û nawîşa aliyê din vedigere. `connect_happy` wergira TCP ya navxweyî ya wê ye, rasterast `D::Sock` vedigere.

## Hûrtayên Nirxandina Karûdengiyê

${ ./bench/detail.md }
