# hio_dns

hio DNS аңлату катламы. Ул бер үзәкле асинхрон runtime-та домен исеме соравларын бетерә, `getaddrinfo` кебек синхрон блокланган чакыруларны эшләр пулына ташламай. Сокетлар [hio_net](https://docs.rs/hio_net) дан алына, җибәрү/аулау драйвер контракты [hio_trait](https://docs.rs/hio_trait) дан алына.

Сорав пакеты турыста билгеләнгән стак буферына яза, җавап шул ук пакет өстендә анализлана; анализ нәтиҗәләре TTL буенча төп эчке кэштә саклана, бер исемле параллель соравлар барысы да бер генә сәгать пакетын җибәрә. Ике стаклы доменнар RFC 8305 буенча `A` һәм `AAAA` параллель чиелә, аннары аралаш адрес исемлеге белән тоташу ярышына керә.

Башлангыч режимда UDP гына кулланыла. `tcp` мөмкинлеге ачылгач, `resolve_auto`, `connect_happy` һәм `connect_happy_with` өстәлә; киселгән җаваплар автоматик рәвештә TCP сорауларына күчә.

## Җитештерүчәнлекне бәяләү

${ ./bench.md }

## Төп мөмкинлекләр

- Хипсыз кодлау/декодлау: `encode_query` соравны 1232 байтлы стек массивына яза һәм EDNS0 OPT языгы аша 1232 байт UDP йөкләмәсен белдерә; `decode_reply` җавапны урынында укый һәм OPT-ны үтә. Компрессия указательлары арыкка гына күчә ала, күчеш саны, максат чикләре һәм исем озынлыгы чикләнгән; яман әйләнә указатель `PointerLoop` яки `MalformedPkt` бирә.
- Тыгыз TTL кэш: турыста чикләнгән ике яклы LRU, слотлар буш исемлектән кабат кулланыла, кэш чиккә җиткәч өстәлми. Хәр керем абсолют истәргәч вакытны тора, 1 Hz кайтару хуксы истәргән керемнәрне чистарта.
- Бара торган соравларны берләштерү: бер `(домен, тип)` параллель соравлары бер `Notify` уртак куллана, бары тик беренче чакыручы сәгатькә керә, калган чакыручылар уятылганнан соң шул ук нәтиҗәне укый. Җитәкче cancel ителгәндә дә вакыт чыгу нәтиҗәсе таратыла, соңрак килүчеләр мәңге тукталмас.
- Ике-stack ярыш: `AAAA` һәм `A` бер үк вакытта сорала. `A` беренче уңышлы булганда `AAAA` 50 миллисекундлык ярыш вакыты ала; `AAAA` беренче булганда `A` дәвам итә, чөнки барлык IPv6 тырышлары уңышсыз булгач бары тик IPv4 исемлеге кала. Бер family уңышсыз яки буш булганда икенче family үз сорав вакыты беткәнче көтә, бер family уңышсызлыгы артык иртә ташлап калмый. Бәйләнеш урнаштырганда IPv6, IPv4 алмашып терелә, 250 миллисекунд аралык белән тырышу башлана; бердәнбер эшләп торган тырышу уңышсыз булганда икенче адрес тотрында башлана, беренче уңышлы бәйләнеш барлык җиңелешкән эшләрне бетерә һәм аларның сокетын кире ала.
- UDP һәм TCP ике юл: гади җаваплар UDP аша бара, исамагы сокеты һәм кабул буферы серверлар буенча кабатлана; `tcp` feature ачык булса һәм драйвер `TcpDriver` реализацияләсә, truncate билгесе белән җавап автоматик ике байтлы озынлык алгысы белән TCP соравына үзгәрә.
- Систем конфигурациясе: `load_system_cfg` Unix-та `/etc/resolv.conf` һәм `/etc/hosts` укый; Windows-та `%SystemRoot%\System32\drivers\etc\hosts` укый һәм һәрвакыт `localhost` өчен loopback адресын өсти. Файллар юк булганда `127.0.0.1:53` һәм буш хост исемлегенә кире бара, сандык һәм Miri тирә-юнь шартларында хәрәкәт бер үк кала.

## Файл дүзелеше

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` һәм кыскарту укышларыннан саклану.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` һәм `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU слот таблицасы һәм бара торган соравларны берләштерү.
- `src/resolver/`: `Resolver` — хост исемлеге, кэш, UDP соравлары һәм TCP кире кайту өчен җаваплы; `mod.rs` — уртак хәл һәм бер сорав керү ноктасы, `future.rs` — әзер яки көтүдәге кайту типлары, `udp.rs` һәм `tcp.rs` — аерым ике транспорт юллары.
- `src/eyeball.rs`: адресларны аралаш куйу, ике стаклы чиеләү ярышы һәм тоташу ярышы.
- `examples/dns_resolve.rs`: чиеләү, адресларны аралаш куйу һәм ярышның тулы күрсәтмәсе.

## Куллану һәм интерфейс

Түбәндәге тулы эшләнә торган мисал `examples/dns_resolve.rs` файлына туры килә:

```rust
//! Бер ике-stack доменны аңлап, алынган адреслар аша ярыш башлау.
//!
//! Программа детерминистик мемория backend-та эшли: бер эш исамагы ролен ала, резолвер симуляцияле
//! челтәр аша чын датаграммалар җибәрә/аула, executor симуляцияле сәгатьне алга этерә. Шунлыктан чыгарылган адрес тәртибе теләсә кайсы
//! платформадан бәйсез бер үк.
//!
//! `--features tcp` ачылганнан соң, мисал шулай ук [`hio_dns::connect_happy`] аша аңлап
//! һәм бәйләнеш урнаштыра: ул башта TCP аша truncate булган UDP җавапны кабат итә, аннан соң шул ук бәйләнеш ярышын куллана.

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

/// Мисал бәйләнеше өчен порт.
const PORT: u16 = 8080;
/// Мисал сервер җибәргән һәр җавапның TTL-е.
const TTL: u32 = 60;

/// Байланмаган stream сокетын ачып, аны үз аста алыштыру.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Loopback вакыты port-та datagram сокетын бәйләү.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Җавап билгеләр сүзен төзелү, truncate билгесен сайлап кую.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` соравының questionsын кире кайтара, loopback адрес җавабы белән.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Сорав ахырындагы EDNS0 OPT җавапка кире кайтмый.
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

/// `A` өчен `127.0.0.1` җавап бирә, `AAAA` өчен `::1` җавап бирә, цикл ташланганчыга кадәр.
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

## Чиеләү интерфейсы

`Resolver::resolve` хост исемлеге, TTL кэш, эштәге берләштерү, UDP сорав тәртибендә кыйммәт ала, сорав типын адрес исемлеге `AddrList` (`SmallVec<[IpAddr; 4]>`, гади бер-дүрт адрес хип тотмый) кайтарды. Домен исеме барлыкка кечкенә хәрефкә әйләндерелә һәм ахырындагы нокта алына; IP литерал үзен кайтарды.

`Resolver::resolve_one` — шул ук хост исемлеген синхрон бер адрес пробесы: исем нормализацияләннән һәм исемлекте бер генә сорав family адресына карата бәйләнгән булганда турыдан `IpAddr` кайтара, future төзелми, бер генә адрес кирәклеген белгән чакыручы өчен якты; калган очракларда `None` кайтара, `resolve` кэш һәм челтәр белән дәвам итә.

Ул `ResolveFuture` кайтарды: бер адреслы хост исемлеккә тиек исем нормализациясен үтә, бары тик бер адресны саклый һәм беренче poll-та җыелып кайтарды, таблица тикшерү һәм бу җыелу чакыручыга inline ителә; кэш яки калган хост исемлеккә тиекләр дә беренче poll-та турыдан нәтиҗә бирә; чын сорав җибәрелгәндә генә boxing һәм транспорт чыгым түлләнә, һәм челтәр хәл машинасы trait object буларак boxланды, киләчәк тип аның конкрет тип параметрын тотмый.

`Resolver::resolve_auto` `tcp` feature ачык булганда ярдәм итә. Ул башта шул ук UDP юл аша бара, truncate билгесен алганнан соң автоматик TCP соравына үтә һәм тулы нәтиҗәне шул ук кэшкә яза; ядро артык озын датаграмманы үз буферына кисеп, truncate билгесез булса да аңлатылмый торган җавапларны шулай ук TCP аша җибәрә.

`connect_happy` шулай ук `Resolver::resolve_auto` аша ике стаклы адресларны чиелә, шуңа күрә киселгән UDP җавабы башта TCP аша тултырыла, аннары тоташу ярышына керә.

`connect_happy_with` — шул ук процессның гомуми формасы: парсер, домен һәм порттан тыш, ул `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` кабул итә, бәйләнешне ничек урнаштырырга чакыручы ягыннан бәйле; җиңүче үз адресы белән бергә кайтарыла. `connect_happy` — `NetCore` аша TCP агымын ачып алып баручы төп `dial`.

`Resolver<D, C = SystemClock>` сагаты алыштырырга мөмкин. `Resolver::new` систем сагатын һәм төп кэшне куллана; `Resolver::with_cache` үзәк сагатлы `Rc<DnsCache<C>>` кабул итә, тестлау яки барып килгән нәтиҗәләрне уртаклау өчен җайлы; `core`, `cfg` һәм `cache` аерым-аерым сыйлып үзәген, конфигурацияне һәм кэшне үз итә.

## Кодлау-сүләү интерфейсы

`QType` `A`, `AAAA` яки `TXT` аңлата. `encode_query` чакыручының 1232 байтлы массивында EDNS0 OPT белән рекурсив сорав язды һәм озынлыкны кайтарды; `decode_reply` транзакция номерын, җавап битен һәм компрессия указательларын тикшерә, truncate билгесен, минималь TTL һәм адрес языкларын чыгара. `decode_txt_li` шул ук пакетның TXT языкларын аңлый.

## Бастыру интерфейсы

`DnsCfg` исем серверлары исемлеген, хостлар таблицасын, бер тапкыр таймаутны һәм кабатлау әйләнешләре санын саклый. Килешү буенча таймаут 2 секунд, ике кабатлау әйләнеше. `with_host_map` `AddrList`-ка әйләндерелергә мөмкин булган теләсә нинди кыйммәтне кабул итә, `HashMap<String, Vec<IpAddr>>` һәм `parse_host_file` нәтиҗәсен турыдан-туры тапшырырга була.

`parse_resolv_conf` һәм `parse_host_file` таза текст анализ функцияселәре, файл системасына керми. `load_system_cfg` платформа файлларын укый һәм бастыруга тутыра; файллар юк булганда циклик сервер һәм буш хост таблицасы саклана.

## Кэш интерфейсы

`DnsCache<C = SystemClock>` `QueryKey` ачкычы буенча адреслар исемлеген саклый. `new` систем сагатын куллана, `with_clock` үзәк сагатны кабул итә; икесе дә үзәк контекстка инде кергәндә `enable_reclaim` чакырып 1 Hz ысулы җыю хукъасын теркәтә. Хукъа `hio_exec::WeakReclaim` аша зәгыйфь референция тота, кэш гомерен озайтмый, `Drop` вакытында ташлана. `insert` секунд дәрәҗәсендәге TTL буенча яза, `get` укып LRU тәртибен яңартыла, `evict_expired` гадәттәге элементларны шунда ук тазарта; `now_ns`, `len` һәм `is_empty` күзәтү өчен кулланыла.

## Ярыш интерфейсы

`interleave_addr_li` IPv6, IPv4 алышкан рәвештә максат адрес исемлеген җыя.

`race_resolve` ике гаилә адресларын параллель рәвештә чишә. `A` беренче килгәндә, `AAAA` 50 миллисекунд куып җитү вакыты ала; `AAAA` беренче килгәндә, `A` эшләвен дәвам итә, IPv4 резерв исемлеген саклый. `tcp` мөмкинлеге кушылгач, `race_resolve_auto` да тәкъдим ителә, ул UDP киселгәндә автоматик рәвештә TCP сорауга күчә.

`race_connect` бирелгән аралык белән алыш-балаш тоташу сынауларын башлата, беренче уңышлы нәтиҗә кайтканнан соң калган бурычларны cancel итә.

`connect_happy_with` `tcp` мөмкинлеге ачылганда кулланырга мөмкин; парсыллау, адресларны катнаштыру һәм бәйләнеш көрәшен бер чакыруда берләштерә, чакыручы `dial` тәэмин итә, җиңүче бәйләнешне һәм каршы як адресын кайтара. `connect_happy` — аның төп TCP версиясе, турыдан-туры `D::Sock` кайтара.

## Җитештерүчәнлекне бәяләү детальләре

${ ./bench/detail.md }
