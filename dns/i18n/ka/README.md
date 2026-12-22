# hio_dns

hio-ს DNS რეზოლუშენის ფენა. იგი ერთგანტის ასინქრონულ runtime-ში ასრულებს დომენის გარჩევას და აღარ გადასვამს `getaddrinfo`-ის ტიპის სინქრონულ ბლოკირებად გამოძახებას threads pool-ში. სოკეტები მოდის [hio_net](https://docs.rs/hio_net)-დან, I/O driver-ის კონტრაქტი მოდის [hio_trait](https://docs.rs/hio_trait)-დან.

ზუბდის პაკეტი იწერება ფიქსირებულ სტეკის ბუფერში, პასუხი საწყის პაკეტზე ანალიზდება; შედეგები TTL-ის მიხედვით ბირთვში იკეშებიან, ამიტომ ერთსა და იმავე სახელწოდების პარალელური მოთხოვნები მხოლოდ ერთ მარშუტულ პაკეტს გასცემენ. ორმაგი სტექის დომენი RFC 8305-ის მიხედვით პარალელურად კვავს `A` და `AAAA` ტიპებს, შემდეგ შეხურებულ მისამართთა სიაზე დაკავშირების დარბას ახორციელებს.

ნაგულისხმევად მხოლოდ UDP-ზე მიმდინარეობს. `tcp` ფიჩერის ჩართვის შემდეგ დამატებულია `resolve_auto`, `connect_happy` და `connect_happy_with`; შეკვეცილი პასუხების შემთხვევაში სისტემა ავტომატურად გადის TCP ოპერებზე.

## წარმადობის შეფასება

${ ./bench.md }

## ძირითადი მახასიათებლები

- Heap-ის გარეშე კოდირება-დეკოდირება: `encode_query` კითხვას 1232 ბაიტის სტეკის მასივში წერს და EDNS0 OPT ჩანაწერით განაცხადებს 1232 ბაიტის UDP payload-ს; `decode_reply` ადგილზე იკითხვს პასუხს და იგნორირებს OPT-ს. კომპრესიული pointer-ი მხოლოდ სტრიქტულად უკან გადახტომას იღებს; გადახტომების რაოდენობა, მიზნის საზღვრები და სახელის სიგრძე ზედა ზღვრით შეზღუდულია; მაცდური ციკლური pointer-ი `PointerLoop`-ს ან `MalformedPkt`-ს დასახელებს.
- სიმკვრივეთი TTL კეში: ფიქსირებული ზღვრის ორმაგი ბმული LRU; ოთახები თავისუფალი ბმულის ჯაჭვიდან იხმარება, კეშის ზღვრის მიაღწევის შემდეგ აღარ იზრდება. თითოეული ჩანაწერი აბსოლუტურ ამოღების წარმუხს ინახავს, 1 Hz რეკლამაციის კრჩქა ამოღებულ ჩანაწერებს წაშლის.
- მიმდინარე მოთხოვნების გაერთიანება: ერთი და იმავე `(დომენი, ტიპი)`-ს პარალელური მოთხოვნები ერთ `Notify`-ს აზიარებენ; მხოლოდ პირველი გამომწერის ხვდება ქსელს, დანარჩენი გამომწერები გამოღვიძების შემდეგ იმავე შედეგს იკითხვენ. ლიდერის გაუქმებისას ასევე გამოიყავს დროის ამოფარცილის შედეგი, მოგვიანებით მობილენები გარდამწყვეტი შეჩერებით აღარ უნდა ჩერდნენ.
- ორსტექიანიანი race: ერთდროულად `AAAA` და `A` კითხვებს ცხადებს. `A` პირველად წარმატებით დასრულდეს — `AAAA`-ს 50 მს catch-up დროს აძლევს; `AAAA` პირველად წარმატებით დასრულდეს — `A` გაგრძელებს, რადგან ყველა IPv6 ცდას წააგოთ, მხოლოდ IPv4 სია დარჩა fallback-ად. ერთი ოჯახის წაგა ან ცარილობა მეორე ოჯახს საკუთარ timeout-ს ჩაცალაქსებს, ერთ ოჯახის წაგაზე ადრეულ გაუქმებას არ ახდენს. კავშირის დროს IPv6/IPv4 ალტერნირული წესით ირიბება, 250 მს ინტერვალზე ცდილობს; ერთადერთი მიმდინარე ცდა წააგოს — მაშინვე მომდევნო მისამართს იწყებს; პირველი წარმატული კავშირი ყველა წაგებულ ამოცანას უქმდება და მათ სოკეტებს აგროვებს.
- UDP და TCP ორი მარშრუტი: ჩვეულებრივი პასუხები UDP-ით მიმდის, nameserver-ის სოკეტები და მიღების buffer-ები სერვერის მიხედვით იმხმარება; `tcp` feature-ის ჩართვით და driver-ის `TcpDriver`-ის განხორციელებით, truncation flag-ის მქონე პასუხები ავტომატურად 2 ბაიტის length prefix-ის მქონე TCP კითხვებად იქცევა.
- სისტემის კონფიგურაცია: `load_system_cfg` Unix-ზე კითხულობს `/etc/resolv.conf` და `/etc/hosts`; Windows-ზე კითხულობს `%SystemRoot%\System32\drivers\etc\hosts`, და ყოველთვის ამატებს `localhost`-ის loopback მისამართს. ფაილის გარეშე fallback `127.0.0.1:53` და ცარიელი hosts-ის ცხრილია; sandbox-ისა და Miri-ის გარემოში ქცევა ერთნაირია.

## ფაილების განლაგება

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` და შეკუმშვის საჩვენებლების დაცვა.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` და `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU ოთახთა ცხრილი და მიმდინარე მოთხოვნების გაერთიანება.
- `src/resolver/`: `Resolver` — hosts-ის ცხრილი, cache, UDP კითხვები და TCP fallback-ის პასუხისმალუ; `mod.rs` — საერთო მდგომარეობა და ერთი კითხვის შესვლის წერტილი, `future.rs` — ready ან pending დაბრუნების ტიპი, `udp.rs` და `tcp.rs` — ორივე transport-ის მარშრუტი.
- `src/eyeball.rs`: მისამართთა შეხურება, ორმაგი სტექის გარბენის დარბა და დაკავშირების დარბა.
- `examples/dns_resolve.rs`: სრული დემონსტრაცია — გარბენა, მისამართთა შეხურება და დარბა.

## გამოყენება და ინტერფეისი

შემდეგი სრულად გაშვებადი მაგალითი შეესაბამება `examples/dns_resolve.rs`:

```rust
//! ორსტექიანიანი დომენის გარჩევა და მიღებული მისამართების race-ის დაწყება.
//!
//! პროგრამა დეტერმინისტული memory backend-ზე მუშაობს: ერთი task-ი nameserver-ის როლს ასრმულებს, resolver-ი sim network-ზე
//! რეალური datagram-ებს მიიღებს/გაგზავნის, executor-ი sim clock-ს წინ აწევს. ამიტომ იმპრინტი მისამართების მიმდევრობა ყველა
//! პლატფორმაზე ერთნაირია.
//!
//! `--features tcp` ჩართვის შემდეგ, მაგალითი ასევე [`hio_dns::connect_happy`] მეშვეობით იწყებს გარჩევას
//! და კავშირს: ჯერ TCP-ით truncated UDP პასუხს ცდილობს, შემდეგ იმავე კავშირის race-ს ამყარებს.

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

/// მაგალითის კავშირის პორტი.
const PORT: u16 = 8080;
/// მაგალითის სერვერის მიერ დაბრუნებული თითოეული პასუხის TTL.
const TTL: u32 = 60;

/// მობმუნი (unbound) streaming სოკეტის გახსნა და მართვით მიღება.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// loopback-ის საშუალო (temp) პორტზე datagram სოკეტის დაბმადბა.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// პასუხის flag სიტყვის აგება, საარჩევოდ truncation flag-ის დადება.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query`-ის კითხვის echo და loopback მისამართის პასუხის დართვა.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // კითხვის ბოლოში მყოფი EDNS0 OPT პასუხში echo-ს არ ჩანს.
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

/// `A`-ს `127.0.0.1`-ს პასუხობს, `AAAA`-ს `::1`-ს, სანამ loop drop-ს არ იქნება.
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

## გარბენის ინტერფეისი

`Resolver::resolve` hosts-ის ცხრილით, TTL cache-ით, in-flight dedup-ით, UDP კითხვით თანმიმდევრობით იღებს და კითხვის ტიპის მისამართების სიას `AddrList` (`SmallVec<[IpAddr; 4]>`, ჩვეულებრივი 1–4 მისამართი heap-ს არ იყენებს) დაბრუნებს. დომენი ერთსუფთოდ ქვედა რეგისტრში იქცევა და ბოლოს წერტილი იცილება; IP literal-ები თავადვე დაბრუნდებიან.

`Resolver::resolve_one` იმავე hosts-ის ცხრილის სინქრონული ერთმისამართიანი პრობერია: სახელი უკვე ნორმალიზებულია და ჩანაწერი მხოლოდ ერთი კითხვის ოჯახის მისამართს ასახავს — პირდაპირ `IpAddr` დაბრუნება, future არ ააგებს, მომხმარებლებისთვის, რომლებიც ერთი მისამართი საკმარისია; დანარჩენ შემთხვევებში `None` დაბრუნება, `resolve` გრძელებს cache-ისა და network-ის ძიებას.

იგი `ResolveFuture`-ს დაბრუნებს: ერთმისამართიანი hosts-ის ცხრილის hit-ზე სახელის ნორმალიზაცია გატარდება, მხოლოდ ერთი მისამართი იწერება და პირველი poll-ის დროს ააგება-დაბრუნება ხდება, ცხრილის ძიება და ეს აგება მწოდანს inline-ში ჩამისულდება; cache ან დანარჩენი hosts-ის hit-ი ასევე პირველი poll-ზე პირდაპირ შედეგს აძლევს; მხოლოდ რეალური კითხვის დაწყებაზე ხდება boxing და transport-ის ხარჯი, და network-ის state machine trait object-ში იboxing-დება, მომავლის ტიპი მის კონკრეტულ ტიპის პარამეტრს არ ატანს.

`Resolver::resolve_auto` `tcp` feature-ის ჩართვასთან ხელმისაწვდომია. იგი ჯერ იმავე UDP მარშრუტს მივლის, truncation flag-ის მიღებაზე ავტომატურად TCP კითხვაზე გადამისვლას და სრულ შედეგს იმავე cache-ში წერს; kernel-ის მიერ ზედმეტი datagram-ის საკუთარ buffer-ში კვეთვა, truncation flag-ის გარეშე, მაგრამ unparsable პასუხი, ასევე TCP-ზე გადადის.

`connect_happy` ასევე `Resolver::resolve_auto`-ს მეშვეობით აკვავებს ორმაგი სტექის მისამართებს, ამიტომ მკვეთრი UDP პასუხები ჯერ TCP-ით დასრულდება, შემდეგ გადავა დაკავშირების დარბაზე.

`connect_happy_with` იმავე პროცესის განზოგადებული ფორმაა: გარდა რეზოლვერის, დომენისა და პორტის, იღებს `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` — მომწოდებელი განისაზღვრავს კავშირის დაყენების მეთოდს, ხოლო გამარჯვებული ბრუნდება მისი მისამართის თანა. `connect_happy` არის ჩაშენებული `dial`, რომელიც `NetCore`-ის მეშვეობით ხსნის და აგებს TCP დინებებს.

`Resolver<D, C = SystemClock>`-ში საათი შეცვლადია. `Resolver::new` იყენებს სისტემურ საათსა და ნაგულისხმევ ქეშს; `Resolver::with_cache` იღებს მომხმარებლის მიერ განსაზღვრული საათის `Rc<DnsCache<C>>`-ს, რაც გამოცდებისთვის ან არსებული შედეგების გაზიარებისთვის სასარგებლოა; `core`, `cfg` და `cache` შესაბამისად იღებენ (borrow) ქსელურ ბირთვს, კონფიგურაციასა და ქეშს.

## კოდირების/დეკოდირების ინტერფეისი

`QType` `A`, `AAAA` ან `TXT`-ს ასახავს. `encode_query` მწოდნის 1232 ბაიტის მასივში EDNS0 OPT-ის მქონე რეკურსიულ კითხვას წერს და სიგრძეს დაბრუნებს; `decode_reply` transaction ID-ს, response bit-ს და compression pointer-ებს აშკლიალებს, truncation flag-ს, minimal TTL-ს და მისამართის ჩანაწერებს ამოწმებს. `decode_txt_li` იმავე datagram-ის TXT ჩანაწერებს პარსავს.

## კონფიგურაციის ინტერფეისი

`DnsCfg` ინახავს nameserver-ების სიას, ჰოსტების ცხრილს, ერთჯერად timeout-სა და retry-ების რაოდენობას. ნაგულისხმევი timeout არის 2 წამი, ხოლო retry-ების რაოდენობა — ორი რაუნდი. `with_host_map` იღებს ნებისმიერ მნიშვნელობას, რომლის გარდაქმნაც `AddrList`-ად შეიძლება; `HashMap<String, Vec<IpAddr>>` და `parse_host_file`-ის შედეგი პირდაპირ შეიძლება გადაეცეს.

`parse_resolv_conf` და `parse_host_file` ზუსტ ტექსტურ ანალიზის ფუნქციებია, ფაილური სისტემისკენ არ მიდიან. `load_system_cfg` კითხულობს პლატფორმის ფაილებს და კონფიგურაციაში შეიყვანება; ფაილების არარსებობისას loopback სერვერი და ცარიელი მასპინძელთა ცხრილი ინახება.

## კეშის ინტერფეისი

`DnsCache<C = SystemClock>` ინახავს მისამართების სიას `QueryKey`-ის გასაღებით. `new` იყენებს სისტემურ საათს, `with_clock` იღებს მომხმარებლის მიერ განსაზღვრულ საათს; ორივე, ბირთვულ კონტექსტში ყოფნისას, მოიწოდებს `enable_reclaim`-ს 1 Hz დაბრუნების hook-ის რეგისტრაციისთვის. hook-ი `hio_exec::WeakReclaim`-ის მეშვეობით ქმნის სუსტ რეფერენსს, არ აგრძელებს ქეშის სიცოცხლეს და `Drop`-ის დროს გააქვს. `insert` წერს წამიანი TTL-ით, `get` კითხულობს და ახლებულებს LRU თანმიმდევრობას, `evict_expired` აუყოვნებლივ წაშლის ამოვლენილ ჩანაწერებს; `now_ns`, `len` და `is_empty` გამოიყენება მონიტორინგისთვის.

## დარბის ინტერფეისი

`interleave_addr_li` IPv6-ის, IPv4-ის შეხურული თანმიმდევრობით ქმნის სამიზნე მისამართთა სიას.

`race_resolve` პარალელურად ამუშავებს ორი ოჯახის მისამართებს. როცა `A` პირველი მოდის, `AAAA`-ს ეძლევა 50 მილიწამი დაეწიოს; როცა `AAAA` პირველი მოდის, `A` აგრძელებს მუშაობას და ინახავს IPv4 fallback სიას. `tcp` feature-ის ჩართვისას ასევე ხელმისაწვდომია `race_resolve_auto`, რომელიც UDP-ის შეკვეცისას ავტომატურად გადადის TCP მოთხოვნაზე.

`race_connect` მოცემული ინტერვალის მიხედვით ექი ექიმ დაკავშირების მცდელობას იწყებს; პირველი წარმატებული შედეგის დაბრუნებისას დანარჩენ ამოცანებს გააუქმებს.

`connect_happy_with` ხელმისაწვდომია `tcp` ფიჩერის ჩართვისას; ის აერთიანებს რეზოლვციას, მისამართების გახვევასა და კავშირის დაყენების რეისს ერთი მოწოდებაში, სადაც მომწოდებელი აწვდის `dial`-ს, ხოლო შედეგი არის გამარჯვებული კავშირი და მოპირდაპირე მისამართი. `connect_happy` მისი ჩაშენებული TCP ვერსიაა და პირდაპირ ბრუნავს `D::Sock`-ს.

## წარმადობის შეფასების დეტალები

${ ./bench/detail.md }
