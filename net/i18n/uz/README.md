# hio_net

hio tarmoq stagi uchun umumiy poydevor. U barcha transport orqasining umumiy qismlarini bir qatorda joylashtiradi: manzil literalining joyida tahlil qilinishi, yadro asosida kechiktirilib yaratiladigan bufer havuzi, soket variantlari quruvchisi hamda hali hech bir yadro tomonidan o'ziga olinmagan chiziqli soket uchunchisi.

Interfeys bir yadroli hodisalar sikli atrofida qurilgan. `NetCore<D>` bitta driverni va bitta bufer pulini ushlab turadi, `Unbound<D>` sozlangan, lekin roʻyxatdan oʻtmagan soketni bildiradi, `ToSockAddr` faqat raqamli manzillarni tahlil qiladi va domen nomlari boʻyicha izlanishni amalga oshirmaydi.

## Ish unumdorligi bahosi

${ ./bench.md }

## Asosiy xususiyatlar

- Nol ajratish bilan manzil tahlili: `ToSockAddr` ning `to_sock_addr` va `first_sock_addr` matnni joyida `SocketAddr` ga tahlil qiladi, domen tahlili qilmaydi. `SingleAddrIter` natijani stackdagi `Option<SocketAddr>` da saqlaydi, `size_hint`, `count` va `ExactSizeIterator::len` barchasi shu bitta maydon hisobga olinadi. `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` va `&T` uchun amalga oshirilgan; matn notoʻgʻri boʻlsa `NetError::InvalidAddr` qaytariladi, manba boʻsh boʻlsa `NetError::EmptyAddr` qaytariladi.
- Kechiktirilgan bufer puli: `NetBufPool<D>` ikkita `OnceCell` dan foydalanib, driverning boshqaruvidagi pul va mahalliy arena pulini saqlaydi. `NetBufPool::new` va `NetCore::new` faqat boʻsh maydonlarni tuzadi, bufer ajratmaydi; `driver_pool` birinchi chaqiruvda `NetDriver::buf_pool_new` ga soʻrov yuboradi, muvaffaqiyatsizlikda keshga yozilmaydi, keyingi chaqiruvda qayta uriniladi; `local_pool` birinchi chaqiruvda `BufPool::with_cfg` orqali pul tuzadi. `alloc(size)` `size` ni sigʻdira oladigan eng kichik `SizeClass` ni tanlaydi, `alloc_class(class)` toʻgʻridan-toʻgʻri koʻrsatilgan oʻlcham sinfini oladi.
- 1 Hz qayta qaytarish g'akasi: mahalliy havuz yaratilganda agar `hio_exec::CoreContext` ga kirib bo'lgan bo'lsa, `hio_exec::try_register_reclaim` orqali `ReclaimHook` sifatida ro'yxatdan o'tadi; ijrochi har soniyalik qayta qaytarish tick'i keyinchalik `on_reclaim` ni chaqirib bo'sh arena'ni chiqarib tashlaydi. `is_reclaim_registered` ro'yxatdan o'tish natijasini hisobot qilib beradi; kontekstga kirilmagan holatda havuz ro'yxatdan o'tmagan bo'lib qoladi va ishga tushirish sikli oldin havuzni yaratish mumkin. `trim_idle_rss(now_ns)` havuz allaqachon mavjud bo'lganda shu bir xil qayta qaytarish jarayonini qo'lda faollashtiradi, yaratilmagan havuz shu sababli yaratilmaydi; `NetBufPool` qirqilganda g'ak olinib tashlanadi.
- Chiziqli soket uchunchilari: `Unbound<D>` `NetDriver::UnboundSock` ni qoplashadi va qiymat asosida parvonalari orasida ko'chiriladi; `adopt` uchunchini iste'mol qilib maqsad yadrosida `NetDriver::sock_adopt` ni chaqiradi, shu sababli bir xil deskriftor ikki marta ro'yxatdan o'tkazib bo'lmaydi. `OwnedSock<D>` ro'yxatdan o'tgan uchunchining egaligi bo'lib, uni `ManuallyDrop` ichida saqlaydi, qirqilganda sinxron ravishda chiqarib tashlaydi; `close` va `into_parts` esa uchunchini qiymat asosida driver tugatish callback'iga yoki boshqa qoplashiga beradi. `SockOpt` `SockCfg` uchun nusxalanadigan quruvchi bo'lib, `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` va `with_v6_only` ni taqdim etadi; ularning ikkita to'plam sozlash usuli `SockCfg` amaliyotini to'g'ridan-to'gir qayta ishlatadi. `NetCore<D>` ikkita `Rc` orqali driver va havuzni umumiy qilib tutadi, `clone` faqat iqtidosh sonini oshiradi.
- Past bog'lanish va parvona sinxronizatsiyasiz: crate `thiserror` dan tashqari faqat `hio_trait`, `hio_buf` va `hio_exec` ga bog'liq, `hio_sync`, `hio_dns` yoki protokol crate'lariga bog'liq emas. `NetBufPool` `PhantomData<*mut ()>` orqali `!Send + !Sync` ni saqlab qoladi, `NetCore<D>` ichidagi `Rc<NetBufPool<D>>` orqali shu xil cheklovni meros qilib oladi; parvona orasida faqat `Unbound<D>` egaligi ko'chiriladi. Havuz ichidagi holat `Rc`, `Cell` va `RefCell` orqali tashkil etiladi, atomik buyruqlar va qulflar yo'q.

