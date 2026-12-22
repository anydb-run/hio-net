[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio'ning Unix domenli soket qatlami. U [hio_trait](https://docs.rs/hio_trait) ning `UdsDriver` yo'l interfeysi asosida ulanğan oqim, tinglovchi hamda o'qish/yozish yarim qismlarini taqdim etadi, aynan bir kompyuter ichidagi mahalliy IPC, SSH Agent kabi aloqani yagona yadro hodisalar siklida jamlashadi.

Interfeys faqat `Path` ni qabul qiladi, deskriptor turi, manzil tuzilmasi yoki platforma doimiylarini ochib bermaydi; pastki qatlam imkoniyatlari butunlay haydovchiga vakolat etiladi, crate ichida platformaga mos shartli kompilyatsiya bir qatordan ham yo'q, TCP, UDP, DNS, fayl yoki sinxron paketlarga ham bog'liq emas.

Identifikatorlar egalarlik asosida boshqariladi: `connect`, `accept` va `accept_unbound` ro'yxatga olingan yoki hali ro'yxatga olinmagan identifikatorlarni topshiradi; `close().await` driverning yopishni tugatishini kuzatib xatoni qaytaradi; destruktor esa `sock_drop` orqali chaqiruvchi thread'da ajratishsiz sinxron ravishda identifikatorni bo'shatadi. Bo'lindigan ikki yarim bitta gvardni umumlashtiradi; faqat so'nggi yarim yo'q qilinganda ulanish yopiladi, shuning uchun atomar hisoblagich yoki qulf kerak emas.

## Asosiy xususiyatlar

- Yo'l bog'lash va eskirgan yo'llar: `UnixListener::bind` va `bind_with_backlog` yo'lni faqat `UdsDriver::uds_bind` ga beradi. Eskirgan yozuvni olib tashlash mumkin yoki yo'qini haydovchi aniqlaydi, bu paket hech qachon ko'z yopib fayl o'chirmaydi, shuning uchun tinglovchi soket yoki bog'liq emas fayllar ustiga yozilmaydi.
- Ikki xil qabul sikli: `accept_unbound` hali ro'yxatga olinmagan boshqaruвchini qaytaradi, chaqiruvchi uni joriy yadroga olishi yoki avval joylash strategiyasiga berishi mumkin; `accept` joriy yadroda qabul qiladi; `serve` bog'lanishlarni bir joyda ketma-ket qayta ishlaydi; `serve_concurrent` har bir bog'lanish uchun yagona yadro vazifasini hosil qiladi, sekin ishlovchi qabul siklini sekinlatmaydi.
- Ishlatish va mulk bo'lish: `split` `ReadHalf` va `WriteHalf` ni ishladi, ajratmaydi va islohot sonini oshirmaydi; `into_split` ikkita mustaqil mulk bo'lgan, bir xil muhofizani baham ko'ruvchi yarim qismlarni beradi, o'qish va yozish ikki vazifada bir vaqtda olib borilishi mumkin, boshqaruвchi oxirgi yarim qism destruksiya bo'lganda yopiladi. `OwnedReadHalf::reunite` bir oqimning ikkala yarim qismini qayta `UnixStream` ga qaytaradi, turli oqimlar uchun erkin juftlashishda ikkala yarim qismini o'z ichiga olgan `ReuniteError` qaytariladi.
- Ixtiyoriy boshqaruвchi uzatish: haydovchi `UdsHandlePassDriver` ni amalga oshirganda, `send_with_handle` va `recv_with_handle` bir xabarda atomar ravishda native deskriptorlarni yuboradi va qayta oladi, bu bir kompyuter dagi jarayonlarga ochiq fayl yoki soketni uzatishda ishlatiladi.

## Modullar tuzilmasi

- `src/lib.rs`: modul deklaratsiyalari va crate ildiz qayta eksportlari.
- `src/error.rs`: `UdsError` ning muvaffaqiyatsizlik tarmoqlari `Net`, `Io`, `Closed`, hamda `std::io::Error` ga o'tish.
- `src/stream.rs`: `UnixStream`, ulanish va olib olish, yopish, identifikator uzatish hamda yo'q qilishda identifikatorni sinxron bo'shatish.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` va ikki xil qabul sikli.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ichki umumiy muhofiza va `ReuniteError`.
- `examples/uds_agent.rs`: uzunlik prefiksi fremlarining emulatsiya qilingan SSH Agent so'rov-javob namoyishi.

## Ishlatish namunalari

Quyidagi to'liq ishlaydigan namuna `examples/uds_agent.rs` ga mos keladi, aniq xotira orqali ishlaydi, barcha platformalarda bir xil natija beradi:

```rust
//! Simulated SSH agent request and response over a Unix domain socket.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform. Every message is a `u32` big-endian length followed by
//! that many payload bytes, the framing a real agent uses.

use std::{error::Error, io, path::Path, rc::Rc};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{AsyncReadRent, AsyncWriteRent, DriverCfg};
use hio_uds::{UnixListener, UnixStream};

/// Length of the big-endian frame prefix.
const HEAD_LEN: usize = 4;

/// Payload of one simulated `SSH_AGENTC_SIGN_REQUEST`.
const REQUEST: &[u8] = b"sign this payload";

/// Local path of the simulated agent socket.
const AGENT_PATH: &str = "/tmp/hio_uds_agent_demo.sock";

/// Writes one length-prefixed frame.
async fn write_frame<S: AsyncWriteRent>(sink: &mut S, payload: &[u8]) -> io::Result<()> {
  let len = u32::try_from(payload.len()).expect("frame length fits u32");
  let mut framed = Vec::with_capacity(HEAD_LEN + payload.len());
  framed.extend_from_slice(&len.to_be_bytes());
  framed.extend_from_slice(payload);
  let (res, _buf) = sink.write_all(framed).await;
  res
}

/// Reads one length-prefixed frame.
async fn read_frame<S: AsyncReadRent>(src: &mut S) -> io::Result<Vec<u8>> {
  let (res, head) = src.read_exact(vec![0u8; HEAD_LEN]).await;
  res?;
  let len = usize::try_from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]))
    .expect("frame length fits usize");
  let (res, body) = src.read_exact(vec![0u8; len]).await;
  res?;
  Ok(body)
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // The path is bound once; the driver decides whether a stale entry may be
  // reclaimed, so a live agent is never replaced.
  let listener = UnixListener::bind(core.clone(), Path::new(AGENT_PATH))?;

  exec.block_on(async move {
    // The agent accepts one connection, answers the request and closes.
    let agent_task = spawn_local(async move {
      let mut agent = listener.accept().await?;
      let request = read_frame(&mut agent).await?;
      let mut response = vec![0x0e];
      response.extend_from_slice(&[0x42; 256]);
      write_frame(&mut agent, &response).await?;
      Ok::<_, io::Error>(request)
    });

    // The client connects and splits, so one direction writes while the other
    // reads the reply through the shared half.
    let client = UnixStream::connect(core, Path::new(AGENT_PATH)).await?;
    let (rd, wr) = client.into_split();
    let mut out = &wr;
    write_frame(&mut out, REQUEST).await?;
    let mut src = &rd;
    let response = read_frame(&mut src).await?;

    let request = agent_task.await??;
    assert_eq!(request, REQUEST);
    assert_eq!(response.len(), 257);
    println!("agent answered {} bytes", response.len());
    Ok::<(), io::Error>(())
  })?;
  Ok(())
}
```

## Dizayn asoslari

Mahalliy oqimda tarmoq manzili yo'q, faqat bitta yo'l bor. Manzilni `Path` ga moslashtirgach, chaqiruvchi deskriptor turi, `sockaddr_un` kodlashi yoki platforma doimiylarini bilish majburiy emas; bog'lash, tinglash, qabul qilish va ulanish barchasi `UdsDriver` ga tushadi, shuning uchun crate ichida platformaga mos shartli kompilyatsiya yo'q.

Eskirgan yo'llar ma'nosi haydovchiga topshirilgan, chunki faqat haydovchi ushbu platformada bog'lashning muvaffaqiyatsizlik sabablarini biladi. macOS va Linux boshlanishida tekshirish ulanishini ishlatib «hech kim tinglamayapti» va «fayl hali ishlatilmoqda» ni farqlash mumkin, Windows dagi `AF_UNIX` qoidalari esa boshqacha; `hio_uds` o'zi `remove_file` ni chaqirsang, tinglovchi yo'lni yoki bog'liq emas faylni o'chirib qo'yishi mumkin.

Yopish chiziqlidir. Aniq `close().await` driverning jarayonni tugatishini kuzatib xatoni qaytaradi; destruktor `sock_drop` orqali chaqiruvchi thread'da ajratishsiz sinxron ravishda identifikatorni bo'shatadi, ijrochidan mustaqil, ikkala yo'l ham deskrriptor oqib chiqishiga sabab bo'lmaydi. Ajratish faqat bitta yadro ichida sodir bo'ladi: qarz olingan yarim faqat ikkita umumiy referansdan iborat; egalarlik yarimi `Rc` orqali bitta gvardni umumlashtiradi, so'nggi yarim yo'q qililganda sinxron bo'shatiladi. O'qish va yozish yo'nalishlari bir-biridan mustaqil, lekin tayyorlik qatlami har bir yo'nalish uchun faqat bitta kutuvchini saqlaydi – ikki vazifa bir vaqtda bir xil yo'nalishni kutolmaydi.
