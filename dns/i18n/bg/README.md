# hio_dns

DNS-слоят за разрешение в hio. Извършва DNS запитвания за домейни в едноядрова асинхронна среда и вече не изпраща синхронни блокиращи извиквания като `getaddrinfo` в пул от нитове. Сокетовете идват от [hio_net](https://docs.rs/hio_net), договорите за драйвери за предаване и получаване идват от [hio_trait](https://docs.rs/hio_trait).

Заявките се записват в фиксирано стеково буфер, отговорите се декодират върху оригиналната заявка; резултатите от разрешаването се кешират в ядрото според TTL, а едновременни заявки за същото име изпращат само едно мрежово съобщение. Имената от двустак се разрешават паралелно според RFC 8305 за `A` и `AAAA`, след което се използва преплетен списък с адреси за състезание при свързване.

По подразбиране се използва само UDP. След активиране на функционалността `tcp` се добавят `resolve_auto`, `connect_happy` и `connect_happy_with`, а отрязаните отговори автоматично се превключват на TCP запитвания.

## Оценка на производителността

${ ./bench.md }

## Основни характеристики

- Кодиране и декодиране без куп: `encode_query` записва въпроса в стек масив от 1232 байта и прилага EDNS0 OPT запис, деклариращ UDP натоварване от 1232 байта; `decode_reply` чете отговора на място и пропуска OPT. Компресираният указатели допускат само строго назаднени скокове; броят на скоковете, целевата граница и дължината на името са ограничени – враждебни циклични указатели водят до `PointerLoop` или `MalformedPkt`.
- Компактен TTL кеш: двусъвръзък LRU с фиксиран максимум, слотовете се повторно използват от списък на свободни позиции; след достигане на границата кешът не се разширява. Всяка записва абсолютния момент на изтичане, хукът за събиране с честота 1 Hz премахва изтеклите записи.
- Обединяване на заявки в процес: едновременни заявки за същото `(име, тип)` споделят един `Notify`; само първият повикващ достъпва мрежата, останалите четат същия резултат след събуждане. При преустановяване на лидера се публикува резултат за изтичане на отговор – по-късните не остават вечнo блокирани.
- Състезание на двоен стек: едновременно запитване на `AAAA` и `A`. Когато `A` успее първо, `AAAA` получава 50 милисекунди догонване; когато `AAAA` успее първо, `A` продължава запитването, защото след неуспех на всички IPv6 опити единствен резерв е IPv4 списъкът. При неуспех или празнота на едно семейство другото продължава до собственото си времево изтичане, без предвременно отказване при неуспех на едно семейство. При изграждане на връзка адресите се сортират сменяно IPv6, IPv4, опитите се стартират на 250-милисекундни интервали; при неуспех на единствения в процес опит се стартира веднага следващия адрес, а първата успешна връзка отменя всички губещи задачи и освобождава техните сокети.
- Два пътя – UDP и TCP: обикновените отговори отиват по UDP, сокетът на именния сървър и буферът за получаване се използват повторно на сървър; когато е активирана характеристиката `tcp` и драйверът имплемантира `TcpDriver`, отговорите с флаг за отрязване автоматично преминават към TCP запитване с дву-байтен дължинен префикс.
- Системна конфигурация: `load_system_cfg` в Unix чете `/etc/resolv.conf` и `/etc/hosts`; в Windows чете `%SystemRoot%\System32\drivers\etc\hosts` и винаги добавя loopback адреса на `localhost`. При липса на файловете се възвръща към `127.0.0.1:53` и празна таблица с хостове; в пясъчница и Miri средата поведението остава последователно.

## Разположение на файловете

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` и защита от компресирани указатели.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` и `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU таблица със слотове и обединяване на заявки в процес.
- `src/resolver/`: `Resolver` – отговорен за таблица на хостове, кеш, UDP запитвания и TCP резерв; `mod.rs` – споделено състояние и единен вход за запитване, `future.rs` – тип на връщане за готов или изчакващ, `udp.rs` и `tcp.rs` – съответно двата пътя за транспорт.
- `src/eyeball.rs`: преплитане на адреси, състезание при разрешаване на двустак и състезание при свързване.
- `examples/dns_resolve.rs`: пълна демонстрация на разрешаване, преплитане на адреси и състезание.

## Използване и интерфейс

Следният пълноценен изпълним пример съответства на `examples/dns_resolve.rs`:

```rust
//! Разрешава двоен-стек домейн и стартира състезание с получените адреси.
//!
//! Програмата работи върху детерминистична паметна подложка: една задача играе ролята на именен сървър, resolver-ът изпраща и получава
//! реални датаграми през симулирана мрежа, а изпълнителът придвижва симулирания часовник. Следователно редът на изпечатаните адреси на всяка
//! платформа е еднакъв.
//!
//! При активирано `--features tcp` примерът също използва [`hio_dns::connect_happy`] за
//! разрешение и свързване: първо повтаря отрязан UDP отговор чрез TCP, после прилага същото състезание за свързване.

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

/// Порт за примерната връзка.
const PORT: u16 = 8080;
/// TTL за всеки отговор, върнат от примерния сървър.
const TTL: u32 = 60;

/// Отваря и поема контрол върху несвързан потоков сокет.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Свързва датаграм сокет на временен loopback порт.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Съставя знака на отговора, с възможност за поставяне флаг за отрязване.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Ехомиса въпроса от `query` и прилага един loopback адрес като отговор.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT в края на запитването не се ехомиса в отговора.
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

/// Отговаря на `A` с `127.0.0.1`, на `AAAA` с `::1`, докато цикълът не бъде изхвърлен.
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

## Интерфейс за разрешаване

`Resolver::resolve` взема стойност по реда: таблица на хостове, TTL кеш, сливане на изчакващи, UDP запитване; връща списък с адреси на заявения тип `AddrList` (`SmallVec<[IpAddr; 4]>`, обичайни 1–4 адреса не заемат куп). Домейните се нормализират към малки букви и се отстранява крайната точка; IP литерали връщат себе си директно.

`Resolver::resolve_one` е синхронен едноадресен пробник за същата таблица: когато името е вече нормализирано и записът отнася само един адрес от заявения семейство, връща директно `IpAddr`, без да изгражда future – подходящ за повикващи, които знаят, че им е нужен само един адрес; в останалите случаи връща `None` и `resolve` продължава да търси в кеша и мрежата.

Връща `ResolveFuture`: при попадане в таблица с един адрес се пропуска нормализация на името, запазва се само един адрес и се събира при първо обхождане; и търсенето и събирането се инлайнят в повикващия; попадане в кеш или други попадания в таблица също дават резултат при първо обхождане; само действително стартираното запитване изисква кутияране и транспортни разходи, а мрежовата машина на състоянието се кутияра като trait object, бъдещите типове вече не носят конкретния им тип-параметър.

`Resolver::resolve_auto` е наличен при активирана характеристика `tcp`. Първо минава през същия UDP път, при получаване на флаг за отрязване автоматично преминава към TCP запитване и записва пълния резултат в същия кеш; отговори, които ядрото отрязва до собствената си памет и следователно нямат флаг за отрязване, но не могат да се разшифроват, също преминават към TCP.

`connect_happy` също разрешава двустак адреси чрез `Resolver::resolve_auto`, затова отрязан UDP отговор първо се допълва през TCP, преди да влезе в състезанието за свързване.

`connect_happy_with` е общата форма на същия процес: освен резолвера, домейнното име и порта, приема и `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, като повикващата страна сама определя как се изгражда връзката; печелившият се връща заедно с неговия адрес. `connect_happy` е вграденият `dial`, който отваря и поема TCP потока чрез `NetCore`.

Часовникът в `Resolver<D, C = SystemClock>` е сменяем. `Resolver::new` използва системния часовник и стандартното кеш; `Resolver::with_cache` приема `Rc<DnsCache<C>>` с произволен часовник, което улеснява тестване или споделени резултати; `core`, `cfg` и `cache` заимстват съответно мрежовото ядро, конфигурацията и кеша.

## Интерфейс за кодиране/декодиране

`QType` представлява `A`, `AAAA` или `TXT`. `encode_query` записва рекурсивно запитване с EDNS0 OPT в масив от 1232 байта на повикващия и връща дължината; `decode_reply` проверява транзакционния номер, отговорния бит и компресираният указатели, извлича флага за отрязване, минималния TTL и адресните записи. `decode_txt_li` разшифровва TXT записи от същото съобщение.

## Интерфейс за конфигурация

`DnsCfg` съхранява списък със сървъри за имена, таблица на хостове, единичен таймаут и брой опити за повторение. По подразбиране таймаутът е 2 секунди, повторението е два цикъла. `with_host_map` приема всяка стойност, която може да се конвертира в `AddrList`; и `HashMap<String, Vec<IpAddr>>`, и резултатът от `parse_host_file` могат да се предадат директно.

`parse_resolv_conf` и `parse_host_file` са чисти текстови функции за разпадане и не достъпват файловата система. `load_system_cfg` четe платформените файлове и попълва конфигурацията; при липса на файлове се запазва сървър за обръщане и празна таблица с имена.

## Интерфейс за кеш

`DnsCache<C = SystemClock>` съхранява списъци с адреси, индексирани по `QueryKey`. `new` използва системния часовник, `with_clock` приема произволен часовник; и двата при наличие на ядров контекст повикват `enable_reclaim` за регистриране на хук за възстановяване с честота 1 Hz. Хукът държи слаб референс чрез `hio_exec::WeakReclaim`, не удължава живота на кеша и се отрегистрира при `Drop`. `insert` записва с TTL в секунди, `get` чете и обновява LRU реда, `evict_expired` незабавно премахва изтичащите записи; `now_ns`, `len` и `is_empty` са за наблюдение.

## Интерфейс за състезание

`interleave_addr_li` генерира целеви списък с адреси, черпейки наредно IPv6 и IPv4.

`race_resolve` извършва паралелно разрешаване на двата вида адреси. Когато `A` дойде първи, `AAAA` получава 50 милисекунди догонващо време; когато `AAAA` дойде първи, `A` продължава изпълнението, запазвайки резервния IPv4 списък. След активиране на функцията `tcp` се предлага и `race_resolve_auto`, който автоматично преминава към TCP запитване при UDP отрязване.

`race_connect` стартира опити за свързване един по един с даден интервал; след връщане на първия успешен резултат останалите задачи се преустановяват.

`connect_happy_with` е наличен при активирана функционалност `tcp`, синтезира резолюция, заплитане на адреси и състезание за връзка в едно повикване; повикващата страна осигурява `dial`, като се връща печелившата връзка заедно с адреса на противната страна. `connect_happy` е вграденият TCP вариант, който директно връща `D::Sock`.

## Подробности по оценка на производителността

${ ./bench/detail.md }
