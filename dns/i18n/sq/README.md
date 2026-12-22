# hio_dns

Shtresa e zgjidhjes së DNS-it për hio. E kryen kërkesat e emrave në një runtime asinkron monokern, pa e hedhur më thirrjen sinkrone bllokuese `getaddrinfo` në një puset shqipësh. Socketet vijnë nga [hio_net](https://docs.rs/hio_net), ndërsa kontrakti i drivereve për dërgim-pranim vjen nga [hio_trait](https://docs.rs/hio_trait).

Paketet e kërkesave shkruhen në një bufer fikse mbi shtrydheshëm, ndërsa përgjigjet interpretohet mbi paketën origjinale; rezultati i zgjidhjes ruhet me TTL brenda bërthorës, dhe kërkesat e njëkohshme me të njëjtin emër kryhen me vetëm një paketë në rrugë. Domenet me dy-stak zgjidhen në paralel sipas RFC 8305 për `A` dhe `AAAA`, pastaj ndërthurin listën e adresave për garën e lidhjes.

Në mënyrë të parazgjedhur përdoret vetëm UDP. Pas aktivizimit të veçorisë `tcp`, shtohen `resolve_auto`, `connect_happy` dhe `connect_happy_with`; përgjigjet e tranguara ndryshohen automatikisht në pyetje TCP.

## Vlerësimi i performancës

${ ./bench.md }

## Veçori kryesore

- Përpilim pa shtesë: `encode_query` shkruan pyetjen në një array 1232 bajte në stak, i cili përfshin një regjistër EDNS0 OPT që deklaron ngarkesë UDP prej 1232 bajte; `decode_reply` lexon përgjigjen në vend dhe e kalon OPT-in. Treguesit e ngjeshur lejojnë vetëm kërce strict pas, me kufime për numrin e kërcimeve, kufijtë e destinacionit dhe gjatësinë e emrit; tregues me cikël të keqdojë do të kthejnë `PointerLoop` ose `MalformedPkt`.
- Kosh TTL i ngjeshur: LRU me dy lidhje me kufi fikse, ku vendet ripërdoren nga lista e lirë, dhe koshi nuk rritet më përtej kufirit. Çdo njësi regjistron momentin absolut të skadimit, dhe një çapësojë 1 Hz pastron njisitë e skaduara.
- Bashkim i kërkesave në transit: Kërkesat e njëkohshme me të njëjtin `(emër, tipi)` pjestojnë një `Notify`; vetëm thirrësi i parë akseson rrugën, ndërsa të tjerët, pas zgjalljes, lexojnë të njëjtin rezultat. Nëse udhëheqësi anulohet, publikohet rezultat skadimi, dhe të vonuarit nuk mbahen përgjithmonë.
- Garë dy-stack: kërkesa e `AAAA` dhe `A` njëkohësisht. Kur `A` arrin sukses para, `AAAA` fiton 50 milisekonda kohë ndjekëse; kur `AAAA` arrin sukses para, `A` vazhdon kërkesën, sepse pasi të gjitha provat IPv6 të dështojnë vetëm lista IPv4 mbetet si rikthim. Kur një familje dështon ose është bosh, familja tjetër vazhdon të presë deri në kufimin e kohes së vetë, pa e lënë herët vetëm për dështje të një familjeje. Në lidhje, adresat renditen me ndërrim IPv6, IPv4, me ndërrim çdo 250 milisekonda; kur e vetmja provë në rrugë dështon, adresa e ardhshme nis menjëherë, dhe lidhja e parë suksese e anulon të gjithë detyrat humbjese dhe i rikthen socketet e tyre.
- Dy rrugë UDP dhe TCP: përgjigjet e rregullta shkojnë përmes UDP, socketet e serverave emrues dhe buferet e primit ripërdoren sipas serverit; kur veçoria `tcp` është e aktivizuar dhe driveri implementon `TcpDriver`, përgjigjet me shenjë prerjeje ndryshohen automatikisht në kërkesë TCP me prefiks gjatësie dy bajte.
- Konfigurimi i sistemit: `load_system_cfg` lexon `/etc/resolv.conf` dhe `/etc/hosts` në Unix; në Windows lexon `%SystemRoot%\System32\drivers\etc\hosts` dhe shton gjithmonë adresën loopback për `localhost`. Kur skedarët mungojnë, rikthehet në `127.0.0.1:53` dhe tabelë bosh hostesh, me sjellje të njëjtë në mjedise sandbox dhe Miri.

## Strukturë e skedarëve

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` dhe mbrojtja nga treguesit e komprimimit.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` dhe `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, tabela e vendeve LRU dhe bashkimi i kërkesave në transit.
- `src/resolver/`: `Resolver`, përgjigjet për tabelën e hosteve, kashën, kërkesat UDP dhe rikthimin TCP; `mod.rs` përmban gjendjen e përbashkët dhe hyrjen e vetme të kërkesës, `future.rs` llojet e kthimit të gati ose të penduar, `udp.rs` dhe `tcp.rs` janë rrugët e dy transferimeve.
- `src/eyeball.rs`: ndërthurja e adresave, gara e zgjidhjes me dy-stak dhe gara lidhjeje.
- `examples/dns_resolve.rs`: demonstrim i plotë i zgjidhjes, ndërthurjes dhe garës.

## Përdorimi dhe interfasa

Shembulli i plotë dhe i ekzekutueshëm më poshtë përputhet me `examples/dns_resolve.rs`:

```rust
//! Zgjidh një emër dy-stack dhe nis garën e adresave të marra.
//!
//! Programi ekzekutohet në një backend memorie determinist: një detyrë luan rolin e serverit emrues, zgjidhësi përmes simulimit
//! të rrjetit dërgon-pran paketa reale, ekzekutori thyei orën simuluar. Pra rendi i adresave të shtypura është i njëjtë në çdo
//! platformë.
//!
//! Pas aktivizimit të `--features tcp`, shembulli gjithashtu përmes [`hio_dns::connect_happy`] zgjidh
//! dhe lidh: ai fillon të riprovojë përgjigjet e prera UDP me TCP, pastaj zbaton të njëjtën garë lidhjeje.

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

/// Porti i lidhjes së shembullit.
const PORT: u16 = 8080;
/// TTL-i i secilës përgjigje të kthyer nga shërbimi i shembullit.
const TTL: u32 = 60;

/// Hap dhe merr nën kontroll një socket rrjedhës të palidhur.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Lidh një socket paketash në një port të përkohshëm loopback.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Ndërton fjalën e shenjave të përgjigjes, me shenjën e prerjes opcionale.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Eshon pyetjen e `query`-s dhe bashkëlidh një përgjigje me adresë loopback.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT në fund të kërkesës nuk eshon në përgjigje.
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

/// Përgjigjet me `127.0.0.1` për `A` dhe me `::1` për `AAAA`, derisa cikli të hedhet.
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

## Ndërfaqja e zgjidhjes

`Resolver::resolve` merr vlera sipas rendit: tabela e hosteve, kasha TTL, bashkim i kërkesave në rrugë, kërkesë UDP, dhe kthen listën e adresave të llojit të kërkuar `AddrList` (`SmallVec<[IpAddr; 4]>`, një deri në katër adresat e rregullta nuk zënë shtesë). Emrat e domainit normalizohen në shkronja të vogla dhe pika fundore hiqet; literalat IP kthehen drejtpërdrejt vetvete.

`Resolver::resolve_one` është sondazh sinkron i një adresë i së njëjtës table hostesh: kur emri është normalizuar dhe hyrja tabelore mapon vetëm një adresë të familjes së kërkuar, kthen drejtpërdrejt `IpAddr` pa ndërtuar future, i përshtatshëm për thirrësit që dijnë se u duhet vetëm një adresë; në raste të tjera kthen `None`, dhe `resolve` vazhdon të kërkojë në kashë dhe rrjet.

Kthen `ResolveFuture`: goditja në tabelë hostesh me një adresë kalo normalizimin e emrit, ruaj vetëm adresën e vetme dhe e monton për kthim në polling-u të parë, ku qarkimi dhe montimi ndodhin të gjithë brenda thirrësit; goditja e kashës ose e tabelave të tjera hostesh gjithashtu jep rezultatin direkt në polling-u të parë; vetëm nisma e vërtetë e një kërkesë mban koston e mbështjelljes dhe transferimit, dhe makineria e gjendjes së rrjetit mbështillen si trait object, lloji i ardhshëm nuk mban më parametrin e tij specifik të llojit.

`Resolver::resolve_auto` është i disponueshëm kur veçoria `tcp` është e aktivizuar. Fillon përmes të njëjtës rrugë UDP, pas marrjes së shenjës së prerjes ndryshon automatikisht në kërkesë TCP dhe shkruan rezultatin e plotë në të njëjtën kashë; përgjigjet që bërthama i preron datagramat e tepërta te buferi i vet, pa shenjë prerjeje por të pazgjidhshme, gjithashtu ndryshojnë në TCP.

`connect_happy` gjithashtu përdor `Resolver::resolve_auto` për të zgjidhur adresat me dy-stak, prandaj përgjigjet e prera UDP plotësohen së pari me TCP, pastaj hyjnë në garën e lidhjes.

`connect_happy_with` është forma e përgjithshme e të njëjtit proces: përveç zgjidhësit, emrit të domenit dhe portit, pranohet edhe `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, ku thirrësi vendos se si të formohet lidhja; fituesi kthehet bashkë me adresën e tij. `connect_happy` është thjesht `dial`-i i integruar që përdor `NetCore` për të hapur dhe marrë në dorë rrjedhjen TCP.

Orari i `Resolver<D, C = SystemClock>` është i zëvendësueshëm. `Resolver::new` përdor orarin e sistemit dhe keshën e parazgjedhur; `Resolver::with_cache` pranon `Rc<DnsCache<C>>` me orari të personalizuar, të dobishëm për testime ose ndarjen e rezultateve ekzistuese; `core`, `cfg` dhe `cache` huazojnë përkatësisht bërthamën e rrjetit, konfigurimin dhe keshën.

## Ndërfaqja e kodekut

`QType` përfaqëson `A`, `AAAA` ose `TXT`. `encode_query` shkruan në array-in 1232 bajte të thirrësit një kërkesë rekursive me EDNS0 OPT dhe kthen gjatësinë; `decode_reply` verifikon numrin e transaksionit, bitin e përgjigjes dhe treguesit e ngjeshur, dhe ekstragon shenjën e prerjes, TTL-in minimal dhe regjistret e adresave. `decode_txt_li` interpreton regjistrat TXT në të njëjtën paketë.

## Ndërfaqja e konfigurimit

`DnsCfg` ruan listën e serverëve emrash, tabelën e pritjeve, kohërrënjen e njësoj dhe numrin e raundesh të ripërpjetjes. Kohërrënia parazgjedhur është 2 sekonda, me dy raunde ripërpjetje. `with_host_map` pranon çdo vlerë e cila mund të konvertohet në `AddrList`; rezultatet e `HashMap<String, Vec<IpAddr>>` dhe të `parse_host_file` mund të përdoren drejtpërdrejt.

`parse_resolv_conf` dhe `parse_host_file` janë funksione interpretimi teksti të pastër, pa aksesuar sistemin e skedarëve. `load_system_cfg` lexon skedarët e platformës dhe i plotëson në konfigurim; kur skedarët nuk ekzistojnë, ruhet shërbuesi me rrugë të mbyllur dhe tabela e bosh e pritësve.

## Ndërfaqja e koshe

`DnsCache<C = SystemClock>` ruaj listat e adresave me çelës `QueryKey`. `new` përdor orarin e sistemit, `with_clock` pranon orari të personalizuar; të dyja thirrjen `enable_reclaim` për të regjistruar një hook rikuperimi me frekuencë 1 Hz kur janë tashmë në kontekstin e bërthamës. Hook-u mban një referencë të dobët përmes `hio_exec::WeakReclaim`, nuk zgjat jetëgjatësinë e keshës dhe anulohet gjatë `Drop`-it. `insert` shkruan me TTL në nivel sekondash, `get` lexon dhe rinovon rendin LRU, `evict_expired` pastroh menjëherë hyjet e skaduara; `now_ns`, `len` dhe `is_empty` përdoren për observim.

## Ndërfaqja e garës

`interleave_addr_li` gjeneron listën e adresave destinacione me ndërthurje IPv6, IPv4.

`race_resolve` zgjidh paralelisht dy familje adresash. Kur `A` mbërrin paraprakisht, `AAAA` fiton 50 milisekonda kohë ndjekëse; kur `AAAA` mbërrin paraprakisht, `A` vazhdon ekzekutimin, duke ruajtur listën e rikthimit IPv4. Kur aktivizohet veçoria `tcp`, ofrohet edhe `race_resolve_auto`, i cili kthehet automatikisht në pyetje TCP në rast prerjeje UDP.

`race_connect` nis tentativat e lidhjes një nga një me intervalin e dhënë; pas kthimit të rezultati të parë suksesor, anulohen të gjitha detyrat e mbetura.

`connect_happy_with` është i disponueshëm kur veçoria `tcp` është aktivizuar, bashkon zgjidhjen, ndërthurjen e adresave dhe garën e lidhjeve në një thirrje të vetme; thirrësi ofron `dial`, kthehet lidhja fituese dhe adresa e palës tjetër. `connect_happy` është versioni i integruar TCP i tij, kthen direkt `D::Sock`.

## Detajet e vlerësimit të performancës

${ ./bench/detail.md }