## Fayl joylashuvi

- `src/lib.rs`: modul deklaratsiyasi, crate darajasidagi hujjatlashtirish, global lint cheklovlari va crate ildiz qayta eksporti.
- `src/error.rs`: `NetError` ning muvaffaqiyatsizlik tarmoqlari, `Result<T>` aliasi va `std::io::Error` ga konversiya.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` va barcha manzil manbalarining implementatsiyasi.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` va `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` va `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, umumiy `ReuniteError<R, W>`, shuningdek `forward_half!` va `split_io!` makrolari; TCP va UDS uchun qarz/egalik yarmi hamda o'qish/yozish trait realizatsiyalari ular orqali qayta ishlatiladi.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` va `DEFAULT_BACKLOG`, TCP va UDS dinovchilari uchun umumiy. Ketma-ket sikl faqat qabul qilish muvaffaqiyatsiz bo'lganda tugaydi, ishlovchi muvaffaqiyatsizligi faqat o'z shu ulanishiga ta'sir qiladi; `serve_with` har bir ishlovchi muvaffaqiyatsizligini callback'ga o'tkazadi.
- `examples/net_base.rs`: manzil tahlili, kechiktirilgan bufer puli va bogʻlanmagan soketlar uchun toʻliq demonstratsiya.

## Ishlatish va interfeys

Quyidagi toʻliq ishlaydigan misol `examples/net_base.rs` ga mos keladi:

```rust
//! Soket manzilini joyida tahlil qiladi, kechiktirilib yaratilgan havuz buferlaridan foydalanadi va yagona yadroda chiziqli bog'lanmagan soketni o'ziga oladi.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Matn va qiymat manbalarini tahlil qiladi, ustunga tegmaydi.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Matn literalari joyida tahlil qilinadi: DNS so'rovi qilinmaydi, o'rtacha string ham hosil qilinmaydi. IPv4 va IPv6
  // literalari bir xil kirish nuqtasini umumiy qilib tutadi.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Manzil qiymati va port allaqachon xotirada mavjud, korplet manbasi uni faqat `SocketAddr` ga qoplashadi.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Birinchi foydalanishda ikkita havuz yaratiladi va bitta bog'lanmagan soket o'ziga olinadi.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` boshlang'itlashilmagan havuzni qoplashadi: ikkala zaxira havuzi ham hali mavjud emas, shu sababli yadro qurilishi
  // hech qanday bufer saqlash joyini ajratmaydi.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Birinchi mahalliy qarzlanishda arena havuzi yaratiladi. Ushbu paytda allaqachon kirib bo'lgan yadro kontekstida bo'lgani uchun, havuz shuningdek
  // o'zining 1 Hz qayta qaytarish g'akisini ro'yxatdan o'tkazadi.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` so'ralgan o'lchamga sig'adigan eng kichik o'lcham klassini tanlaydi.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Driver boshqaruvidagi qabul qilish havuzi orqasida birinchi qarzlanishda yaratiladi, keyin keshga saqlanadi; yaratish muvaffaqiyatsizlik natijasi keshga saqlanmaydi.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Variantlar nusxalanadigan quruvchi bo'lib, shartnomadagi `SockCfg` ni qoplashadi.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` chiziqli uchunchi: o'ziga olish uni iste'mol qilib joriy yadroga ro'yxatdan o'tkazadi, shu sababli bir xil deskriftor
  // ikki marta o'ziga olib bo'lmaydi.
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

