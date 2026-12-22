# hio_dns

hio'nun DNS çözümleme katmanı. Domain adı sorgularını tek çekirdekli asenkron çalışma zamanında tamamlar; `getaddrinfo` gibi senkron bloke edici çağrıları artık iş parçacığı havuzuna fırlatmaz. Soketler [hio_net](https://docs.rs/hio_net) üzerinden gelir, alım/sağım sürücü sözleşmesi [hio_trait](https://docs.rs/hio_trait) üzerinden tanımlanır.

Sorgu paketleri sabit bir yığın tamponuna yazılır; yanıtlar orijinal paket üzerinde ayrıştırılır. Ayrıştırma sonuçları çekirdek içinde TTL'ye göre önbelleğe alınır; aynı adlı eşzamanlı sorgular yalnızca bir kez ağ paketi gönderir. Çift yığın alan adları RFC 8305'e göre `A` ve `AAAA` paralel olarak çözülür, ardından iç içe geçmiş adres listeleriyle bağlantı kurma yarışması yapılır.

Varsayılan olarak yalnızca UDP kullanılır. `tcp` özelliği etkinleştirilirse `resolve_auto`, `connect_happy` ve `connect_happy_with` eklenir; kırpılmış yanıtlar otomatik olarak TCP sorgusuna yönlendirilir.

## Performans Değerlendirmesi

${ ./bench.md }

## Temel Özellikler

- Öbek birleştirmesiz kodlama/çözme: `encode_query`, sorguyu 1232 baytlık yığın dizisine yazar ve 1232 baytlık UDP yükü bildiren bir EDNS0 OPT kaydını ekler; `decode_reply`, yanıtı yerinde okur ve OPT'yi atlar. Sıkıştırılmış işaretçiler yalnızca katı arka yönde sıçrama yapabilir; sıçrama sayısı, hedef sınırı ve ad uzunluğu sınırlara sahiptir. Kötü niyetli döngüsel işaretçiler `PointerLoop` veya `MalformedPkt` döner.
- Kompakt TTL önbelleği: sabit üst sınırlı çifte bağlı LRU; slotlar boş bağlantılı listeden yeniden kullanılır, önbellek sınırı aşıldıktan sonra büyümeyi durdurur. Her kayıt mutlak son kullanma zamanını kaydeder; 1 Hz geri toplama kancası son kullanımı geçmiş kayıtları temizler.
- Sürmekte olan sorgu birleştirme: aynı `(alan_adı, tip)` için eşzamanlı sorgular tek bir `Notify` paylaşır; yalnızca ilk çağıran ağa erişir, diğer çağıranlar uyandırıldıktan sonra aynı sonucu okur. Lider iptal edildiğinde zaman aşımı sonucu da yayımlanır; sonradan gelenler kalıcı olarak askıda kalmaz.
- Çift yığın yarışması: `AAAA` ve `A` aynı anda sorgulanır. `A` önce başarılı olursa `AAAA`'ya 50 milisaniyelik takip süresi verilir; `AAAA` önce başarılı olursa `A` sorgulamaya devam eder, çünkü tüm IPv6 denemeleri başarısız olduktan sonra yalnızca IPv4 listesi geri düşülebilir. Bir aile başarısız olursa veya boşsa, diğer aile kendi sorgu zaman aşımına kadar beklemeye devam eder; tek aile başarısızlığında erken vazgeçilmez. Bağlantı kurulurken IPv6, IPv4 sırasıyla dönüşümlü sıralanır ve 250 milisaniye aralıklarla denemeler başlatılır; tek devam eden deneme başarısız olduğunda bir sonraki adres hemen başlatılır; ilk başarılı bağlantı, tüm kaybeden görevleri iptal eder ve soketlerini geri alır.
- UDP ve TCP olmak üzere iki yol: normal yanıtlar UDP üzerinden gider, ad sunucusu soketi ve alma tamponu sunucu başına yeniden kullanılır; `tcp` özelliği etkinse ve sürücü `TcpDriver` uygularsa, kesilme bayrağı taşıyan yanıtlar otomatik olarak iki baytlık uzunluk öneki içeren bir TCP sorgusuna çevrilir.
- Sistem yapılandırması: `load_system_cfg`, Unix'te `/etc/resolv.conf` ve `/etc/hosts` dosyalarını okur; Windows'ta `%SystemRoot%\System32\drivers\etc\hosts` dosyasını okur ve her zaman `localhost` için geri dönüş adresini ekler. Dosya bulunmadığında `127.0.0.1:53` ve boş ev sahibi tablosuna düşülür; kum havuzu ve Miri ortamlarında davranış tutarlı kalır.

