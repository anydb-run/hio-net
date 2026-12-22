[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio UDP qatlami. U [hio_net](https://docs.rs/hio_net) soketlar bazasi va [hio_trait](https://docs.rs/hio_trait) datagram haydovchisi shartlari asosida portlar havuzi bog'lashni, ulangan soketlarni, 64 paketchi partiya yuborish/olishni, segmentatsiya va birlashtirish offload sozlashni hamda issiq bosqichlarda kogerent almashmasdan ishlovchi no-blokli tezkor yo'lni taqdim etadi.

Datagram stacki ikki xil tezlikka ega. Asinxron interfeys vazifani pauzaga olib, yadro oldinga intilguncha kutilishni davom ettiradi; `try_` seriyasi faqat bitta tizim chaqiruvini amalga oshiradi, soket bo'sh bo'lsa darhol `None` qaytaradi. Bir xil oynalar to'plami ikkalasini ham taqdim etadi: reaktor avval o'nlab `try_` chaqiruvlarni ketma-ket yo'nib navbatni bo'shatadi, faqat haqiqiy bo'sh holatda asinxron kutishga qaytadi.

## Asosiy xususiyatlar

- Ketma-ket portlar hovuzi: `UdpSock::bind_pool` `cnt` bo‘yicha ketma-ket portlarni bog‘laydi. `P` porti ko‘rsatilganda `P, P+1, …` ketma-ketligida bog‘laydi; port 0 bo‘lganda avval vaqtinchalik portni bog‘laydi, so‘ng yadro tanlagan portdan boshlab keyingi uyachalarni bog‘laydi, shuning uchun hovuzdagi portlar doimo ketma-ket bo‘ladi. Portlar tugab qolsa yoki biror uyachada xatolik yuz bersa, bog‘langan barcha soketlar sinxron ravishda bo‘shatiladi va hech qanday deskriptor qolmaydi.
- Oyna olib olish va port teshish: `UdpSock::from_std` bog'langan standart soketni bevosita qabul qiladi, deskriptorni qayta ochmaydi, port teshish bosqichida tanlangan port va yadro holati o'z holatida saqlanadi; `from_unbound` hali ro'yxatga olmagan oynani qabul qiladi. `connect` mavjud raqibni mahalliy holga keltiradi, `into_connected` bir xil oynani saqlaydigan `ConnectedUdp` ni taqdim etadi, u raqib manzilini saqlaydi, keyingi yuborish/olishda manzil uzilmaydi.
- Bitta tizim chaqiruvida massali ishlash: `UdpSendBatch` `BATCH_CAP` (64) chegarasida yuk va manzil manzillarini juftlashtirib saqlaydi, `UdpRecvBatch` har bir slot uchun yozishga mos buffer va bitta metamaxumat tayyorlaydi. Ikkalasi mos ravishda `UdpBatch` va `UdpBatchMut` mulkiy shartlarini amalga oshiradi, yadro yukni ushlab turgan paytda partiya konteyneri xavfsiz qaytarilishi mumkin. Qaytarilgan hisob yadro qabul qilgan paketlar soni bo'lib, u navbat uzunligidan kam bo'lishi mumkin; `drain_front` yuborilgan oldingi qismni olib tashlagandan so'ng qolgan qismini yubormaga davom etish mumkin, bo'sh navbat uchun partiya yuborish `EmptyBatch` bilan rad etiladi va haydovchiga tushirilmaydi.
- Havuzli olish slotlari: `UdpRecvBatch::from_net_pool` yadro ichki `NetBufPool` dan `SizeClass::K2` (2KB, bitta Ethernet kadrasi va protokol sarlavhasi) darajasidagi bloklarni ijaraga oladi, barqaror bosqichlarda faqat havuz bloklari qaytariladi, yangi ajratish bo'lmaydi. Har bir slot yuklanganda bitta marta nolga olib tashlanadi, shuning uchun `try_recv_batch` butun blok hajmini xavfsiz ravishda yadroga topshirishi mumkin.
- Offload sozlash: `set_gro` olishni birlashtirishni yoqib/o'chiradi, `gso_max_seg` bitta segment uchun maksimal yukni qaytaradi (1 bo'lsa qo'llab-quvvatlanmaydi degani), `set_tos_ecn` ECN bitlarini tashiydigan trafik toifasi bitysini sozlaydi. Qo'llab-quvvatlanmagan platformalar so'rovni qabul qilib, avvalgi xatti-harakatni saqlab qoladi, chaqiruvchi tomon platformani aniqlashni talab qilmaydi.
- No-blokli bo'shatish: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` faqat `WouldBlock` yoki `EAGAIN` holatida `None` qaytaradi, boshqa natijalar (qattiq xatolarni ham) `Some` ichida saqlanadi, reaktor qattiq xatoni "vaqtincha ma'lumot yo'q" deb o'zlashtirib qayta urinisha olmaydi. `send_gso` va `try_send_gso` segment uzunligi 0 bo'lganda `InvalidSegSize` bilan rad etiladi va buffer qaytariladi; bitta `try_send_gso` eng ko'p `BATCH_CAP` segmentni qamrab oladi, undan uzun buffer qaytarilgan bitlar soni asosida davom ettiriladi.

## Modul tuzilishi

- `src/lib.rs`: modul deklaratsiyalari va crate ildizdan tekis qayta eksport.
- `src/error.rs`: `UdpError` xato tarmoqlari `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` hamda `std::io::Error` ga o'tkazish.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` va ikkita massali mulkiy amalga oshirish.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, yopish qo'riqchisi va barcha yuborish/olish yo'llari.
- `examples/udp_batch.rs`: 64 paketchi partiya yuborish, partiya bo'shatish va segmentatsiya yuborishning to'liq namoyishi.

## Ishlatish misollari

Quyidagi to'liq ishlaydigan misol `examples/udp_batch.rs` ga mos keladi:

```rust
//! Moves a burst of datagrams through one batched system call and drains the
//! replies through the non-blocking path.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, net::Ipv4Addr, rc::Rc};

use hio_buf::{PooledBuf, SizeClass};
use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{DriverCfg, IoBufMut};
use hio_udp::{BATCH_CAP, UdpRecvBatch, UdpSendBatch, UdpSock};

/// Datagrams one burst moves.
const PKT_CNT: usize = BATCH_CAP;

/// Payload length of one datagram.
const PKT_LEN: usize = 64;

/// Segment payload size of the coalesced send.
const SEG_LEN: u16 = 256;

/// Bytes the coalesced send carries, spread over several segments.
const GSO_LEN: usize = SEG_LEN as usize * 4;

/// Rents one 2 KB pool block holding `len` bytes of `seq`.
fn payload_block(core: &NetCore<MockDriver>, seq: u8, len: usize) -> PooledBuf {
  let mut buf = core.pool().alloc_class(SizeClass::K2);
  for slot in &mut buf.as_uninit()[..len] {
    slot.write(seq);
  }
  // SAFETY: the loop above initialized exactly the first `len` bytes, which never
  // exceeds the block capacity.
  unsafe { buf.set_len(len) };
  buf
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Both sockets bind an ephemeral loopback port.
  let sender = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let receiver = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let peer = receiver.local_addr()?;

  exec.block_on(async move {
    // One batch queues one datagram per block rented from the core pool, and the
    // whole queue goes out in a single system call.
    let mut batch = UdpSendBatch::new();
    for seq in 0..PKT_CNT {
      batch.push(payload_block(&core, seq as u8, PKT_LEN), peer)?;
    }
    let (res, _batch) = sender.send_batch(batch).await;
    assert_eq!(res?, PKT_CNT);

    // The receiver drains the burst with one batched receive, then reads the
    // metadata of every datagram it published.
    let mut burst = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP);
    let cnt = receiver
      .try_recv_batch(&mut burst)
      .expect("a queued burst never waits")
      .expect("batched receive");
    assert_eq!(cnt, PKT_CNT);
    for idx in 0..cnt {
      let (payload, meta) = burst.pkt(idx).expect("published datagram");
      assert_eq!(payload.len(), meta.len);
      assert_eq!(meta.addr, sender.local_addr()?);
    }

    // A coalesced send splits one buffer into fixed segments, and the receiver
    // reports one metadata entry per datagram the kernel delivered.
    let payload = payload_block(&core, 0xA5, GSO_LEN);
    let (res, _buf) = sender.send_gso(payload, peer, SEG_LEN).await;
    assert_eq!(res?, GSO_LEN);
    let mut got = 0;
    while got < GSO_LEN {
      match receiver.try_recv_batch(&mut burst) {
        Some(Ok(seg_cnt)) => {
          for idx in 0..seg_cnt {
            let (part, _meta) = burst.pkt(idx).expect("published datagram");
            got += part.len();
          }
        }
        Some(Err(err)) => return Err(err.into()),
        None => break,
      }
    }
    assert_eq!(got, GSO_LEN);

    sender.close().await?;
    receiver.close().await?;
    println!("moved {PKT_CNT} datagrams in one batch and drained {got} segmented bytes");
    Ok::<_, Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## Loyihalash asoslari

Ko'p yo'nalishli agregatsiyadagi o'tkazish ikki narsaga bog'liq: bitta uyg'otishda necha datagram olib ketilishi va bitta tizim chaqiruvida necha taqdim etilishi. Paket-paket asinxron yuborish/olish issiq bosqichda har paket uchun bitta holat avtomati uyg'otish narxini to'laydi, partiya interfeysi 64 datagramni bitta tizim chaqiruviga siqadi, apparat segmentatsiyasi (Linux'da GSO, Windows'da USO, macOS'da `sendmsg_x`) va olishni birlashtirish (GRO/URO/`recvmsg_x`) bilan birga har bir uyg'otishda tashiladigan bitlar soni bir necha barobar oshadi.

Partiya konteynerlari shu sababdan barqaror chegara bo'yicha loyihalangan. `BATCH_CAP` kompilyatsiya davri doimiyi, ikkala konteyner jadvali uzunligi undan oshmaydi, bosqich shkalasi faqat bir joyda cheklanadi. Yuborish partiyasi yuk va manzil manzillarini ikkita parallel jadvalda saqlaydi, manzil indeks orqali olinadi, tuzilmalar orasida sakrash kerak emas; olish partiyasi har bir slot uchun bitta metamaxumatni qo'shadi, manba manzili, yuk uzunligi, offload segmenti uzunligi va ECN bitlari bir marta qaytariladi.

Olish slotlari to'g'ridan-to'g'ri yadro ichki havuzning 2KB darajasidan keladi. 1500 baytlik MTU va protokol sarlavhasi aynan bitta blokka sig'adi, havuz bloklari bosqichlar orasida takroran qaytariladi, barqaror holatda olish uchun yirikta ajratish bo'lmaydi. Slotlar yuklanganda nolga olib tashlanadi, shu sababdan butun blok hajmi boshlangan baytlardan iborat, no-blokli massali olish xom kesakni yadroga topshirishda boshlanmagan o'qish yuzaga kelmaydi.

No-blokli va asinxron bir xil oynalar to'plamidan foydalanadi, farq faqat semantikada. `try_` seriyasi qat'iy "faqat `WouldBlock`/`EAGAIN` holida `None`" qoidasiga amal qiladi, reaktor haqiqiy xatoga duch kelganda qayta urinishga yo'l qo'ymasligi kafolatlanadi; asinxron interfeys pauzaga olish va uyg'otish vazifalarini davom ettiradi. Chaqiruvchi tomon avval bo'shatib, so'ng kutish orqali uyg'otishlar sonini bosqichlar soni darajasigacha tushirishi mumkin.

Tutqichlar chiziqli. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` yagona egalikni topshiradi, `close` va `into_connected` esa qiymat bo‘yicha qabul qiladi; destruktor `sock_drop` orqali chaqiruvchi oqimda xotira ajratmasdan sinxron ravishda bo‘shatadi, faqat aniq chaqirilgan `close().await` drayverning asinxron yopilishini kutadi va xatoni qaytaradi, ikkala yo‘l ham deskriptorlarning sizib chiqishiga yo‘l qo‘ymaydi.
