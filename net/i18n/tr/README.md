# hio_net

hio ağ yığınının ortak altyapısı. Her aktarım arka ucunun ortak kısımlarını aynı katmanda toplar: adres sözdizimlerinin yerinde ayrıştırılması, çekirdek bazında tembel oluşturulan tampon havuzları, soket seçenek oluşturucuları ve henüz hiçbir çekirdek tarafından sahiplenilmemiş doğrusal soket sapaları.

Arayüz, tek çekirdekli olay döngüsü etrafında tasarlanmıştır. `NetCore<D>` bir sürücü ve bir tampon havuzu tutar; `Unbound<D>`, yapılandırılmış ancak kaydedilmemiş bir soketi temsil eder; `ToSockAddr` yalnızca sayısal adresleri ayrıştırır, alan adı sorgulaması yapmaz.

## Performans Değerlendirmesi

${ ./bench.md }

## Temel Özellikler

- Sıfır atamalı adres ayrıştırması: `ToSockAddr`'ın `to_sock_addr` ve `first_sock_addr` yöntemleri metni yerinde `SocketAddr` türüne dönüştürür, alan adı çözümlemesi yapmaz. `SingleAddrIter`, sonucu yığın üzerindeki bir `Option<SocketAddr>` alanında saklar; `size_hint`, `count` ve `ExactSizeIterator::len` tamamıyla bu tek alan tarafından türetilir. `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` ve `&T` türleri için uygulanmıştır; metin geçersizse `NetError::InvalidAddr`, kaynak boşsa `NetError::EmptyAddr` döndürülür.
- Tembel tampon havuzları: `NetBufPool<D>`, sürücüye ait havuzu ve yerel arena havuzunu ayrı ayrı iki `OnceCell` ile saklar. `NetBufPool::new` ve `NetCore::new` yalnızca boş yuvaları oluşturur, tampon ataması yapmaz; `driver_pool` ilk çağrıda `NetDriver::buf_pool_new` üzerinden havuz ister, başarısızsa önbelleğe almaz ve bir sonraki çağrıda yeniden dener; `local_pool` ilk çağrıda `BufPool::with_cfg` ile havuz oluşturur. `alloc(size)`, `size` değerini alabilecek en küçük `SizeClass`'ı seçer; `alloc_class(class)` doğrudan belirtilen boyut sınıfından alır.
- 1 Hz geri kazanım kancası: Yerel havuz, oluşturulduğunda `hio_exec::CoreContext` bağlamına girilmişse `hio_exec::try_register_reclaim` ile `ReclaimHook` olarak kayıt edilir; yürütücünün saniyelik geri kazanım tıklaması ardından `on_reclaim` çağırarak boş arena'ları serbest bırakır. `is_reclaim_registered` kayıt sonucunu raporlar; bağlama girilmediğinde havuz kayıt edilmeden kalır, bu sayede başlangıç döngüsü öncesinde havuz oluşturulabilir. `trim_idle_rss(now_ns)` havuz zaten mevcutken aynı geri kazanım akışını manuel olarak tetikler, henüz oluşturulmamış havuzlar bundan dolayı oluşturulmaz; `NetBufPool` sonlandırıldığında kanca kayıttan düşürülür.
- Doğrusal soket sapağı: `Unbound<D>`, `NetDriver::UnboundSock`'u sarmalar, değer bazında iş parçacıkları arasında taşınır; `adopt` sapağı tüketir ve hedef çekirdekte `NetDriver::sock_adopt` çağırır, böylece aynı tanımlayıcı iki kez kayıt edilemez. `OwnedSock<D>`, kayıtlı sapağın sahibidir; sapağı `ManuallyDrop` içinde tutar, sonlandırmada eş zamanlı serbest bırakma yapar. `close` ve `into_parts` sapağı değer bazında sürücünün tamamlama geri çağırmasına veya başka bir sarmalayıcıya devreder. `SockOpt`, `SockCfg`'nin kopyalanabilir oluşturucusudur; `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` ve `with_v6_only` yöntemlerini sağlar. Bunlardan iki toplu ayar yöntemi doğrudan `SockCfg` uygulamasını yeniden kullanır. `NetCore<D>`, iki `Rc` ile sürücüyü ve havuzu paylaşır; `clone` yalnızca referans sayacını artırır.
- Düşük bağlanabilirlik ve iş parçacığı eşzamanlamasızlığı: crate, `thiserror` dışında yalnızca `hio_trait`, `hio_buf` ve `hio_exec`'e bağımlıdır; `hio_sync`, `hio_dns` veya bir protokol crate'ine bağımlı değildir. `NetBufPool`, `PhantomData<*mut ()>` ile `!Send + !Sync` kısıtlamasını korur; `NetCore<D>`, içindeki `Rc<NetBufPool<D>>` üzerinden aynı kısıtlamayı devralır. İş parçacıkları arasında yalnızca `Unbound<D>` mülkiyeti taşınır. Havuz içi durum `Rc`, `Cell` ve `RefCell` ile yönetilir; atomik talimat ve kilit yoktur.

