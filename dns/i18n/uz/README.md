# hio_dns

hio DNS yechish qatlami. U domen so'rovlarni bir yadroli asinxron ish muhitida bajaradi va `getaddrinfo` kabi sinxron bloklanuvchi chaqiruvlarni potoklar havuziga tashlamaydi. Soketlar [hio_net](https://docs.rs/hio_net)dan olinadi, qabul-jo'natish haydovchisi shartnomasi esa [hio_trait](https://docs.rs/hio_trait)dan olinadi.

So'rov paketlari o'zgarmas stak buferiga yoziladi, javoblar bir xil paket ustida joyida tahlil qilinadi; natijalar TTL asosida yadro ichida keshga saqlanadi, bir xil nomdagi parallel so'rovlar faqat bitta tarmoq paketi yuboradi. Ikki to'plamli domenlar RFC 8305 bo'yicha `A` va `AAAA` ni parallel tahlil qiladi, so'ng almashinuvchi manzil ro'yxati bilan ulanishni yarishda o'rnatadi.

Standart holatda faqat UDP ishlatiladi. `tcp` xususiyati yoqilgach `resolve_auto`, `connect_happy` va `connect_happy_with` qoʻshiladi, kesilgan javoblar avtomaton TCP soʻrovlariga oʻtkaziladi.

## Ishlash samaradorligi baholash

${ ./bench.md }

## Asosiy xususiyatlar

- Heap-siz yig'ish asosidagi kodlash-dekodlash: `encode_query` savolni 1232 baytli stek massiviga yozadi va EDNS0 OPT yozuvi orqali 1232 baytli UDP yuklamasini e'lon qiladi; `decode_reply` javobni joyida o'qiydi va OPT'ni o'tkazib yuboradi. Siqish ko'rsatkichlari faqat qat'iy orqaga qoplash mumkin; qoplashlar soni, maqsad chegaralari va nom uzunligi uchun cheklovlar mavjud. Salbiy aylanma ko'rsatkichlar `PointerLoop` yoki `MalformedPkt` qaytaradi.
- Ixcham TTL keshi: o'zgarmas yuqori chegarali ikki zanjirli LRU, slotlar bo'sh zanjirli ro'yxatdan qayta ishlatiladi, kesh chegaraga yetgach o'smaydi. Har bir yozuv mutlaqo muddati o'tish vaqtini yozib oladi, 1 Hz to'plash iligi muddati o'tgan yozuvlarni tozalaydi.
- Yo'ldagi so'rovlarni birlashtirish: bir xil `(domen, tur)` parallel so'rovlari bitta `Notify` ni baham ko'radi, faqat birinchi chaqiruvchi tarmoqqa murojaat qiladi, qolganlari uyg'onilgach bir xil natijani o'qiydi. Lider bekor qilinganda ham vaqt tugashi natijasi e'lon qilinadi, keyin kelganlar doimiy so'ragan qolmaydi.
- Ikki-stack yarishi: bir vaqtda `AAAA` va `A` so'rovlari yuboriladi. `A` avval muvaffaqiyatli bo'lsa, `AAAA`ga 50 millisekundlik qo'shish vaqti beriladi; `AAAA` avval muvaffaqiyatli bo'lsa, `A` so'rovi davom etadi, chunki barcha IPv6 urinishlari muvaffaqiyatsiz bo'lganda faqat IPv4 ro'yxati zaxira sifatida qoladi. Bir oila muvaffaqiyatsiz yoki bo'sh bo'lsa, ikkinchi oila o'z so'rov muddati tugagunicha kutib turadi, bitta oila muvaffaqiyatsizligi sababli oldindan voz kechilmaydi. Ulanishda IPv6 va IPv4 navbat bilan tartiblanadi, 250 millisekundli oraliklarda urinishlar boshlanadi; yagona yo'lda bo'lgan urinish muvaffaqiyatsiz bo'lganda keyingi manzil darhol boshlanadi, birinchi muvaffaqiyatli ulanish barcha yutqazgan vazifalarni bekor qiladi va ularning soketlarini qaytaradi.
- UDP va TCP ikki yo'li: oddiy javoblar UDP orqali ketadi, nom xizmatkori soketi va qabul buferi xizmatkorga qayta ishlatiladi; `tcp` xususiyati yoqilgan va haydovchi `TcpDriver`ni amalga oshirgan holda, kesilgan belgisi bilan javoblar avtomatik ravishda ikki baytli uzunlik prefiksiga ega TCP so'rovlarga o'zgartiriladi.
- Tizim sozlamalari: `load_system_cfg` Unix tizimida `/etc/resolv.conf` va `/etc/hosts` fayllarni o'qiydi; Windowsda `%SystemRoot%\System32\drivers\etc\hosts` o'qiladi va har doim `localhost` uchun loopback manzil qo'shiladi. Fayl topilmasa, `127.0.0.1:53` va bo'sh tizim ro'yxatiga qaytadi; sandbox va Miri muhitida xulq-osdat bir xil qoladi.

## Fayl tuzilishi

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` va siqilgan ko'rsatkichlar himoyasi.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` va `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU slot jadvali va yo'ldagi so'rovlarni birlashtirish.
- `src/resolver/`: `Resolver` – tizim ro'yxati, kesh, UDP so'rovlari va TCP zaxirasidan mas'ul; `mod.rs` – umumiy holat va yagona so'rov kirish nuqtasi, `future.rs` – tayyor yoki yechilmagan qaytarish turlari, `udp.rs` va `tcp.rs` – mos ravishda ikki tashish yo'li.
- `src/eyeball.rs`: Manzil almashinuvi, ikki to'plamli tahlil yarishi va ulanish yarishi.
- `examples/dns_resolve.rs`: Tahlil, manzil almashinuvi va yarishning to'liq namoyishi.

## Ishlatish va interfeys

Quyidagi to'liq ishlaydigan namunalar `examples/dns_resolve.rs` ga mos:

```rust
//! Ikki-stack domenni yechish va olingan manzillar bo'yicha yarishni boshlash.
//!
//! Dastur aniq xotira orqasida ishlaydi: bir vazifa nom xizmatkori rolini o'ynaydi, yechar simulyatsiya orqali
//! tarmoqda haqiqiy datagramalarni qabul-jo'natadi, ijrochi simulyatsiya soatini oldinga suradi. Shu sababli chiqariladigan
//! manzillar tartibi har qanday platformada bir xil bo'ladi.
//!
//! `--features tcp` yoqilganda, misol shuningdek [`hio_dns::connect_happy`] orqali yechadi
//! va ulanadi: u avval kesilgan UDP javobni TCP orqali qayta urinadi, so'ng shu ulanish yarishini qo'llaydi.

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

/// Misol ulanishining porti.
const PORT: u16 = 8080;
/// Misol xizmatkor qaytaradigan har bir javob uchun TTL.
const TTL: u32 = 60;

/// Boshlangan, lekin bog'lanmagan oqim soketini ochish va o'ziga olish.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Loopback vaqtinchalik portda datagram soketini bog'lash.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Javob belgilari sohasini tuzish, ixtiyoriy kesilgan belgini o'rnatish.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query`dagi savolni qaytarish va bitta loopback manzil javobi qo'shish.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // So'rov oxiridagi EDNS0 OPT javobga qaytarilmaydi.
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

/// `A` uchun `127.0.0.1`, `AAAA` uchun `::1` javob berish, sikl bekor qilingunicha.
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

## Resulyutsiya interfeysi

`Resolver::resolve` tizim ro'yxati, TTL keshi, yo'lda birlashtirish, UDP so'rovi tartibida qiymat oladi va so'ralgan turdagi manzillar ro'yxati `AddrList`ni (`SmallVec<[IpAddr; 4]>`, odatda bittadan to'rttagacha manzil heap'ni talab qilmaydi) qaytaradi. Domenlar jamlab kichik harflarga o'tkaziladi va oxirgi nuqta olib tashlanadi; IP literal o'z-o'zini qaytaradi.

`Resolver::resolve_one` – shu tizim ro'yxatining sinxron yagona manzil sinovi: nom normallashtirilgan va ro'yxat yoki faqat bitta so'ralgan oila manziliga mos kelsa, `IpAddr`ni to'g'ridan-to'g'ri qaytaradi, future yaratilmaydi, faqat bitta manzil kerak bo'lgan chaqiruvchilar uchun mos; boshqa holatlarda `None` qaytaradi va `resolve` kesh va tarmoqdan davom etadi.

U `ResolveFuture` qaytaradi: yagona manzil tizim ro'yxati mos kelganda nom normallashtirish o'tkazib yuboriladi, faqat bitta manzil saqlanadi va birinchi polingda yig'ilib qaytariladi, ro'yxatdan so'rov va bu yig'ish chaqiruvchiga ichki bajariladi; kesh yoki boshqa tizim ro'yxati mos kelganda ham birinchi polingda to'g'ridan-to'g'ri natija beriladi; faqat haqiqiy so'rov yuborilganda qutilash va tashish xarajati keladi, shuningdek tarmoq holat mashinasi trait object shaklida qutiladi, kelajak turlari undagi aniq tur parametrini olib yurmaydi.

`Resolver::resolve_auto` `tcp` xususiyati yoqilganda ishlash imkoniyatiga ega. U avval shu UDP yo'lidan o'tadi, kesilgan belgisi olinganda avtomatik TCP so'roviga o'tadi va to'liq natijani shu keshga yozadi; yadro ortiqcha datagramani o'z buferiga moslash uchun qisqartirib, kesilgan belgisiz lekin yechib bo'lmaydigan javobni ham TCP yo'liga o'tkazadi.

`connect_happy` ham `Resolver::resolve_auto` orqali ikki to'plamli manzillarni tahlil qiladi, shuning uchun kesilgan UDP javoblar avval TCP orqali to'ldiriladi, so'ng ulanish yarishiga kiradi.

`connect_happy_with` shu jarayonning umumiy koʻrinishidir: rezolyutor, domen va portdan tashqari `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` ni ham qabul qiladi, ulanish qanday oʻrnatilishini chaqiruvchi tomon hal qiladi, gʻolib oʻz manzili bilan birga qaytariladi. `connect_happy` esa `NetCore` orqali TCP oqimini ochib boshqarib oladigan ichki `dial`dir.

`Resolver<D, C = SystemClock>` soati almashtirilishi mumkin. `Resolver::new` tizim soati va standart keshdan foydalanadi; `Resolver::with_cache` maxsus soatga ega `Rc<DnsCache<C>>` ni qabul qiladi, bu testlar yoki mavjud natijalarni baham koʻrish uchun qulay; `core`, `cfg` va `cache` mos ravishda tarmoq yadrosi, sozlamalar va keshni ijaraga oladi.

## Kodlash/dekodlash interfeysi

`QType` `A`, `AAAA` yoki `TXT`ni ifodalaydi. `encode_query` chaqiruvchining 1232 baytli massivida EDNS0 OPT bilan rekursiv so'rov yozadi va uzunlikni qaytaradi; `decode_reply` tranzaksiya raqamini, javob bitini va siqish ko'rsatkichlarini tekshiradi, kesilgan belgisi, minimal TTL va manzil yozuvlarini ajratib oladi. `decode_txt_li` shu xabar ichidagi TXT yozuvlarini tushiradi.

## Sozlamalar interfeysi

`DnsCfg` nomserverlar roʻyxati, host jadvali, yagona vaqtinchilik va qayta urinish davralari sonini saqlaydi. Standart vaqtinchilik 2 soniya, qayta urinishlar soni ikki davra. `with_host_map` `AddrList` ga aylantiriladigan istalgan qiymatni qabul qiladi; `HashMap<String, Vec<IpAddr>>` va `parse_host_file` natijalari toʻgʻridan-toʻgʻri uzatilishi mumkin.

`parse_resolv_conf` va `parse_host_file` sof matn tahlil funksiyalari bo'lib, fayl tizimiga murojaat qilmaydi. `load_system_cfg` platforma fayllarini o'qib sozlamalarni to'ldiradi; fayllar mavjud bo'lmasa loopback server va bo'sh xost jadvali saqlanadi.

## Kesh interfeysi

`DnsCache<C = SystemClock>` manzil roʻyxatini `QueryKey` kalit boʻyicha saqlaydi. `new` tizim soatidan foydalanadi, `with_clock` maxsus soatni qabul qiladi; ikkalasi ham yadro kontekstiga kirilganda `enable_reclaim` orqali 1 Hz qayta tiklash ganchoqini roʻyxatdan oʻtkazadi. Ganchoq `hio_exec::WeakReclaim` orqali zaif havola ushlab turadi, kesh umrini uzaytirmaydi, `Drop` da roʻyxatdan chiqariladi. `insert` soniya darajasidagi TTL boʻyicha yozadi, `get` oʻqib LRU tartibini yangilaydi, `evict_expired` muddati oʻtgan yozuvlarni darhol tozalaydi; `now_ns`, `len` va `is_empty` kuzatish uchun xizmat qiladi.

## Yarish interfeysi

`interleave_addr_li` IPv6 va IPv4 almashinuv tartibida maqsad manzil ro'yxatini hosil qiladi.

`race_resolve` ikki manzil oilasini parallel hal qiladi. `A` avval kelganda `AAAA` ga 50 millisekundlik quvib yetishish vaqti beriladi; `AAAA` avval kelganda `A` ishlashda davom etadi, IPv4 zaxira roʻyxati saqlanib qoladi. `tcp` xususiyati yoqilgandan soʻng `race_resolve_auto` ham taqdim etiladi, UDP javobi kesilganda avtomatik TCP soʻroviga oʻtadi.

`race_connect` berilgan oralik bilan ulanish urinmalarini navbat bilan boshlaydi, birinchi muvaffaqiyatli natija qaytgach qolgan vazifalarni bekor qiladi.

`connect_happy_with` `tcp` xususiyati yoqilganda ishlaydi, soʻrovni, manzil almashinuvini va ulanish poygasini bitta chaqiruvga birlashtiradi, chaqiruvchi `dial` ni taʼminlaydi, gʻolib ulanish va qarshi tomon manzilini qaytaradi. `connect_happy` uning ichki TCP versiyasi boʻlib, toʻgʻridan-toʻgʻri `D::Sock` ni qaytaradi.

## Ishlash samaradorligi baholash tafsilotlari

${ ./bench/detail.md }
