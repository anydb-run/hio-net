# hio_dns

Haen datrys DNS hio. Mae'n gwblhau ymgeisiodau enwog yn weithredyn angenhyfeiriad un-chenin, heb fwyach roi galwadau blocio cydweddiad fel `getaddrinfo` i mewn i bwled ynni. Mae socketau yn dod o [hio_net](https://docs.rs/hio_net), a chyfandaliad cyrradd galw/derbyn o [hio_trait](https://docs.rs/hio_trait).

Mae gwybodaeth holi yn cael ei ysgrifennu i ffiniau stac sefydlog, ac mae'r ateb yn cael ei ddeall ar y gwybodaeth wreiddiol; mae canlyniadau dad-ddeallu yn cael eu cachio yn ôl TTL o fewn y craidd, ac mae holi paralel yr un enw ond yn anfon un gwybodaeth rhwydwaith. Mae enwau meysydd ddwy stac yn cael eu dad-ddeallu'n gyfoethraidd yn ôl RFC 8305 ar gyfer `A` a `AAAA`, ac yna'n defnyddio rhestr cyfeiriadau gwrthgwrth mewn ras sefydlu cysylltiad.

By amrywiad, dim ond UDP sy'n cael ei ddefnyddio. Ar ôl galluogi nodwedd `tcp`, caiff `resolve_auto`, `connect_happy` a `connect_happy_with` eu hychwanegu, ac mae atebion trinciedig yn awtomatig yn cael eu newid i ymholion TCP.

## Asesu Perfformiad

${ ./bench.md }

## Nodweddau Craidd

- Gofoddi/adaedu heb stac: mae `encode_query` yn ysgrifennu cwestiynau i arae stac o 1232 byth, gyda chofnod OPT EDNS0 yn datgansoddi argraff UDP o 1232 byth; mae `decode_reply` yn darllen yr ymateb ar y lle a gweithredu OPT. Mae pwyntwyr cywasgedig yn caniatáu dim ond troi i ol, gyda thawlfy i nifer troi, ffiniau nodweddig a hyd enwog — bydd cylch pwyntwyr gwrthrych yn rhoi `PointerLoop` neu `MalformedPkt`.
- Cach TTL tynnu: LRU dilyniannol ddwyoch gyda therfyn sefydlog, mae sleitau yn cael eu haildefnyddio o'r rhestr rydd, ac ar ôl cyrraedd y terfyn nid yw'n dyddio. Mae pob eitem yn cofnodi amser cau hynodol, ac mae hwc adferol 1 Hz yn glirio eitemau hynodol.
- Cyfuno holi ar y llwybr: mae holi paralel yr un `(enw meysydd, math)` yn rhannu un `Notify`, ond mae'r gyntaf galwgyrch yn myned at y rhwydwaith, mae'r eraill yn darllen yr un canlyniad ar ôl eu hadfywio. Pan ganslir y arweinydd, caiff canlyniad amser cau gael ei gyhoeddau hefyd, ac ni fydd y rhai sy'n cael eu dilyn yn cael eu rhuddio'n barhaeddi.
- Rasio dwy-stac: ymgeisio `AAAA` a `A` yn gyfoelyd. Pan fo `A` yn llwyddo yn gyntaf, mae `AAAA` yn cael 50 milieil o amser cyrraedd; pan fo `AAAA` yn llwyddo yn gyntaf, mae `A` yn parhau â'r ymgeisiad, gan mai dim ond rhestr IPv4 sydd ar ôl i bob prawf IPv6 fethu. Pan fo un stac yn methu neu'n wag, mae'r stac arall yn aros hyd at amser terfyn ei hymgeisiad ei hun, heb roi gorau yn gynharach ar fethiant un stac. Ar gysylltu, trefnu yn olwg rhwng IPv6 ac IPv4, dechrau ceisio bob 250 milieil; pan fo'r unig geisiad yn y gweithredu yn methu, dechrau'r cyfeiriad nesaf ar unwaith, a'r cysylltiad llwyddiannus cyntaf yn canslo pob dasg goll a dychwelyd eu socketau.
- Dau lwybr — UDP a TCP: mae ymatebiaeth arferol yn mynd trwy UDP, a rhai socketau a phwch derbyn gweinydd enwog yn cael eu rhai bob gweinydd; pan fo nodweddiad `tcp` wedi'i agor a'r gyrradd wedi gweithredu `TcpDriver`, mae ymatebiaeth â chennad tarian yn awtomatig newid i ymgeisiadau TCP â chynnod hyd dwy letrhaint.
- Cofrestr system: mae `load_system_cfg` ar Unix yn darllen `/etc/resolv.conf` a `/etc/hosts`; ar Windows yn darllen `%SystemRoot%\System32\drivers\etc\hosts`, ac yn bob amser yn ychwanegu cyfeiriad lws `localhost`. Pan fo ffeil wedi'i colli, addef i `127.0.0.1:53` a thabl hostiau gwag, gyda'r un gweithredoedd mewn amgylcheddau sbaes a Miri.

