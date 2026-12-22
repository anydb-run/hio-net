# hio_dns

hio-ren DNS ebazte-geruza da. Mononucleo asinkro exekutzaileran domeinu-izen konprometak burutzen ditu, `getaddrinfo` bezalako sinkroniko blokeante deitek ez dute lortzen hilo-pilara. Socketak [hio_net](https://docs.rs/hio_net) datoz, eta bidali-jaso driver kontratua [hio_trait](https://docs.rs/hio_trait) datoz.

Kontsulta-mesuak stack-eko atzizki finkoan idazten dira, eta erantzuna mesu berean aztertzen da; azterketa-emaitzak TTLren arabera nukleo barruan kaxean gordetzen dira, eta izen bereko kontsulta paraleloek sare-mezu bakarra bidaltzen dute. Bi-stack domeinuak RFC 8305 arren arabera `A` eta `AAAA` paraleloki aztertzen dira, eta gero, txertakailu helbide-zerrendarekin lasterketan konektatzen da.

Isilean, UDP bakarrik erabiltzen da. `tcp` ezaugarria gaituta, `resolve_auto`, `connect_happy` eta `connect_happy_with` gehitzen dira; moztutako erantzunak automatikoki TCP kontsultetara aldatzen dira.

## Errendimendu-ebaluazioa

${ ./bench.md }

## Ezaugarri nagusiak

- Heapik gabeko kodeketa: `encode_query`-k galderak 1232 byteko pile-errenkadara idazten du, EDNS0 OPT erregistroarekin 1232 byteko UDP karga adieraziz; `decode_reply`-k in-situ irakurten du erantzuna eta OPT saltzatzen du. Presaturiko pointerek atzerako salta zorrotzak soilik baimentzen dituzte; salta kopurua, helburu-muga eta izen-luzera guztiek muga duten, eta ziklo pointer zikinak `PointerLoop` edo `MalformedPkt` jasoko du.
- TTL kaxe trinkoa: goi-muga finkoko LRU bikoitz-katekoa, slotak kate librean berretzen dira, eta kaxea mugan iristean ez da handitzen. Erregistro bakoitzak azken-data absolutua erregistratzen du, eta 1 Hz berreskuramendu hook-ek kadututa dauden erregistroak garbikitzen ditu.
- Bidean dauden kontsulten batzea: `(domeinua, mota)` bereko kontsulta paraleloek `Notify` bat partekatzen dute; lehen deitzaileak soilik sarbidea du sarea, eta gainerako deitzaileek, piztuta, emaitza bera irakurten dute. Lidera bertan behera utzita bada, ordu-muga emaitza ere argitaratzen da, eta gertukoek ez dute betiko geldirik egongo.
- Bikoiztu-stack lasterketa: `AAAA` eta `A` batera konprometen dira. `A` lehen arrakatzean `AAAA`-ri 50 milisegundeko jarraipen-denbora ematen zaio; `AAAA` lehen arrakatzean `A`-k jarraitzen du, IPv6 saio guztiak huts egin ondoren soilik IPv4 zerrenda behera-eramauna gisa erabil daitekeelako. Lehen familia huts egiten edo hutsa dagoenean bestea bere konpromete muga-derba arte espero du, ez da lehen familia hutsakengatik azken orduan utziko. Konexioa eraikitzean IPv6 eta IPv4 txandaka ordenatzen dira, 250 milisegundeko tartea hasi; in-flight saio bakarra huts egitean hurrengo helbidea berehala hasten da, eta lehen arrakastatsu konexioak huts egindako zereginak guztiak bertan behera uzten ditu eta haien socketak berreskuratzen ditu.
- UDP eta TCP bide bi: erantzun arraroak UDP bidea erabiltzen du, izen-server socketak eta jasotako bufferak serveraren arabera erabiltzen dira; `tcp` ezaugarria gaituta eta driverak `TcpDriver` inplementatzean, trunkazio flaga duten erantzunak automatikoki 2 byteko luze-aurradua duten TCP konprometuetara aldatzen dira.
- Sistemaren konfigura: `load_system_cfg` Unix-en `/etc/resolv.conf` eta `/etc/hosts` irakurten ditu; Windows-en `%SystemRoot%\System32\drivers\etc\hosts` irakurten du, eta beti `localhost`-en loopback helbidea gehitzen du. Fitxategiak falta bada `127.0.0.1:53` eta huts ostalgailu-taula erabiltzen ditu, sandbox eta Miri inguruetan jokabera berdina mantentzen du.

## Fitxategi-negarra

- `src/codec.rs`:`QType`, `encode_query`, `decode_reply`, `DnsReply` eta pointer ukituen babesa.
- `src/conf.rs`:`DnsCfg`, `parse_resolv_conf`, `parse_host_file` eta `load_system_cfg`.
- `src/cache.rs`:`DnsCache`, `QueryKey`, LRU slot-taula eta bidean dauden kontsulten batzea.
- `src/resolver/`: `Resolver`, ostalgailu-taula, cachea, UDP konprometak eta TCP behera-eramauna erantzun; `mod.rs` partekatutako egoera eta konpromete-irabaspuntu bakarra, `future.rs` prest edo itxaron-egoeran den itzulera-motak, `udp.rs` eta `tcp.rs` bi transporte-bideak banaka.
- `src/eyeball.rs`:helbideen txertaketa, bi-stack ireser lasterketa eta konektu lasterketa.
- `examples/dns_resolve.rs`:iresera, helbideen txertaketa eta lasterketa erakustaldi osoa.

## Erabilera eta interfazea

Hurrengo adibide exekutzain osoa `examples/dns_resolve.rs`-i dagokio:

```rust
//! Bikoiztu-stack domeinu-izena ebazten du eta lortutako helbideen lasterketa abiarazten du.
//!
//! Programa determinista memoria-backend baten gainean exekutatzen da: zeregin batek izen-servera antzen du, eta ebaztaileak simulazio-
//! sare bidez datagrama erreak bidali-jaso egiten ditu, exekutzaileak simulazio-orloja aurreratzen du. Beraz, inprimatutako helbideen ordena edozein
//! plataforman berbera da.
//!
//! `--features tcp` gaitzean, adibidea [`hio_dns::connect_happy`] bidez ebazten
//! eta konexioa eraikitzen ere bada: lehen TCP bidez UDP erantzun trunkatuak berriztatzen ditu, eta gero konexio lasterketa bera aplikatzen du.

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

/// Adibide konexioaren portua.
const PORT: u16 = 8080;
/// Adibide-zerbitzariak itzultzen duen erantzun bakoitzaren TTL-a.
const TTL: u32 = 60;

/// Socket fluxu gatzik gabeko bat irekitzen eta kontrolatzen du.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Datagrama socketa loopback portu aldi baterakoan lotzen du.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Erantzun flaga hitza eraikitzen du, aukeran trunkazio-flaga ezarriz.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query`-ren galdera bereraman, loopback helbide-erantzun batekin.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Konpromete amaieran EDNS0 OPT ez da erantzunean bereraman.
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

/// `A`-ri `127.0.0.1` erantzuten dio, `AAAA`-ri `::1` erantzuten dio, zikloak baztertzen den arte.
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

## Ireser interfazea

`Resolver::resolve` ostalgailu-taula, TTL cachea, in-flight konbinazioa, UDP konpromete ordenan balioak eskuratzen ditu, eta konpromete motako helbide zerrenda `AddrList` itzultzen du (`SmallVec<[IpAddr; 4]>`, arraroa den batetik laura helbideek ez dute heap erabiltzen). Domeinu-izenak txiki-letretara biratzen dira eta azken puntu kendu; IP literalak bere buru itzultzen dute.

`Resolver::resolve_one` ostalgailu-taula beraren sinkroniko helbide-ziurketu bakarra da: izena normalizatuta dagoenean eta sarrera bakarrik konpromete motako helbide bakarra mapatzen duenean `IpAddr` zuzenean itzultzen du, future ez da eraikitzen, helbide bakarra jakin badagun deitailerentzat egokia; gainerako kasuetan `None` itzultzen du, eta `resolve`-k cachea eta sarearekin jarraitzen du.

`ResolveFuture` itzultzen du: helbide-bakarreko ostalgailu-taula akatsak izen normalizazioa saltzatzen du, helbide bakarra gordetzen du eta lehenengo poltzadan eraikiz itzultzen du, taula-konprometea eta eraikera hau deitaileran inline dira; cachea edo ostalgailu-taula bestelako akatsak lehenengo poltzadan emaitza zuzenean ematen du; konpromete erreailean soilik boxea eta transporterako kostua ordaintzen du, eta sare-egoera makina trait objektu gisa boxatzen da, etorkizun motak ez du bere tipo-espezifiko parametroa garraiatzen.

`Resolver::resolve_auto` `tcp` ezaugarria gaituta erabilgarri dago. Lehen bide berdean UDP bidea erabiltzen du, trunkazio flaga jasotzean automatikoki TCP konprometera aldatzen du, eta emaitza osoa cache berean idazten du; nukleoak datagrama luzeak bere bufferera tronkatzen dituenean trunkazio flaga gabe baina ezin irakurritako erantzunak, berehalako TCP bideratzen dira.

`connect_happy`-k berdin `Resolver::resolve_auto` bidez bi-stack helbideak aztertzen ditu; beraz, trunkeatutako UDP erantzunek lehen TCP bidea osatzen dute, eta gero konektu lasterketan sartzen dira.

`connect_happy_with` prozesu berearen forma orokorra da: analizatzailea, domeinua eta portuak gainera, `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` ere onartzen du; deitzaileak konexioa nola ezarri erabakitzen du, eta irabazlea bere helbidearekin batera itzultzen da. `connect_happy` ez da besterik `NetCore` bidez TCP fluxua irekitzen eta harrapatzen duen `dial` barrukoa.

`Resolver<D, C = SystemClock>`-ren erloja ordezka daiteke. `Resolver::new` sistemaren erloia eta lehenetsita dagoen cachea erabiltzen ditu; `Resolver::with_cache` erloia pertsonalizatuta duen `Rc<DnsCache<C>>` onartzen du, probak egiteko edo emaitza existenteak partekatzeko errazago; `core`, `cfg` eta `cache` hurrenez hurren sarearen nuklea, konfigurazioa eta cachea mailegatzen dituzte.

## Kodeketa-deskodeketa interfazea

`QType` `A`, `AAAA` edo `TXT` adierazten du. `encode_query` deitaileriaren 1232 byteko errenkadara EDNS0 OPT errepikari konpromete bat idazten du eta luze itzultzen du; `decode_reply` transakzio-zenbakia, erantzun bita eta presaturiko pointerak egiaztatzen ditu, trunkazio-flaga, min TTL eta helbide erregistroak ateratzen ditu. `decode_txt_li` mezua bera TXT erregistroak analizatzen ditu.

## Konfigurazio interfazea

`DnsCfg` izen-zerbitzarien zerrenda, ostalerren taula, saio bakoitzeko mailegoa eta errepikapen-inguru kopurua gordetzen ditu. Mailego lehenetsia 2 segundukoa da, bi errepikapen-inguru. `with_host_map` `AddrList`-era bihur dezakeen edozein balio onartzen du; `HashMap<String, Vec<IpAddr>>` eta `parse_host_file`-ren emaitzak zuzenean igarotu daitezke.

`parse_resolv_conf` eta `parse_host_file` testu zurrun azterketa funtzioak dira, ez dute fitxategi-sistema kutsatzen. `load_system_cfg`-k plataforma-fitxategiak irakurtzen ditu eta konfigurazioan betetzen; fitxategiak ez badiraude, buikle zerbitzaria eta ostalari-taula hutsa gordetzen dira.

## Kaxe interfazea

`DnsCache<C = SystemClock>`-k `QueryKey` giltza gisa helbide-zerrendak gordetzen ditu. `new` sistemaren erloia erabiltzen du, eta `with_clock` erloia pertsonalizatuta onartzen du; biak nukleoaren testuinguruan sartzean `enable_reclaim` deitzen dute 1 Hz berreskuratze hook-a izendatzeko. Hook-ak `hio_exec::WeakReclaim` bidez erreferentzia ahula dauka, cachearen bizitza ez du luzatzen, eta `Drop`-ean kendu egiten da. `insert` segundoko TTL erabiltzen du idazteko, `get` irakurten du eta LRU ordena freskatzen du, `evict_expired` berehala garbitzen du kadututako sarrerak; `now_ns`, `len` eta `is_empty` behar erabiltzen dira.

## Lasterketa interfazea

`interleave_addr_li`-k IPv6, IPv4 txertailuz helbide-zerrenda sortzen du.

`race_resolve` bi helbide-milen ebazketa paraleloan egiten du. `A` lehenengo iristen denean, `AAAA`-k 50 milisegundoko atzetik-joen denbora lortzen du; `AAAA` lehenengo iristen denean, `A` jarraian dago, IPv4 ordezko zerrenda gordetuta. `tcp` ezaugarria gaituta, `race_resolve_auto` ere eskaintzen da, UDP trinkatzean TCP kontsultaetara automatikoki itzultzeko.

`race_connect`-k emandako tartean, bat-bat konektu saioak abiarazten ditu; lehen emaitza arrakastatsua itzultzean, gainerako lanak bertan behera uzten ditu.

`connect_happy_with` `tcp` ezaugarria gaituta erabilgarri dago: analisia, helbideen artean txandakatzea eta konexioaren lehia deitu bakarrean batzen ditu; deitzaileak `dial` ematen du, eta irabazten duen konexioa eta kontrako helbidea itzultzen ditu. `connect_happy` bere TCP bertsio barrukoa da, zuzenean `D::Sock` itzultzen duena.

## Errendimendu-ebaluazioaren xehetasunak

${ ./bench/detail.md }