## Dosya Düzeni

- `src/lib.rs`: Modül bildirimleri, crate düzeyinde belgeler, genel lint kısıtları ve crate kök yeniden dışa aktarmaları.
- `src/error.rs`: `NetError` başarısız dalları, `Result<T>` takma adı ve `std::io::Error`'e dönüştürücü.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` ve tüm adres kaynak uygulamaları.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` ve `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` ve `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, genel `ReuniteError<R, W>` ve `forward_half!`, `split_io!` makroları; TCP ve UDS ödünç alma/sahiplik yarıları ile okuma/yazma trait uygulamaları bunlar tarafından paylaşılır.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` ve `DEFAULT_BACKLOG`; TCP ve UDS dinleyicilerinde ortak kullanılır. Seri döngü yalnızca kabul başarısızlığında sona erer, işlemci başarısızlığı yalnızca kendi bağlantısını etkiler; `serve_with`, her işlemci başarısızlığını geri çağrıya iletir.
- `examples/net_base.rs`: Adres ayrıştırma, tembel tampon havuzu ve bağlı olmayan soketler için eksiksiz örnek.

## Kullanım ve Arayüz

Aşağıdaki eksiksiz, çalıştırılabilir örnek `examples/net_base.rs` ile eşleşir:

```rust
//! Soket adreslerini yerinde ayrıştır, tembel oluşturulan havuz tamponlarını ödünç al ve tek bir çekirdekte doğrusal bağlı olmayan soketi sahiplen.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Metin ve değer kaynaklarını ayrıştır, yığana dokunma.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Metin sözdizimlerinin yerinde ayrıştırılması: DNS sorgusu yapılmaz, ara dizeler üretilmez. IPv4 ve IPv6
  // sözdizimleri aynı girdi noktasını paylaşır.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Adres değeri ve portu bellekte zaten mevcut; tüp kaynağı onu yalnızca `SocketAddr` olarak sarmalar.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// İlk kullanımda iki havuz oluştur ve bir bağlı olmayan soketi sahiplen.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new`, başlatılmamış bir havuzu sarmalar: iki yedek havuz henüz mevcut değildir, bu yüzden çekirdek oluşturulurken
  // hiçbir tampon depolaması ayırt edilmez.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Arena havuzu yalnızca ilk yerel ödünç alımda oluşturulur. Bu noktada çekirdek bağlamına girilmiş olduğundan havuz ayrıca
  // 1 Hz geri kazanım kancasını da kayıt eder.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc`, istenen boyutu karşılayabilecek en küçük boyut sınıfını seçer.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Sürücü tarafından yönetilen alıcı havuzu, arka uç tarafından ilk ödünç alımda oluşturulur ve sonrasında önbelleğe alınır; oluşturma başarısızlığı önbelleğe alınmaz.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Seçenekler kopyalanabilir oluşturuculardır, sözleşmedeki `SockCfg`'yi sarmalarlar.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` doğrusal bir sapağıdır: sahiplenme onu tüketir ve mevcut çekirdeğe kayıt eder, bu yüzden aynı tanımlayıcı
  // iki kez sahiplenemez.
  let sock = unbound.adopt(core.driver())?;
  println!("adopted socket: {sock:?}");
  Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
  parse_demo()?;
  core_demo()?;
  Ok(())
}
```

## Tasarım Bağlamı

Standart kitaplıktaki `ToSocketAddrs`, metni ad çözümlemesine emanet eder; bellek ayırtma ve bloklama ihtimali taşır, sayısal ayrıştırma ile ad çözümlemesini aynı yola bağlar. `hio_net` yalnızca sayısal adresleri üstlenir: metin yerinde `SocketAddr::parse`'e teslim edilir, ad dizeleri üst katmandaki `hio_dns`'e bırakılır. `ToSockAddr`, trait ile metin, `SocketAddr`, adres-port tüpleri ve diziler gibi kaynakları birleştirir; protokol kodu çağıranın hangisini verdiğini ayırt etmek zorunda kalmaz. `SingleAddrIter`, tek bir sonucun da iteratör biçiminde dönmesine olanak tanır; kutulama ya da `Vec` ayırtma gerekmez.

Tampon havuzu seçimi, bağlantının gerçekten sürücüye ait kabulü kullanıp kullanmadığına bağlıdır. Sadece sıradan soket alıp gönderen uygulamalar sürücü havuzuna ihtiyaç duymaz; yalnızca az miktarda protokol ayrıştırması yapan uygulamalar da büyük arena'lara ihtiyaç duymaz. İki `OnceCell`, oluşturma zamanını ilk borç almaya erteler; `NetBufPool::new` kendi başına yığın ataması yapmaz, `NetCore::new` yalnızca paylaşılan tanım için bir `Rc` atar; `driver_pool` başarısızlık sonucu yuvaya yazılmaz, böylece tek bir geçici hata havuzu kalıcı olarak kullanılamaz hale getirmez. Sürücü havuzu arka uç tarafından sabit blok sayısıyla atanır, yerel havuz boyut sınıflarına göre arena'ya eşlenir; ikisi farklı amaçlara hizmet eder, dolayısıyla biri diğerini tetiklemez.

Arena, trafik patlamasında genişler; patlama bittikten sonra boşta kalan bloklar hâlâ eşlemeli sayfaları işgal eder. Her çekirdeğin çalıştırıcısının geri toplama tik'i zaten vardır; havuz yalnızca `ReclaimHook` olarak kaydolur, kendi zamanlayıcısını ya da arka plan iş parçacığını taşımak zorunda değildir. Bir saniyelik tane, boşta belleği geri toplamak için yeterlidir ve toplamanın kendisi yük oluşturmaz. Geri toplama havuzun yerine çalıştırıcıya bağlıdır: boşluk belirleme için ortak bir saat kaynağı vardır, havuzun kendi zamanlayıcısını tutmasına gerek yoktur, kendini çalışan bir döngü içinde olduğunu varsaymak zorunda değildir.

Soket tanımı yalnızca bir kez kaydedilebilir; `Unbound`, tüketim tabanlı `adopt` ile bu kısıtı tip sistemine işler: tanım değer olarak geçirilir, devralındıktan sonra orijinal değer ortadan kalkar. Havuz durumu tek çekirdeğe aittir; `NetBufPool`'ün `!Send + !Sync` kısıtı, iş parçacıkları arası paylaşımı derleme hatasına çevirir. Çekirdekler arası yalnızca `Unbound` taşınır ve bu tanımın tuttuğu ham tanım `Send`'dir. Böylece atomik sayaç ya da kilit gerekmez; doğruluk, senkronizasyon primitifleri yerine sahiplik tarafından garanti edilir.

## Performans Değerlendirmesi Ayrıntıları

${ ./bench/detail.md }
