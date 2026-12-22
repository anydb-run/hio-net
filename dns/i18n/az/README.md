# hio_dns

hio-nun DNS həll qatı. O, tək nüvəli async işləmə mühitində domain adı sorğularını tamamlayır, `getaddrinfo` kimi sinxron bloklayıcı çağırışları artıq iş parçacığı havuzuna atmır. Soketlər [hio_net](https://docs.rs/hio_net)-dən gəlir, göndərmə/qəbəl sürücü müqavilələri isə [hio_trait](https://docs.rs/hio_trait)-dən gəlir.

Sorğu paketləri sabit stek buferinə yazılır, cavablar orijinal paket üzərində təhlil olunur; təhlil nəticələri TTL-ə görə nüvə daxili keşdə saxlanılır, eyni adlı paralel sorğular yalnız bir şəbəkə paketi göndərir. Çift protokol stekli domen adları RFC 8305-ə uyğun paralel şəkildə `A` və `AAAA` sorğuları həyata keçirilir, daha sonra növbəli ünvan siyahısı ilə yarışıqlı bağlantı qurulur.

Standart kimi yalnız UDP istifadə olunur. `tcp` xüsusiyyəti fəallaşdırıldıqda `resolve_auto`, `connect_happy` və `connect_happy_with` əlavə olunur; kəsilmiş cavablar avtomatik olaraq TCP sorğusuna çevrilir.

## Performans qiymətləndirməsi

${ ./bench.md }

## Əsas xüsusiyyətlər

- Heap-dən istifadə etməyən kodlaşdırma/dekodlaşdırma: `encode_query` sorğunu 1232 baytluq stek massivinə yazır və 1232 bayt UDP yüklüməsi elan edən EDNS0 OPT qeydini əlavə edir; `decode_reply` cavabı yerində oxuyur və OPT-ni keçir. Siqilışdırılmış göstəricilər yalnız ciddi geri istiqamətdə sıçrayışa icazə verir, sıçrayış sayı, hədəf sərhədi və ad uzunluğu üçün limitlər mövcuddur; zərərli dövr göstəriciləri `PointerLoop` və ya `MalformedPkt` qaytarar.
- Kompakt TTL keşi: sabit limitli ikiqat zəncirli LRU, slotlar boş zəncirdən təkrar istifadə olunur, keş həddə çatdıqda artıq böyümür. Hər bir qeyd mütləq qərar günü vaxtını qeyd edir, 1 Hz azad etmə xutu qərar günü keçmiş qeydləri təmizləyir.
- Yolüstə sorğu birləşdirməsi: eyni `(domen, növ)` üçün paralel sorğular bir `Notify`-ni ortaq istifadə edir, yalnız ilk çağıran şəxs şəbəkəyə müraciət edir, digər çağırışlar oyanandan sonra eyni nəticəni oxuyur. Lider ləğv edildikdə qərar günü nəticəsi də yayımlanır, daha sonra gələn şəxslər sonsuz gözləmədə qalmır.
- İki stekli yarış: eyni vaxtda `AAAA` və `A` sorğusu edilir. `A` əvvəlcə uğurla cavablandığında `AAAA`-ya 50 millisekundluq yetişmə müddəti verilir; `AAAA` əvvəlcə uğurla cavablandığında `A` sorğusu davam edir, çünki bütün IPv6 cəhdləri uğursuz olduqda yalnız IPv4 siyahısı ehtiyat kimi istifadə edilə bilər. Bir ailə uğursuz olduqda və ya boş olduqda digər ailə öz sorğu timeout-una qədər gözləməyə davam edir, tək ailə uğursuzluğuna görə erkən imtina edilmir. Əlaqə qurularkən IPv6, IPv4 ardıcıllığı ilə əvəzləşməli tərtib edilir, cəhdlər 250 millisekund aralıqla başlayır; yeganə hərəkətdəki cəhd uğursuz olduqda dərhal növbəti ünvan başlanılır, ilk uğurlu əlaqə bütün məğlub tapşırıqları ləğv edir və onların soketlərini azad edir.
- UDP və TCP iki yolu: adi cavablar UDP-dən keçir, ad serveri soketləri və qəbəl buferləri server üzrə yenidən istifadə olunur; `tcp` xüsusiyyəti açılanda və sürücü `TcpDriver`-ı reallaşdırdıqda, kəsik nişanı olan cavablar avtomatik iki baytlıq uzunluq önbəyənli TCP sorğusuna keçir.
- Sistem konfiqurasiyası: `load_system_cfg` Unix-də `/etc/resolv.conf` və `/etc/hosts`-u oxuyur; Windows-da `%SystemRoot%\System32\drivers\etc\hosts`-u oxuyur və həmişə `localhost` üçün loopback ünvanı əlavə edir. Fayllar tapılmadığında `127.0.0.1:53` və boş ev sahibi cədvəlinə düşür, sandbox və Miri mühitlərində davranış eyni qalır.

## Fayl yerləşdirilməsi

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` və kompress edilmiş kursör qorunması.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` və `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU slot cədvəli və yolüstə sorğu birləşdirməsi.
- `src/resolver/`: `Resolver`, ev sahibi cədvəli, kəşf, UDP sorğuları və TCP ehtiyatından məsuliyyət daşıyır; `mod.rs` ümumi vəziyyət və tək sorğu girişi, `future.rs` hazırdır və ya gözləyən qaytarma tipi, `udp.rs` və `tcp.rs` müvafiq olaraq iki ötürmə yolu.
- `src/eyeball.rs`: ünvan növbələməsi, çift protokol stekli həll yarışı və bağlantı yarışı.
- `examples/dns_resolve.rs`: həll, ünvan növbələməsi və yarışın tam nümayişi.

## İstifadə və interfeys

Aşağıdakı tam işlək nümunə `examples/dns_resolve.rs` faylına uyğundur:

```rust
//! Bir iki-stekli domeni həll edir və alınan ünvanlara yarış başlatır.
//!
//! Proqram deterministik yaddaş backend-inə əsaslanır: bir tapşırıq ad serveri kimi çıxış edir, həll edici virtual
//! şəbəkə üzərindən real datagramlər ötürür, icraçı virtual saatı irəli aparır. Buna görə çap olunan ünvan ardıcıllığı
//! bütün platformalarda eyni qalır.
//!
//! `--features tcp` açıldıqda, nümunə [`hio_dns::connect_happy`] vasitəsilə həll edərək
//! əlaqə qurur: əvvəl kəsik UDP cavablarını TCP ilə təkrar sınayır, sonra eyni əlaqə yarışını tətbiq edir.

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

/// Nümunə əlaqənin portu.
const PORT: u16 = 8080;
/// Nümunə server tərəfindən qaytarılan hər cavabın TTL-i.
const TTL: u32 = 60;

/// Bağlanmamış axın soketini açıb idarəetməyə götürür.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Loopback geçici porta datagram soketi bağlayır.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Cavab nişan sözünü qurur, kəsik nişanını istəyə görə qoyur.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` sorğunu cavabla qaytarır və bir loopback ünvan cavabını əlavə edir.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Sorğunun sonunda olan EDNS0 OPT cavaba əks olunmur.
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

/// `A` üçün `127.0.0.1`, `AAAA` üçün `::1` cavab verir, dövr imtina edilənə qədər davam edir.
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

## Həll interfeysi

`Resolver::resolve` ev sahibi cədvəli, TTL kəşfi, hərəkətdə birləşdirmə, UDP sorğusu ardıcıllığı ilə qiymət əldə edir, istənilən tipin ünvan siyahısını `AddrList` (`SmallVec<[IpAddr; 4]>`, adətən birdən dördə qədər ünvan heap-də yer tutmır) qaytarır. Domen adları birmənalı olaraq kiçik hərflərə çevrilir və son nöqtə silinir; IP literalı özü birbaşa qaytarılır.

`Resolver::resolve_one` eyni ev sahibi cədvəlinin sinxron tək ünvan probe-sidir: ad artıq normallaşdırılıb və cədvəl qeydi yalnız bir istənilən ailə ünvanına uyğun gəlirsə birbaşa `IpAddr` qaytarır, future qurmur, yalnız bir ünvan tələb edən çağırışlar üçün uyğundur; digər hallarda `None` qaytarır, `resolve` kəşf və şəbəkəni yoxlamağa davam edir.

`ResolveFuture` qaytarır: tək ünvanlı ev sahibi cədvəl düşməsi ad normallaşdırmasından keçir, yalnız tək ünvanı saxlayır və ilk poll-də yığıb qaytarır, cədvəl yoxlaması və bu yığma çağırana inline edilir; kəşf və ya digər ev sahibi cədvəl düşmələri də ilk poll-də birbaşa nəticə verir; yalnız real sorğu başlananda qutulama və ötürmə xərci ödənilir, və şəbəkə vəziyyət mexanizmi trait object kimi qutulayır, gələcək tip onun konkret tip parametrlərini daşımır.

`Resolver::resolve_auto` `tcp` xüsusiyyəti açılanda mövcuddur. Əvvəl eyni UDP yolundan keçir, kəsik nişanı aldıqda avtomatik TCP sorğusuna keçir və tam nəticəni eyni kəşfə yazır; kernel artıq datagramı öz buferinə kəsdiyinə görə kəsik nişanı olmayaqda lakin təhlil oluna bilməyən cavablar da TCP-yə keçir.

`connect_happy` eyni şəkildə `Resolver::resolve_auto` vasitəsilə çift protokol stekli ünvanları həll edir, ona görə kəsik UDP cavabı əvvəlcə TCP ilə tamamlandıqdan sonra bağlantı yarışına daxil olur.

`connect_happy_with` həmin axının ümumi formasıdır: həll edici, domen adı və portdan əlavə `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` də qəbul edir, əlaqənin necə qurulacağını çağıran tərəf müəyyən edir, qalib ünvanı ilə birlikdə qaytarılır. `connect_happy` isə yalnız `NetCore` vasitəsilə TCP axınını açan və ələ keçirən daxili `dial`-dir.

`Resolver<D, C = SystemClock>`-ün saati əvəzlənə bilər. `Resolver::new` sistem saatı və defolt keşiş istifadə edir; `Resolver::with_cache` öz saatı olan `Rc<DnsCache<C>>` qəbul edir, testlər üçün və ya mövcud nəticələri paylaşmaq üçün rahatdır; `core`, `cfg` və `cache` uyğun olaraq şəbəkə nüvəsini, konfiqurasiyayı və keşişi ödünç götürür.

## Kodlaşdırma/dekodlaşdırma interfeysi

`QType` `A`, `AAAA` və ya `TXT` ifadə edir. `encode_query` çağırıcının 1232 bayt massivində EDNS0 OPT ilə rekursiv sorğunu yazır və uzunluğu qaytarır; `decode_reply` tranzaksiya nömrəsini, cavab bitini və siqilışdırılmış göstəriciləri yoxlayır, kəsik nişanını, minimum TTL-i və ünvan qeydlərini çıxarır. `decode_txt_li` eyni paketin TXT qeydlərini təhlil edir.

## Konfiqurasiya interfeysi

`DnsCfg` ad serverləri siyahısını, host cədvəlini, tək sorğu timeoutunu və yenidən cəhd turu sayını saxlayır. Standart timeout 2 saniyədir, iki yenidən cəhd turu həyata keçirilir. `with_host_map` istənilən `AddrList`-ə çevrilə bilən dəyəri qəbul edir; `HashMap<String, Vec<IpAddr>>` və `parse_host_file` nəticələri birbaşa ötürülə bilər.

`parse_resolv_conf` və `parse_host_file` təmiz mətn təhlili funksiyalarıdır, fayl sisteminə müraciət etmir. `load_system_cfg` platforma fayllarını oxuyub konfiqurasiyaya doldurur; fayl mövcud olmadıqda loopback server və boş host cədvəli saxlanılır.

## Keş interfeysi

`DnsCache<C = SystemClock>` ünvan siyahılarını `QueryKey` açarı ilə saxlayır. `new` sistem saatını istifadə edir, `with_clock` öz saatını qəbul edir; ikisi də artıq nüvə kontekstində olduqda `enable_reclaim` çağıraraq 1 Hz toparlama qancığını qeydiyyatdan keçirir. Qancık `hio_exec::WeakReclaim` vasitəsilə zəif referens saxlayır, keşişin ömrünü uzatmır, `Drop` zamanı ləğv olunur. `insert` saniyə səviyyəli TTL ilə yazır, `get` oxuyur və LRU ardıcıllığını yeniləyir, `evict_expired` möhləti bitən qeydləri dərhal təmizləyir; `now_ns`, `len` və `is_empty` müşahidə üçün xidmət edir.

## Yarış interfeysi

`interleave_addr_li` IPv6, IPv4 növbəli şəkildə hədəf ünvan siyahısı yaradır.

`race_resolve` iki ünsiyyət ailəsini paralel həll edir. `A` birinci gəldikdə `AAAA`-ya 50 millisekunderliq təqib müddəti verilir; `AAAA` birinci gəldikdə `A` işə davam edir və IPv4 ehtiyat siyahısını saxlayır. `tcp` xüsusiyyəti aktiv olduqda əlavə olaraq `race_resolve_auto` təklif olunur; UDP kəsiləndə avtomatik olaraq TCP sorğusuna geri dönür.

`race_connect` verilmiş aralıqla bağlantı cəhdlərini ardıcıl başlatır, ilk uğurlu nəticə qaytarıldıqdan sonra qalan tapşırıqlar ləğv olunur.

`connect_happy_with` `tcp` xüsusiyyəti fəallaşdırıldıqda mövcuddur, həll, ünvanların növbələnməsi və əlaqə yarışı bir çağırışda birləşdirilir, `dial`-ı çağıran tərəf təmin edir, qalib əlaqə və qarşı tərəfin ünvanı qaytarılır. `connect_happy` onun daxili TCP versiyasıdır, birbaşa `D::Sock` qaytarır.

## Performans qiymətləndirməsi detalları

${ ./bench/detail.md }
