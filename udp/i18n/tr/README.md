[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio'nun UDP katmanı. [hio_net](https://docs.rs/hio_net) çorap temelini ve [hio_trait](https://docs.rs/hio_trait) datagram sürücü sözleşmesini referans alarak; port havuzu bağlama, bağlantılı çorap, 64 paket toplu gönderme/alma, segmentasyon ve birleştirme offload ayarları ile sıcak patlamalarda coroutine değiştirmeden çalışan non-blocking hızlı yol sağlar.

Datagram yığını iki hızda çalışır. Asenkron arayüz görevi askıya alır, kernel ilerleme kaydedene kadar uyandırır; `try_` serisi yalnızca tek system call gönderir, çorap boşsa anında `None` döndürür. Aynı handle seti ikisini birden sunar; event loop onlarca `try_` üst üste göndererek kuyruğu boşaltabilir, gerçekten boş kaldığında asenkron bekleme moduna düşer.

## Öne Çıkan Özellikler

- Sürekli port havuzu: `UdpSock::bind_pool`, `cnt` değerine göre ardışık portlar bağlar. `P` portu belirtildiğinde sırasıyla `P, P+1, …` bağlanır; port 0 ise önce geçici bir port bağlanır, ardından kernel'in seçtiği portla sonraki slotlar bağlanmaya devam eder, böylece havuzdaki portlar her zaman ardışık kalır. Portlar tükenir veya herhangi bir slot başarısız olursa, bağlanmış tüm çoraplar senkron olarak serbest bırakılır, descriptor bırakılmaz.
- Handle devralma ve NAT delme: `UdpSock::from_std`, zaten bağlanmış standart çorabı doğrudan devralır, descriptor'ı yeniden açmaz; NAT delme aşamasında seçilen port ve kernel durumu olduğu gibi korunur. `from_unbound` henüz kaydedilmemiş handle'ı devralır. `connect` varsayılan karşı tarafı sabitler, `into_connected` aynı handle'ı tutan `ConnectedUdp` teslim eder; bu nesne karşı taraf adresini saklar, sonraki gönderme/almada adres iletme gerekmez.
- Tek system call ile toplu işleme: `UdpSendBatch`, `BATCH_CAP` (64) üst sınırıyla yük ve hedef adresi çiftler hâlinde saklar; `UdpRecvBatch` her slot için bir yazılabilir tampon ve bir metadata hazırlar. İkisi sırasıyla `UdpBatch` ve `UdpBatchMut` sahiplik sözleşmelerini uygular; kernel yükü tutarken toplu konteyner güvenle döndürülebilir. Dönen sayaç, kernel'in kabul ettiği paket sayısıdır ve kuyruk uzunluğundan küçük olabilir; `drain_front` gönderilen bu öneki kaldırınca kalan kısım gönderilmeye devam edilebilir. Boş kuyrukta toplu gönderme `EmptyBatch` ile reddedilir, sürücüye inmez.
- Havuzlanmış alma slotları: `UdpRecvBatch::from_net_pool`, kernel içi `NetBufPool`'dan `SizeClass::K2` (2KB, bir Ethernet çerçevesi + protokol başlığı) sınıfındaki blokları ödünç alır; kararlı patlamada yalnızca havuz blokları geri alınır, yeni atama yapılmaz. Her slot yüklenirken bir kez sıfırlanır, bu sayede `try_recv_batch` tüm kapasiteyi güvenle kernel'e teslim edebilir.
- Offload ayarları: `set_gro` alma birleştirme (GRO) anahtarını açar/kapatır, `gso_max_seg` tek segmentin maksimum yükünü raporlar (1 desteklenmediği anlamına gelir), `set_tos_ecn` ECN bitlerini taşıyan TOS baytını ayarlar. Desteklenmeyen platformlar isteği kabul eder ve mevcut davranışı korur; çağıran taraf platformu tespit etmeye gerek duymaz.
- Non-blocking boşaltma: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` yalnızca `WouldBlock` veya `EAGAIN` durumunda `None` döndürür; diğer tüm sonuçlar (sert hatalar dahil) `Some` içine sarılır, event loop sert hatayı "geçici olarak veri yok" sanıp yeniden denemez. `send_gso` ve `try_send_gso`, segment boyutu 0 ise `InvalidSegSize` ile reddedilir ve tampon iade edilir; tek `try_send_gso` en fazla `BATCH_CAP` segmenti kapsar, daha uzun tamponlar dönen bayt sayısına göre devam ettirilir.

## Modül Yapısı

- `src/lib.rs`: Modül açıklamaları ve crate kökünde düz yeniden dışa aktarma.
- `src/error.rs`: `UdpError` hata dalları `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` ve `std::io::Error`'a dönüştürme.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` ve iki toplu sahiplik uygulaması.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, kapatma koruyucusu ve tüm gönderme/alma yolları.
- `examples/udp_batch.rs`: 64 paket toplu gönderme, toplu boşaltma ve segmentli göndermenin eksiksiz demosu.

## Kullanım Örneği

Aşağıdaki eksiksik çalıştırılabilir örnek `examples/udp_batch.rs`'a karşılık gelir:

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

## Tasarım Arka Planı

Çok yollu toplulaştırmanın verimliliği iki şeye bağlıdır: bir uyandırmada kaç datagram taşınabildiği ve bir system call'da kaç paketin gönderilebildiği. Paket bazlı asenkron gönderme/alma, sıcak patlamada her paket için state machine uyandırma bedeli öder; toplu arayüz 64 datagramı tek system call'a sığdırır. Donanım segmentasyonu (Linux GSO, Windows USO, macOS `sendmsg_x`) ve alma birleştirme (GRO/URO/`recvmsg_x`) ile birlikte, uyandırma başına taşınan bayt sayısı katlanarak artar.

Toplu konteynerler bu nedenle sabit üst sınıra göre tasarlanmıştır. `BATCH_CAP` derleme zamanı sabitidir; iki konteynerin tablo uzunluğu bu sınırı aşmaz, patlama ölçeği yalnızca tek noktada kısıtlanır. Gönderme topluluğu yük ve hedef adresi iki paralel tabloda tutar, adrese indeksle erişilir, yapılar arasında sıçrama gerekmez; alma topluluğu her slot için bir metadata atar, kaynak adres, yük uzunluğu, offload segment boyutu ve ECN bitleri tek seferde geri döner.

Alma slotları doğrudan kernel içi havuzun 2KB sınıfından gelir. 1500 baytlık MTU + protokol başlığı tam bir bloğa sığar; havuz blokları patlamalar arasında sürekli geri alınır, kararlı durumda alımda heap ataması yapılmaz. Slotlar yüklenirken sıfırlanır, tüm blok kapasitesi baştan yazılmış bayt demektir; non-blocking toplu alma kernel'e ham slice verebilir, baştan yazılmamış okuma olmaz.

Non-blocking ve asenkron aynı handle setini paylaşır, fark yalnızca semantiktir. `try_` serisi "yalnızca `WouldBlock`/`EAGAIN` `None`'dır" kuralını katı şekilde uygular; event loop gerçek bir hata ile karşılaştığında yeniden denemeye aldanmaz. Asenkron arayüz askıya alma ve uyandırma işlevini sürdürür. Çağıran önce boşaltıp sonra bekleyebilir, uyandırma sayısını patlama sayısıyla aynı mertebede tutar.

Handle'lar doğrusaldır (linear). `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` tek sahip teslim eder; `close` ve `into_connected` değer olarak alır. İmha, `sock_drop` üzerinden çağıran thread'de sıfır atamayla senkron serbest bırakma yapar; explicit `close().await` ise sürücünün asenkron kapatmasını bekleyip hata döndürür. İki yol da descriptor sızıntısı yapmaz.
