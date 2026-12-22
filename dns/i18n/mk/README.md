# hio_dns

DNS-слој за резолвирање на hio. Тој ги извршува дознавот на домени во еднојдрен асинхронилен runtime, наместо да ја фрла `getaddrinfo` оваа синхрон блокирачка повикување во пул на нишки. Сокетите се од [hio_net](https://docs.rs/hio_net), а договорот за I/O водечот е од [hio_trait](https://docs.rs/hio_trait).

Пораката за барање се запишува во фиксен бафер на стекот, а одговорот се анализира врз истиот пакет; резултатите од анализата се кешираат во јадрото според TTL, а истовремените барања за исто име испраќаат само еден мрежен пакет. Имињата со двоен стек според RFC 8305 паралелно се резолвираат за `A` и `AAAA`, а потоа врската се воспоставува со трка преку список на наизменични адреси.

По дефолт се користи само UDP. Со вклучување на `tcp` карактеристиката се додаваат `resolve_auto`, `connect_happy` и `connect_happy_with`; отсечените одговори автоматски се претвораат во TCP барања.

## Евалуација на перформанси

${ ./bench.md }

## Клучни карактеристики

- Код-декод без спојување во хип: `encode_query` го пишува прашањето во 1232-бајтен стековен масив, со EDNS0 OPT запис што декларира 1232-бајтен UDP товар; `decode_reply` го чита одговорот на месте и го префрлува OPT. Компресираните покажувачи дозволуваат само строго наназад скокање; бројот на скокања, целните граници и должината на името имаат горни граници, злонамерен цикличен покажувач дава `PointerLoop` или `MalformedPkt`.
- Компактен TTL-кеш: двонасочен LRU со фиксен горен лимит, слотовите се повторно користат од списокот на слободни слотови, а кешот престанува да расте откако ќе го достигне лимитот. Секоја ставка го бележи апсолутниот момент на истекување, а куката за чистење од 1 Hz ги отстранува истечените ставки.
- Спојување на барања во тек: истовремените барања за истото `(домен, тип)` делат еден `Notify`, само првиот повикувач пристапува до мрежата, а останатите по будењето го читаат истиот резултат. Ако лидерот биде откажан, тој сепак објавува резултат за истек на време, па подоцнежните повикувачи нема да останат суспендирани засекогаш.
- Двојно-стекоен надтресување: `AAAA` и `A` се дознаваат истовремено. Кога `A` прво ќе успее, `AAAA` добива 50 милисекунди за надтресување; кога `AAAA` прво ќе успее, `A` продолжува да дознава, бидејќи по неуспех на сите IPv6 обиди, само IPv4 листата може да се повлече. Кога една фамилија не успеа или е празна, другата продолжува да чека до сопството мрежно истекување, без рано одустнување поради неуспех на една фамилија. При поврзување, IPv6 и IPv4 се наредувани наизменично, обидите се стартуваат со интервал од 250 милисекунди; единствениот обид во тек што ќе не успеа одмах стартува следната адреса, првиот успешен поврз ќе ги откаже сите губувачки задачи и ќе ги повлече нивните сокети.
- Два патеки UDP и TCP: обичните одговори минуваат преку UDP, сокети на DNS сервери и примајки буфри се реискористуваат по сервер; кога `tcp` функцијата е вклучена и водечот го имплементира `TcpDriver`, одговори со ознака за сечење автоматски се претвораат во TCP прашања со двубајтен должински префикс.
- Системска конфигурација: `load_system_cfg` на Unix ги чита `/etc/resolv.conf` и `/etc/hosts`; на Windows го чита `%SystemRoot%\System32\drivers\etc\hosts`, и секогаш ги додава loopback адресите за `localhost`. Кога фајл ќе недостасува, се поврнува на `127.0.0.1:53` и празна табела на домени; поведението останува конзистентно во sandbox и Miri окружуванија.

## Распоред на фајлови

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` и заштита од компресирани покажувачи.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` и `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, табела на LRU-слотови и спојување на барања во тек.
- `src/resolver/`: `Resolver` — одговорна за табела на домени, кеш, UDP прашања и TCP повраток; `mod.rs` — заедничка состојба и единствено влезна точка за прашање, `future.rs` — вратен тип за подготвен или неразрешен, `udp.rs` и `tcp.rs` — соодветно два патеки за пренос.
- `src/eyeball.rs`: наизменично редење на адреси, трка при резолуција со двоен стек и трка при воспоставување врска.
- `examples/dns_resolve.rs`: целосна демонстрација на резолуција, наизменично редење на адреси и трка.

## Користење и интерфејс

Следниот целосен извршлив пример одговара на `examples/dns_resolve.rs`:

```rust
//! Дознава двостекоен домени и стартува надтресување на добиените адреси.
//!
//! Програмота работи на детерминистичен меморијски backend: една задача игра DNS сервер, резолверот преку симулиран
//! мрежно примање/праќање вистински пакети, извршувачот го движи симулираниот часовник. Затоа редоследот на испечатените адреси на било
//! платформа е ист.
//!
//! По вклучување на `--features tcp`, примерот исто така преку [`hio_dns::connect_happy`] дознава
//! и поврзува: прво преку TCP го повторува сечениот UDP одговор, потоа го применува истиот поврзувачки надтресување.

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

/// Порт на примерниот поврз.
const PORT: u16 = 8080;
/// TTL на секој одговор што го вратува примерниот сервер.
const TTL: u32 = 60;

/// Отвора и презема невезан стримсокет.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Врзува датаграмсокет на привремен loopback порт.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Конструира збор за одговорни ознаки, со опционално поставување на ознака за сечење.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Ехо на прашањето од `query`, со еден loopback одговор.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT на крајот на прашањето не се ехо-вратува во одговорот.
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

/// За `A` одговора `127.0.0.1`, за `AAAA` одговора `::1`, сè додека циклусот не се фрли.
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

## Интерфејс за резолуција

`Resolver::resolve` зема вредности во редослед: табела на домени, TTL кеш, спојување на втекст, UDP прашање; враќа листа на адреси на бараниот тип `AddrList` (`SmallVec<[IpAddr; 4]>`, обични 1–4 адреси не заземаат хип). Доменските имиња се унификано претвораат во мала буква и се отстранува последната точка; IP литерали се враќаат директно како се.

`Resolver::resolve_one` е синхронен едноадресен пробник за иста табела на домени: кога името е нормализирано и таблицата содржи само една адреса за бараната фамилија, директно враќа `IpAddr`, без конструирање на future — погоден за повикувачи што знаат дека им треба само една адреса; во останатите случаи враќа `None`, и `resolve` продолжува да бара во кеш и мрежа.

Враќа `ResolveFuture`: при погон на табела со една адреса се скока нормализацијата на името, се чува само еден адреси и се собира и враќа при прво полнење; претрага и собирање се инлайнат во повикувачот; при погон на кеш или друга табела на домени исто така директно се дава резултат при прво полнење; само навистина стартувани прашања го носат трошокот на пакување и пренос, а мрежната степенувана машина се пакува во trait object — идните типови повеќе не носат конкретни тип параметри.

`Resolver::resolve_auto` е достапен кога `tcp` функцијата е вклучена. Прво следи иста UDP патека; по примање на ознака за сечење, автоматски преминува на TCP прашање и го пишува целиот резултат во истиот кеш; одговори што јадрото ги сече преку долги датаграми во сопствениот буфер и затоа носат без ознака за сечење но не се можат да се парсираат, исто така преминуваат на TCP.

`connect_happy` исто така ги резолвира адресите со двоен стек преку `Resolver::resolve_auto`, затоа скратениот UDP-одговор прво се комплетира преку TCP, а потоа започнува трката за воспоставување врска.

`connect_happy_with` е општата форма на истиот тек: освен резолвер, домен и порт, прима и `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, при што повикот одредува како се воспоставува конекцијата; победникот се вратува заедно со неговата адреса. `connect_happy` е вградениот `dial` преку `NetCore` што отвора и презема TCP поток.

Сатот во `Resolver<D, C = SystemClock>` е заменува. `Resolver::new` користи системски сат и дефолтен кеш; `Resolver::with_cache` прима `Rc<DnsCache<C>>` со сопствен сат, за да се олесни тестирање или споделување на постојни резултати; `core`, `cfg` и `cache` ги позајмуваат мрежната јадрa, конфигурацијата и кешот соодветно.

## Интерфејс за кодирање и декодирање

`QType` означува `A`, `AAAA` или `TXT`. `encode_query` во 1232-бајтен масив на повикувачот пишува едно рекурзивно прашање со EDNS0 OPT и ја враќа должината; `decode_reply` го проверува транзакцискиот број, одговорниот бит и компресираните покажувачи, издвојувајќи ја ознаката за сечење, минималниот TTL и адресни записи. `decode_txt_li` го парсира TXT записот од истата порака.

## Интерфејс за конфигурација

`DnsCfg` ги чува листата на имиња-сервери, табелата на домови, единечниот временски истек и бројот на кругови на повторување. Подразбран временски истек е 2 секунди, со два круга повторување. `with_host_map` прифаќа секоја вредност што може да се конвертира во `AddrList`; резултатите од `HashMap<String, Vec<IpAddr>>` и `parse_host_file` може директно да се пренесат.

`parse_resolv_conf` и `parse_host_file` се функции за парсирање на обичен текст и не пристапуваат до датотечниот систем. `load_system_cfg` ги чита платформските датотеки и ја пополнува конфигурацијата; ако датотеките не постојат, ги задржува loopback-серверот и празната табела на домаќини.

## Интерфејс за кеш

`DnsCache<C = SystemClock>` чува листи на адреси клучани со `QueryKey`. `new` користи системски сат, `with_clock` прима сопствен сат; двете ја викаат `enable_reclaim` за регистрација на 1 Hz хук за повраќање кога веќе се во контекст на јадрото. Хукот држи слаба референца преку `hio_exec::WeakReclaim`, не го зголемува траењето на кешот, и се одрегистрацира на `Drop`. `insert` пишува со TTL во секунди, `get` чита и го освежува LRU редоследот, `evict_expired` веднаш ги чисти истечените ставки; `now_ns`, `len` и `is_empty` се за набљудување.

## Интерфејси за трка

`interleave_addr_li` генерира список на целни адреси со наизменични IPv6 и IPv4.

`race_resolve` паралелно решава двете фамилии на адреси. Кога `A` пристигнува прво, `AAAA` добива 50 милисекунди дофатување; кога `AAAA` пристигнува прво, `A` продолжува да работи, зачувувајќи го IPv4 резервниот лист. Кога е овозможена карактеристиката `tcp`, е достапен и `race_resolve_auto`, кој автоматски се враќа на TCP упитувања при отсекнување на UDP.

`race_connect` започнува обиди за поврзување еден по еден во дадениот интервал и, откако ќе се врати првиот успешен резултат, ги откажува останатите задачи.

`connect_happy_with` е достапен кога е вклучена `tcp` карактеристиката; ги спојува резолвирањето, наизмешувањето на адресите и трката на конекции во еден повик, при што повикот го обезбедува `dial`, враќајќи ја победничката конекција и адресата на страната. `connect_happy` е вградената TCP верзија и директно враќа `D::Sock`.

## Детали за евалуацијата на перформанси

${ ./bench/detail.md }