## Dosya düzeni

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` ve sıkıştırılmış işaretçi koruması.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` ve `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU slot tablosu ve sürmekte olan sorgu birleştirme.
- `src/resolver/`: `Resolver`, ev sahibi tablosu, önbellek, UDP sorgusu ve TCP geri düşme yolundan sorumludur; `mod.rs` ortak durumu ve tek sorgu giriş noktasını barındırır, `future.rs` hazır veya askıda dönüş tiplerini, `udp.rs` ve `tcp.rs` sırasıyla iki taşıma yolunu tanımlar.
- `src/eyeball.rs`: adres iç içeleştirme, çift yığın çözümleme yarışması ve bağlantı kurma yarışması.
- `examples/dns_resolve.rs`: çözümleme, adres iç içeleştirme ve yarışmanın tam bir demosu.

## Kullanım ve arayüz

Aşağıdaki tamamen çalıştırılabilir örnek `examples/dns_resolve.rs` ile eşleşir:

```rust
//! Çift yığın bir domain adını çözümleyip elde edilen adreslerle yarışma başlatır.
//!
//! Program, deterministik bellek arka ucunda çalışır: bir görev ad sunucusu rolünü oynar, çözümleyici simüle
//! ağı üzerinden gerçek veri bültenleri alıp gönderir, yürütücü simüle saati ileri alır. Bu nedenle basılan adres sırası herhangi bir
//! platformda tutarlıdır.
//!
//! `--features tcp` etkinleştirildiğinde, örnek ayrıca [`hio_dns::connect_happy`] aracılığıyla çözümleyip
//! bağlantı kurar: önce kesilen UDP yanıtlarını TCP ile yeniden dener, ardından aynı bağlantı yarışmasını uygular.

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

/// Örnek bağlantının portu.
const PORT: u16 = 8080;
/// Örnek sunucu tarafının döndürdüğü her yanıtın TTL'si.
const TTL: u32 = 60;

/// Bağlanmamış bir akış soketini açıp devralır.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Geri dönüş geçici portunda bir datagram soketi bağlar.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Yanıt bayrağı kelimesini oluşturur; isteğe bağlı olarak kesilme bayrağını ayarlar.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query`'nin sorusunu yankılar ve bir geri dönüş adresi cevabı ekler.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Sorgunun sonundaki EDNS0 OPT, yanıtta yankılanmaz.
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

/// `A` için `127.0.0.1`, `AAAA` için `::1` yanıtlar; döngü atılana kadar.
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

## Çözümleme Arayüzü

`Resolver::resolve`, ev sahibi tablosu → TTL önbelleği → devam eden birleştirme → UDP sorgusu sırasıyla değer alır ve istenen türün adres listesini `AddrList` (`SmallVec<[IpAddr; 4]>`, normalde 1-4 adres öbek almaz) olarak döner. Domain adları küçük harfe çevrilir ve sondaki nokta kaldırılır; IP yerelleri doğrudan kendilerini döner.

`Resolver::resolve_one`, aynı ev sahibi tablosu üzerindeki senkron tek adres sondası: ad normalize edilmişse ve tablo kalemi yalnızca istenen aileden tek bir adrese eşleniyorsa doğrudan `IpAddr` döner, future oluşturulmaz; bu, yalnızca bir adres gerektiğini bilen çağrı tarafları için uygundur. Diğer durumlarda `None` döner ve `resolve`, önbellek ve ağ sorgusunu devam ettirir.

`ResolveFuture` döner: tek adresli ev sahibi tablosu isabetinde ad normalizasyonu atlanır, yalnızca tek adres saklanır ve ilk yoklamada birleştirilerek döndürülür; tablo araması ve bu birleştirme çağrı tarafa satır içi yapılır. Önbellek veya diğer ev sahibi tablosu isabetleri de aynı şekilde ilk yoklamada doğrudan sonuç verir. Yalnızca gerçek bir sorgu başlatıldığında kutulama ve taşıma maliyeti ödenir; ağ durum makinesi trait object olarak kutulanır, gelecek tipi artık somut tip parametresini taşımaz.

`Resolver::resolve_auto`, `tcp` özelliği etkin olduğunda kullanılabilir. Önce aynı UDP yolunu izler, kesilme bayrağı alınca otomatik olarak TCP sorgusuna geçer ve tam sonucu aynı önbelleğe yazar; çekirdeğin aşırı uzun datagramı kendi tamponuna kısaltması nedeniyle kesilme bayrağı taşımayan ama çözümlenemeyen yanıtlar da aynı şekilde TCP'ye çevrilir.

