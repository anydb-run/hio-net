# hio_net

hio şəbəkə stekinin ümumi əsas platforması. O, bütün ötürmə arxa tərəflərinin ortaq istifadə etdiyi hissələri eyni qatda yerləşdirir: ünvans litralının yerində təhlili, nüvəyə görə tələb olunduqda yaradılan bufer hovuzu, socket seçim qurucusu və hələ heç bir nüvə tərəfindən qəbul olunmamış xətti socket sapı.

İnterfeys tək çekirəkli hadisə döngəsi ətrafında dizayn olunub. `NetCore<D>` bir sürücü və bir bufer havuzu saxlayır, `Unbound<D>` konfiqurasiyası aparılmış, lakin qeydiyyatdan keçməmiş soketi ifadə edir, `ToSockAddr` yalnız rəqəmi ünvanları təhlil edir, domain adı sorğusu aparmır.

## Effektivlik qiymətləndirməsi

${ ./bench.md }

## Əsas xüsusiyyətlər

- Sıfır aloqasiyalı ünvan təhlili: `ToSockAddr`-in `to_sock_addr` və `first_sock_addr` metodları mətni yerindəcə `SocketAddr`-ə təhlil edir, domain adı təhlili aparmır. `SingleAddrIter` nəticəni stekdəki `Option<SocketAddr>` sahəsində saxlayır, `size_hint`, `count` və `ExactSizeIterator::len` bu tək sahədən çıxarılır. `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` və `&T` üçün reallaşdırılıb; qeyri-düzgün mətn `NetError::InvalidAddr` qaytarır, boş mənbə `NetError::EmptyAddr` qaytarır.
- Tənbəl bufer havuzu: `NetBufPool<D>` iki `OnceCell` istifadə edərək sürücünün idarə etdiyi havuzu və yerli arena havuzunu ayrı-ayrılıqda saxlayır. `NetBufPool::new` və `NetCore::new` yalnız boş yeri yaradır, bufer aloqasiya etmir; `driver_pool` ilk çağırışda `NetDriver::buf_pool_new`-dən soruşur, uğursuzluq keşdə saxlanmır, növbəti çağırışda yenidən cəh olunur; `local_pool` ilk çağırışda `BufPool::with_cfg` ilə havuz yaradır. `alloc(size)` `size`-i siyahıya ala bilən ən kiçik `SizeClass`-ı seçir, `alloc_class(class)` birbaşa verilmiş ölçü sinfini götürür.
- 1 Hz azadetmə qancağı: yerli hovuz yaradılış zamanı artıq `hio_exec::CoreContext`-ə daxil olubsa, `hio_exec::try_register_reclaim` vasitəsilə `ReclaimHook` kimi qeydiyyata götürülür; icracının hər saniyəlik azadetmə ticki sonrakı `on_reclaim`-i çağıraraq boş arenanı sərbəst buraxır. `is_reclaim_registered` qeydiyyat nəticəsini hesabat verir; kontekstə daxil olunmadıqda hovuz qeydiyyatdan kənarda qalır, başlanğıc dövründən əvvəl hovuz yaradıla bilər. `trim_idle_rss(now_ns)` hovuz mövcuddursa eyni azadetmə axınına əl ilə tətriq olunur, yaradılmamış hovuz buna görə yaradılmır; `NetBufPool` ləğv zamanı qancağı qeydiyyatdan çıxarır.
- Xətti socket sapı: `Unbound<D>` `NetDriver::UnboundSock`-i bürüyür, qiymətə görə cross-thread köçürülür; `adopt` sapı istehlak edir və hədəf nüvəsində `NetDriver::sock_adopt`-u çağırır, eləliklə eyni deskriptor iki dəfə qeydiyyatdan keçə bilməz. `OwnedSock<D>` qeydiyyatdan keçmiş sapın sahibidir, sapı `ManuallyDrop`-da saxlayır, ləğv zamanı sinkron sərbəst buraxır; `close` və `into_parts` isə sapı qiymətə görə drivin tamamlanma geri çağırışına və ya başqa bir bürüyüşə verir. `SockOpt` `SockCfg`-in kopyalanabilən qurucusudur, `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` və `with_v6_only` təmin edir; ikisi toplu tənzimləmə üsulu birbaşa `SockCfg` tətbiqindən istifadə edir. `NetCore<D>` driv və hovuzu iki `Rc` vasitəsilə paylaşır, `clone` yalnız referans sayını artırır.
- Aşağı birləşmə və threadsiz sinkronizasiya: crate `thiserror`-dən başqa yalnız `hio_trait`, `hio_buf` və `hio_exec`-dən asılıdır; `hio_sync`, `hio_dns` və protokolların crate-lərindən asılı deyil. `NetBufPool` `PhantomData<*mut ()>` vasitəsilə `!Send + !Sync` saxlayır, `NetCore<D>` onun daxilindəki `Rc<NetBufPool<D>>` vasitəsilə eyni məhdudiyyəti irs tutur; cross-thread yalnız `Unbound<D>` sahibliyini köçürür. Hovuz içindəki vəziyyət `Rc`, `Cell` və `RefCell` ilə təşkil olunur, atom təlimat və qıflar yoxdur.

