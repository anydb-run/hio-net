# hio_dns

DNS-слой рэзалюцыі hio. Ён выконвае запыты даменаў у аднанітравым асинхронным рунтку і больш не перадае сінхронныя блакуючыя выклікі, напрыклад `getaddrinfo`, у пул нітэў. Сокеты паходзяць з [hio_net](https://docs.rs/hio_net), кантракт драйвера ўвода-вывядзення — з [hio_trait](https://docs.rs/hio_trait).

Паведамленні запытаў запісваюцца ў фіксаваны стэкавы буфер, а адказ разбіраецца непасрэдна ў зыходным паведамленні. Вынікі развязвання кэшуюцца ў межах ядра з улікам TTL, а для аднайменных паралельных запытаў у сетку адпраўляецца толькі адно паведамленне. Для двухстэкавых даменаў запыты `A` і `AAAA` развязваюцца паралельна паводле RFC 8305, пасля чаго ўсталёўваюцца злучэнні ў рэжыме гонкі з выкарыстаннем спісу чаргуемых адрасоў.

Па змаўчанні выкарыстоўваецца толькі UDP. Пасля ўключэння мадэўжы `tcp` дадаюцца `resolve_auto`, `connect_happy` і `connect_happy_with`; абрэзаныя адказы аўтаматычна пераключаюцца на TCP-запыты.

## Ацэнка выкананасці

${ ./bench.md }

## Асноўныя магчымасці

- Кадзіраванне і дыкодзіраванне без кучы: `encode_query` запісвае пытанне ў 1232-байтавы стакавы масіў і ўключае запіс EDNS0 OPT, якая абвешчвае UDP-нагрузку ў 1232 байт; `decode_reply` чытае адказ на месцы і прапускае OPT. Сціснутыя паказчыкі дазваляюць толькі строгія зваротныя пераскокі; колькасць пераскокаў, мяжа мэта і даўжыня імя абмежаваны, ворагавыя цыклічныя паказчыкі вяртаюць `PointerLoop` або `MalformedPkt`.
- Кампактны кэш TTL: двухзвязаны LRU з фіксаваным верхнім лімітам; слоты паўторна выкарыстоўваюцца са спісу вольных, а пасля дасягнення ліміту кэш не расце. Кожны запіс захоўвае абсалютны момант заканчэння тэрміну дзеяння, а хук ачысткі з частатой 1 Гц выдаляе пратэрмінаваныя запісы.
- Аб’яднанне актыўных запытаў: паралельныя запыты з аднолькавай парай `(дамен, тып)` выкарыстоўваюць адзін `Notify`. Толькі першы выклікальнік звяртаецца да сеткі, астатнія пасля абуджэння чытаюць той самы вынік. Калі лідар скасаваны, вынік па тайм-аўце ўсё роўна публікуецца, таму наступныя выклікальнікі не застануцца заблакіраванымі назаўжды.
- Двухстэкавае спабор: адначасовыя запыты да `AAAA` і `A`. Калі `A` паспяховае першым, `AAAA` атрымлівае 50 мс на дагонку; калі `AAAA` паспяховае першым, `A` працягвае запыт, бо пасля ўсіх няўдалых спроб IPv6 застаецца толькі спіс IPv4 як адкат. Калі адна сям'я не паспяхова або пустая, іншая чакае да ўласнага таймаўту запыту, не спыняючыся на раннім адмаўленні з-за адной сям'і. Пры ўстаноўцы злучэння адрасы сартуюцца па чарзе IPv6, IPv4; спробы пачынаюцца з інтэрвалам 250 мс; калі адзіная ў-токах спроба не паспяховае, наступны адрас пачынаецца неадкладна; першае паспяховае злучэнне скасоўвае ўсе пераможаныя задачі і вызваляе іх сокеты.
- Дзве сцежкі — UDP і TCP: звычайныя адказы ідуць па UDP, сокеты іменавых сэрвераў і буферы прыёму выкарыстоўваюцца паўторна для кожнага сервера; калі ўключаная функцыя `tcp` і драйвер рэалізуе `TcpDriver`, адказы з сцяжком абразання аўтаматычна пераключаюцца на TCP-запыты з двухбайтным перадстаўленнем даўжыні.
- Сістэмная канфігурацыя: `load_system_cfg` на Unix чытае `/etc/resolv.conf` і `/etc/hosts`; на Windows чытае `%SystemRoot%\System32\drivers\etc\hosts` і заўсёды дадае адрас калькавага для `localhost`. Пры адсутнасці файлаў адбываецца адкат да `127.0.0.1:53` і пустай табліцы гаспадоў; паводзіны застаюцца аднолькавымі ў асяроддзі пескаровіка і Miri.

## Размяшчэнне файлаў

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` і механізмы абароны пры апрацоўцы сціснутых паказальнікаў.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` і `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, табліца слотаў LRU і аб’яднанне актыўных запытаў.
- `src/resolver/`: `Resolver` — адказны за табліцу гаспадоў, кэш, UDP-запыты і TCP-адкат; `mod.rs` — агульны стан і адзіная ўваходная кропка запыту, `future.rs` — тып вяртання «гатовы або ў чаканні», `udp.rs` і `tcp.rs` — адпаведна дзве трансмісійныя сцежкі.
- `src/eyeball.rs`: чаргаванне адрасоў, гонка двухстэкавага развязвання і гонка ўсталявання злучэнняў.
- `examples/dns_resolve.rs`: поўная дэманстрацыя развязвання, чаргавання адрасоў і гонкі.

## Выкарыстанне і інтэрфейс

Наступны поўны прыклад, які можна запусціць, адпавядае `examples/dns_resolve.rs`:

```rust
//! Рэзалюе двухстэкавае даменнае імя і запускае спабор па атрыманых адрасах.
//!
//! Праграма працуе на дэтэрмінаваным памятавым бэкэндзе: адна задача адгуляе іменавы сервер, рэзалюер праз сімуляваную
//! сетку адпраўляе і прымае рэальныя датаграмы, выканаўчы рухаль рухае сімуляваны гадзіннік. Таму парадак выводжаных адрасаў
//! аднолькавы на любой платформе.
//!
//! Пасля ўключэння `--features tcp`, прыклад таксама праз [`hio_dns::connect_happy`] рэзалюе
//! і ўсталёўвае злучэнне: спачатку па TCP паўтарае абразаны UDP-адказ, потым ужывае тое ж самае спабор злучэння.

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

/// Порт прыкладнага злучэння.
const PORT: u16 = 8080;
/// TTL кожнага адказу, які вяртае прыкладны сервер.
const TTL: u32 = 60;

/// Адкрывае і прымае няпрывязаны патокавы сокет.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Прывязвае датаграмны сокет да часовых портаў калькавага.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Фарміруе слова сцяжкоў адказу, магчыма устаўляе сцяжок абразання.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Вяртае пытанне `query` і дадае адзін адказ з адрасам калькавага.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT у канцы запыту не вяртаецца ў адказе.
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

/// Адказвае `127.0.0.1` на `A` і `::1` на `AAAA`, пакуль цыкл не будзе скінуты.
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

## Інтэрфейс развязвання

`Resolver::resolve` бярзе значэнні па парадку: табліца гаспадоў, TTL-кэш, зліццё ў-токах запытаў, UDP-запыт, вяртае спіс адрасаў `AddrList` (`SmallVec<[IpAddr; 4]>`) патрабаванага тыпу (звычайна адзін да чатырох адрасаў не выкарыстоўваюць кучу). Дамены абавязкова пераводзяцца ў ніжні рэгістр і без канцавога кропкі; IP-літэралы вяртаюцца як ёсць.

`Resolver::resolve_one` — сінхронны аднаадрасны проб той жа табліцы гаспадоў: калі імя ўжо нармалізавана і запіс адпавядае толькі аднаму адрасу патрабаванага сямейства, вяртае `IpAddr` непасрэдна, не фарміруючы future, пасуе выклікатэлям, якім вядома, што патрэбны толькі адзін адрас; у астатніх выпадках вяртае `None`, і `resolve` працягвае праверку кэша і сеткі.

Яно вяртае `ResolveFuture`: пры трапленні ў табліцу з адным адрасам скарочваецца нармалізацыя імя, захоўваецца толькі адзін адрас і вяртальнае значэнне фармуецца пры першым апытанні; пошук у табліцы і гэтае фарміраванне абодва ўстраўваюцца ў выклікатэля; трапленне ў кэш або іншай табліцы гаспадоў таксама дае вынік непасрэдна пры першым апытанні; толькі сапраўдны запуск запыту каштуе ўпакоўку і перадачу, а сеткавы станавы аўтамат упакоўваецца як аб'ект трейту, таму future больш не нясе канкрэтны тыповы параметр.

`Resolver::resolve_auto` даступнае пры ўключанай функцыі `tcp`. Спачатку ідзе тая ж UDP-сцежка, пры атрыманні сцяжка абразання аўтаматычна пераключаецца на TCP-запыт, і поўны вынік запісваецца ў той жа кэш; датаграмы, абразаныя ядром, якія не нясуць сцяжок абразання, але не могуць быць парсаваныя, таксама ідуць па TCP.

`connect_happy` таксама развязвае двухстэкавыя адрасы праз `Resolver::resolve_auto`, таму абразаны адказ UDP спачатку дапаўняецца запытам па TCP, а затым пачынаецца гонка ўсталявання злучэнняў.

`connect_happy_with` — агульная форма таго ж працэсу: акрамя рэзалвера, дамена і порта, прымае `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, выклікальны бок вырашае, як засноўваць злучэнне, пераможца вяртаецца разам з яго адрасам. `connect_happy` — проста ўбудаваны `dial`, які праз `NetCore` адкрывае і пераймае TCP-паток.

Гадзіннік у `Resolver<D, C = SystemClock>` можна замяніць. `Resolver::new` выкарыстоўвае сістэмны гадзіннік і кэш па змаўчанні; `Resolver::with_cache` прымае `Rc<DnsCache<C>>` з уласным гадзіннікам, зручна для тэставання або абмену існуючымі вынікамі; `core`, `cfg` і `cache` асобна прымаюць у заём сеткавае ядро, канфігурацыю і кэш.

## Інтэрфейс кадавання і дэкадавання

`QType` абазначае `A`, `AAAA` або `TXT`. `encode_query` запісвае рэкурсіўны запыт з EDNS0 OPT у 1232-байтавы масіў выклікатэля і вяртае даўжыню; `decode_reply` праверяе нумар транзакцыі, біт адказу і сціснутыя паказчыкі, выконвае вымкненне сцяжка абразання, мінімальнага TTL і адрасных запісаў. `decode_txt_li` парсуе TXT-запісы таго ж паведамлення.

## Інтэрфейс канфігурацыі

`DnsCfg` захоўвае спіс сервераў імёнаў, табліцу хастоў, час чакання адной аперацыі і колькасць павторных раўндаў. Па змаўчанні час чакання — 2 секунды, павторы — два раўнды. `with_host_map` прымае любое значэнне, якое можна ператварыць у `AddrList`; вынікі `HashMap<String, Vec<IpAddr>>` і `parse_host_file` можна перадаць безпосрэнна.

`parse_resolv_conf` і `parse_host_file` — чыстыя функцыі разбору тэксту, якія не звяртаюцца да файлавай сістэмы. `load_system_cfg` чытае файлы платформы і запаўняе канфігурацыю; пры адсутнасці файлаў захоўваюцца сервер на адрасе зваротнай петлі і пустая табліца хастоў.

## Інтэрфейс кэша

`DnsCache<C = SystemClock>` захоўвае спісы адрасаў з ключом `QueryKey`. `new` выкарыстоўвае сістэмны гадзіннік, `with_clock` прымае ўласны гадзіннік; абодва пры ўваходзе ў асноўны кантэкст выклікаюць `enable_reclaim` для рэгістрацыі хука аднаўлення з частатой 1 Гц. Хук трымае слабую спасылку праз `hio_exec::WeakReclaim`, не працягвае жыццё кэшу, адрэгістроўваецца пры `Drop`. `insert` запісвае з TTL у секундах, `get` чытае і абнаўляе парадак LRU, `evict_expired` неадкладна выдаляе пратэрмінаваныя запісы; `now_ns`, `len` і `is_empty` для назірання.

## Інтэрфейс гонкі

`interleave_addr_li` стварае спіс мэтавых адрасоў, чаргуючы IPv6 і IPv4.

`race_resolve` паралельна раздзяляе адрасы абодвух сямей. Калі `A` атрыманы раней, `AAAA` атрымлівае 50 мілісекунд на дагонку; калі `AAAA` атрыманы раней, `A` працягвае выконвацца, захоўваючы рэзервовы спіс IPv4. Пасля ўключэння функцыянальнасці `tcp` таксама даступны `race_resolve_auto`, які аўтаматычна пераключаецца на запыты TCP пры абрэзе UDP.

`race_connect` запускае спробы злучэння па адной праз зададзены інтэрвал; пасля вяртання першага паспяховага выніку астатнія задачы скасоўваюцца.

`connect_happy_with` даступны пры ўключанай мадэўжы `tcp`, аб'ядноўвае рэзалюцыю, чаргаванне адрасаў і гонку злучэнняў у адным выкліку, выклікальны бок задае `dial`, вяртае пераможчае злучэнне і адрас кантрагенту. `connect_happy` — яго ўбудаваны TCP-варыянт, напрамую вяртае `D::Sock`.

## Дэталі ацэнкі выкананасці

${ ./bench/detail.md }
