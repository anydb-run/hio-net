# hio_dns

Слой DNS-разрешения в hio. Выполняет запросы доменных имён в одноядерной асинхронной среде выполнения, не отправляя синхронные блокирующие вызовы вроде `getaddrinfo` в пул потоков. Сокеты поступают из [hio_net](https://docs.rs/hio_net), контракт драйвера отправки и приёма — из [hio_trait](https://docs.rs/hio_trait).

Пакеты запросов записываются в фиксированный стековый буфер, ответы разбираются на исходном пакете; результаты кэшируются в ядре по TTL, конкурентные запросы одного имени отправляют только один сетевой пакет. Домены двойного стека разрешаются параллельно для `A` и `AAAA` согласно RFC 8305, затем списки адресов чередуются для гонки при установлении соединения.

По умолчанию используется только UDP. При включении фичи `tcp` появляются `resolve_auto`, `connect_happy` и `connect_happy_with`, а обрезанные ответы автоматически переключаются на TCP-запрос.

## Оценка производительности

${ ./bench.md }

## Основные особенности

- Кодирование и декодирование без выделения в куче: `encode_query` записывает вопрос в стековый массив на 1232 байта и добавляет EDNS0 OPT-запись, объявляющую UDP-полезную нагрузку в 1232 байта; `decode_reply` читает ответ на месте и пропускает OPT. Указатели сжатия допускают только строго обратные переходы; число переходов, границы целевых адресов и длина имён ограничены. Злонамеренные циклические указатели приводят к `PointerLoop` или `MalformedPkt`.
- Компактный кэш TTL: двунаправленный связный LRU с фиксированным пределом, слоты переиспользуются из свободного списка, после достижения предела кэш не растёт. Каждая запись хранит абсолютное время истечения, хук освобождения с частотой 1 Гц удаляет просроченные записи.
- Объединение запросов в полёте: конкурентные запросы одного `(домен, тип)` разделяют один `Notify`; к сети обращается только первый вызывающий, остальные после пробуждения читают тот же результат. При отмене лидера публикуется результат по таймауту, чтобы поздние вызывающие не зависали навсегда.
- Гонка двух стеков: одновременные запросы `AAAA` и `A`. Если `A` получает ответ первым, `AAAA` получает 50 мс на догоняние; если `AAAA` первым, `A` продолжает запрос, поскольку после исчерпания всех попыток IPv6 остаётся только список IPv4 для отката. При сбое или пустом результате одной семьи другая продолжает ждать до собственного таймаута запроса, не сдаваясь досрочно из-за сбоя одной семьи. При установлении соединения адреса сортируются поперечно IPv6/IPv4, попытки запускаются с интервалом 250 мс; при провале единственной текущей попытки следующая запускается немедленно, первая успешная связь отменяет все проигравшие задачи и освобождает их сокеты.
- Два пути — UDP и TCP: обычные ответы идут по UDP, сокет имени-сервера и буфер приёма переиспользуются по серверу; при включённой фиче `tcp` и реализации драйвером `TcpDriver` ответы с флагом усечения автоматически переводятся в TCP-запрос с двухбайтовым префиксом длины.
- Системная конфигурация: `load_system_cfg` на Unix читает `/etc/resolv.conf` и `/etc/hosts`; на Windows — `%SystemRoot%\System32\drivers\etc\hosts`, всегда добавляя loopback-адрес `localhost`. При отсутствии файлов откатывается на `127.0.0.1:53` и пустую таблицу хостов; в песочницах и под Miri поведение одинаково.

## Размещение файлов

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` и защита от сжатых указателей.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` и `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, таблица слотов LRU и объединение запросов в полёте.
- `src/resolver/`: `Resolver` — таблица хостов, кэш, UDP-запросы и откат на TCP; `mod.rs` — общее состояние и единая точка входа для запроса, `future.rs` — возвращаемый тип (готов или в ожидании), `udp.rs` и `tcp.rs` — два транспортных пути.
- `src/eyeball.rs`: чередование адресов, гонка разрешения двойного стека и гонка при подключении.
- `examples/dns_resolve.rs`: полный пример разрешения, чередования адресов и гонки.

## Использование и интерфейс

Ниже приведён полностью исполняемый пример, соответствующий `examples/dns_resolve.rs`:

```rust
//! Разрешает двустековое доменное имя и запускает гонку для полученных адресов.
//!
//! Программа работает на детерминированном бэкенде памяти: одна задача играет
//! роль имени-сервера, резолвер обменивается реальными датаграммами через эмулированную
//! сеть, а планировщик продвигает эмулированные часы. Поэтому порядок напечатанных адресов
//!
//! После включения `--features tcp` пример также выполняет разрешение через [`hio_dns::connect_happy`]
//! При включённой фиче `--features tcp` пример дополнительно использует [`hio_dns::connect_happy`]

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

/// для разрешения и подключения: сначала TCP-повтор усечённого UDP-ответа, затем та же гонка подключений.
const PORT: u16 = 8080;
/// Порт для примера подключения.
const TTL: u32 = 60;

/// TTL каждого ответа, возвращаемого сервером в примере.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Открывает и забирает несвязанный потоковый сокет.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Связывает датаграммный сокет на временном loopback-порту.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Формирует слово флагов ответа, по желанию устанавливая флаг усечения.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Повторяет вопрос из `query` и добавляет ответ с loopback-адресом.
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

/// EDNS0 OPT в конце запроса не повторяется в ответе.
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

## Интерфейс разрешения

`Resolver::resolve` извлекает значения последовательно из таблицы хостов, кэша TTL, объединяет висящие запросы и UDP-запросы, возвращая список адресов запрошенного типа `AddrList` (`SmallVec<[IpAddr; 4]>`, обычно один–четыре адреса не размещаются в куче). Имена доменов приводятся к нижнему регистру и обрезаются от завершающей точки; IP-литералы возвращаются как есть.

`Resolver::resolve_one` — синхронный одноадресный зонд той же таблицы хостов: если имя уже нормализовано, а запись таблицы маппит лишь один адрес запрошенной семьи, возвращается `IpAddr` без построения future, что подходит для вызывающих, которым нужен только один адрес; во всех остальных случаях возвращается `None`, и `resolve` продолжает поиск в кэше и по сети.

Возвращает `ResolveFuture`: при попадании в одноадресную запись таблицы хостов нормализация имени пропускается, сохраняется лишь один адрес, и он собирается при первом опросе; и поиск по таблице, и эта сборка инлайнятся в вызывающий код; попадание в кэш или другие записи таблицы хостов аналогично дают результат при первом опросе; только реально запущенный запрос несёт накладные расходы на упаковку и передачу, причём сетевой автомат состояния упаковывается в trait object, и типу future больше не приходится нести его конкретный типовой параметр.

`Resolver::resolve_auto` доступен при включённой фиче `tcp`. Сначала идёт по тому же UDP-пути; при получении флага усечения автоматически переключается на TCP-запрос и записывает полный результат в тот же кэш; ответы, в которых ядро укоротило слишком длинную датаграмму до собственного буфера (флаг усечения при этом отсутствует, но парсинг невозможен), тоже переключаются на TCP.

`connect_happy` также использует `Resolver::resolve_auto` для разрешения адресов двойного стека, поэтому усечённый UDP-ответ сначала допрашивается по TCP, затем начинается гонка при подключении.

`connect_happy_with` — универсальная форма того же потока: помимо резолвера, домена и порта принимает `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, при этом вызывающая сторона сама решает, как устанавливать соединение; победитель возвращается вместе со своим адресом. `connect_happy` — встроенный `dial`, который через `NetCore` открывает и перехватывает TCP-поток.

Часы в `Resolver<D, C = SystemClock>` заменяемы. `Resolver::new` использует системные часы и кэш по умолчанию; `Resolver::with_cache` принимает `Rc<DnsCache<C>>` с настраиваемыми часами — удобно для тестов или повторного использования уже имеющихся результатов; `core`, `cfg` и `cache` предоставляют заимствованный доступ к сетевому ядру, конфигурации и кэшу соответственно.

## Интерфейс кодека

`QType` обозначает `A`, `AAAA` или `TXT`. `encode_query` записывает в массив из 1232 байт вызывающей стороны рекурсивный запрос с EDNS0 OPT и возвращает длину; `decode_reply` проверяет идентификатор транзакции, бит ответа и указатели сжатия, извлекает флаг усечения, минимальный TTL и адресные записи. `decode_txt_li` разбирает TXT-записи из той же пакеты.

## Интерфейс конфигурации

`DnsCfg` хранит список именованных серверов, таблицу хостов, таймаут отдельного запроса и число волн повтора. Таймаут по умолчанию — 2 секунды, две волны повтора. `with_host_map` принимает любое значение, приводимое к `AddrList`; `HashMap<String, Vec<IpAddr>>` и результат `parse_host_file` можно передавать напрямую.

`parse_resolv_conf` и `parse_host_file` — чистые функции парсинга текста без обращения к файловой системе. `load_system_cfg` читает системные файлы и заполняет конфигурацию; при отсутствии файлов сохраняются сервер на loopback и пустая таблица хостов.

## Интерфейс кэша

`DnsCache<C = SystemClock>` хранит списки адресов с ключом `QueryKey`. `new` использует системные часы, `with_clock` принимает настраиваемые; оба, находясь в контексте ядра, вызывают `enable_reclaim` для регистрации хука освобождения с частотой 1 Гц. Хук удерживает слабую ссылку через `hio_exec::WeakReclaim`, не продлевая время жизни кэша; при `Drop` хук снимается с регистрации. `insert` пишет с TTL в секундах, `get` читает и обновляет порядок LRU, `evict_expired` сразу удаляет истёкшие записи; `now_ns`, `len` и `is_empty` служат для наблюдения за состоянием.

## Интерфейс гонки

`interleave_addr_li` формирует список целевых адресов с чередованием IPv6 и IPv4.

`race_resolve` параллельно разрешает адреса двух семейств. Если `A` приходит раньше, `AAAA` получает 50 миллисекунд на догоняющую; если `AAAA` приходит раньше, `A` продолжает работу, сохраняя резервный список IPv4. При включении фичи `tcp` также предоставляется `race_resolve_auto`, который автоматически переключается на TCP-запрос при усечении UDP.

`race_connect` последовательно запускает попытки соединения с заданным интервалом; после получения первого успешного результата остальные задачи отменяются.

`connect_happy_with` доступен при включённой фиче `tcp`, объединяя резолвинг, чередование адресов и гонку подключений в единый вызов; `dial` задаётся вызывающей стороной, на выходе возвращается победившее соединение вместе с адресом противной стороны. `connect_happy` — встроенная TCP-версия, которая напрямую возвращает `D::Sock`.

## Подробные результаты оценки производительности

${ ./bench/detail.md }
