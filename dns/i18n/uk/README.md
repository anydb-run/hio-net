# hio_dns

Шар DNS-розв'язування hio. Він виконує запити доменів у одноядерному асинхронному рантаймі, тож синхронні блокуючі виклики на кшталт `getaddrinfo` більше не передаються в пул потоків. Сокети надаються [hio_net](https://docs.rs/hio_net), контракт драйверів вводу-виводу — [hio_trait](https://docs.rs/hio_trait).

Запитні пакети записуються у фіксований стек-буфер, відповідь розкодується поверх того ж пакета; результат розв'язання кешується в ядрі за TTL, а паралельні запити з однаковою назвою надсилають лише один мережевий пакет. Двосімейні домени розв'язуються паралельно `A` та `AAAA` відповідно до RFC 8305, а потім — з чергуванням адрес для гонки підключення.

За замовчуванням використовується лише UDP. Після вмикання фічі `tcp` додаються `resolve_auto`, `connect_happy` та `connect_happy_with`; обрізані відповіді автоматично перемикаються на запити TCP.

## Оцінка продуктивності

${ ./bench.md }

## Основні особливості

- Кодування/декодування без виділення в кучі: `encode_query` записує запит у масив у стеку на 1232 байти, додаючи запис EDNS0 OPT, що декларує UDP-навантаження на 1232 байти; `decode_reply` читає відповідь на місці, пропускаючи OPT. Стиснені вказівники допускають лише строго зворотні стрибки; кількість стрибків, межі цілей та довжина імен мають обмеження. Зловмисні циклічні вказівники призведуть до `PointerLoop` або `MalformedPkt`.
- Компактний кеш TTL: двоспр'яжений LRU з фіксованим лімітом; слоти перевидаються зі вільного зв'язкового списку, після досягнення межі кеш більше не розширюється. Кожен запис зберігає абсолютний час завершення дії, гачок прибирання сміття з частотою 1 Гц очищує простречені записи.
- Об'єднання запиту в дорозі: паралельні запити з тим самим `(домен, тип)` спільно користуються одним `Notify`; лише перший викликач звертається до мережі, решта після прокидання читають той самий результат. Якщо лідера скасовано, публікується результат таймауту, а запізнилі виклики не зависають безстроково.
- Гонка подвійного стека: одночасні запити `AAAA` та `A`. Якщо `A` вдається першим, `AAAA` отримує 50 мс на догану; якщо `AAAA` вдається першим, запит `A` продовжується, оскільки після провалу всіх спроб IPv6 єдиним варіантом резервного відступу лишається список IPv4. Якщо одна сім'я зазнає невдачі або виявиться порожньою, інша продовжує очікування до власного таймауту запиту, не відмовляючись достроково через невдачу окремої сім'ї. Під час встановлення з'єднання адреси чергуються IPv6/IPv4, спроби розпочинаються з інтервалом 250 мс; якщо єдина активна спроба зазнає невдачі, одразу розпочинається спроба наступної адреси. Перше успішне з'єднання скасовує всі програші задачі та повертає їхні сокети.
- Два транспортні шляхи: UDP і TCP. Звичайні відповіді йдуть через UDP; сокети DNS-серверів і буфер отримання повторювано використовуються на сервер. Якщо увімкнено функцію `tcp` і драйвер реалізує `TcpDriver`, відповіді з прапорцем обрізання автоматично перемикатимуться на TCP-запит із двобайтовим префіксом довжини.
- Системна конфігурація: `load_system_cfg` у Unix читає `/etc/resolv.conf` та `/etc/hosts`; у Windows читає `%SystemRoot%\System32\drivers\etc\hosts` і завжди додає адресу петлі `localhost`. При відсутності файлів відхиляється до `127.0.0.1:53` і порожньої таблиці хостів; поведінка залишається однаковою в пісочниці та в середовищі Miri.

## Розташування файлів

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` та захист від стислених вказівників.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` та `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, таблиця слотів LRU та об'єднання запиту в дорозі.
- `src/resolver/`: `Resolver` — відповідає за таблицю хостів, кеш, UDP-запити та TCP-відхилення; `mod.rs` — спільний стан і єдиний вхідний пункт запиту; `future.rs` — тип повернення для готового або в очікуванні; `udp.rs` і `tcp.rs` — відповідно два транспортні шляхи.
- `src/eyeball.rs`: чергування адрес, гони двосімейного розв'язання та гони підключення.
- `examples/dns_resolve.rs`: повна демонстрація розв'язання, чергування адрес і гон.

## Використання та інтерфейс

Нижче наведено повний робочий приклад, що відповідає `examples/dns_resolve.rs`:

```rust
//! Розв'язати подвійностековий домен і розпочати гонку за отриманими адресами.
//!
//! Програма працює на детермінованому бекенді в пам'яті: одне завдання виступає як DNS-сервер, розв'язувач через імітовану
//! мережу обмінюється реальними датаграмами, а виконавець просуває імітовані годинники. Тому порядок виведених адрес на будь-якій
//! платформі є однаковим.
//!
//! Після вмикання `--features tcp` приклад також через [`hio_dns::connect_happy`] розв'язує
//! і встановлює з'єднання: спочатку повторює обрізану UDP-відповідь через TCP, потім застосовує ту саму гонку з'єднання.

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

/// Порт з'єднання у прикладі.
const PORT: u16 = 8080;
/// TTL кожної відповіді, яку повертає прикладний сервер.
const TTL: u32 = 60;

/// Відкрити і взяти під контроль не зв'язаний потоковий сокет.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Зв'язати датаграмний сокет на тимчасовому порту петлі.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Сконструювати поле прапорців відповіді, за бажанням встановивши прапорець обрізання.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Віддзеркалити запит `query` і додати одну відповідь з адресою петлі.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT наприкінці запиту не віддзеркалюється в відповіді.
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

