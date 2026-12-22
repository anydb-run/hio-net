[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio TCP qatlami. U [hio_net](https://docs.rs/hio_net) socket asosida chiziqli socket quruvchisini, kuzatuvchini, ulangan oqimni va ajratilgan yarim qismlarni taqdim etadi; bog'lash, ulanish, qabul qilish va yuborishni yagona yadroli hodisa sikliga yig'adi.

Interfeys egallik asosida loyihalangan: sozlash usullari quruvchini iste'mol qilib uni qaytaradi; `bind`, `listen`, `connect` boshqaruvchini qiymat bo'yicha o'tkazadi; ajratilgan ikkita yarim qism bitta deskriptorni hamkorlikda ushlaydi va oxirgi yarim qism so'nishida ulanish yopiladi. Shu sababli bir xil socket ikkita ro'yxatga olinmaydi, yarim qismlar orasida atom hisoblagich yoki qulf ham zarur emas.

Yopish ikki yoʻnalishdan amalga oshiriladi: aniq `close().await` haydovchi toʻliq tugatsiguncha kutib, yopish xatosini qaytaradi; destruktor esa `sock_drop` orqali asosiy tredda nol ajratish bilan sintxron ravishda handle'ni chiqaradi, hodisalar siklini bloklamaydi.

## Asosiy xususiyatlar

- NAT teshik olish usulidagi qayta ulanish bogʻlashi: `TcpSock` `set_reuse_addr` va `set_reuse_port` orqali qayta ishlatish sozlamalarini belgilaydi, `bind` lokal manzilni ochib bogʻlaydi, `connect` allaqachon bogʻlangan handle'da toʻgʻridan-toʻgʻri ulanish oʻrnatadi, lokal port ulanishdan oldin va keyin oʻzgarmay qoladi. Bogʻlanmagan holda `connect` har bir nomzod manzil uchun yangi handle ochadi, muvaffaqiyatsiz boʻlganida avval sintxron chiqaradi, keyin keyingisini sinaydi; `connect_with` birinchi yukmani qoʻl ushlash bosqichida birga chiqaradi va barcha muvaffaqiyatsiz yoʻllarda buferni qaytaradi.
- Ikkila rejimdagi kuzatuv: `TcpListener::bind_reused` manzil va port qayta foydalanishini bir vaqtda yoqadi, bir necha yadro bir xil manzilga bog'lana oladi, yadro (kernel) yangi ulanishlarni har bir qo'shma to'plamiga taqsimlaydi; `TcpListener::bind` faqat manzil qayta foydalanishini yoqadi, qayta ishga tushirilgan serverlar dastlabki portni bevosita qaytarib olishi uchun xizmat qiladi. `accept_unbound` hali ro'yxatga olinmagan boshqaruvchini qaytaradi; `accept` bu yadroda qabul qiladi; `serve` boshidan seriyali ishlaydi; `serve_concurrent` har bir ulanish uchun yadro vazifasini yaratadi. `mesh` xususiyati yoqilganda `serve_dispatch` ro'yxatga olinmagan boshqaruvchini `SockCorePort` ga beradi, joylashtirish siyosati uni eng kam yuklanishdagi ish yadrosiga yuboradi.
- Yassi oqim va boshqarilgan qabul: `TcpStream` bo'sh holatda kernel buferini ushlamaydi; boshqaruvchi, umumiy drivar va pool egasi hamda ixtiyoriy qabul oynasi 128 baytdan kam holatga sig'adi. `recv_managed` drivar poolidan blok ijaraga oladi; `AsyncReadManaged::fill_buf` va `consume` to'g'ridan-to'g'ri shu blokda o'qiydi, oyna bo'shatilganda qaytariladi.
- Talabga koʻra nol nusxa yozish: `AsyncWriteRent::write` har doim oddiy yuborish yoʻlidan oʻtadi; `write_zc` nol nusxani aniq tanlaydi, yukma `SEND_ZC_THRESHOLD` (4096 bayt) ga yetganda haydovchining nol nusxa yuborishiga topshiradi, kichikroq yukmalar hali ham yadroga nusxalanadi, kichik freymlar uchun roʻyxatdan oʻtkazish va bajarilish callback xarajatlarini toʻlashdan qochiladi.
- Atom operatsiyalarsiz, ikkita yarim qism bilan to'liq ikki tomonlama: `split` `ReadHalf` va `WriteHalf` ni ijaraga beradi, taqsimot yoki referens hisobini oshirmaydi; `into_split` har biri umumiy sokinchi egasi bo'lgan ikkita yarim qismlarni beradi, o'qish va yozish bir vaqtda amalga oshiriladi, boshqaruvchi oxirgi yarim qism so'nishida yopishni amalga oshiradi. `OwnedReadHalf::reunite` bir xil oqimning ikkita yarim qismini `TcpStream` ga qayta birlashtiradi va hali iste'mol qilinmagan qabul oynasini o'ziga oladi; oqimlararo juftlash ikkita yarim qism bilan `ReuniteError` ni qaytaradi.

## Xususiyat eshigi

| Xususiyat     | Holat   | Vazifa                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Standart qurilish | Xususiyatsiz | Lokal bog'lash, ulanish, kuzatuv, ajratish va almashinuv; [hio_mesh](https://docs.rs/hio_mesh) ga bog'liq emas                          |
| `mesh`   | Standart emas | `TcpListener::serve_dispatch` va `TcpError::Mesh` ni qo'shadi, [hio_mesh](https://docs.rs/hio_mesh) bog'liqlikni kiritadi |

## Modullar tuzilishi

- `src/lib.rs`: modul deklaratsiyalari va crate ildizidan qayta eksport.
- `src/error.rs`: `TcpError` ning muvaffaqiyatsiz tarmoqlari `Net`, `Io`, `Closed`, `ManagedPending` va `Mesh`, shuningdek `std::io::Error` ga o'tkazish.
- `src/sock.rs`: `TcpSock` quruvchisi va bog'lash, ulanish jarayonlari.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` va uch xil qabul sikli.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, boshqarilgan qabul oynasi va moslashuvchan yuborish.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ichki umumiy sokinchi va `ReuniteError`.
- `examples/tcp_echo.rs`: qayta foydalanuvchan kuzatuv, teshik ochish uslubidagi bog'lash, ajratilgan yarim qismlar orqali esholash va boshqarilgan o'qishning to'liq namoyishi.

## Ishlatish namunasi

Quyidagi to'liq ishlaydigan namuna `examples/tcp_echo.rs` ga mos keladi:

```rust
//! Echo one payload through a reused listener and a split, full-duplex stream.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, io, net::Ipv4Addr, rc::Rc};

use hio_buf::IoBufExt;
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_tcp::{OwnedReadHalf, OwnedWriteHalf, SEND_ZC_THRESHOLD, TcpListener, TcpSock};
use hio_trait::{AsyncReadManaged, AsyncReadRent, DriverCfg, TcpDriver};

/// Sends the whole initialized prefix through the shared write half.
///
/// A send may accept only part of the payload, so the unsent tail is retried as
/// a slice of the returned buffer.
async fn send<D: TcpDriver>(wr: &OwnedWriteHalf<D>, mut buf: Vec<u8>) -> io::Result<Vec<u8>> {
  let mut sent = 0;
  while sent < buf.len() {
    let (res, view) = wr.write_zc(buf.slice(sent..)).await;
    buf = view.into_inner();
    match res? {
      0 => return Err(io::Error::from(io::ErrorKind::WriteZero)),
      cnt => sent += cnt,
    }
  }
  Ok(buf)
}

/// Echoes every received byte back through the shared halves.
async fn echo<D: TcpDriver>(
  mut rd: &OwnedReadHalf<D>,
  wr: &OwnedWriteHalf<D>,
) -> io::Result<usize> {
  let mut total = 0;
  // One buffer is reused across iterations; a receive replaces its prefix.
  let mut buf = vec![0u8; SEND_ZC_THRESHOLD];
  loop {
    let (res, back) = rd.read(buf).await;
    let cnt = res?;
    buf = back;
    if cnt == 0 {
      return Ok(total);
    }
    total += cnt;
    // `write_zc` takes the zero-copy path at or above 4 KiB and copies below.
    buf = send(wr, buf).await?;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Address and port reuse lets several cores bind the same listening address.
  let listener = TcpListener::bind_reused(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let addr = listener.local_addr()?;

  exec.block_on(async move {
    // Reuse flags let the client pick its local port before connecting, so the
    // bound address survives the handshake.
    let bound = TcpSock::new_v4(core.clone())
      .set_reuse_addr(true)
      .set_reuse_port(true)
      .set_nodelay(true)
      .bind((Ipv4Addr::LOCALHOST, 0))?;
    let local = bound.local_addr()?;
    let client = bound.connect(addr).await?;

    let (server, peer) = listener.accept().await?;
    assert_eq!(peer, local);

    // The server halves run on their own task: one direction reads while the
    // other writes.
    let (rd, wr) = server.into_split();
    let echo_task = spawn_local(async move { echo(&rd, &wr).await });

    // The client writes from its own task while this task reads the echoes.
    let (mut crd, cwr) = client.into_split();
    let payload = vec![b'e'; SEND_ZC_THRESHOLD];
    let writer = spawn_local(async move {
      let buf = send(&cwr, payload).await?;
      Ok::<_, io::Error>((cwr, buf))
    });

    // Managed windows read the echo: fill, copy the bytes, then consume them.
    let mut got = Vec::with_capacity(SEND_ZC_THRESHOLD);
    while got.len() < SEND_ZC_THRESHOLD {
      let window = crd.fill_buf().await?;
      if window.is_empty() {
        return Err(io::Error::new(
          io::ErrorKind::UnexpectedEof,
          "echo ended before the payload came back",
        ));
      }
      let cnt = window.len().min(SEND_ZC_THRESHOLD - got.len());
      got.extend_from_slice(&window[..cnt]);
      crd.consume(cnt);
    }

    let (cwr, echoed) = writer.await??;
    assert_eq!(echoed, got);

    // Rejoining the halves restores one stream, which is closed explicitly.
    let stream = crd.reunite(cwr).expect("halves belong to the same stream");
    stream.close().await?;

    let total = echo_task.await??;
    assert_eq!(total, SEND_ZC_THRESHOLD);
    println!("echoed {total} bytes");

    // The same address stays reusable: a second live listener shares `addr`.
    let second = TcpListener::bind_reused(core, addr)?;
    assert_eq!(second.local_addr()?, addr);

    second.close().await?;
    listener.close().await?;
    Ok(())
  })?;
  Ok(())
}
```

## Loyihalash asoslari

Deskriptor faqat bir marta ro'yxatga olinishi mumkin bo'lgan shart interfeys shaklini belgilaydi. `TcpSock` ning `bind` o'zini iste'mol qilib qaytaradi; allaqachon bog'langan qiymat qayta bog'langanda `InvalidInput` qaytadi; `listen` va `connect` boshqaruvchini qiymat bo'yicha oladi, chaqiruvchi topshirilgandan keyin undan foydalana olmaydi. Teshik ochish uchun kerak bo'lgan uch bosqich qayta foydalanish sozlamalari, lokal manzilni bog'lash va qarama-qarshi tomonga ulanish sifatida mustahkamlangan.

Kuzatuvchi bir xil manzilga bog'langanda yadro (kernel) yangi ulanishlarni turli to'plamlarga taqsimlashdan mas'ul; yadrolararo taqsimot bitta ma'lumot ko'chirishni keltirmaydi. `accept_unbound` ro'yxatga olinmagan boshqaruvchini qaytaradi, shu sababli joylashtirish siyosati har qanday yadro qabul qilishdan oldin maqsad manzilini ko'ra oladi; `serve_dispatch` boshqaruvchini to'g'ridan-to'g'ri ish yadrosiga beradi, avval qabul yadrosida ro'yxatga olib keyin ko'chirish yo'lini qisqartiradi.

Oqim yadro buferini haqiqiy zarurat tugʻilgunga qadar kechiktiradi. Boshqarilayotgan qabul pool bloklari bilan bir oʻqishni koʻtaradi, oyna toʻliq ishlatilgach darhol qaytaradi, boʻsh turayotgan ulanish blok band etmaydi; oddiy oʻqishlar chaqiruvchi tomon buferidan foydalanishni davom ettiradi. Nol nusxa yuborish xotirani roʻyxatdan oʻtkazish va yakunlashni kutishni talab qiladi, mustaqil xarajat kichik yukmalarga tushsa samarali boʻlmaydi, shuning uchun `write_zc` `SEND_ZC_THRESHOLD` asosida nol nusxa va nusxalash orasida almashadi; `AsyncWriteRent::write` shu almashuvda ishtirok etmaydi, har doim oddiy yuborish yoʻlidan oʻtadi.

Bölish faqat bitta yadro ichida sodir boʻladi. Qarzin yarmasi referens hisobini oʻz ichida saqlamaydi; mulkiy yarmasi `Rc` orqali bitta gʻardni umumlashtiradi, oxirgi yarmi destruktirlanganda sintxron ravishda chiqaradi. Oʻqish va yozish yoʻnalishlari mustaqil, lekin tayyorlik qatlami har yoʻnalish uchun faqat bir kutuvchini saqlaydi, ikki vazifa bir yoʻnalishni bir vaqtda kutolmaydi. Gʻard `sock_drop` orqali chaqiruvchi tredda sintxron ravishda handle'ni chiqaradi, vazifa ajratilmaydi, ijrochiga bogʻliq emas va oqmaydi.
