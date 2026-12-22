# hio_dns

hio DNS чечүү катламы. Ал бир ядролуу async иштетүүчүдө домен атын издөөнү аткарып, `getaddrinfo` сыяктуу синхрондук блоктоочу чакырууну кайрадан поток пулуна ыргытпайт. Сокеттер [hio_net](https://docs.rs/hio_net) менен жеткирилет, жөнөтүү-алуу драйверинин келишими [hio_trait](https://docs.rs/hio_trait) менен аныкталат.

Издөө пакети бекилген стак буферге жазылат, жооп ошол эле пакеттин ичинде чечилет; чечүү жыйынтыгы TTL боюнча ядро ичинде кэштелет, бир атка параллел издөөлөр бир гана тармак пакети жөнөтөт. Дубал-стек домендер RFC 8305 боюнча `A` жана `AAAA` параллелдүү чечилет, андан соң аралаш дареке тизмеси менен жарыштырып байланыш түзүлөт.

Баштапкы абалда UDP гана колдонулат. `tcp` мүмкүнчүлүгү ишктенгенден кийын `resolve_auto`, `connect_happy` жана `connect_happy_with` кошулат, кесилген жооптор автоматтык түрдө TCP сурамдарына которулат.

## Өнүмдүүлүк баалоо

${ ./bench.md }

## Негизги өзгөчөлөр

- Жекелүү эмес коддоо-чечүү: `encode_query` суроону 1232 байттык стак-массивине жазып, 1232 байттык UDP жүктөмүн билдирүүчү EDNS0 OPT жазуусун кошот; `decode_reply` жоопту жеринде окуп, OPT'tу өткөрөт. Кысуу көрсөткүчү гана кыймыл артка секирүүгө уруксат алат, секирүүлөрдүн саны, максат чектери жана ат узундугу чектелген; жамандыктык циклдүү көрсөткүч `PointerLoop` же `MalformedPkt` берет.
- Компакттуу TTL кэши: бекилген чектүү эки тараптуу LRU, слоттор бош тизмеден кайра колдонулат, кэш чекке жеткенде өсүүдө токтойт. Ар бир жазуу абсолюттук өтүү убактын белгилейт, 1 Hz жыйноо хуку өткөн жазуларды тазалайт.
- Жолдогу издөөлөрдү бириктирүү: бир эле `(домен, тип)` үчүн параллел издөөлөр бир `Notify`'ни бөлүшөт, биринчи чакыруучу гана тармака чыгат, калгандар оятылгандан кийин ошол эле жыйынтыкты окушат. Лидер жок болсо, убакыт чегинен өтүү жыйынтыгы жарыяланат, кийинки чакыруучулар түбөлүккө кармоогон калбайт.
- Эки-стек жарышы: `AAAA` менен `A` бир убакта суралат. `A` алгач ийгиликтүү болсо `AAAA` 50 миллисекунддук куугунуу убактысын алат; `AAAA` алгач ийгиликтүү болсо `A` издөөнү улантат, анткени бардык IPv6 аракеттери жетишсиз болсо гана IPv4 тизмеси кайтаруу катары калат. Бир үй-бүлө ийгиликсиз же бош болсо экинчи үй-бүлө өзүнүн издөө timeout'una чейин күтө берет, бир үй-бүлөнүн ийгиликсиздиги менен алдын ала таштабайт. Байланыш түзүүдө IPv6, IPv4 аралаш сарыктоо менен 250 миллисекунддук аралыкта аракеттер башталат; бирден учурдагы аракет ийгиликсиз болсо кийинки дарек дароо башталат, биринчи ийгиликтүү байланыш бардык жетишсиз тапшырмаларды жокко чыгарып алардын сокеттерин кайтарат.
- UDP жана TCP эки жол: кадимки жооптор UDP аркылуу өтөт, аты берилген сервердин сокеттери жана кабыл алуу буферлери сервер боюнча кайра колдонулат; `tcp` өзгөчөлүгү ачылган жана драйвер `TcpDriver`'ди иштеткенде кесилген белгиси бар жооптор автоматтык түрдө эки байттык узундук алдысы бар TCP сурамына өтөт.
- Системалык конфигурация: `load_system_cfg` Unix'tе `/etc/resolv.conf` жана `/etc/hosts`'ту окуп, Windows'tе `%SystemRoot%\System32\drivers\etc\hosts`'ту окуп, ар дайым `localhost` үчүн loopback даректи кошуп берет. Файл табылбаса `127.0.0.1:53` жана бош мезб таблицасына кайтарат, sandbox жана Miri чөйрөсүндө жүрүм-турум туруктуу калат.

## Файл жайгашуусу

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` жана кысылган көрсөткүч коргоосу.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` жана `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU слоттор табиги жана жолдогу издөөлөрдү бириктирүү.
- `src/resolver/`: `Resolver` мезб таблицасын, кэшти, UDP сурамдарын жана TCP кайтарууну камсыз кылат; `mod.rs` жалпы абалды жана бирдиктүү сурам кирүү чекитин, `future.rs` даяр же чечилбөөнүн кайтарым түрүн, `udp.rs` жана `tcp.rs` эки транспорт жолун бөлүп көрсөтөт.
- `src/eyeball.rs`: дареке аралаштыруу, эки стек чечүү жарышы жана байланыш жарышы.
- `examples/dns_resolve.rs`: чечүүнү, дареке аралаштырууну жана жарыштырууну толук көрсөтүү.

## Колдонуу жана интерфейс

Төмөндөгү толук иштөөчү мисал `examples/dns_resolve.rs`'ке туура келет:

```rust
//! Эки-стек домен атын чечип, табылган даректер үчүн жарыш баштайт.
//!
//! Программа детерминисттик ышкыраң арткада иштейт: бир тапшырма аты
//! берилген серверди ойноп чыгарат, чечүүчү симуляцияланган тармак аркылуу чыныгы датаграммаларды жөнөтүп-алат, аткаруучу симуляцияланган саатты алга жылдырат. Ошондуктан чыгарылган даректердин
//! тартиби каалаган платформада бирдей.
//!
//! `--features tcp` ачылганда мисал да [`hio_dns::connect_happy`] аркылуу чечип
//! байланыш түзөт: ал кесилген UDP жоопторду TCP менен кайра аракет кылат, андан кийин ошол эле байланыш жарышын колдонот.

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

/// Мисал байланыштын порту.
const PORT: u16 = 8080;
/// Мисал сервердин ар бир жообунун TTL.
const TTL: u32 = 60;

/// Байланбаган stream сокетти ачып алмашат.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Loopback убактылуу портто датаграм сокет байланышат.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Жооп белги сөзүн куруйт, кааласа кесүү белгисин коёт.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` суроосун кайра чыгарып, бир loopback дарек жообун кошот.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Сурамынын аягындагы EDNS0 OPT жоопто кайра чыгарылбайт.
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

/// `A` үчүн `127.0.0.1` менен, `AAAA` үчүн `::1` менен жооп берет, цикл жокко чыкканга чейин.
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

## Чечүү интерфейси

`Resolver::resolve` мезб таблицасы, TTL кэши, учурдагы бириктирүү, UDP сурамынун тартиби менен маанини алып, сурам түрүнүн дарек тизмесин `AddrList` (`SmallVec<[IpAddr; 4]>`, кадимки 1-4 дарек жекени ээлбейт) кайтарат. Домен аттары бирдиктүү кичине тамгаларга айланып, аягындагы чекит өчүрүлөт; IP литереалдар өзүнөн кайтарылат.

`Resolver::resolve_one` ошол эле мезб таблицасынын синхрондук бир-дарек текшерүүсү: ат айкалыштырылган жана жазуу бир гана сурам үй-бүлөсүнүн дарегине дал келгенде `IpAddr` түз кайтарылат, future курулбайт, бир гана дарек керектигин билген чакыруучуларга ыңгайлуу; калган учурларда `None` кайтарылат, `resolve` кэши жана тармакты улантат.

Ал `ResolveFuture` кайтарат: бир-дарек мезб таблицасы дал келсе ат айкалыштыруу өткөрүлөт, бир гана дарек сакталып биринчи poll учурунда чогултулуп кайтарылат, таблица окуп-чогултуу чакыруучуга инлайнделет; кэш же башка мезб таблицасы дал келсе да биринчи poll учурунда түздөн-түз натыйжа берилет; чындыгында сурам башталгандан гана жактоо жана транспорт чыгымды төлөйт, жана тармак машинасы trait object аркылуу жакталат, келечек тип анын конкреттүү тип параметрин эми көргүзбөйт.

`Resolver::resolve_auto` `tcp` өзгөчөлүгү ачылганда жеткиликтүү. Ал биринчи ошол эле UDP жолун колдонот, кесилген белгини алгандан кийин автоматтык түрдө TCP сурамына өтөт жана толук натыйжаны ошол эле кэшине жазат; ядро өткөн датаграмманы өз буферине чейин кесип, кесүү белгиси жок болгону менен чечүүбүстүү жооптор да TCP жолго өтөт.

`connect_happy` ошондой эле `Resolver::resolve_auto` аркылуу эки стек дареке чечет, ошондуктан кесилген UDP жооптору алгач TCP менен толукталып, андан кийин байланыш жарышына кирет.

`connect_happy_with` — ошол эле процесстин жалпы формасы: чечкиндөөчү, домен жана порттон башка, `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` да кабыл алат; байланышты кантип түзүүнү чалуучу тарап чечет, жеңүүчү анын дареги менен бирге кайтарылалат. `connect_happy` — `NetCore` аркылуу TCP агымын ачып, аны өзүнө алган ички `dial` гана.

`Resolver<D, C = SystemClock>` деген сааты алмаштырылуучу. `Resolver::new` системалуук саатты жана баштапкы кэшти колдонот; `Resolver::with_cache` өзүнчө саат менен `Rc<DnsCache<C>>` кабыл алат, тесттөөгө же бардагы натыйжаларды бөлүшүүгө ыңгайлуу; `core`, `cfg` жана `cache` тириктирүүчү, конфигурация жана кэшти өзүнчө-өзүнчө алышат.

## Коддоо-декоддоо интерфейси

`QType` `A`, `AAAA` же `TXT` көрсөтөт. `encode_query` чакыруучунун 1232 байттык массивинде EDNS0 OPT'туу рекурсивдүү сурамды жазып узундукту кайтарат; `decode_reply` иш-аракет номерин, жооп биттерин жана кысуу көрсөткүчтөрүн текшерип, кесүү белгин, минималдуу TTL жана дарек жазууларын алат. `decode_txt_li` ошол эле пакеттин TXT жазууларын чечет.

## Конфигурация интерфейси

`DnsCfg` аталган серверлер тизмесин, түп маалыматтар таблицасын, бир чектөөлүү убакытты жана кайталоо айланууларынын санын сактайт. Ыңгайлуу чектөө 2 секунд, кайталоо эки айла болот. `with_host_map` `AddrList` ге айлануучу каалаган маанини кабыл алат, `HashMap<String, Vec<IpAddr>>` жана `parse_host_file` жыйынтыктары түз өткөрүлө алат.

`parse_resolv_conf` жана `parse_host_file` таза текстти чечүү функциялары, файл системасына кирбейт. `load_system_cfg` платформанын файлын окуп, конфигурацияга толтурат; файл жок болсо loopback сервер жана бош hosts табиги калат.

## Кэш интерфейси

`DnsCache<C = SystemClock>` дареги тизмесин `QueryKey` ачкычы боюнча сактайт. `new` системалуук саатты колдонот, `with_clock` өзүнчө саат кабыл алат; экөө ядро контекстине киргенде `enable_reclaim` чакырып 1 Гц калыбына келтирүү хукун каттайт. Хук `hio_exec::WeakReclaim` аркылуу алсызсылыкка ээ болуп, кэштин жашоосун узартпайт, `Drop` учурунда каттоодон чыгарылат. `insert` секунддук TTL менен жазат, `get` окуп LRU ырааттуулугун жаңылайт, `evict_expired` өтмөк каттарды дароо тазалайт; `now_ns`, `len` жана `is_empty` байкоо үчүн колдонулат.

## Жарыш интерфейси

`interleave_addr_li` IPv6, IPv4 аралаш ирет менен максат дареке тизмесин түзөт.

`race_resolve` эки адрес курамын параллелдүү чечет. `A` алгач чечилсе, `AAAA` га 50 миллисекунд кууган убакыт берилет; `AAAA` алгач чечилсе, `A` иштөөнү улантат, IPv4 куткаруу тизмесин сактайт. `tcp` өзгөчөлүгү иштетилгенде `race_resolve_auto` да жеткиликтүү болот — UDP үзгүлтүк болгондо TCP сурамдарына автоматтык түрдө кайра өтөт.

`race_connect` берилген аралык менен байланыш аракеттерин бирден баштайт, биринчи ийги жыйынтык келгенде калган тапшырмалар жок кылынат.

`connect_happy_with` `tcp` мүмкүнчүлүгү ишктенгенде колдонулат, чечүүнү, дареги кыйшаштырып, байланыш түзүү жарышын бир чакырууга бириктирет, `dial` чалуучу тараптан берилет, жеңген байланыш жана каршы дареги кайтарылалат. `connect_happy` анын ички TCP версиясы, түздөн-түз `D::Sock` кайтарат.

## Өнүмдүүлүк баалоо деталдары

${ ./bench/detail.md }