## Fayl yerləşdirməsi

- `src/lib.rs`: modul bəyannamələri, crate səviyyəli sənədləşmə, qlobal lint məhdudiyyətləri və crate kökündən yenidən ixrac.
- `src/error.rs`: `NetError`-in uğursuzluq budaqları, `Result<T>` aliası və `std::io::Error`-ə çevirmə.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` və bütün ünvan mənbəyi reallaşdırmaları.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` və `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` və `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, ümumi `ReuniteError<R, W>`, eləcə də `forward_half!` və `split_io!` iki makrosu; TCP və UDS ödünç/sahiblik yarım hissələri ilə oxuma-yazma trait tətbiqləri onlardan istifadə edirlər.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` və `DEFAULT_BACKLOG`, TCP və UDS dinləyiciləri ortaq istifadə edirlər. Seri dövr yalnız qəbul uğursuz olduqda bitir, prosessor uğursuzluğu yalnız öz bağlantısını təsir edir; `serve_with` hər prosessor uğursuzluğunu geri çağırışa ötürür.
- `examples/net_base.rs`: ünvan təhlili, tənbəl bufer havuzu və qeyd bağlı olmayan soketin tam demosu.

## İstifadə və interfeys

Aşağıdakı tam icra oluna bilən nümunə `examples/net_base.rs`-ə uyğundur:

```rust
//!/ Ünvan litralını yerində təhlil edir, tələb olunduqda yaradılan hovuz buferlərindən ödünç götürür və tək nüvə üzərində xətti bənd olunmamış socketi qəbul edir.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Mətn və qiymət mənbələrini təhlil edir, yığa toxunmur.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Mətn litralı yerində təhlil olunur: DNS sorğusu aparılmır, ara zəncir əmələ gəlmir. IPv4 və IPv6
  // litrallar eyni girişdən istifadə edirlər.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Ünvan qiyməti və port artıq yaddaşda mövcuddur, (tuple) mənbə yalnız onu `SocketAddr` kimi bürüyür.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// İlk istifadə zamanı iki hovuz yaradılır və bənd olunmamış socket qəbul edilir.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` başlanğıcda təşkil edilməmiş hovuzu bürüyür: iki rezervisor hovuz hələ mövcud deyil, buna görə konstruktor
  // heç bir bufer saxlanma yerinə xərcləmir.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // İlk yerli ödünç götürmə zamanı arena hovuz yaradılır. Bu zaman artıq daxil olunan nüvə kontekstində olduğu üçün hovuz onun
  // 1 Hz azadetmə qancağını da qeydiyyata götürür.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` sorğu ölçüsünü əhatə edən ən kiçik ölçü sinfini seçir.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Driver qullayan qəbul hovuzunu arxa tərəf ilk ödünç götürmə zamanı yaradır, bundan sonra keşdə saxlayır; yaradma uğursuzluğu keşdə saxlanmır.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Seçimlər kopyalanabilən qurucudur, müqavilənin `SockCfg`-ini bürüyür.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` xətti sapdır: qəbul onu istehlak edir və cari nüvəyə qeydiyyata alır, eləliklə eyni deskriptor
  // iki dəfə qəbul oluna bilməz.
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

