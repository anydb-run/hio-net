# hio_dns

hio-ի DNS լուծման շերտ։ Այն դոմեյնների հարցումները հաշվարկում է մեկուս ասինխրոն առաքումայում, այլևս չի արձակում `getaddrinfo`-ի նման համատեղ կանգնեցնող հանգույցները հոսքերի ավազան։ Սոքետները [hio_net](https://docs.rs/hio_net)-ից են, իսկ ընդունելու/փոխանցման մղիչի պայմանագիրը [hio_trait](https://docs.rs/hio_trait)-ից։

Հարցման հաղորդագրությունները գրվում են ֆիքսված ստեկային զանգվածաթել, պատասխանը բաժնվում է բնօրինակ հաղորդագրության վրա, իսկ բաժնման արդյունքը TTL-ով կաշ է դնվում արգելակումում, նույնանուն զուգահեռ հարցումները ցանցային հաղորդագրություն փնդում են միայն մեկ անգամ։ Կրկնակի ստվեր դոմենները RFC 8305-ով զուգահեռ բաժնվում են `A` և `AAAA` տիպերով, ապա փոխգործնակի հասցեների ցուցակով մրցավազքային միացում է հաստատվում։

Գործնականում միայն UDP-ն է օգտագործվում։ Երբ ընդգրկվում է `tcp` բնութագիրը, ավելանում են `resolve_auto`, `connect_happy` և `connect_happy_with`-ը, իսկ հատված պատասխաններն ավտոմատորեն փոխարինվում են TCP հարցումներով։

## Կատարվածության գնահատական

${ ./bench.md }

## Կենտրոնական առանձնահատկություններ

- Դիմահաշվե շարժակային կոդավորում/առաձևեցում՝ `encode_query`-ը հարցը գրում է 1232 բայթանոց շտաբի զանգված, EDNS0 OPT գրառմամբ, որը նշանակում է 1232 բայթանոց UDP բեռ։ `decode_reply`-ը հարաբերական դիրքում կարդում է պատասխանը և անտեսում է OPT-ն։ Սեղմված ցուցիչները թույլ են տալիս միայն խիստ հետադիմ անցումներ, իսկ անցումների քանակը, նպատակային սահմանները և անվան երկարությունը սահմանափակված են։ Ոճով ցիկլային ցուցիչները տալիս են `PointerLoop` կամ `MalformedPkt`։
- Փաթեթաձև TTL կաշ. Ֆիքսված վերին սահմանով կրկնակի շղթայով LRU, բջիջները վերօգտագործվում են ազատ շղթայից, կաշը սահմանին հասնելուց հետո չի մեծանում։ Յուրաքանչյուր մուտք գրանցում է բացարձակ ամրագրման պահ, իսկ 1 Hz վերադարձման փականը մաքրում է ամրագրված մուտքերը։
- Ուղևորվող հարցումների միավորում. նույն `(դոմեն, տիպ)`-ի զուգահեռ հարցումները բաժանում են մեկ `Notify` կառույց, միայն առաջին կանչողը ցանց է դիմում, իսկ մյուսները արթնումից հետո կարդում են նույն արդյունքը։ Ձեկավարի ընդհատման դեպքում անհապաղ արդյունք է հրապարակվում, և հետագա կանչողները չեն կարող հավերժ ընկել։
- Կրկնակի կույկի մրցավազա՝ միաժամանակ հարցնել `AAAA` և `A`։ `A`-ն առաջինն ավարտելիս `AAAA`-ն ստանում է 50 միլիվայրկյան ընտելու ժամանակ։ `AAAA`-ն առաջինն ավարտելիս `A`-ն շարունակում է հարցումը, քանի որ բոլոր IPv6 փորձերի անհաջողությունից հետո մնում է միայն IPv4 ցուցակը։ Մեկ ցանցի անհաջողություն կամ դատարկ լինելիս մյուս ցանցը շարունակում է սպասել իր հարցման ժամանակավաղումին, չի լքում առաջատար ձևով մեկ ցանցի անհաջողության պատճառով։ Կապի ստեղծման ժամանակ IPv6, IPv4 հերթականությամբ կարգադրվում են, փորձերը մեկնարկվում են 250 միլիվայրկյանից մեկնարկով։ Երբ միակ ընթացք փորձը մերժվում է, անմիջապես մեկնարկում է հաջորդ հասցեը։ Առաջին հաջող կապը դադարեցնում է բոլոր ձախողված խնդիրները և ապափափում է դրանց սոքետները։
- UDP և TCP ճանապարհներ՝ զուտ պատասխանները անցնում են UDP-ով, անունների սերվերի սոքետները և ստացման զանգումները վերաօգտագործվում են սերվերով ըստ անհատական։ `tcp` հատկանիշը միացված լինելիս և մղիչի կողմից `TcpDriver` իրականացված լինելիս, կտրտվածության թվանշանով պատասխանները ավտոմատ փոխարինվում են երկբայթանոց երկարության թվանշանով TCP հարցումներով։
- Համակարգի կարգավորում՝ `load_system_cfg`-ը Unix-ում կարդում է `/etc/resolv.conf` և `/etc/hosts`։ Windows-ում կարդում է `%SystemRoot%\System32\drivers\etc\hosts` և միշտ հանդիսավորում է `localhost`-ի հետադիմ հասցե։ Ֆայլի բացակայության դեպքում վերադարձում է `127.0.0.1:53` և դատարկ հյուրատիրոջ ցուցակ, ճարպիչ և Miri միջավայրերում վարվածքը մնում է միանշանակ։

## Ֆայլերի դասավորություն

- `src/codec.rs`. `QType`, `encode_query`, `decode_reply`, `DnsReply` և սեղմված ցուցիչների պաշտպանություն։
- `src/conf.rs`. `DnsCfg`, `parse_resolv_conf`, `parse_host_file` և `load_system_cfg`։
- `src/cache.rs`. `DnsCache`, `QueryKey`, LRU բջիջների աղյուսակ և ուղևորվող հարցումների միավորում։
- `src/resolver/`՝ `Resolver`-ը պատասխանատու է հյուրատիրոջ ցուցակի, պահպանման, UDP հարցումների և TCP վերադարձի համար։ `mod.rs`-ը՝ ընդհանուր վիճակ և միակ հարցման մուտք, `future.rs`-ը՝ պատրաստի կամ չհաշված վերադարձ տեսակ, `udp.rs` և `tcp.rs`՝ համապատասխանաբար երկու փոխանցման ճանապարհ։
- `src/eyeball.rs`. Հասցեների փոխգործնակություն, կրկնակի ստվեր բաժնման մրցավազք և միացման մրցավազք։
- `examples/dns_resolve.rs`. Արդյունավոր ցուցադրում բաժնման, հասցեների փոխգործնակության և մրցավազքի։

## Օգտագործում և ինտերֆեյս

Ցանկալիս արդյունավոր գործարկվող օրինակը համապատասխանում է `examples/dns_resolve.rs`-ին.

```rust
//! Լուծել կրկնակի կույկի դոմեյն և իրականացնել ստացած հասցեների մրցավազա։
//!
//! Վերապահելը աշխատում է որոշիչ հիշողության հետևանքային միջավայրի վրա՝ մեկ խնդիր խաղում է անունների սերվեր, լուծիչը սիմուլյացիայով
//! ցանցային փոխանցմամբ իրական տվյալներ, վարչիչը տեղաշարժում է սիմուլյացիոն ժամանակը։ Այսպիսով, տպագրված հասցեների հերթականությունը բոլոր
//! հարթակներում նույնն է։
//!
//! `--features tcp` միացնելուց հետո օրինակը նաև [`hio_dns::connect_happy`] միջոցով լուծում
//! և կապ է ստեղծում՝ ըստ փոփոխված UDP պատասխանի համար TCP-ով նորից փորձել, ապա նույն կապի մրցավազան։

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

/// Օրինակի կապի թվանշան։
const PORT: u16 = 8080;
/// Օրինակի սերվերի կողմից վերադարձված յուրաքանչյուր պատասխանի TTL։
const TTL: u32 = 60;

/// Բացել և վերցնել անպայմանված հոսքային սոքետ։
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Հետադիմ ժամանակավոր թվանշանին կապել տվյալների սոքետ։
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Կառուցել պատասխանի թվանշանը, պատահական կտրտվածության թվանշանով։
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Անդրադարձնել `query`-ի հարցը, կցելով մեկ հետադիմ հասցե պատասխան։
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Հարցման ավարտի EDNS0 OPT-ն չի անդրադարձվում պատասխանում։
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

/// `A`-ի համար պատասխանել `127.0.0.1`-ով, `AAAA`-ի համար՝ `::1`-ով, մինչև ցիկլը փափթվի։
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

## Բաժնման հատված

`Resolver::resolve`-ը հաշվարկում է հյուրատիրոջ ցուցակի, TTL պահպանման, ընթացքի միավորման, UDP հարցման հերթականությամբ, վերադարձնում է հարցման տեսակի հասցեների ցուցակ՝ `AddrList` (`SmallVec<[IpAddr; 4]>`, խոշորը մեկ-որս հասցեներ չեն գրավում շարժակ)։ Դոմեյնները միաժամանակ նվազագիծ են և վերջի կետը հեռու է գնում։ IP արտահայտումները ուղիղ վերադարձվում են իրենք։

`Resolver::resolve_one`-ը նույն հյուրատիրոջ ցուցակի համատեղ մեկ հասցե փորձիչ է։ Անունը արդեն նորմալիզացված է և ցուցակի գրառումը մեկ ցանցի միայն մեկ հասցե է ուղարկում, ուղիղ վերադարձնում է `IpAddr`, առանց future կառուցելու, հարմար է այն հրավիրողների համար, որոնք գիտեն, որ օգտագործում են մեկ հասցե։ Մյուս դեպքերում վերադարձնում է `None`, և `resolve`-ը շարունակում է ստուգել պահպանումը և ցանցը։

Այն վերադարձնում է `ResolveFuture`՝ մեկ հասցե հյուրատիրոջ ցուցակի հայտնաբերումը սեղմում է անունի նորմալիզացիան, պահպանում է միայն մեկ հասցե և առաջին քայլում հաշվարկում ու վերադարձնում, ցուցակի ստուգումն ու այդ հաշվարկը միանում են հրավիրողի ներս։ Պահպանման կամ մյուս հյուրատիրոջ ցուցակի հայտնաբերումը նույնպես առաջին քայլում ուղիղ տալիս է արդյունքը։ Միայն իրական հարցման մեկնարկն է պարտադրում փաթեթավորման և փոխանցման ծախս, իսկ ցանցի վիճակային մեքենան փարեթ ոբյեկտ է փաթեթավորված, ինչը նշանակում է, որ ապագայի տեսակը արդեն չի կրում նրա կոնկրետ տեսակային պարամետրը։

`Resolver::resolve_auto`-ը հասանելի է `tcp` հատկանիշը միացնելիս։ Այն ըստ իսկապես նույն UDP ճանապարհով, կտրտվածության թվանշան ստանալուց հետո ավտոմատ անցնում է TCP հարցման և ամբողջական արդյունքը գրում է նույն պահպանման մեջ։ Երբ միջուկը չափազուց տվյալները կտրատում է իր զանգումը, չունենալով կտրտվածության թվանշան, բայց չկարողանալով լուծել պատասխանը, նույնպես անցնում է TCP-ով։

`connect_happy`-ը նույնպես փոխադարձ բաժնում է կրկնակի ստվեր հասցեներ `Resolver::resolve_auto`-ով, ուստի կրճատված UDP պատասխանները նախ ավարտվում են TCP-ով, ապա անցնում միացման մրցավազք։

`connect_happy_with`-ը նույն գործընթացի ընդհանուր ձևն է. բացի լուծիչից, դոմենի անունից և կոնդակից, ընդունում է նաև `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`-ը, որտեղ կանչողը որոշում է, թե ինչպես հաստատել կապը, իսկ հաղթողը և նրա հասցեն վերադարձվում են միասին։ `connect_happy`-ը միայն ներքին `dial` է, որը `NetCore`-ով բացում և ստանձնում է TCP հոսքը։

`Resolver<D, C = SystemClock>`-ի ժամացույցը կարելի է փոխարինել։ `Resolver::new`-ը օգտագործում է համակարգային ժամացույց և նախնական քեշ. `Resolver::with_cache`-ը ընդունում է ինքնափոխ ժամացույցով `Rc<DnsCache<C>>`-ը, ինչը հարմար է փորձարկման կամ գոյություն ունեցող արդյունքների շատրվելու համար. `core`-ը, `cfg`-ը և `cache`-ը համապատասխանաբար փոխառեն ցանցային միջուկը, կարգավորումը և քեշը։

## Կոդավորման/հակաքոդավորման հատված

`QType`-ը նշանակում է `A`, `AAAA` կամ `TXT`։ `encode_query`-ը հրավիրողի 1232 բայթանոց զանգումում գրում է EDNS0 OPT ունեցող ռեկուրսիվ հարցում և վերադարձնում երկարությունը։ `decode_reply`-ը ստուգում է գործարանի թիվը, պատասխանի բիտը և սեղմված ցուցիչները, գործում է կտրտվածության թվանշանը, նվազագույն TTL-ը և հասցե գրառումները։ `decode_txt_li`-ը լուծում է նույն խառը տվյալների TXT գրառումները։

## Կարգավորման հատված

`DnsCfg`-ը պահպանում է անվան սերվերների ցանկը, հոսթների աղյուսակը, մեկանգամյա ժամանակի անցման սահմանը և կրկնելու ցիկլերի քանակը։ Նախապես որոշված ժամանակի անցումը՝ 2 վայրկյան, կրկնումը՝ երկու ցիկլ։ `with_host_map`-ը ընդունում է ցանկացած արժեք, որը կարելի է փոխարկել `AddrList`-ի, `HashMap<String, Vec<IpAddr>>`-ը և `parse_host_file`-ի արդյունքները կարելի է ուղղակիորեն փոխանցել։

`parse_resolv_conf` և `parse_host_file` զուտ տեքստային բաժնման ֆունկցիաներ են, որոնք չեն դիմում ֆայլային համակարգի։ `load_system_cfg`-ը կարդում է պլատֆորմի ֆայլերը և լցնում կարգավորումներ. ֆայլերի բացակայության դեպքում պահում է պետական սերվերն ու դատարկ համակարգիչների աղյուսակը։

## Կաշի հատված

`DnsCache<C = SystemClock>`-ը հասցեների ցուցակները պահպանում է `QueryKey` բանալիով։ `new`-ը օգտագործում է համակարգային ժամացույց, `with_clock`-ը ընդունում է ինքնափոխ ժամացույց. երկուսն էլ, երբ արդեն ներքին համատեքստում են, կանչում են `enable_reclaim`-ը՝ գրանցելու 1 Hz վերագրման լիք։ Լիքը `hio_exec::WeakReclaim`-ով ունի թույլ հղում և չի երկարեցնում քեշի կյանքը, `Drop`-ի դեպքում ջնջվում է։ `insert`-ը գրում է վարքական TTL-ով, `get`-ը կարդում է և թարմացնում LRU հերթականությունը, `evict_expired`-ը անմիջապես մաքրում է ժամկետանցված գրանցումները. `now_ns`-ը, `len`-ը և `is_empty`-ը ծառայում են հսկողության համար։

## Մրցավազքի հատված

`interleave_addr_li`-ը փոխադարձաբար IPv6, IPv4 հերթականությամբ մշակում է թիրախային հասցեների ցուցակը։

`race_resolve`-ը զուգահեռ բացահայտում է երկու հասցեների ընտանիքի հասցեները։ `A`-ն առաջինը հասնելիս `AAAA`-ն ստանում է 50 միլիվայրկյան լրացուցիչ ժամանակ, `AAAA`-ն առաջինը հասնելիս `A`-ն շարունակում է աշխատել՝ պահպանելով IPv4 հետ վերադարձի ցանկը։ `tcp` առանձնահատկությունը ակտիվացնելիս տրամադրվում է նաև `race_resolve_auto`, որն UDP կտրվածքի դեպքում ավտոմատ հետ վերադառնում է TCP հարցման։

`race_connect`-ը տրված միջակայքով առանձին-առանձին սկսում է միացման փորձեր, առաջին հաջող արդյունքի հետադարձումից հետո զրկում է մնացած անոցները։

`connect_happy_with`-ը հասանելի է `tcp` բնութագրի ընդգրկման դեպքում. լուծումը, հասցեների փոխադարձ փորձը և կապի մրցավազքը միավորվում են մեկ կանչում, որտեղ `dial`-ը մատուցվում է կանչողի կողմից, իսկ վերադարձվում են հաղթող կապը և հակադիր կողմի հասցեն։ `connect_happy`-ը նրա ներքին TCP տարբերակն է, որը ուղղակիորեն վերադարձնում է `D::Sock`-ը։

## Կատարվածության գնահատման մանրամասներ

${ ./bench/detail.md }
