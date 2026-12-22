[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio-nun UDP təbəqəsi. [hio_net](https://docs.rs/hio_net) soket əsasına və [hio_trait](https://docs.rs/hio_trait) datagram sürücü müqaviləsinə dayanaraq porta pool bağlanması, bağlı soketlər, 64 paketchə toplu göndərmə/qabul, segmentasiya və birləşmə offload tənzimləməsi, eləcə də isti burst zamanı korequt dəyişdirməyən bloklamağaz sürətli yol təqdim edir.

Datagram stack-da iki sürət var. Asinkron interfeys tapşırığı susudur, kernel irəliləyiş etdikdə oyandırır; `try_` seriyası yalnız bir sistem çağırması edər, soket boş olduqda dərhal `None` qaytarar. Eyni handle ikisini birdə təqdim edir, reaktor əvvəlcə onlarla ardıcıl `try_` çağırması ilə növbəni boşalda bilər, yalnız həqiqətən boş olanda asinkron gözləməyə keçər.

## Əsas xüsusiyyətlər

- Ardıcıl port poolu: `UdpSock::bind_pool` `cnt` əsasınca ardıcıl portları bağlayır. Port `P` göstərildikdə ardıcıllıqla `P, P+1, …` bağlanır; port 0 olduqda əvvəlcə bir müvəqqəti port bağlanır, sonra kernelin seçdiyi portla növbəti slotlar bağlanmağa davam edir – beləliklə pool içindəki portlar həmişə ardıcıl qalır. Portlar tükəndikdə və ya hər hansı bir slot uğursuz olduqda, artıq bağlanmış bütün socketlər sinxron şəkildə azad edilir və deskriptor qalmır.
- Handle əvəzə götürülməsi və punch-through: `UdpSock::from_std` artıq bağlanmış standart soketi birbaşə əvəzə götürür, deskriptoru yenidən açmır, punch-through mərhələsində seçilmiş port və kernel vəziyyəti olduğu kimi qorunur; `from_unbound` hələ qeydiyyatdan keçməmiş handle-ı əvəzə götürür. `connect` rıqib ünvanını sabitləşdirir, `into_connected` eyni handle-ı saxlayan `ConnectedUdp` təqdim edir, sonuncu rıqib ünvanını saxlayır, sonrakı oxuma/yazma zamanı ünvan keçirilmir.
- Tək sistem çağırması ilə batch işləmə: `UdpSendBatch` `BATCH_CAP` (64) limiti daxilində yük və mənbə ünvanını cütlərlə saxlayır, `UdpRecvBatch` hər yuva üçün yazıla bilən bir buffer və bir meta məlumat təyin edir. İkisi müvafiq olaraq `UdpBatch` və `UdpBatchMut` mülkiyyət müqavilələrini təmin edir, kernel yükü saxladıqda batch konteyneri təhlükəsiz şəkildə qayıda bilər. Qayıdan say kernel tərəfindən qəbul edilən paket sayıdır, növbənin uzunluğundan kiçik ola bilər; `drain_front` göndərilmiş prefiksi kəndirəndən sonra qalan hissəni göndərməyə davam edə bilər, boş növbənin batch göndərilməsi `EmptyBatch` ilə rədd edilir və sürücüyə ötürülmür.
- Pooşulmuş qabul yuvaları: `UdpRecvBatch::from_net_pool` kernel daxili `NetBufPool`-dan `SizeClass::K2` (2KB, bir ethernet çərçivəsi + protokol başlığı) sinfinin blokunu ödünç götürür, sabit burst zamanı yalnız pooş blokları yenidən qaytarılır, yeni ayrılma baş verməz. Hər yuva yüklənəndə bir dəfə sıfırlanır, beləliklə `try_recv_batch` bütün blok tutumunu təhlükəsiz şəkildə kernelə təqdim edə bilər.
- Offload tənzimləməsi: `set_gro` qabul birləşməsini açır, `gso_max_seg` tək segment üçün maksimal yük ölçüsünü (1 = dəstəklənməmə) bildirir, `set_tos_ecn` ECN bitlərini daşıyan TOS baytını təyin edir. Dəstəklənməyən platformalar tələbi qəbul edir və əvvəlki davranışı saxlayır, çağırmaçı platforma kəşf etməli deyil.
- Bloklamağaz boşaltma: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` yalnız `WouldBlock` və ya `EAGAIN` halında `None` qaytarır, digər nəticələr (sərt xətlər daxil) hamısı `Some` içində qorunur, reaktor sərt xətləri "zəmanətən data yoxdur" kimi qəbula alıb yenidən cəhd etməz. `send_gso` və `try_send_gso` segment uzunluğu 0 olduqda `InvalidSegSize` ilə rədd edir və buffer qaytarır; bir `try_send_gso` çağırması ən çox `BATCH_CAP` segmenti əhatə edir, daha uzun buffer qayıdan bayt sayı əsasınca davam etdirilir.

## Modulların strukturu

- `src/lib.rs`: modul elanları və crate kökü düz yenidən çıxarışları.
- `src/error.rs`: `UdpError`-un uğursuz variantları: `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, və `std::io::Error`-ə çevirmələr.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` və iki batch mülkiyyət tətbiqi.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, bağlanma qoruyucusu və bütün oxuma/yazma yolları.
- `examples/udp_batch.rs`: 64 paketchə batch göndərmə, batch boşaltma və segmentli göndərmənin tam nümayişi.

## İstifadə nümunələri

Aşağıdakı tam işlək nümunə `examples/udp_batch.rs`-ə uyğundur:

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

## Dizayn fonu

Multi-pass agregasiya throughput-unu iki amil müəyyən edir: bir oyandırma neçə datagram götürelə bilər və bir sistem çağırması neçəsini təsadüfə bilər. Paket-paket asinkron oxuma/yazma isti burst zamanı hər paket üçün bir dəfə vəziyyət maşınını oyandırır, batch interfeys 64 datagramı bir sistem çağırmasına sıxışdırır, hardware segmentasiya (Linux GSO, Windows USO, macOS `sendmsg_x`) və qabul birləşməsi (GRO/URO/`recvmsg_x`) ilə bərabər, hər oyandırma başına daşınan bayt sayı qat-qat artır.

Batch konteynerləri sabit limitə görə dizayn edilmişdir. `BATCH_CAP` kompilasiya dövrü sabitidir, iki konteynerin cədvəl uzunluğu ondan çox olmuyor, burst miqyası yalnız bir yerdə məhdudlaşdırılır. Göndərmə batch yük və mənbə ünvanını iki paralel cədvəldə saxlayır, indekslə ünvan götürülür, strukturlar arasında sıçrama tələb olunmur; qabul batch hər yuva üçün bir meta məlumat təyin edir, mənbə ünvanı, yük uzunluğu, offload segment uzunluğu və ECN bitləri bir dəfə qaytarılır.

Qabul yuvaları birbaşə kernel daxili pooşun 2KB sinfinə aiddir. 1500 baytlıq MTU + protokol başlığı dəqiq bir blokə sığır, pooş blokları burst-lar arasında təkrar-təkrar qaytarılır, sabit vəziyyətdə qabul heap ayrılmasına səbəb olmaz. Yuva yüklənəndə sıfırlanır, beləliklə bütün blok tutumu tələbləşdirilmiş baytlardır, bloklamağaz batch qabul çıplaq dilimləri kernelə təqdim edə bilər və tələbləşdirilməmiş oxuma olmaz.

Bloklamağaz və asinkron eyni handle-ləri paylaşır, fərq yalnız semantikadadır. `try_` seriyası "yalnız `WouldBlock`/`EAGAIN` `None`-dir" qaydasına qatı əməl edir, reaktor həqiqi xəta qarşılaşdıqda yenidən cəhdə yönəldilməz; asinkron interfeys susdurma və oyandırmanı davam etdirir. Çağırmaçı əvvəlcə boşaltıb sonra gözləyə bilər, oyandırma sayını burst sayı ilə eyni tərtibdə saxlaya bilər.

Handle lineardır. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` yeganə sahibini təhvil verir; `close` və `into_connected` qiymətlə götürülür. Destraktor `sock_drop` vasitəsilə çağırış thread-inə sıfır allocasiya ilə sinxron şəkildə azad edilir; açıq `close().await` isə sürücünün assinxron bağlanmasını gözləyir və səhvan qaytarır – iki yol da deskriptor sızmaz.