## Cefndlr ffeiliau

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` a phrotegu pwyntyddiau gwasgiad.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` a `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, tabl sleitau LRU a chyfuno holi ar y llwybr.
- `src/resolver/`: `Resolver`, yn gyfrifol am dabl hostiau, pwch cof, ymgeisiadau UDP a thrawsnewid TCP; `mod.rs` yn rhannu cyflwr a chysylltiad ymgeisiad sengl, `future.rs` mathau adferu barod neu anhun, `udp.rs` a `tcp.rs` yn wahanol o lawer lwybr.
- `src/eyeball.rs`: gwrthgwrth cyfeiriadau, rasio dad-ddeallu ddwy stac a rasio cysylltu.
- `examples/dns_resolve.rs`: dangos llawn o ddiffoddau, gwrthgwrth cyfeiriadau a rasio.

## Defnydd a rhyngwyneb

Mae'r enghraifft llawn gweithredu a ganlynol yn cyfateb i `examples/dns_resolve.rs`:

```rust
//! Datrys enwog dwy-stac ac yna rasio'r cyfeiriadau a gafodd o hynny.
//!
//! Mae'r rhaglen yn gweithredu ar gefndlr cof bendant: mae tasg un yn chwarae rhan gweinydd enwog, mae'r datryslydd
//! yn anfon a derbyn datgymrydion go iawn trwy rhwydwaith modelaidd, ac mae'r gweithredydd yn symud yr gloc modelaidd ymlaen. Felly mae trefn
//! y cyfeiriadau a argraffir yn gyson ar unrhyw blatfform.
//!
//! Ar ôl galluogi `--features tcp`, mae'r enghraifft hefyd yn datrys trwy [`hio_dns::connect_happy`]
//! a chysylltu trwy [`hio_dns::connect_happy`]: mae'n ddefnyddio TCP i ailgael ymatebion UDP a ganfod, yna yn gweithredu'r un rasio cysylltu.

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

/// Port cysylltu'r enghraifft.
const PORT: u16 = 8080;
/// TTL pob ymateb a dargorwir gan y gweinydd enghraifft.
const TTL: u32 = 60;

/// Agor a chymryd rheolaeth dros socket llif heb ei gysylltu.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Cysylltu socket datgymryd ar borth dros dro ar y lws.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Cyfansoddi'r gair nodweddig ymateb, ag opsiwn i gosod y cennad tarian.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Ailadrodd cwestiwn `query`, gyda un ateb cyfeiriad lws.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Ni chaiff y cofnod OPT EDNS0 ar ddiwedd ymgeisiad ei ailadrodd yn yr ymateb.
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

/// Ymateb â `127.0.0.1` i `A`, â `::1` i `AAAA`, hyd nes i'r cylch gael ei ddychwelyd.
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

## Ryngwynebau Dad-ddeallu

`Resolver::resolve` yn cymryd gwerth yn ôl trefn tabl hostiau, pwch cof TTL, cyfuno yn y gweithredu, ymgeisiad UDP, ac yn dychwelyd rhestr cyfeiriadau `AddrList` o'r math a geisiwyd (`SmallVec<[IpAddr; 4]>`, dim stac ar gyfer un i bedair cyfeiriad arferol). Enwog yn cael eu troi i lythrennau bach ac yn dileu'r pwynt terfynol; cyfernodion IP yn cael eu dychwelyd fel eu hunain.

`Resolver::resolve_one` yw brofyn sengl cyfeiriad cydweddiad o'r un tabl hostiau: pan fo'r enw wedi'i gyfnodi ac mae'r cofnod yn mapio dim ond un cyfeiriad o'r groes a geisiwyd, dychwelyd `IpAddr` ar unwaith heb greu ffutur, addas ar gyfer ceiswyr sy'n gwybod eu bod dim ond un cyfeiriad yn rhaid; ar y cyferbyniad, dychwelyd `None`, a bydd `resolve` yn parhau i chwilio'r pwch cof a'r rhwydwaith.

Mae'n dychwelyd `ResolveFuture`: prynhwr tabl hostiau sengl cyfeiriad yn llechu cyfnodi enwog, yn cadw unig gyfeiriad yn unig ac yn casglu adferu ar y tro cyntaf i brof; mae'r prynhwr a'r casgliad hwnnw'n cael eu hymosod i'r ceisydd; prynhwr pwch cof neu dabl hostiau arall yn rhoi'r canlyniad ar y tro cyntaf i brof yn unig; dim ond ymgeisiad go iawn yn talu costau pacio a thransfurfio, ac mae cyflwr rhwydwaith yn cael ei wahanu o lawr object trait, nid yw mathau ffutur yn cludo ei pharamedrau math penodol.

`Resolver::resolve_auto` yn gweithredu pan fo nodweddiad `tcp` wedi'i agor. Mae'n mynd trwy'r lwybr UDP un yn gyntaf, pan fo'n derbyn cennad tarian, yn awtomatig newid i ymgeisiad TCP, ac yn ysgrifennu'r canlyniad cyflawn i'r un pwch cof; ymateb a ganfod gan y kernel sydd wedi'i dorri i'w bŵch ei hun, heb gennad tarian ond na ellir ei ddadansoddi, yn newid i TCP hefyd.

