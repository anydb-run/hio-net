# hio_dns

hio DNS шешу қабаты. Ол жекелең асинхронды орындалу ортасында домен атауларын іздейді, `getaddrinfo` сияқты синхронды блокланатын шақыруды шаша жиынына жібермейді. Сокектер [hio_net](https://docs.rs/hio_net) кітапханасынан, қабылдау-жіберу тірегі шарты [hio_trait](https://docs.rs/hio_trait) кітапханасынан алынады.

Сұрау хабарламасы бекітілген стек буферіне жазылады, жауап түпнұсқа хабарламаның өзінде талданады; талдау нәтижелері TTL мерзімімен өзек ішінде кэштеледі, бір атауға параллель жасалған сұрауларда желіге тек бір хабарлама жіберіледі. Қос стекті домендер RFC 8305 бойынша `A` мен `AAAA` арқылы параллель шешіледі, содан кейін алма-кезек орналасқан мекенжайлар тізімі бойынша қосылу жарысы жүргізіледі.

Әдетте тек UDP қолданылады. `tcp` мүмкіндігін қосқаннан кейін `resolve_auto`, `connect_happy` және `connect_happy_with` қосылып, қысқартылған жауаптар автоматты түрде TCP сұрауына ауысады.

## Өнімділік бағалау

${ ./bench.md }

## Негізгі ерекшеліктер

- Кучисіз қосыстыру кодекі: `encode_query` сұрақты 1232 байттық стек массивіне жазады, EDNS0 OPT жазбасы арқылы 1232 байт UDP жүктелімін мәлімдейді; `decode_reply` жауапты орынынан оқып, OPT-ті өткізіп жибереді. Қысқартылған көрсеткіштер тек қатаң артқа секіруге ғана рұқсат етіледі, секіру саны, мақсат шекарасы мен атау ұзындығы шектеулі; жаман ниетті циклдік көрсеткіштер `PointerLoop` немесе `MalformedPkt` қайтады.
- Ықшам TTL кэші: шегі бекітілген екі байланысты LRU, слоттар бос тізімнен қайта қолданылады, кэш шегіне жеткеннен кейін өспейді. Әр жазбада мерзімі өтетін нақты уақыт сақталады, 1 Hz жинау ілгегі мерзімі өткен жазбаларды тазартады.
- Орындалып жатқан сұрауларды біріктіру: бірдей `(домен, түрі)` үшін параллель сұраулар бір `Notify` объектісін бөліседі, желіге тек бірінші шақырушы шығады, қалғандары оятылғаннан кейін бір нәтижені оқиды. Жетекші жойылған кезде де уақыт аяқталу нәтижесі жарияланады, сондықтан кейін келгендер мәңгілікке ілініп қалмайды.
- Дестек жарысы: `AAAA` мен `A` бір мезгілде сұралып жатады. `A` алдымен сәтті болса, `AAAA`-ға 50 миллисекунда ұналық уақыт беріледі; `AAAA` алдымен сәтті болса, `A` іздеуді жалғастырады, себебі барлық IPv6 талқылауы жеңісінді болса, тек IPv4 тізіміне қайту мүмкін. Бір отбасы жеңісінді немесе бос болса, екінші отбасы өз іздеу уақыты өткімше күтеді, бір отбасын жеңісінін себебінен алдын ала тастамайды. Қосылым орнату кезінде IPv6, IPv4 кезектен орналастырылады, 250 миллисекунда аралықпен талқылау басталады; жалғыз жолдағы талқылау жеңісінді болса, келесі мекенжай бірден басталады, алғашқы сәтті қосылым барлық жеңілген тапсырмаларды жойып, олардың сокектерін қайтарады.
- UDP және TCP – екі жол: кәдімгі жауаптар UDP арқылы өтеді, аты анықталған сервер сокектері мен қабылдау буфері сервер бойынша қайта пайдаланылады; `tcp` қасиеті қосылған және тірек `TcpDriver`-ді іске асырған кезде, кесілген белгісі бар жауаптар автоматты түрде екі байттық ұзындық алдыны бар TCP сұрауға ауысады.
- Жүйелік баптау: `load_system_cfg` Unix-те `/etc/resolv.conf` мен `/etc/hosts` файлын оқиды; Windows-та `%SystemRoot%\System32\drivers\etc\hosts` файлын оқиды және әрқашан `localhost` loopback мекенжайын толықтайды. Файл табылмаса `127.0.0.1:53` және бос мекендер кестесіне қайтады, сандбокс пен Miri ортасында мінез-құлық бірдей сақталады.

## Файлдар орналасуы

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` және сығу көрсеткіштеріне қатысты қорғаныс.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` және `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU слоттар кестесі және орындалып жатқан сұрауларды біріктіру.
- `src/resolver/`: `Resolver` – мекендер кестесі, кеш, UDP сұрау және TCP қайтуға жауапты; `mod.rs` – ортақ жағдай мен жалғыз сұрау кірісін, `future.rs` – дайын немесе шешілмеген қайту типін, `udp.rs` және `tcp.rs` – сәйкесінше екі жолданыс жолын қамтиды.
- `src/eyeball.rs`: мекенжайларды алма-кезек орналастыру, қос стекті шешу жарысы және қосылу жарысы.
- `examples/dns_resolve.rs`: шешуді, мекенжайларды алма-кезек орналастыруды және жарысты толық көрсетеді.

## Пайдалану және интерфейс

Төмендегі толық жұмыс істейтін мысал `examples/dns_resolve.rs` файлына сәйкес келеді:

```rust
//! Дестек домен атауын шешіп, алынған мекенжайлар бойынша жарысты бастау.
//!
//! Бағдарлама детерминистік жады тірегіне ие: бір тапсырма аты анықталған сервер рөлін атқарады, шешуші жасанды
//! желі арқылы нақты дерекпакеттерді жіберіп-қабылдайды, орындаушы жасанды сағатты жылжытады. Сондықтан
//! басып шығарылған мекенжайлар реті кез келген платформада бірдей.
//!
//! `--features tcp` қосылғаннан кейін, мысал сонымен [`hio_dns::connect_happy`] арқылы шешіп қосылым
//! орнатады: ол алдымен кесілген UDP жауабын TCP арқылы қайта сұрайды, содан кейін сол қосылым жарысын қолданады.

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

/// Мысалдағы қосылымның порты.
const PORT: u16 = 8080;
/// Мысалдағы сервер қайтаратын әр жауаптың TTL-і.
const TTL: u32 = 60;

/// Байланыспаған ағым сокетін ашып, оны иемдену.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Loopback уақытша портта дегерекпакет сокетін байлау.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Жауап белгісін құру, мүмкіндікпен кесілген белгісін қою.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` сұрағын қайталап, loopback мекенжай жауабын қосып беру.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Сұрау аяғындағы EDNS0 OPT жауапта қайталанбайды.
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

/// `A`-ға `127.0.0.1`, `AAAA`-ға `::1` жауап беру, цикл тасталғанша.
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

## Шешу интерфейсі

`Resolver::resolve` – мекендер кестесі, TTL кеші, жолдағы біріктіру, UDP сұрау ретімен мәндер алады, сұраныс типіне сәйкес мекенжайлар тізімін `AddrList` (`SmallVec<[IpAddr; 4]>`, кәдімгі бір-төрт мекенжай кучі баспайды) қайтарады. Домен атаулары біркелкі кіші әріптерге айналдырылып, аяғындағы нүкте алынады; IP литералдары өзін-өзі қайтарады.

`Resolver::resolve_one` – сол мекендер кестесінің синхронды жалғыз мекенжай зонды: атау нормалданған және кесте жазбасы сұраныс отбасысының тек бір мекенжайына сәйкес келсе, тікелей `IpAddr` қайтарады, future құрмайды, тек бір мекенжай керек екенін білетін шақырушыларға ыңғайлы; қалған жағдайларда `None` қайтарады, `resolve` кеш пен желін жалғасады.

Ол `ResolveFuture` қайтарады: жалғыз мекенжай кестесі табылса атау нормальдастыру өткізіледі, тек бір мекенжай сақталып, алғашқы сұрақ кезінде құрастырылып қайтарылады, кестеге қарау мен осы құрастыру шақырушыға инлайнданған; кеш немесе басқа кесте табылса да алғашқы сұрақ кезінде тікелей нәтиже береді; нақты сұрау басталғанда ғана орау мен тасымал шығыны төленеді, ал желілік күй машинасы trait object арқылы оранады, болашақ тип оның нақты тип параметрін қамти алмайды.

`Resolver::resolve_auto` – `tcp` қасиеті қосылғанда қолжетімді. Алдымен сол UDP жолымен өтеді, кесілген белгі алынған соң автоматты түрде TCP сұрауға ауысып, толық нәтижені сол кешке жазады; ядро артық дерекпакетті өз буферіне кесіп, кесілген белгісіз бірақ шешілмейтін жауаптарды да TCP арқылы өткізеді.

`connect_happy` де қос стекті мекенжайларды `Resolver::resolve_auto` арқылы шешеді, сондықтан кесілген UDP жауабы алынса, алдымен TCP арқылы толық нәтиже алынады, содан кейін ғана қосылу жарысына өтіледі.

`connect_happy_with` — сол процестің жалпы түрі: резолвер, домендік атау және портан бөлек, `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` параметрін де қабылдайды, байланыс орнату тәсілін шақырушы айқынайды, жеңімпаз оның мекенжайымен бірге қайтарылады. `connect_happy` — `NetCore` арқылы TCP ағынын ашып, оны қабылдайтын ішкі `dial`.

`Resolver<D, C = SystemClock>` сағатын ауыстыруға болады. `Resolver::new` жүйелік сағат пен әдепкі кешенді қолданады; `Resolver::with_cache` таңдалған сағатпен `Rc<DnsCache<C>>` қабылдайды, бұл тестілеу немесе бар нәтижелерді бөлісу үшін ыңғайлы; `core`, `cfg` және `cache` сәйкесінше желілік ядроны, конфигурацияны және кешенді қысқа мерзімді иемденеді.

## Кодтау және декодтау интерфейсі

`QType` – `A`, `AAAA` немесе `TXT` түрін білдіреді. `encode_query` шақырушының 1232 байттық массивінде EDNS0 OPT бар рекурсивті сұрауды жазып, ұзындығын қайтарады; `decode_reply` өтінім нөмірін, жауап биті мен қысқартылған көрсеткіштерді тексеріп, кесілген белгіні, минималды TTL мен мекенжай жазбаларын анықтайды. `decode_txt_li` сол хабарламаның TXT жазбаларын талдайды.

## Конфигурация интерфейсі

`DnsCfg` наменодный серверлер тізімін, хост кестесін, бір реттік уақыт шектеуін және қайталау айналым санын сақтайды. Әдепкі уақыт шектеуі 2 секунд, қайталау — 2 айналым. `with_host_map` кез келген `AddrList` түріне түрленетін мәнді қабылдайды, `HashMap<String, Vec<IpAddr>>` пен `parse_host_file` нәтижелерін тікелей енгізуге болады.

`parse_resolv_conf` мен `parse_host_file` — файл жүйесіне жүгінбейтін, тек мәтінді талдайтын функциялар. `load_system_cfg` платформа файлдарын оқып, конфигурацияны толтырады; файлдар болмаса, loopback сервері мен бос хосттар кестесі сақталады.

## Кэш интерфейсі

`DnsCache<C = SystemClock>` `QueryKey` анықтаушысы бойынша мекенжай тізімін сақтайды. `new` жүйелік сағатты қолданады, `with_clock` таңдалған сағатты қабылдайды; екеуі де ядро контекстінде болғанда `enable_reclaim`-ді шақырып, 1 Hz қалпына келту хукін тіркейді. Хук `hio_exec::WeakReclaim` арқылы әлсіз сілтемеді ұстайды, кешеннің өмір сүру ұзақтығын ұзарта алмайды, `Drop` кезінде тіркеуден шығарылады. `insert` секунд деңгейіндегі TTL бойынша жазу жүргізеді, `get` оқып LRU реттілігін жаңартады, `evict_expired` мерзімі өткен жазбаларды бірден тазартып; `now_ns`, `len` және `is_empty` бақылау үшін қолданылады.

## Жарыс интерфейсі

`interleave_addr_li` IPv6 және IPv4 мекенжайларын алма-кезек орналастырып, мақсатты мекенжайлар тізімін құрады.

`race_resolve` екі адрес отбасын параллель түрде шешеді. `A` бірінші жетсе, `AAAA`-ға 50 миллисекундтық жетілу уақыты беріледі; `AAAA` бірінші жетсе, `A` жұмысын жалғастырады, IPv4 қайтару тізімін сақтайды. `tcp` мүмкіндігі қосылғанда қосымша `race_resolve_auto` ұсынылады, UDP қиып тастаған жағдайда автоматты түрде TCP сұрауына өтеді.

`race_connect` берілген аралықпен қосылу әрекеттерін бір-бірден бастайды, алғашқы сәтті нәтиже қайтарылғаннан кейін қалған тапсырмаларды тоқтатады.

`connect_happy_with` `tcp` мүмкіндігі қосылған кезде қолжетімді, резолвацияны, мекенжайларды алмастыруды және байланыс жарысын бір шақыруға біріктіреді, `dial`-ды шақырушы береді, жеңімпаз байланысты және қарсы жақ мекенжайын қайтарады. `connect_happy` — оның ішкі TCP нұсқасы, тікелей `D::Sock` қайтарады.

## Өнімділік бағалау детальдары

${ ./bench/detail.md }