/// Відповісти `127.0.0.1` на `A` і `::1` на `AAAA`, доки цикл не буде відкинутий.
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

## Інтерфейс розв'язання

`Resolver::resolve` повертає значення за порядком: таблиця хостів, кеш TTL, згортання активних запитувань, UDP-запит. Повертає список адрес `AddrList` (`SmallVec<[IpAddr; 4]>`) запитаного типу; звичайні 1–4 адреси не займають кучу. Доменні імена уніфіковано в нижній регістр із прибраною кінцевою крапкою; IP-літерали повертаються як є.

`Resolver::resolve_one` — це синхронний одноточковий зонд в цій самій таблиці хостів: якщо імена вже нормалізовані і запис таблиці відображає лише одну адресу запитаної сім'ї, повертається `IpAddr` без побудови future — це підходить для викликаючих, яким достатньо однієї адреси; в інших випадках повертається `None`, і `resolve` продовжує пошук у кеші та в мережі.

Він повертає `ResolveFuture`: при збіганні в таблиці хостів з однією адресою пропускається нормалізація імен, зберігається лише одна адреса, і результат збирається при першому опитуванні — і пошук у таблиці, і це збирання інлайнуються в викликаючого. Збіг у кеші або в іншому записі таблиці хостів також повертає результат безпосередньо при першому опитуванні. Витрати на пакування та передачу виникають лише при фактичному запуску запиту; при цьому мережевий кінцевий автомат пакується як trait object, і тип future більше не несе його конкретний параметр типу.

`Resolver::resolve_auto` доступний, якщо увімкнено функцію `tcp`. Спочатку він проходить тим самим UDP-шляхом; отримавши прапорець обрізання, автоматично переходить на TCP-запит і записує повний результат у той самий кеш. Відповіді, які ядро обрізає до власного буфера (надмірно великі датаграми) і тому не містять прапорця обрізання, але не піддаються розбору, також переходять на TCP.

`connect_happy` також розв'язує двосімейні адреси через `Resolver::resolve_auto`, тому обрізані UDP-відповіді спочатку доповнюються через TCP, а потім входить у гони підключення.

`connect_happy_with` — узагальнена форма того самого процесу: окрім резолвера, домену та порту, вона приймає `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, де викликатор сам визначає, як встановлювати з'єднання; переможець повертається разом із його адресою. `connect_happy` — це вбудований `dial`, який відкриває та приймає TCP-потік через `NetCore`.

Годинник у `Resolver<D, C = SystemClock>` можна замінити. `Resolver::new` використовує системний годинник і кеш за замовчуванням; `Resolver::with_cache` приймає `Rc<DnsCache<C>>` із власним годинником — зручно для тестування або спільного використання наявних результатів; `core`, `cfg` та `cache` відповідно позичають мережеве ядро, конфігурацію та кеш.

## Інтерфейс кодування/розкодування

`QType` позначає `A`, `AAAA` або `TXT`. `encode_query` записує рекурсивний запит з EDNS0 OPT у масив на 1232 байти викликаючого і повертає довжину; `decode_reply` перевіряє номер транзакції, біт відповіді та стиснені вказівники, виділяє прапорець обрізання, мінімальний TTL та адресні записи. `decode_txt_li` розбирає записи TXT у тому самому пакунку.

## Інтерфейс налаштування

`DnsCfg` зберігає список name server, таблицю хостів, таймаут одного запиту та кількість циклів повторних спроб. Таймаут за замовчуванням становить 2 с, повторних спроб — два цикли. `with_host_map` приймає будь-яке значення, яке можна перетворити на `AddrList`, тому `HashMap<String, Vec<IpAddr>>` і результат `parse_host_file` можна передавати безпосередньо.

`parse_resolv_conf` та `parse_host_file` — це функції чистого текстового розбору, які не звертаються до файлової системи. `load_system_cfg` читає платформи файли і заповнює налаштування; якщо файлів немає, зберігається зворотний сервер і порожня таблиця хостів.

## Інтерфейс кешу

`DnsCache<C = SystemClock>` зберігає списки адрес із ключем `QueryKey`. `new` використовує системний годинник, `with_clock` приймає власний; обидва, якщо вже перебуває в контексті ядра, викликають `enable_reclaim` для реєстрації гачка видалення з частотою 1 Гц. Гачок утримує слабке посилання через `hio_exec::WeakReclaim`, не подовжує час життя кешу та дерегуструється при `Drop`. `insert` записує з TTL у секундах, `get` читає та оновлює порядок LRU, `evict_expired` негайно прибирає прострочені записи; `now_ns`, `len` та `is_empty` — для спостереження.

## Інтерфейс гон

`interleave_addr_li` генерує список цільових адрес у порядку чергування IPv6, IPv4.

`race_resolve` паралельно розв'язує обидві родини адрес. Якщо `A` приходить першим, `AAAA` отримує 50 мілісекунд на доганку; якщо `AAAA` приходить першим, `A` продовжує працювати, зберігаючи список резерву IPv4. Після вмикання функції `tcp` також надається `race_resolve_auto`, який автоматично переключається на запити TCP, якщо відбувається обрізання UDP.

`race_connect` запускає спроби підключення по одному з зазначеним інтервалом; після повернення першого успішного результату скасовує решту завдань.

`connect_happy_with` доступний, коли увімкнено фічу `tcp`; вона поєднує розрізнення, чергування адрес та гонку встановлення з'єднання в один виклик, де викликатор надає `dial`, а повертається переможене з'єднання разом із адресою контрагента. `connect_happy` — вбудована TCP-версія, яка безпосередньо повертає `D::Sock`.

## Деталі оцінки продуктивності

${ ./bench/detail.md }
