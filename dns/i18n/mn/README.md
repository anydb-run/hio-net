# hio_dns

hio-ийн DNS тайlbrlgyin tvshin. En ni tsel ner tsodrotny asuulagui guitsuglgedgi biis, `getaddrinfo` zereg tsynkhron blokzhog duudlagygi dahiiad horgudl pul ruu shilzhulggei. Socket-uuud [hio_net](https://docs.rs/hio_net)-eess iyrdgi bol ilgee/khvlneen draiberin gerel [hio_trait](https://docs.rs/hio_trait)-eess garaltai.

Асуулгын мессежийг тогтсон стак буферт бичиж, хариуг анхны мессежин дээр загсвардаг; загсварсан үр дүнг TTL-ээр цэгэн дотор кэшлэж, ижил нэрийн параллель асуулгууд зөвхөн нэг нэтийн мессеж илгээнэ. Давхар стак доменүүдийг RFC 8305-ээр `A` ба `AAAA`-г параллель загсварч, дараа нь холилдсон хаягийн жагсаалтаар хурдны уралдаанаар холболт үүсгэнэ.

Гүйцэтгэл нь үндсэндээр UDP-ээр л явна. `tcp` онцлогийг нээсний дараа `resolve_auto`, `connect_happy` болон `connect_happy_with` нэмэгдэнэ, хураасан хариу автоматаар TCP асуулт руу шилжинэ.

## Гүйцэтгэлийн үнэлгээ

${ ./bench.md }

## Үндсэн онцлогүүд

- Khailbargui niylburiyn kodchlol: `encode_query` asuulatygi 1232 oyiin stack array-d bichikh ba EDNS0 OPT bichigtei 1232 byte-iin UDP teegcheea medegdene; `decode_reply` hariug aguulakh bairndaa unshikh ba OPT-g alga bolgono. Kompresiin zaaagur zovkhon yag khoishoo chiglelde l zorilulgdana, chigleltilin too, zorilтын hila nerin urt bukh n khiazaaraal, muu ergeltilin zaaagur `PointerLoop` esvel `MalformedPkt` ogno.
- Нямтай TTL кэш: тогтсон дээд хязгаартай давхар холбоотой LRU, зайгаар хуваагдсан холбоосноос дахин ашиглах, кэш хязгаарыг хүрсний дараа нэмэгдэхгүй. Өгөгдлийн бүрэлдэхүүн бүр абсолют дэрэгдэх цагийг бүртгэж, 1 Hz цэвэрлэх хугацаанд дэрэгдсэн өгөгдлийг хасдаг.
- Явсаар асуулгуудыг нэгдүүлэх: ижил `(домен, төрөл)` параллель асуулгууд нэг `Notify`-г хуваасай, зөвхөн анхны дуудагч нэтэд хандаж, бусад дуудагчид сэрээс дараа нь ижил үр дүнг уншино. Ахлагийг цуцлах үед хугацаа давах үр дүнг хуваасай, дараах асуулгагчид эцэстэйгээр суудаггүй.
- Hoiron stack-in race: `AAAA` ba `A`-gi zeragsa asuuna. `A` eklagd amжилtтай bol `AAAA` 50 ms-iin khoorgon khugatsaa avna; `AAAA` eklagd амжилттай bol `A` asuulthygi urgeljululni, uchir n' bukh IPv6 oroldlogo amжилтгүй bol zovkhon IPv4 zhagsaaltaar bucaj боломжтой. Neg bag амжилтгүй esvel hooson bol nogoo bag oeiriin asuulthin timeout khurtel urgeljluulen hulee, neg bagin амжилтгүй болgoroо omno zeragsagi tasalguy. Holboltoo uigshegdede IPv6, IPv4-iig eeljlegeer erelegi ba 250 ms-in intervalaar oroldlogygi ekhlulgnei; zovkhon gancaaraa yaj bui oroldlod amжилтгүй bol daraagyn khayagi shud ekhlulgnei, ekhnii амжилттай holbolt bukh амжилтгүй daalglavygi tsutsakh ba tdegeerin socket-iig daхин huuleen avna.
- UDP ba TCP gesen hoiron zam: heviin hariu UDP-gaar yavna, nerin serveriin socket ba khvlneen buffer serverээр daхин ashihgldana; `tcp` feature-iig idvekhzhuleesn bolon draiber `TcpDriver`-iin khizraaleesni uede, khemniliin temdegtei hariu автоматаар hoiron byte-iin urtin prefix-tei TCP asuult bolj shilzhinei.
- Системийн тохиргоо: `load_system_cfg` Unix дээр `/etc/resolv.conf` болон `/etc/hosts`-ийг уншдаг; Windows дээр `%SystemRoot%\System32\drivers\etc\hosts`-ийг уншдаг, мөн үргэлж `localhost`-ын loopback хаягийг нэмнэ. Файл олдохгүй үед `127.0.0.1:53` болон хоосон хотоны хүсэл рүү буцна, sandbox болон Miri орчинд хандлага нь ижил хэвээр үлдэнэ.

## Failin baydal

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` ба компресс чиглүүрлэгчийн хамгаалалт.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` ба `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU зайн хүснэгт ба явсаар асуулгуудын нэгдүүлэлт.
- `src/resolver/`: `Resolver` — хотоны хүсэл, кэш, UDP асуулга болон TCP буцалтыг хариуцдаг; `mod.rs` хуваасан төлөв болон нэгдүгээрт асуулга оролдох цэг, `future.rs` бэлэн эсвэл дуусаагүй буцаах төрөл, `udp.rs` болон `tcp.rs` нь хоёр дамжуулалтын зам.
- `src/eyeball.rs`: хаягийн холилдос, давхар стак загсварлын хурдны уралдаан ба холболтын хурдны уралдаан.
- `examples/dns_resolve.rs`: загсварлалт, хаягийн холилдос ба хурдны уралдааны бүрэн үзүүлэн.

## Ашиглалт болон интерфейс

Доорх бүрэн ажилладаг жишээ `examples/dns_resolve.rs`-тэй нийцэж байна:

```rust
//! Давхар стектэй домэйн нэрийг задалж, гарсан хаягуудад хурдан уралдаан эхлүүлнэ.
//!
//! Хөдөлгөөн тогтвортой дотоодын санах ойн backend дээр ажиллана: нэг ажил нэр томилгооны серверийн үүргийг гүйцэтгэж, задалгаагч
//! сүлжээгээр бодит датаграм илгээж хүлээн авч, гүйцэтгэгч имитаци цагийг урагшлуулна. Иймд хэвлэгдсэн хаягуудын дараалал аливаа
//! платформ дээр ижилхэн байна.
//!
//! `--features tcp`-г нээснээр, жишээ нь мөн [`hio_dns::connect_happy`] ашиглан
//! holboltooi uigshei: ekhlad TCP-eer khemnilesn UDP hariugi daхин oroldodog, daraa nih ijl holbolton race-iin khreglenei.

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

/// Жишээ холболтын порт.
const PORT: u16 = 8080;
/// Жишээ серверийн хариу бүрийн TTL.
const TTL: u32 = 60;

/// Холбоогүй stream socket-ийг нээж хянах.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Loopback түрхэн порт дээр datagram socket-ийг холбох.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Хариу flag-ыг бүтээх, шаардлагаатаар truncation flag-ийг тохируулах.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query`-ийн асуулгыг дахин буцааж, нэг loopback хаяг хариу бүтээх.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Асуулгын сүүлчийн EDNS0 OPT хариунд дахин буцаагдахгүй.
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

/// `A`-д `127.0.0.1`, `AAAA`-д `::1` хариулж, цикл хаягдах хүртэл үргэлжилнэ.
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

## Загсварлалтын интерфейс

`Resolver::resolve` host table, TTL cache, yaj bui niyilber, UDP asuulthin daraalaar utgaa avdag, asuult torliin khayagyn zhagsaalt `AddrList` (`SmallVec<[IpAddr; 4]>`, erviin negde khedun khyag khailbar avdag-gui)-iin butsana. Domen nereii n'egtlgen khvtu khakh bolgon oorchlokhi ba tsuiyin tset khasaгdana; IP literal oeirseoo butsana.

`Resolver::resolve_one` нь ижил хотоны хүсэл дээрх синхрон нэг хаягийн probe: нэр нормализацлагдсан, мөн талбар зөвхөн нэг асуулгын бүлгийн хаягтай байвал шууд `IpAddr` буцааж, future бүтээхгүй, зөвхөн нэг хаяг хэрэгтэй гэгч асуудагддаг; бусад тохиолдолд `None` буцааж, `resolve` нь кэш болон сүлжээг үргэлжлүүлэн шинуулнэ.

Eni `ResolveFuture` butsana: gants khayagyn host table-d tsuukh uede nerin standardzhluulaltai alga bolgono, zovkhon ganca khayagyi khdgalan ekhnii poll uede khuraaj butsana, table shalgakh ba ene khuraalt hoirulaa caller-d inline orno; cache esvel busad host table-d tsuukh uede mon ekhnii poll-d shud ur dun ogno; zovkhon bodit asuult ekhlakh uede l boxing ba transmission zardal tolno, mon network state machine-iig trait object-oor box hiinai, future type-ud mon tuunii konkret type parameter-iig daхин dachaagui.

`Resolver::resolve_auto` ni `tcp` feature-iig idvekhzhuleesni uede khergelegdel bolomjtoi. Eni ekhlad ijl UDP zamаар yaj, khemniliin flag-iig avsni daraa автоматаар TCP asuult ruu shilzhinei, buuren ur dungi ijl cache-d bichini; kernel khet urt datagramyg oeirin buffer-d khemnhesen, imd khemniliin flaggui боловch tailbrlgdagkhuugi harsuu mon TCP zamаар shilzhulgnei.

`connect_happy` мөн `Resolver::resolve_auto`-ээр давхар стак хаягийг загсварч, иймээс огтлогдсон UDP хариуг TCP-ээр зэрэг зурвасаар, дараа нь холболтын хурдны уралдаан руу орно.

`connect_happy_with` нь ижил урсгалын ерөнхий хэлбэр юм: шийдэгч, доменийн нэр болон портын гадна `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` гэж хүлээн авдаг, холбоог хэрхэн суурилахыг дуудагч өөрөө шийддэг, хожигч болох түүний хаягийг хамт буцааж илгэнэ. `connect_happy` нь зүгээр л `NetCore`-ээр TCP урсгалыг нээж удирдах төвлөрсөн `dial` юм.

`Resolver<D, C = SystemClock>`-ийн цагийг солих боломжтой. `Resolver::new` нь системийн цаг болон үндсэн кэш ашиглах; `Resolver::with_cache` нь өөрийн цагтай `Rc<DnsCache<C>>`-ийг хүлээн авдаг, шалгаалт эсвэл аль хэдийн бий болсон үр дүнг хуваахад хялбар; `core`, `cfg` болон `cache` нь тус тус сүлжээний цөм, тохиргоо болон кэш-ийг зээлдэнэ.

## Кодлох/загсрах интерфейс

`QType` ni `A`, `AAAA` esvel `TXT`-iin ilerhiilnei. `encode_query` caller-in 1232 byte-in array-d EDNS0 OPT-tei rekurсив asuultyi bichij urtyi butsana; `decode_reply` transaction number, response bit ba compression pointer-iin shalgaj, khemniliin flag, khamgin baga TTL ba khayagyn bichigteiig garhaj avna. `decode_txt_li` ijl packet-in TXT bichigteiig tailbrlana.

## Тохиргооны интерфейс

`DnsCfg` нь нэр томилгооны серверийн жагсаалт, хотоны хүсэл, нэг удах хугацаа болон дахин оролдох тоог хадгална. Дахин оролдох хугацаа нь 2 секунд, дахин оролдох нь 2 дахин. `with_host_map` нь ямар ч `AddrList` болгон хөрвүүлэх утгад нийцэх үйлдвэрийг зөвшөөрдөг, `HashMap<String, Vec<IpAddr>>` болон `parse_host_file`-ийн үр дүн нь шууд дамжуулна.

`parse_resolv_conf` ба `parse_host_file` нь цэвэр текстийн загсварлалтын функцүүд, файлын системд хандахгүй. `load_system_cfg` нь платформын файлуудыг уншиж тохиргоо руу бөглөж; файл байхгүй үед хулгана сервер ба хоосон хостын хүснэгтийг хадгална.

## Кэшийн интерфейс

`DnsCache<C = SystemClock>` нь `QueryKey`-г түлхүүр болгон хаягийн жагсаалтыг хадгална. `new` нь системийн цагийг ашиглах, `with_clock` нь өөрийн цагийг хүлээн авах; хоёр нь цөмийн контекстэд орох үед `enable_reclaim`-ийг дуудаж 1 Hz-ийн сэргээлтийн hook-ийг бүртгэнэ. Hook нь `hio_exec::WeakReclaim`-ээр сул хавтгай барьж, кэш-ийн амьдралын хугацааг уртасгахгүй, `Drop` үед цуулах. `insert` нь секундээр TTL-ээр бичих, `get` нь уншиж LRU дарааллыг шинэчлэх, `evict_expired` нь манайд хугацаа нь өнгөрсөн бүртгэлийг арилгах; `now_ns`, `len` болон `is_empty` нь хяналтад ашиглагдана.

## Хурдны уралдааны интерфейс

`interleave_addr_li` нь IPv6, IPv4 дараалж эргүүлэн зурвас үйлдвэрлэнэ.

`race_resolve` нь хоёр бүлгийн хаягийг параллель задална. `A` эхлээд ирвэл `AAAA` нь 50 миллисекунд давах хугацаа авна; `AAAA` эхлээд ирвэл `A` үргэлжилж, IPv4 буцалт жагсаалтыг хэвээр үлдэнэ. `tcp` тохиргоо нээснээр `race_resolve_auto`-ийг мөн өгнө, UDP truncation үед автоматаар TCP асуулгад буцна.

`race_connect` нь өгөгдсөн интервалд нэг нь нэгээр холболтын оролцоог эхлүүлж, анхны амжилттай үр дүн ирснээр бусад үүрэгтэйгүүдийг цуцална.

`connect_happy_with` нь `tcp` онцлогийг нээснээр ашиглах боломжтой, шийдэлт, хаягийн эргэлт болон холбооны үсрэлтийг нэг дуудлагад нэгтгэнэ, дуудагч `dial`-ийг өгнө, хожигч холболт болон эсрэг талын хаягийг буцааж илгэнэ. `connect_happy` нь түүний төвлөрсөн TCP хувилбар бөгөөд шууд `D::Sock`-ийг буцааж илгэнэ.

## Гүйцэтгэлийн үнэлгээний дэлгэрэнгүй

${ ./bench/detail.md }