## Dizayn fonu

Standart kitabxananın `ToSocketAddrs`-ı mətni domain ad təhlilinə verir, qiymətləndirə bilər, bloklaya bilər və rəqəmi təhlili ad təhlili ilə eyni yola bağlayır. `hio_net` yalnız rəqəmi ünvana cavabdehdir: mətn yerində `SocketAddr::parse`-ə verilir, domain ad zəncirləri yuxarı səviyyənin `hio_dns`-inə buraxılır. `ToSockAddr` trait vasitəsilə mətn, `SocketAddr`, ünvandan və portdan (tuple) və massiv kimi mənbələri birləşdirir, protokol kodu çağıranın hansı növ verdiyini fərqləndirməli deyil; `SingleAddrIter` tək nəticənin də iterator formasında qaytarılmasına imkan verir, qutu və ya `Vec` qiymətləndirmədən.

Bufer havuzunun seçimi bağlantının həqiqətən idarə olunan qəbülü istifadə edib-etməməsindən asılıdır. Yalnız adi soketlərlə göndəriş/qəbəl əməliyyatı aparan proqramlar sürücü havuzuna ehtiyac duymur, cəmi az miqdarda protokol təhlili aparan proqramlar da böyük arena bloklarına ehtiyac duymur. İki `OnceCell` yaradılma vaxtını ilk istifadəyə təxirə salır, `NetBufPool::new` özündə yığma aloqasiyası yaratmır, `NetCore::new` yalnız ortaq idarəçi üçün bir `Rc` aloqasiya edir; `driver_pool`-in uğursuzluq nəticəsi yerə yazılmır, bir anlıq xətanın havuzu davamlı qeyri-mütləq etməməsi üçün. Sürücü havuzu arxaca tərəfindən sabit blok sayı ilə aloqasiya edilir, yerli havuz ölçü sinfinə görə arena xəritəli olunur, ikisinin məqsədləri fərqli olduğundan, biri o birini qoşmur.

Arena trafik sıçrayışı zamanı genişlənir, sıçrayış bitdikdən sonra boş bloklar hələ də xəritə olunmuş səhifələri tutur. Hər çekirəkdə icracının azad edilmə tick-i artıq mövcuddur, havuzun `ReclaimHook` kimi qeydiyyatdan keçməsi kifayət edir, özündə zamanlayıcı və ya fon thread-ləri saxlamaq tələb olunmur; bir saniyəlik dənəlik boş xatirənin azad edilməsi üçün kifayətdir, azad edilmənin özünü isə yük halına gətirmir. Azad edilmə havuz yox, icracıya asılıdır: boşluq müəyyənləşdirməsində bəhrə olunmuş saat mənbəyi var, havuz özündə zamanlayıcı saxlamalı deyil, işləyən bir döngənin daxilində olduğunu fərz etməli deyil.

Soket deskriptoru yalnız bir dəfə qeydiyyatdan keçə bilər, `Unbound` istehlakçı `adopt` vasitəsilə bu məhdudiyyəti tiplər sisteminə yazır: idarəçi dəyər üzrə ötürülür, qəbul edildikdən sonra ilkin dəyər mövcud deyil. Havuz vəziyyəti tək çekirəyə aiddir, `NetBufPool`-in `!Send + !Sync`-i thread-lər arasındakı ortaq istifadəni kompilator xətasına çevirir; çekişlər arasında yalnız `Unbound` köçürülür, onun saxladığı ilkin idarəçi `Send`-dir. Beləliklə atomik sayğıcı və ya qoncalar tələb olunmur, doğruluq sinxronizasiya primitivləri yox, sahibliklə təmin olunur.

## Effektivlik qiymətləndirməsi detalları

${ ./bench/detail.md }
