# hio_dns

hio ની DNS પારિસકારક સ્તર. તે ઇક-કોર એસિન્ક્રનસ રનટાઇમમાં ડોમેઇન નામ ક્વેરી પૂર્ણ કરે છે, અને `getaddrinfo` જેવી સિન્ક્રનસ બ્લોકિંગ કૉલને હવે થ્રેડ પૂલમાં મૂકતી નથી. સોકેટ [hio_net](https://docs.rs/hio_net) પરથી છે, પ્રસારણ-પ્રાપ્તિ ડ્રાઇવર કરાર [hio_trait](https://docs.rs/hio_trait) પરથી છે.

ઝૂરી પેકેટ્સને ફિક્સ્ડ સ્ટેક બફરમાં લખવામાં આવે છે, અને રિસ્પોન્સ તે જ મૂળ પેકેટ પર પાર્સ થાય છે; પાર્સિંગ નિપજનું TTL મુજબ કોરમાં કેશ કરવામાં આવે છે, અને સમાન નામની સામાંતર ઝૂરીઓ માટે ફક્ત એક નેટવર્ક પેકેટ મોકલાય છે. ડ્યુઅલ-સ્ટેક ડોમેનનમ માટે RFC 8305 પ્રમાણે `A` અને `AAAA` નું સામાંતર પિઠાકરણ કરવામાં આવે છે, ત્યારે રેસિંગ કનેક્શન માટે ક્રોસ-એલ્ટર્નેટિંગ એડ્રેસ લિસ્ટ વાપરવામાં આવે છે.

મૂળભૂત રીતે માત્ર UDP વાપરવામાં આવે છે. `tcp` ફીચર ચાલુ કર્યા પછી `resolve_auto`, `connect_happy` અને `connect_happy_with` ઉમેરાય છે, કટ કરેલા પ્રતિભાવો આપોઆપ TCP ક્વેરીમાં રૂપાંતરિત થાય છે.

## કાર્યક્ષમતા મૂલ્યાંકન

${ ./bench.md }

## મુખ્ય ટેવ

- હિપ-મુક્ત સંકોઢન-વિસંકોઢન: `encode_query` પ્રશ્નને 1232 બાઇટના સ્ટેક એરેમાં લખે છે અને EDNS0 OPT રેકોર્ડ સાથે 1232 બાઇટના UDP પેલોડની જાહેરાત કરે છે; `decode_reply` સ્થાનિક રીતે પ્રતિભાવ વંચે છે અને OPTને પસાર કરે છે. કમ્પ્રેસ્ડ પોઇન્ટર માત્ર કડક રીતે પાછળની કુદકા મંજૂર કરે છે; કુદકાની સંખ્યા, લક્ષ્ય સીમા અને નામની લંબાઇ — બધીની મર્યાદા છે, અને મલકેર લૂપિંગ પોઇન્ટર માટે `PointerLoop` અથવા `MalformedPkt` મળે.
- કંપેક્ટ TTL કેશ: ફિક્સ્ડ મહત્તમ સાથેનું ડ્યુઅલ-લિન્ક્ડ LRU, સ્લોટ ફ્રી લિસ્ટમાંથી પુનઃવરતીય છે, કેશ સીમા પર પહોંચ્યા પછી વધતું નથી. દરેક એન્ટ્રી નિરપેક્ષ એક્સપાયરલ સમય રેકોર્ડ કરે છે, 1 Hz રિકવરી હૂક એક્સપાઇર્ડ એન્ટ્રીઓ સાફ કરે છે.
- ઇન-ફ્લાઇટ ઝૂરી સંયોજન: સમાન `(ડોમેન, પ્રકાર)` ની સામાંતર ઝૂરીઓ એક `Notify` શેર કરે છે, ફક્ત પ્રથમ કૉલર નેટવર્ક ઍક્સેસ કરે છે, અન્ય કૉલર વેક-અપ પછી તે જ નિપજ વાંચે છે. લીડર રદ થાય ત્યારે પણ ટાઈમઆઉટ નિપજ પ્રકાશિત થાય છે, મોડી આવનારા કૉલર કાયમ માટે pending થતાં નથી.
- ડુયલ-સ્ટેક રેસ: `AAAA` અને `A` એકસાથે ક્વેરી થાય છે. `A` પહેલા સફળ થાય ત્યારે `AAAA` ને 50 મિલિસેકન્ડનો ચેઝ ટાઇમ મળે છે; `AAAA` પહેલા સફળ થાય ત્યારે `A` ક્વેરી ચાલુ રાખે છે, કારણ કે તમામ IPv6 પ્રયાસો નિષ્ફળ પડ્યા પછી ફક્ત IPv4 યાદી જ પાછી લાવી શકાય. એક કુળ નિષ્ફળ અથવા ખાલી હોય ત્યારે બીજું કુળ પોતાની ક્વેરી ટાઇમઆઉટ સુધી રાહ જુએ છે — એકમાત્ર કુળના નિષ્ફળ પર આગળ વધી નથી. કનેક્શન બનાવતી વખતે IPv6, IPv4 પરિવર્તી ક્રમમાં ગોઠવે છે, 250 મિલિસેકન્ડના અંતરાળે પ્રયાસો શરૂ કરે છે; એકમાત્ર ચાલુ પ્રયાસ નિષ્ફળ થાય ત્યારે તરત આગલા ઇન્ટરનેટ પ્રાસમાં શરૂ કરે છે, અને પહેલું સફળ કનેક્શન બધા નિષ્ફળ કાર્યો રદ કરે છે અને તેમના સોકેટ મુક્ત કરે છે.
- UDP અને TCP બે માર્ગ: સામાન્ય પ્રતિભાવ UDP થી જાય છે, નેમ સર્વર સોકેટ અને પ્રાપ્તિ બફર સર્વર પ્રમાણે પુનઃવપરાય છે; `tcp` ફીચર ચાલુ હોય અને ડ્રાઇવરે `TcpDriver` અપનાવ્યું હોય ત્યારે, કપાલ નિશાન વાળેલા પ્રતિભાવ આપોઆપ બે-બાઇટ લંબાઇ પ્રતિમુખી ધરાવતા TCP ક્વેરીમાં બદલાય.
- સિસ્ટમ સેટિંગ: `load_system_cfg` યુનિક્સમાં `/etc/resolv.conf` અને `/etc/hosts` વંચે છે; વિન્ડોઝમાં `%SystemRoot%\System32\drivers\etc\hosts` વંચે છે, અને હંમેશા `localhost` નું લૂપબેક ઇન્ટરનેટ ઉમેરે છે. ફાઇલ ન હોય ત્યારે `127.0.0.1:53` અને ખાલી હોસ્ટ ટેબલ પર પાછું ફેરે છે, સેન્ડબોક્સ અને Miri પર્યાવરણમાં વર્તન સમાન રહે છે.

## ફાઇલ મેળવણી

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` અને કમ્પ્રેશન પોઇન્ટર સુરક્ષા.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` અને `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU સ્લોટ ટેબલ અને ઇન-ફ્લાઇટ ઝૂરી સંયોજન.
- `src/resolver/`: `Resolver`, હોસ્ટ ટેબલ, કેશ, UDP ક્વેરી અને TCP પાછું ફેરવો માટે જવાબદાર; `mod.rs` સેંદ્રી સ્થિતિ અને એકમાત્ર ક્વેરી દરવાજો, `future.rs` તૃયે અથવા અધૂરા પરત થવાનો પ્રકાર, `udp.rs` અને `tcp.rs` અલગ અલગ બે ટ્રાન્સપોર્ટ માર્ગ.
- `src/eyeball.rs`: એડ્રેસ ક્રોસ-એલ્ટર્નેશન, ડ્યુઅલ-સ્ટેક રિઝોલ્યુશન રેસિંગ અને કનેક્શન રેસિંગ.
- `examples/dns_resolve.rs`: પૂર્ણ ડેમો – રિઝોલ્યુશન, એડ્રેસ ક્રોસ-એલ્ટર્નિંગ અને રેસિંગ.

## વપરાશ અને ઇન્ટરફેસ

નીચેનું પૂર્ણ ચાલતું ઉદાહરણ `examples/dns_resolve.rs` સાથે સુસંગત છે:

```rust
//! એક ડુયલ-સ્ટેક ડોમેઇન નામ પારિસીત કરો અને મળેલા ઇન્ટરનેટ પર રેસ શરૂ કરો.
//!
//! કાર્યક્રમ નિર્ધારિત મેમરી બેકએન્ડ પર ચાલે છે: એક ટાસ્ક નેમ સર્વર ભૂમિકા ભજવે છે, પારિસકારક સિમ્યુલેટેડ
//! નેટવર્કથી વાસ્તવિક ડેટાગ્રામ વહેદાય, એક્ઝિક્યુટર સિમ્યુલેટેડ ક્લોક આગળ ધેલે. તેથી છપાયેલ ઇન્ટરનેટ ક્રમ કોઈ પણ
//! પ્લેટફોર્મ પર સમાન રહે છે.
//!
//! `--features tcp` ચાલુ કરીને, ઉદાહરણ [`hio_dns::connect_happy`] દ્વારા પણ પારિસીત
//! અને કનેક્શન બનાવે છે: તે પહેલા TCP થી કપાલ થયેલું UDP જવાબને ફરી પ્રયાસ કરે છે, પછી એવું જ કનેક્શન રેસ લાગુ કરે છે.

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

/// ઉદાહરણ કનેક્શનનું પોર્ટ.
const PORT: u16 = 8080;
/// ઉદાહરણ સર્વર દરેક જવાબમાં પાછું આપેલું TTL.
const TTL: u32 = 60;

/// બંધાયેલ ન હોય એવા સ્ટ્રીમિંગ સોકેટ ખોલો અને તેની જવાબદારી લો.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// લૂપબેક ટેમ્પ પોર્ટ પર ડેટાગ્રામ સોકેટ બંધ કરો.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// જવાબ ફ્લેગ વર્ડ બનાવો, વૈકલ્પિક રીતે કપાલ નિશાન સેટ કરો.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` નો પ્રશ્ન પાછો મોકલો, અને એક લૂપબેક ઇન્ટરનેટ જવાબ સાથે.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // ક્વેરી અંતની EDNS0 OPT જવાબમાં પાછું મોકલાતું નથી.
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

/// `A` માટે `127.0.0.1` જવાબ, `AAAA` માટે `::1` જવાબ, જ્યાંસુકે લૂપ નિકળાય ત્યાંસુકે.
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

## રિઝોલ્યુશન ઇન્ટરફેસ

`Resolver::resolve` હોસ્ટ ટેબલ, TTL કેશ, ચાલુ મર્જ, UDP ક્વેરીની ક્રમમાં કિંમત લે છે અને ક્વેરી પ્રકારની ઇન્ટરનેટ યાદી `AddrList` (`SmallVec<[IpAddr; 4]>`, સામાન્ય એક-ચાર ઇન્ટરનેટ હિપ વપરાતી નથી) પરત કરે છે. ડોમેઇન નામ નીચ્ચલિપીમાં ફેરવવામાં આવે છે અને અંતિમ ડોટ દૂર કરવામાં આવે છે; IP લિટરલ પોતે જ પરત થાય છે.

`Resolver::resolve_one` એ જ હોસ્ટ ટેબલનું સિન્ક્રનસ એક-ઇન્ટરનેટ પ્રોબ છે: નામ પ્રમાણિત થયેલું હોય, અને ટેબલ એન્ટ્રી માત્ર એક ક્વેરી કુળ ઇન્ટરનેટ મેપ કરતું હોય, ત્યારે સીધું `IpAddr` પરત કરે છે, ફ્યુચર બનાવતું નથી — મનમાં ચૂકીને એક જ ઇન્ટરનેટ જોઈએ એવા કૉલર માટે યોગ્ય; બાકીની સ્થિતિમાં `None` પરત કરે છે, અને `resolve` કેશ અને નેટવર્ક ક્વેરી ચાલુ રાખે છે.

તે `ResolveFuture` પરત કરે છે: એક-ઇન્ટરનેટ હોસ્ટ ટેબલ મેચ પર નામ પ્રમાણીકરણ છૂટાય છે, ફક્ત એક ઇન્ટરનેટ સાચવે છે અને પ્રથમ પોલિંગ પર એસેમ્બલ કરીને પરત કરે છે, ટેબલ શોધ અને આ એસેમ્બલી બંને કૉલરમાં ઇનલાઇન થાય છે; કેશ અથવા બાકીના હોસ્ટ ટેબલ મેચ પણ પ્રથમ પોલિંગ પર સીધું પરિણામ આપે છે; ફક્ત વાસ્તવિક ક્વેરી શરૂ થાય ત્યારે બોક્સિંગ અને ટ્રાન્સપોર્ટ ખર્ચ થાય છે, અને નેટવર્ક સ્ટેટ મશીન ટ્રેઇટ ઓબ્જેક્ટમાં બોક્સેડ થાય છે, ભવિષ્ય પ્રકાર તેનું કન્ક્રિટ પ્રકાર પ્રમાણ સાથે અનુસરતું નથી.

`Resolver::resolve_auto` `tcp` ફીચર ચાલુ હોય ત્યારે ઉપલબ્ધ છે. તે પહેલા એવો જ UDP માર્ગ લે છે, કપાલ નિશાન મળ્યા પછી આપોઆપ TCP ક્વેરીમાં બદલાય છે, અને સંપૂર્ણ પરિણામ એ જ કેશમાં લખે છે; કર્નલ અત્યંત લંબ ડેટાગ્રામને પોતાના બફર પર કાપે, અને કપાલ નિશાન વગર પણ પારિસીત કરી ન શકાય એવો પ્રતિભાવ, એવો પણ TCP પર મુકાય છે.

`connect_happy` પણ `Resolver::resolve_auto` દ્વારા ડ્યુઅલ-સ્ટેક એડ્રેસ રિઝોલ્વ કરે છે, તેથી ટ્રન્કેટેડ UDP રિસ્પોન્સ પહેલાં TCP દ્વારા પૂર્ણ થાય છે, ત્યારે કનેક્શન રેસિંગમાં પ્રવેશે છે.

`connect_happy_with` એ એ જ પ્રક્રિયાનું સામાન્ય સ્વરૂપ છે: રિઝોલ્વર, ડોમેન અને પોર્ટ ઉપરાંત, તે `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` પણ ઘેટે છે, જેથી કૉલર પાસે કોનેશન કેવી રીતે બનાવવી તે નક્કી કરવાની સ્વાતંત્ર્ય રહે છે; જીતનાર તેની ઍડ્રેસ સાથે પરત થાય છે. `connect_happy` એ માત્ર `NetCore` વાપરી TCP સ્ટ્રીમ ખોલીને ઝંખી લેતું બિલ્ટ-ઇન `dial` છે.

`Resolver<D, C = SystemClock>` નું ક્લોક બદલવામાં આવી શકે છે. `Resolver::new` સિસ્ટમ ક્લોક અને ડીફૉલ્ટ કૅશ વાપરે છે; `Resolver::with_cache` કસ્ટમ ક્લોકવાળું `Rc<DnsCache<C>>` ઘેટે છે, જે ટેસ્ટિંગ અથવા મોજૂદ પરિણામો સાંઝ કરવાની દૃષ્ટિએ સુવિધાજનક છે; `core`, `cfg` અને `cache` અલગ-અલગ નેટવર્ક કોર, કન્ફિગરેશન અને કૅશનું બોરો કરે છે.

## કોડિંગ-ડીકોડિંગ ઇન્ટરફેસ

`QType` `A`, `AAAA` અથવા `TXT` દર્શાવે છે. `encode_query` કૉલરના 1232 બાઇટના એરેમાં EDNS0 OPT સાથે એક રિકર્સિવ ક્વેરી લખે છે અને લંબાઇ પરત કરે છે; `decode_reply` ટ્રાન્ઝેક્શન નંબર, રિસ્પોન્સ બિટ અને કમ્પ્રેસ્ડ પોઇન્ટર ચકાસે છે, કપાલ નિશાન, ન્યૂનતમ TTL અને ઇન્ટરનેટ રેકોર્ડ કાઢે છે. `decode_txt_li` એ જ સંદેશના TXT રેકોર્ડ પારિસીત કરે છે.

## કન્ફિગરેશન ઇન્ટરફેસ

`DnsCfg` નેમ સર્વર યાદી, હોસ્ટ ટેબલ, એકમ સમયમર્યાદા અને પુનઃપ્રયાસ રાઉન્ડ સાચવે છે. ડિફોલ્ટ સમયમર્યાદા 2 સેકન્ડ, પુનઃપ્રયાસ બે રાઉન્ડ. `with_host_map` એવું કોઈ પણ મૂલ્ય સ્વીકારે છે જે `AddrList` માં રૂપાંતરિત કરી શકાય, `HashMap<String, Vec<IpAddr>>` અને `parse_host_file` ના પરિણામો સીધા જ પ્રવેશિત કરી શકાય છે.

`parse_resolv_conf` અને `parse_host_file` શુદ્ધ ટેક્સ્ટ પાર્સિંગ ફંક્શન છે, ફાઈલસિસ્ટમને ઍક્સેસ કરતા નથી. `load_system_cfg` પ્લેટફોર્મ ફાઈલ વાંચે છે અને કન્ફિગરેશન ભરે છે; ફાઈલ ગેબાં હોય ત્યારે લૂપબેક સર્વર અને ખાલી હોસ્ટ ટેબલ જળવાય છે.

## કેશ ઇન્ટરફેસ

`DnsCache<C = SystemClock>` `QueryKey` ને કી તરીકે વાપરી ઍડ્રેસની સૂચિ સાચવે છે. `new` સિસ્ટમ ક્લોક વાપરે છે, `with_clock` કસ્ટમ ક્લોક ઘેટે છે; બંને કોર કંટેક્સ્ટમાં પહેલેથી હોય ત્યારે `enable_reclaim` કૉલ કરી 1 Hz રિક્લેમ હૂક નોંધાવે છે. હૂક `hio_exec::WeakReclaim` દ્વારા ડ્રૉપ રિફરન્સ ધરાવે છે, કૅશની આયુષ્ય વધારતું નથી, `Drop` વખતે નોંધ હટાવી લેવાય છે. `insert` સેકન્ડ-સ્તરના TTL પ્રમાણે લખે છે, `get` વાંચીને LRU ક્રમ ફરીથી તાજા કરે છે, `evict_expired` એકમીની જાહેર થયેલી એન્ટ્રીઓ સાફ કરે છે; `now_ns`, `len` અને `is_empty` નિરીક્ષણ માટે વપરાય છે.

## રેસિંગ ઇન્ટરફેસ

`interleave_addr_li` IPv6, IPv4 ક્રોસ-એલ્ટર્નેટિંગ ક્રમે ટાર્ગેટ એડ્રેસ લિસ્ટ ઉત્પન્ન કરે છે.

`race_resolve` બે પેઠીના ટૂિતરોને સમકાલિક રૂપે અનુભાવે. `A` પહેલા આવી ત્યારે `AAAA` ને 50 મિલિસેકન્ડનો પકડી લેવાનો સમય મળે; `AAAA` પહેલા આવી ત્યારે `A` ચાલુ રહે છે, IPv4 ફોલબેક યાદી જાળવી રાખે છે. `tcp` ફિચર સક્રિય કર્યા પછી `race_resolve_auto` પણ ઉપલબ્ધ છે, જે UDP કપાય ત્યારે સ્વચાલિત રૂપે TCP પ્રશ્ન તરફ ફોલબેક કરે છે.

`race_connect` આપેલ અંતર પ્રમાણે ક્રમશઃ કનેક્શન પ્રયાસ શરૂ કરે છે, પ્રથમ સફળ નિપજ પરત થઈ ત્યારે બાકીનાં ટાસ્ક રદ કરે છે.

`connect_happy_with` `tcp` ફીચર ચાલુ હોય ત્યારે ઉપલબ્ધ છે; રિઝોલ્યુશન, ઍડ્રેસ ઇન્ટરલિવિંગ અને કોનેશન રેસિંગ એક જ કૉલમાં સંયુક્ટ કરે છે, કૉલર `dial` પૂરી પાડે છે, જીતનાર કોનેશન અને પીર ઍડ્રેસ પરત કરે છે. `connect_happy` એ તેનું બિલ્ટ-ઇન TCP સ્વરૂપ છે, સીધું `D::Sock` પરત કરે છે.

## કાર્યક્ષમતા મૂલ્યાંકન વિગતો

${ ./bench/detail.md }
