# hio_dns

Қабати ҳалли DNS дар hio. Он дар муҳити асинхронии ягона ядро пурсиши номи домэинро анҷом медиҳад ва дигар зангиши синхронии бозгаштандаи `getaddrinfo`-ро ба пули ресивҳо намерасонад. Сокетҳо аз [hio_net](https://docs.rs/hio_net) меоянд ва шартномаи ронандаи фиристодан ва қабул аз [hio_trait](https://docs.rs/hio_trait) мебошад.

Паки супориш ба буфери стекии муқаррарӣ навишта мешавад ва ҷавоб ҳамон ҷо, дар асоси паки аслӣ таҳлил карда мешавад; натиҷаҳои таҳлил бо TTL дар ядро кэш карда мешаванд ва супоришҳои муваззони якном танҳо як паки шабакавӣ мефиранд. Номи доменҳои ду-стекӣ мувофиқи RFC 8305 бо таҳлили мувозии `A` ва `AAAA` таҳлил карда мешаванд, сипас бо рӯйхати навбатишии суратҳо рақобати сохтани пайвастагӣ иҷро мешавад.

Дар ҳолати пешфарз танҳо UDP истифода мешавад. Баъди фаъол кардани хусусияти `tcp`, `resolve_auto`, `connect_happy` ва `connect_happy_with` илова мешаванд ва ҷавобҳои буридашуда бо таври худкор ба саволҳои TCP табдил дода мешаванд.

## Баҳогузии корсамарӣ

${ ./bench.md }

## Хусусиятҳои асосӣ

- Кодбаркунӣ ва кодбаромакунӣ бе пайвасти дар хотира: `encode_query` саволро дар массиви 1232 байтии дар стек менависад, ба он рекорди EDNS0 OPT-ро илова мекунад, ки ҳаҷми борбарии UDP-ро 1232 байт эълон мекунад; `decode_reply` ҷавобро ҷойиваш мехонад ва OPT-ро мегузаронад. Pointer-ҳои фиҳрӣ танҳо ҷаҳиши қатъан ба пасо мегиранд; шумораи ҷаҳишҳо, сарҳади ҳадаф ва дарозии ном меҳуд мекунанд, pointer-ҳои доиравиёнаи бадният хатои `PointerLoop` ё `MalformedPkt` медиҳанд.
- Кэши зичи TTL: LRU-и дузанҷирӣ бо сарҳоди муқаррарӣ, ҷойҳо аз занҷири озод такрор истифода мешаванд ва кэш ба чегарасофдида дигар афзун намешавад. Ҳар як қулла лаҳзаи мутлақи саромадшавиро сабт мекунад, қӯқи ҷамъоварии 1 Hz қуллаҳои саромадаро тоза мекунад.
- Якҷоякунии супоришҳои дар роҳ: супоришҳои муваззони як `(ном, намуд)` як `Notify`-ро иштирок мекунанд, танҳо аввалин корбар ба шабака дастрасӣ мекунад, боқимонда корбарон баъд аз обоншавӣ натиҷаи якнавро мегиряд. Вақте роҳбар бекарор карда шуд, натиҷаи охиршуда низ эълон мешавад, охиррасидони ҳариги дар монда намемонанд.
- Мусоибати ду стек: ҳамзамон `AAAA` ва `A`-ро меҷӯяд. Вақте `A` аввал муваффақ бошад, `AAAA` 50 миллисонияи паҳлӯравӣ мегирад; вақте `AAAA` аввал муваффақ бошад, `A` давом мекунад, зеро пас аз нокомии ҳамаи кӯшишҳои IPv6 танҳо рӯйхати IPv4 барои бозгашт мемонад. Вақте ки як гурӯҳ ноком ё холӣ бошад, дигар гурӯҳ то даккии пурсиши худ давом мекунад ва аз нокомии як гурӯҳ ғайрат намекунад. Дар вақти барқароркунӣ, бо тартиби навбатии IPv6, IPv4, кӯшишҳо бо фосилаи 250 миллисония оғоз мешаванд; агар танҳо як кӯшиши дар роҳ ноком бошад, фавран суроғаи навбатӣ оғоз мешавад; аввалин пайвастагии муваффақ ҳамаи вазифаҳои нокомро бекор карда сокети онҳоро бармегардонад.
- Ду роҳи UDP ва TCP: ҷавобҳои оддӣ аз роҳи UDP мегузаранд, сокети серверҳои номигӯйӣ ва буфери қабул барои ҳар сервер такроран истифода мешаванд; агар хусусияти `tcp` фаъол бошад ва ронанда `TcpDriver`-ро амалӣ кунанд, ҷавобҳои бо нишонаи буридашуда худ ба пурсиши TCP бо пешниши ду байтӣ дарозӣ табдил меёбанд.
- Конфигурацияи системӣ: `load_system_cfg` дар Unix файлҳои `/etc/resolv.conf` ва `/etc/hosts`-ро мехонад; дар Windows `%SystemRoot%\System32\drivers\etc\hosts`-ро мехонад ва ҳамеша суроғаи loopback-и `localhost`-ро илова мекунад. Вақте файл вуҷуд надошта бошад, ба `127.0.0.1:53` ва рӯйхати холӣ бозгашт мекунад; рафтор дар муҳити sandbox ва Miri якхела нигоҳ дошта мешавад.

## Ҷойгиршавии файлҳо

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` ва ҳимояи нишондиҳандаҳои фуккшуда.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` ва `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, ҷадвали ҷойҳои LRU ва якҷоякунии супоришҳои дар роҳ.
- `src/resolver/`: `Resolver` – масъули рӯйхати мизонҳо, кэш, пурсиши UDP ва бозгашти TCP; `mod.rs` – ҳолати умумӣ ва ягона дарёзи пурсиш, `future.rs` – навъи баргаштӣ омода ё нофаъол, `udp.rs` ва `tcp.rs` – мувофиқан ду роҳи интиқол.
- `src/eyeball.rs`: навбатишии суратҳо, рақобати таҳлили ду-стекӣ ва рақобати пайвастагӣ.
- `examples/dns_resolve.rs`: намои пурраи таҳлил, навбатишии суратҳо ва рақобат.

## Истифода ва интерфейс

Намунаи пурра ва иҷрошавандаи зер ба `examples/dns_resolve.rs` мувофиқ аст:

```rust
//! Номи домэини ду стекро ҳал карда, бо суроғаҳои гиридашуда мусоибатро оғоз мекунад.
//!
//! Барномаро дар бекенди хотираи детерминистӣ иҷро мекунад: як вазифа нақши сервери номигӯйиро мебозад, ҳалкунанда тавассути симуллятсияи
//! шабака даграммаҳои воқеиро мефиристад ва меқабул мекунад, иҷрокунанда сониқҳои моҳуросӣ-ро пеш мекушояд. Бинобар ин тартиби суроғаҳои чопшуда дар ҳама
//! платформаҳо якхела аст.
//!
//! Пас аз фаъол кардани `--features tcp`, намуна тавассути [`hio_dns::connect_happy`] ҳал карда
//! пайвастагиро барқарор мекунад: аввал ҷавобҳои буридаи UDP-ро тавассути TCP такрор мекунад, баъд ҳамаи пайвастагии ҳамон мусоибатро истифода мебарад.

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

/// Порти пайвастагии намунавӣ.
const PORT: u16 = 8080;
/// TTL-и ҳар як ҷавоби сервери намунавӣ.
const TTL: u32 = 60;

/// Сокети ҷараёни банднокардаро кушода ва ба идорагирӣ мегирад.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Сокети даграммагӣ-ро ба порти мувақтагии loopback банд мекунад.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Калими нишонаҳои ҷавобро месозад, эҳтимол нишонаи буридашударо мекӯшояд.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Саволи `query`-ро такрор карда, ҷавоби суроғаи loopback-ро илова мекунад.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT дар охири пурсиш дар ҷавоб такрор намешавад.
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

/// Ба `A` – ҷавоби `127.0.0.1`, ба `AAAA` – ҷавоби `::1` медиҳад, то давра партофта шавад.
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

## Рӯйпечабии таҳлил

`Resolver::resolve` тавассути рӯйхати мизонҳо, кэши TTL, муттаҳидкунии дар роҳ ва пурсиши UDP қиматро мегирад, рӯйхати суроғаҳои навъи даъошударо `AddrList` (`SmallVec<[IpAddr; 4]>`, як то чор суроғаи оддӣ ҷойгоҳи динамикӣ ишғол намекунанд) бармегардонад. Номи домэин ба ҳарфҳои хурд табдил дода шуда, нуқтаи охирин хориҷ мешавад; аломатҳои IP худро мустақиман бармегардонанд.

`Resolver::resolve_one` моҳри суроғаи ягонаи синхронӣ барои ҳамон рӯйхати мизонҳост: вақте ном стандартизатсия шуда бошад ва дар рӯйхат танҳо як суроғаи гурӯҳи даъошуда маъмул бошад, мустақиман `IpAddr` бармегардонад, future-и сохтӣ нест; барои даъокунандагон, ки медонанд танҳо як суроға лозим аст, мувофиқ аст; дар ҳолатҳои дигар `None` бармегардонад, ки `resolve` давомат кэш ва шабакаро меҷӯяд.

Он `ResolveFuture` бармегардонад: ҳангоми ҳити рӯйхати мизонҳои яксуроға, стандартизатсияи ном мегузарад, танҳо як суроға нигоҳ дошта мешавад ва дар аввалин poll ҷамъбаст карда бармегардад; пайдоиш ва ин ҷамъбаст ҳарду дар даъокунанда ҷойгир карда мешаванд; кэш ё рӯйхати дигар мизонҳо низ дар аввалин poll натиҷа медиҳанд; танҳо вақте ки пурсиш воқеан оғоз шавад, иҳмоли пӯшидан ва интиқол пардохта мешавад, ва холаткунии шабака тавассути trait object пӯшида мешавад, навъи оянда дигар параметри навъи мушаххашро намерасонад.

`Resolver::resolve_auto` вақте ки хусусияти `tcp` фаъол бошад, дастрас аст. Он аввал ҳамон роҳи UDP-ро меравад, пас аз гирифтани нишонаи буридашуда худ ба пурсиши TCP мегузарад ва натиҷаи пурроро дар ҳамон кэш менависад; вақте ки ядро даграммаи зиёдатӣ-ро ба буфери худ мебурад, ки нишонаи буридашуда надорад, аммо ҳал нашаванд, он низ ба TCP мегузарад.

`connect_happy` низ тавассути `Resolver::resolve_auto` суратҳои ду-стекӣро таҳлил мекунад, бинобар ин ҷавобҳои буридаи UDP аввал ба TCP пур карда, баъд ба рақобати пайвастагӣ ворид мешаванд.

`connect_happy_with` шакли умумии ҳамон раванд аст: ғайр аз ҳалкунанда, номи домен ва порт, он `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`-ро ҳам қабул мекунад, ки ҷониб даъокунанда чӣ тавр пайвастро таъмин карданро муайян мекунад, ва ғолиб бо суроғаи худ бармегардонида мешавад. `connect_happy` танҳо `dial`-и дохилӣ аст, ки бо истифода аз `NetCore` оморониши TCP-ро кушода ва ба он соҳиб мешавад.

Соати `Resolver<D, C = SystemClock>` иваз кардан мумкин аст. `Resolver::new` соати системавӣ ва кешеи пешфарзро истифода мекунад; `Resolver::with_cache` `Rc<DnsCache<C>>`-ро бо соати маъмулагардӣ қабул мекунад, барои санҷиш ё мубодилаи натиҷаҳои мавҷуда; `core`, `cfg` ва `cache` мутаносибан ядрои шабака, мувофиқат ва кешеро истифода мебаранд.

## Рӯйпечабии кодгузорӣ ва кодбарорӣ

`QType` `A`, `AAAA` ё `TXT`-ро ифода мекунад. `encode_query` дар массиви 1232 байтии даъокунанда як пурсиши рекурсивӣ бо EDNS0 OPT менависад ва дарозиро бармегардонад; `decode_reply` рақами муомиларо, битҳои ҷавоб ва pointer-ҳои фиҳрӣ-ро санҷида, нишонаи буридашударо, минималии TTL ва рекордҳои суроғаро ҷудо мекунад. `decode_txt_li` рекордҳои TXT-ро дар ҳамон пайком ҷудо мекунад.

## Рӯйпечабии содашуда

`DnsCfg` рӯйхати серверҳои номӣ, ҷадвали меҳмонҳо, маҳдудияти вақти як даъват ва шумораи даврҳои такрорро нигоҳ медорад. Маҳдудияти вақти пешфарз 2 сония, такрор ду давр аст. `with_host_map` ҳар қимматеро қабул мекунад, ки ба `AddrList` табдил дода мешавад; натиҷаи `HashMap<String, Vec<IpAddr>>` ва `parse_host_file` мустақиман гузаронида мешаванд.

`parse_resolv_conf` ва `parse_host_file` функсияҳои таҳлили матнӣ-моҳӣ ҳастанд, ба системаи файл дурнамерасанд. `load_system_cfg` файлҳои платформаиеро меонад ва содашударо пур мекунад; агар файл вуҷуд надошта бошад, сервери қубурӣ ва рӯйхати холӣ нигоҳ дошта мешавад.

## Рӯйпечабии кэш

`DnsCache<C = SystemClock>` рӯйхати суроғаҳоро бо калиди `QueryKey` нигоҳ медорад. `new` соати системавиро истифода мекунад, `with_clock` соати маъмулагардиро қабул мекунад; ҳарду ҳангоми дар контексти ядро будан `enable_reclaim`-ро барои бақайдгирии хукҳои барқароркунӣ бо 1 Hz даъо медиҳанд. Хук бо тавассути `hio_exec::WeakReclaim` ишорати заифро нигоҳ медорад ва умри кешеро дароз намерезад, дар вақти `Drop` бекор карда мешавад. `insert` бо TTL-и сониявӣ навиштан мекунад, `get` хондан ва тартиби LRU-ро навсозӣ мекунад, `evict_expired` қайдҳои мунсариҳро дар фавр тоза мекунад; `now_ns`, `len` ва `is_empty` барои мушоҳида истифода мешаванд.

## Рӯйпечабии рақобат

`interleave_addr_li` рӯйхати суратҳои мақсадро бо тартиби навбатишии IPv6, IPv4 мегузорад.

`race_resolve` ду оилаи суроҳаро параллелӣ муайян мекунад. Вақте ки `A` аввал мерасад, `AAAA` 50 миллисония вақти дарпайӣ мегирад; вақте ки `AAAA` аввал мерасад, `A` идома меёбад ва рӯйхати бозгашти IPv4 нигоҳ дошта мешавад. Баъд аз фаъол кардани хусусияти `tcp`, `race_resolve_auto` низ пешниҳод мешавад, ки дар ҳолати қатъшавии UDP ба тафтишоти TCP бозгашт мекунад.

`race_connect` кӯшишҳои пайвастагиро бо фосилаи муайян як ба як оғоз мекунад, пас аз баргашти аввалин натиҷаи муваффақ боқимонда вазифаҳоро бекарор мекунад.

`connect_happy_with` ҳангоми фаъол будани хусусияти `tcp` дастрас аст, ҳал, маҷмӯъкунии суроғаҳо ва рақобати пайвастро дар як даъо якҷоя мекунад, ки ҷониб даъокунанда `dial`-ро таъмин мекунад, ва пайвашти ғолим бо суроғаи ҷониби дигар бармегардонида мешавад. `connect_happy` варианти TCP-и дохилии он аст, ки `D::Sock`-ро мустақиман бармегардонад.

## Тафсилоти баҳогузии корсамарӣ

${ ./bench/detail.md }