## Dizayn konteksti

Standart kutubxonadagi `ToSocketAddrs` matnni domen nomi tahliliga beradi, ajratilishi yoki bloklanishi mumkin, shuningdek raqamli tahlil bilan nom tahlilini bir xil yo'lga bog'laydi. `hio_net` faqat raqamli manzillarni o'z zimmasiga oladi: matn joyida `SocketAddr::parse` ga beriladi, domen nomlari yuqori qatordagi `hio_dns` ga qoldiriladi. `ToSockAddr` trait orqali matn, `SocketAddr`, manzil va port korpleti hamda massivlar kabi manbalarni birlashtiradi, protokol kodlari qo'ng'iroq qiluvchi narsani ajratib ko'rsatish shart emas; `SingleAddrIter` yagona natijani ham iterator shaklida qaytarishga imkon beradi, qutiga qo'yish yoki `Vec` ajratish talab etilmaydi.

Bufer pulining tanlovi bogʻlanish haqiqatan ham boshqariladigan qabulni ishlatadimi, shunga bogʻliq. Faqat oddiy soketlarni yuborib qabul qiluvchi dasturlar driverning puliga ehtiyoj qilmaydi, faqat kam protokoll tahlili qiladigan dasturlar ham katta arena ga muhtoj emas. Ikkita `OnceCell` yaratish vaqtini birinchi qarzga kechiktiradi, `NetBufPool::new` oʻzi heap ajratmaydi, `NetCore::new` faqat umumiy qoʻllanma uchun bitta `Rc` ajratadi; `driver_pool` ning muvaffaqiyatsiz natijasi maydonga yozilmaydi, bir muddatli xato pulni butunlay ishlamasligini oldini oladi. Driver puili backend tomonidan barqaror blok soni asosida ajratiladi, mahalliy pul oʻlcham sinflari asosida arena ga xaritalanadi, ikkalasining maqsadi har xil, shuning uchun biri birisini boshlamaydi.

Arena trafik portlashida kengayadi, portlash tugagach boʻsh bloklar hali ham xarita sahifalarini band etib turadi. Har bir yadro allaqachon ishlovchining qayta tiklash tiki bor, pul faqat `ReclaimHook` sifatida roʻyxatdan oʻtkazish yetarli, oʻzi taymer yoki fon thread ega boʻlmasa ham; bir soniyalik aniqlik boʻsh xotirani qayta tiklashga yetarli va qayta tiklashning oʻzi yuk boʻlmasligini ta'minlaydi. Qayta tiklash ishlovchiga, pulga emas: boʻshlikni aniqlash uchun birlamli soat manbasi bor, pul oʻzi taymer ushlab turmasa ham, oʻzining ishlayotgan sikl ichida ekanini faraz qilmasa ham.

Soket deskriptori faqat bir marta roʻyxatdan oʻtkazilishi mumkin, `Unbound` iste'moldan foydalanuvchi `adopt` orqali shu cheklovni tizim tilmiga yozadi: qoʻllanma qiymat orqali uzatiladi, qabul qilingandan soʻng asl qiymat mavjud boʻlmaydi. Pul holati bir yadro uchun, `NetBufPool` ning `!Send + !Sync` thread orasida umumlashtirishni kompilyatsiya xatogiga aylantiradi; yadro orasida faqat `Unbound` koʻchiriladi, uning ushlab turgan xom qoʻllanma `Send` boʻlgani uchun. Shu tarzda atomli hisoblash yoki qulf talab qilinmaydi, toʻgʻrilik egallik, sinxronizatsiya primitivlari emas, ta'minlanadi.

## Ish unumdorligi bahosi tafsilotlari

${ ./bench/detail.md }