`connect_happy` da `Resolver::resolve_auto` aracılığıyla çift yığın adreslerini çözer; bu nedenle kesik UDP yanıtları önce TCP ile tamamlanır, ardından bağlantı kurma yarışmasına girilir.

`connect_happy_with`, aynı akışın genel biçimidir: çözümleyici, alan adı ve portun dışında `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` parametresini de kabul eder; bağlantının nasıl kurulacağı çağırıcıya bırakılır, kazanan bağlantı adresiyle birlikte döndürülür. `connect_happy` yalnızca `NetCore` üzerinden TCP akışını açıp devralan yerleşik `dial`'dir.

`Resolver<D, C = SystemClock>` saati değiştirilebilir. `Resolver::new` sistem saatini ve varsayılan önbelleği kullanır; `Resolver::with_cache` özel saatli `Rc<DnsCache<C>>` kabul eder, test veya mevcut sonuçların paylaşımı için uygundur; `core`, `cfg` ve `cache` sırasıyla ağ çekirdeğinin, yapılandırmanın ve önbelleğin ödünç referanslarını alır.

## Kodlama/Çözümleme Arayüzü

`QType`, `A`, `AAAA` veya `TXT` ifadesi taşır. `encode_query`, çağıranın 1232 baytlık dizisine EDNS0 OPT içeren rekürsif bir sorgu yazar ve uzunluğu döner; `decode_reply`, işlem numarasını, yanıt bitlerini ve sıkıştırılmış işaretçileri doğrular; kesilme bayrağını, minimum TTL'yi ve adres kayıtlarını çıkarır. `decode_txt_li`, aynı bültenin TXT kayıtlarını çözümler.

## Yapılandırma Arayüzü

`DnsCfg`, isim sunucusu listesini, ana bilgisayar tablosunu, tek seferlik zaman aşımını ve yeniden deneme tur sayısını saklar. Varsayılan zaman aşımı 2 saniye, yeniden deneme iki turdur. `with_host_map`, `AddrList`'e dönüştürülebilen herhangi bir değeri kabul eder; `HashMap<String, Vec<IpAddr>>` ve `parse_host_file` sonuçları doğrudan iletilebilir.

`parse_resolv_conf` ve `parse_host_file` saf metin ayrıştırma işlevleridir; dosya sistemine erişmez. `load_system_cfg` platform dosyalarını okuyarak yapılandırmayı doldurur; dosya bulunamazsa döngüsel sunucu ve boş ana bilgisayar tablosu korunur.

## Önbellek Arayüzü

`DnsCache<C = SystemClock>`, `QueryKey` anahtarla adres listelerini saklar. `new` sistem saatini kullanır, `with_clock` özel saat kabul eder; her ikisi de çekirdek bağlamına girildiğinde `enable_reclaim` çağırarak 1 Hz toplama kancasını kaydeder. Kanca, `hio_exec::WeakReclaim` üzerinden zayıf referans tutar, önbelleğin ömrünü uzatmaz; `Drop` anında kaydı kaldırılır. `insert` saniye düzeyinde TTL ile yazar, `get` okuyup LRU sırasını yeniler, `evict_expired` süresi dolmuş kayıtları anında temizler; `now_ns`, `len` ve `is_empty` gözlem amaçlıdır.

## Yarışma Arayüzü

`interleave_addr_li` hedef adres listesini IPv6, IPv4 sırasıyla iç içe geçiren şekilde oluşturur.

`race_resolve`, iki adres ailesini paralel olarak çözümler. `A` daha önce tamamlanırsa `AAAA`'ya 50 milisaniyelik kovalama süresi tanınır; `AAAA` daha önce tamamlanırsa `A` çalışmaya devam eder ve IPv4 yedekleme listesi korunur. `tcp` özelliği etkinleştirildiğinde `race_resolve_auto` da kullanılabilir; UDP'de kesilme olduğunda otomatik olarak TCP sorgusuna geri düşer.

`race_connect` verilen aralıkla bağlantı denemelerini tek tek başlatır; ilk başarılı sonuç döndükten sonra diğer görevleri iptal eder.

`connect_happy_with`, `tcp` özelliği etkinleştirildiğinde kullanılabilir; çözümlemeyi, adres iç içe geçirmeyi ve bağlantı yarışını tek çağrıda birleştirir, `dial` çağırıcı tarafından sağlanır ve kazanan bağlantı ile karşı taraf adresi döndürülür. `connect_happy` bunun yerleşik TCP sürümüdür, doğrudan `D::Sock` döndürür.

## Performans Değerlendirmesi Detayları

${ ./bench/detail.md }
