# hio_dns

Tabaka la uchambuzi wa DNS la hio. Inakamilisha uchunguzi wa majina ya domain ndani ya runtime ya asynchronous ya kiini-moja; sasa haibaki tena kuingiza `getaddrinfo` — kiitiko cha synchronous ambacho hujibu — kwenye thread pool. Sockets zinatoka [hio_net](https://docs.rs/hio_net), na mabidi ya driver ya kutuma na kupokea yanatoka [hio_trait](https://docs.rs/hio_trait).

Arifa ya utafutaji huiandikwa kwenye buffer imara ya stack, na jibu linalitafsiriwa kwenye arifa asilia; matokeo ya uchambuzi huhifadhiwa kwa TTL ndani ya kiini, na utafutaji unaendelea kwa jina kilekile hutumia arifa moja tu ya mitandao. Majina ya domeni ya stack mbili huchambuliwa kwa pamoja kulingana na RFC 8305 `A` na `AAAA`, kisha orodha ya maelezo yaliyochanganyikiwa hutumiwa kwa shindani la kuunda muungano.

Kwa chaguo-msingi hutumia UDP pekee. Baada ya kuwasha sifa ya `tcp`, zengwe `resolve_auto`, `connect_happy` na `connect_happy_with`; majibu yaliyokatwa hujibadilisha kiotomatiki kuwa utafutaji wa TCP.

## Tathmini ya Utendaji

${ ./bench.md }

## Sifa muhimu

- Encoding na decoding bila kutumia heap: `encode_query` inandika swali kwenye array ya stack ya baiti 1232, na kuweka rekodi ya EDNS0 OPT inayoangalisha mzigo wa UDP wa baiti 1232; `decode_reply` inasoma jibu mahali pake na kupitisha OPT. Pointi za kukompresa zinakaribishwa tu kuruka nyuma kwa makali, idadi ya kuruka, mipaka ya lengo na urefu wa jina zote zina vikwazo; pointi za mzunguko mbaya zitatoa `PointerLoop` au `MalformedPkt`.
- Hifadhi ya TTL iliyoangaziwa: LRU ya kamba mbili na kiwango cha juu imara, nafuзи zinazorudiwa kutoka kwenye orodha ya bure, na hifadhi haiendelei kukua baada ya kufikia mpaka. Kila sehemu huandika wakati halisi wa kumalizika, na hifadhi ya 1 Hz huondoa sehemu zilizokadha.
- Muunganiko wa utafutaji unaendelea: utafutaji unaendelea kwa jina kilekile `(jina la domeni, aina)` hutumia `Notify` moja, kiongozi wa kwanza tu anaingia mitandaoni, wachungu wengine hufikia jibu ile ile baada ya kuaonyeshwa. Akipigwa kengeu, matokeo ya kupinga wakati huyatilika pia, wakati wote haiwezi kusimama milele.
- Shinikizo la stack mbili: kuchunguza `AAAA` na `A` kwa wakati mmoja. Ukifanikiwa `A` kwanza, `AAAA` inapata milisekondi 50 ya kufuata; ukifanikiwa `AAAA` kwanza, `A` inaendelea kuchunguza, kwa sababu baada ya majaribio yote ya IPv6 kushindwa, orodha ya IPv4 pekee iweze kutumika kama fallback. Ukishindwa au kuwa wapi kikundi kimoja, kikundi kingine kinaendelea kusubiri hadi muda wa uchunguzi wake ukamie; hakiendi nyuma kwa kushindwa kwa kikundi kimoja pekee. Mara ya kuanzisha muunganiko, anwani zinapakwa kwa mpangilio wa IPv6, IPv4 kwa mpinganyo, ikianzisha majaribio kwa umbali wa milisekondi 250; kushindwa kwa jaribio moja lilo kwenye njia linakutia anwani inayofuata mara moja, muunganiko wa kwanza wa kufanikiwa unatahamisha miradi yote iliyoangushwa na kurejelea sockets zake.
- Njia mbili: UDP na TCP. Majibu ya kawaida yanapita kwenye UDP, sockets za server ya majina na buffers za kupokea zinarejelewa kwa kila server; ikiwa feature ya `tcp` imewashwa na driver inakamilisha `TcpDriver`, maelezo yenye alama ya truncation yanabadilishwa kwenye uchunguzi wa TCP wenye prefix ya mbaiti mbili za urefu.
- Mwongozo wa mfumo: `load_system_cfg` kwenye Unix inasoma `/etc/resolv.conf` na `/etc/hosts`; kwenye Windows inasoma `%SystemRoot%\System32\drivers\etc\hosts`, na daima kuongeza anwani ya loopback ya `localhost`. Ikipungukia faili, inarudi kwenye `127.0.0.1:53` na jedwali la hosts tupu, na tabia inayolingana kwenye sandbox na mazingira ya Miri.

## Muundo wa faili

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` na ulinzi dhidi ya kielelezo cha mng'ao.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` na `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, jedwali la nafuзи za LRU na muunganiko wa utafutaji unaendelea.
- `src/resolver/`: `Resolver`, inayojali jedwali la hosts, kumbukumbu, uchunguzi wa UDP na kurejesha kwa TCP; `mod.rs` hushiriki hali ya pamoja na mlango mmoja wa uchunguzi, `future.rs` aina ya kurudi inayojipanga au isiyomalizika, `udp.rs` na `tcp.rs` ni njia mbili za usafirishaji.
- `src/eyeball.rs`: kuchanganya maelezo, shindani la uchambuzi wa stack mbili na shindani la muunganiko.
- `examples/dns_resolve.rs`: onyesho kamili la uchambuzi, kuchanganya maelezo na shindani.

## Matumizi na interface

Mfano kamili unaendeshwa hapa chini unalingana na `examples/dns_resolve.rs`:

```rust
//! Uchunguzi wa domain ya stack mbili na kuanzisha shinikizo kwa anwani zilizopatikana.
//!
//! Programu inatumia backend ya memory ya determinism: kazi moja inainua server ya majina, resolver kupitia
//! network ya kuigwa inatumia datagrams halisi, executor inasukuma saa ya kuigwa. Kwa hiyo mpangilio wa anwani zilizochapishwa kwenye
//! mfumo wowote ni sawa.
//!
//! Ikiwa `--features tcp` imewashwa, mfano pia unachunguza kupitia [`hio_dns::connect_happy`]
//! na kuunganisha: kwanza inarudia majibu ya UDP yaliyopitishwa kwa TCP, kisha inatumia shinikizo la muunganiko sawa.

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

/// Port ya muunganiko wa mfano.
const PORT: u16 = 8080;
/// TTL ya kila jibu ambalo server ya mfano inarudi.
const TTL: u32 = 60;

/// Kufungua na kubadilisha socket ya streaming isiyojibiwa.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Kujibi socket ya datagram kwenye port ya muda ya loopback.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Kuunda neno la alama za jibu, kufafanua alama ya truncation kwa chaguo.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Kurudia swali la `query`, na kufikisha jibu moja la anwani ya loopback.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT ya mwisho wa uchunguzi haihurudishi kwenye jibu.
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

/// Kuajibu `A` na `127.0.0.1`, `AAAA` na `::1`, hadi loop iachwe.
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

## Kifaa cha uchambuzi

`Resolver::resolve` inachukua thamani kwa mpangilio wa jedwali la hosts, kumbukumbu ya TTL, kuunganisha kwa kufanya, na uchunguzi wa UDP, inarudi orodha ya anwani `AddrList` ya aina iliyohitajika (`SmallVec<[IpAddr; 4]>`, anwani 1-4 za kawaida hazichukui heap). Majina ya domain yote yanabadilishwa kwa herufi ndogo na nukta ya mwisho hutoa; anwani za IP zinarudi wewe.

`Resolver::resolve_one` ni probe ya anwani moja ya synchronous kwa jedwali sawa la hosts: jina limekamilika, na entry ya jedwali inawekeza anwani moja tu ya kikundi kilichohitajika, inarudi `IpAddr` moja kwa moja, isianzishie future, inafaa kwa kuita ambao wana taarifa ya kuwahitaji anwani moja; hali nyingine zinarudi `None`, na `resolve` inakaa kuchunguza kumbukumbu na mtandao.

Inarudi `ResolveFuture`: hit ya jedwali la anwani moja inakosea ukanusho wa jina, inahifadha anwani moja tu na kuunda matokeo wakati wa polling ya kwanza, uchunguzi wa jedwali na kuunda matokeo yote vinakamishwa kwenye mkitaji; hit ya kumbukumbu au jedwali la hosts lingine linatoa matokeo sawa wakati wa polling ya kwanza; tu uchunguzi halisi unakodhiya gharama ya packing na usafirishaji, na state machine ya mtandao inapakwa kama trait object, aina ya wakati ujao haina tena parameters zake maalum.

`Resolver::resolve_auto` inatumika ikiwa feature ya `tcp` imewashwa. Kwanza inapita kwenye njia ile ile ya UDP, ikipokea alama ya truncation, inabadili kwenye uchunguzi wa TCP bila kuulizwa, na matokeo kamili yanandikwa kwenye kumbukumbu ile ile; majibu ambayo kernel inakata datagram ndefu kwenye buffer yake, isipo alama ya truncation isikae kuchambua, pia yanabadilika kwenye TCP.

`connect_happy` pia huchambua maelezo ya stack mbili kupitia `Resolver::resolve_auto`, hivyo majoibu ya UDP yaliyotomwa huchukua TCP kwanza, kisha kuingia shindani la muunganiko.

`connect_happy_with` ni umbo la jumla la mzunguko huo huo: isipokuwa kimefuta, jina la domain na msimbo wa port, inakubali pia `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`; mtaamini amuamua jinsi ya kuanzisha muungano, mshindi anarudishwa pamoja na anwani yake. `connect_happy` ni tu `dial` ya ndani inayofungua na kuchukua mtiririko wa TCP kwa kutumia `NetCore`.

`Resolver<D, C = SystemClock>` saa yake inaweza kubadilishwa. `Resolver::new` hutumia saa ya mfumo na hifadhi ya chaguo-msingi; `Resolver::with_cache` inakubali `Rc<DnsCache<C>>` yenye saa ya kibinafsi, ikiwa rahisi kwa majaribu au kushiriki matokeo yaliyopo; `core`, `cfg` na `cache` mstari kwa mstari zinahukukia kiini cha mtandao, mpangilio na hifadhi.

## Kifaa cha upakishi/utafakuzi

`QType` inawakilisha `A`, `AAAA` au `TXT`. `encode_query` inandika uchunguzi wa recursive wenye EDNS0 OPT kwenye array ya baiti 1232 ya mkitaji na kurudi urefu; `decode_reply` inathibisha namba ya transaction, biti ya jibu na pointi za kukompresa, inatoa alama ya truncation, TTL ya chini na rekodi za anwani. `decode_txt_li` inachambua rekodi za TXT za datagram ile ile.

## Kifaa cha mwongozo

`DnsCfg` inunua orodha ya server za majina, jedwali la makumbi, muda wa kupoteza kwa utafutaji mmoja na idadi ya mara za kujaribu tena. Muda wa kupoteza chaguo-msingi ni sekunde 2, na kujaribu tena mara mbili. `with_host_map` inakubali thamani yoyote inayoweza kubadilishwa kuwa `AddrList`, na `HashMap<String, Vec<IpAddr>>` pamoja na matokeo ya `parse_host_file` yanaweza kutumwa moja kwa moja.

`parse_resolv_conf` na `parse_host_file` ni vifungo vya uchambuzi wa maandishi ya kawaida, havishiki faili. `load_system_cfg` husoma faili za mfumo na hujaza mwongozo; ikiwa faili hazipo, seva ya kung'anishwa na orodha tupu ya vifaa huondolewa.

## Kifaa cha hifadhi

`DnsCache<C = SystemClock>` inahifadhi orodha ya anwani kwa kutumia `QueryKey` kufungo. `new` hutumia saa ya mfumo, `with_clock` inakubali saa ya kibinafsi; zote mbili zikiwa tayari ndani ya muktadha wa kiini huziita `enable_reclaim` kubukua kiukuu cha ukusanyaji rudi cha 1 Hz. Kiukuu hicho kinashikilia rejea dhaifu kwa kupitia `hio_exec::WeakReclaim`, haiongezi maisha ya hifadhi, hufutiliwa wakati wa `Drop`. `insert` inaandika kwa TTL ya sekunde, `get` inasoma na kusanisha mpangilio wa LRU, `evict_expired` inasafisha kilele zilizopita haraka; `now_ns`, `len` na `is_empty` hutumika kwa uangalizi.

## Kifaa cha shindani

`interleave_addr_li` huleta orodha ya maelezo lengo kwa mpangilio wa IPv6, IPv4.

`race_resolve` inatafsiri kila wakati aina mbili za maeneo. Inapo `A` ifika kwanza, `AAAA` inapata milisekondi 50 za kufuatilia; inapo `AAAA` ifika kwanza, `A` inaendelea kutumia, na kuhifadhi orodha ya kibaki cha IPv4. Baada ya kuwasha utendakazi wa `tcp`, kuna pia `race_resolve_auto` ambayo inarudi kiotomatiki kwa utafutaji wa TCP inapo matokeo ya UDP yavunjika.

`race_connect` huanzisha jaribio la muunganiko kimoja kimoja kwa nafasi yaliyotolewa, na kwanza matokeo yanayofanikiwa, ajira zingine zote zinaisha.

`connect_happy_with` inapatikana baada ya kuwasha sifa ya `tcp`, inachanganya kimefuta, mwingiliano wa anwani na ushindani wa kuanzisha muungano kuwa mtiririko mmoja; mtaamini anatoa `dial`, inarudisha muungano ulioshinda na anwani ya mshirika. `connect_happy` ni toleo la TCP la ndani, inarudisha `D::Sock` moja kwa moja.

## Maelezo ya Tathmini ya Utendaji

${ ./bench/detail.md }