`connect_happy` yn deilwng drwy `Resolver::resolve_auto` hefyd yn dad-deallu cyfeiriadau ddwy stac, felly bydd atebion UDP torri'n mynd trwy TCP yn gyntaf, ac yna'n mynd i mewn i rasio cysylltu.

Mae `connect_happy_with` yn ffurf gyffredin yr un broses: yn ogystal â'r datrysydd, y parth a'r porth, mae hefyd yn derbyn `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, gan i'r alwyr benderfynu sut i sefydlu'r cysylltiad; dychelir yr enillydd ynghŷ â'i gyfeiriad. Mae `connect_happy` yn dim ond `dial` fewnol sy'n defnyddio `NetCore` i agor a chymryd dros ofn llif TCP.

Gellir amnewid cloc `Resolver<D, C = SystemClock>`. Mae `Resolver::new` yn defnyddio cloc y system a chachyn wrth gwneud; mae `Resolver::with_cache` yn derbyn `Rc<DnsCache<C>>` gyda chloc custom, sy'n ddefnw i brofion neu i rannu canlyniadau presennol; mae `core`, `cfg` a `cache` yn borwyo ganol y rhwydwaith, y cyfluniad a'r cachyn yn annibynnol.

## Ryngwynebau Arlosgi/Adran Rhain

Mae `QType` yn cynrychioli `A`, `AAAA` neu `TXT`. Mae `encode_query` yn ysgrifennu ymgeisiad adnabod gyda OPT EDNS0 i arae 1232 byth y ceisydd ac yn dychwelyd hyd; mae `decode_reply` yn dilysu rhif trafod, nodweddig ymateb a phwyntwyr cywasgedig, ac yn tynnu cennad tarian, TTL lleiaf a chofnodion cyfeiriad. Mae `decode_txt_li` yn dadansoddi cofnodion TXT yr un datgymryd.

## Ryngwynebau Gosodiad

`DnsCfg` yn cadw rhestr gweinyddion enwau, tabl hosts, amser cau unigol a nifer y cylchoedd ailbrawf. Amser cau rhagosodol 2 eiliad, dau gylch ailbrawf. Mae `with_host_map` yn derbyn unrhyw werth y gellir ei drawsnewid i `AddrList`; gellir pasio canlyniau `HashMap<String, Vec<IpAddr>>` a `parse_host_file` yn uniongyrchol.

`parse_resolv_conf` a `parse_host_file` yw ffwythiannau dad-ddeallu testun pur, dim mynediad at y ffiniau ffeil. `load_system_cfg` yn darllen ffeiliau'r platform ac yn llenwi'r gosodiad; pan na fydd ffeil yn bodoli, cadw'r gweinydd cydlo a'r tabl prif gyfeiriadau gwag.

## Ryngwynebau Cech

Mae `DnsCache<C = SystemClock>` yn cadw rhestrau cyfeiriadau gyda `QueryKey` fel allwedd. Mae `new` yn defnyddio cloc y system; mae `with_clock` yn derbyn cloc custom; pan fo eisoes mewn cyd-destun craidd, mae'r ddau yn galw `enable_reclaim` i gofrestru crochen adfer 1 Hz. Mae'r crochen yn dal cyfeirnod gwan drwy `hio_exec::WeakReclaim`, nid yn estyn oes y cachyn, ac yn cael ei ddadcofrestru ar `Drop`. Mae `insert` yn ysgrifennu gydag TTL eiliwod; mae `get` yn darllen ac yn adfer drefn LRU; mae `evict_expired` yn glirio eitemau terfynol ar unwaith; mae `now_ns`, `len` a `is_empty` ar gyfer arsylhad.

## Ryngwynebau Rasio

`interleave_addr_li` yn cynhyrchu rhestr cyfeiriadau targed yn gwrthgwrth rhwng IPv6 a IPv4.

`race_resolve` yn datrys dau deulu o gyfeiriadau yn gyfochrog. Pan fydd `A` yn cyrraedd yn gyntaf, caiff `AAAA` amser olrhain o 50 milieiliad; pan fydd `AAAA` yn cyrraedd yn gyntaf, mae `A` yn parhau i weithio, gan gadw rhestr gorwedd IPv4. Ar ôl galluogi nodwedd `tcp`, darperir `race_resolve_auto` hefyd, sy'n gorwedd yn awtomatig at ymholiadau TCP pryd y caiff UDP ei drin.

`race_connect` yn dechrau ceisiadau cysylltu un wrth un ar y pellter a roddir, pan ddychwela'r canlyniad llwyddiannus cyntaf, canslio'r gweithiau eraill.

Mae `connect_happy_with` ar gael pryd y gall nodwedd `tcp` ei galluogi, yn cyfuno datrys, croesdroi cyfeiriadau a rhwyf sefydlu cysylltiadau mewn alw unigol; mae'r alwyr yn darparu `dial`, ac yn dychwelyd y cysylltiad enillydd a chyfeiriad yr allben. Mae `connect_happy` yn ei fersiwn TCP fewnol, yn dychwelyd `D::Sock` yn uniongyrchol.

## Manylebau Asesu Perfformiad

${ ./bench/detail.md }
