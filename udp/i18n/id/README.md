[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Lapisan UDP hio. Di atas fondasi socket [hio_net](https://docs.rs/hio_net) dan kontrak driver datagram [hio_trait](https://docs.rs/hio_trait), menyediakan pengikatan pool port, socket terhubung, batch kirim/terima 64 paket, penyetelan offload segmentasi dan penggabungan, serta jalur cepat non-blokir tanpa pengalihan korentin pada hot burst.

Tumpukan datagram memiliki dua kecepatan. Antarmuka asinkron menangguhkan task dan menunggu kernel memberikan kemajuan sebelum membangunkan; seri `try_` hanya melakukan satu sistem call, langsung mengembalikan `None` saat socket kosong. Sekelompok handle yang sama menyediakan keduanya, reaktor dapat menembakkan puluhan `try_` beruntun untuk mengosongkan antrean, dan hanya beralih ke waiting asinkron saat benar-benar kosong.

## Fitur Inti

- Pool port berurutan: `UdpSock::bind_pool` mengikat port berurutan sesuai `cnt`. Jika port `P` ditentukan, pengikatan dilakukan secara berurutan `P, P+1, …`; jika port bernilai 0, terlebih dahulu mengikat satu port sementara, lalu menggunakan port yang dipilih kernel untuk melanjutkan pengikatan slot berikutnya, sehingga port dalam pool selalu berurutan. Ketika port habis atau slot mana pun gagal, semua socket yang telah diikat dilepaskan secara sinkron, tanpa meninggalkan deskriptor.
- Pengambilalihan handle dan punch-through: `UdpSock::from_std` langsung mengambil alih socket standar yang sudah terikat, tidak membuka ulang descriptor, port yang dipilih di fase punch-through dan status kernel tetap asli; `from_unbound` mengambil alih handle yang belum terdaftar. `connect` menetapkan lawan default, `into_connected` menyerahkan `ConnectedUdp` yang memegang handle yang sama, yang menyimpan alamat lawan sehingga kirim/terima berikutnya tidak perlu mengirim alamat lagi.
- Batch processing dalam satu sistem call: `UdpSendBatch` menyimpan pasangan payload dan alamat tujuan dengan batas atas `BATCH_CAP` (64), `UdpRecvBatch` menyiapkan blok buffer yang dapat ditulis dan satu metadata untuk setiap slot. Keduanya masing-masing mengimplementasikan kontrak kepemilikan `UdpBatch` dan `UdpBatchMut`, kontainer batch dapat dikembalikan dengan aman selama kernel memegang payload. Jumlah yang dikembalikan adalah jumlah paket yang diterima kernel, yang mungkin lebih kecil dari panjang antrean; `drain_front` menghilangkan prefix yang sudah terkirim lalu dapat melanjutkan pengiriman sisa, pengiriman batch antrean kosong ditolak dengan `EmptyBatch` tanpa diteruskan ke driver.
- Slot terima ber-pool: `UdpRecvBatch::from_net_pool` meminjam blok kelas `SizeClass::K2` (2KB, satu frame Ethernet plus header protokol) dari `NetBufPool` in-kernel, pada burst stabil hanya mereklaimas blok pool tanpa alokasi ulang. Setiap slot di-zero sekali saat diisi, sehingga `try_recv_batch` dapat dengan aman menyerahkan seluruh kapasitas blok ke kernel.
- Penyetelan offload: `set_gro` mengaktifkan/menonaktifkan penggabungan penerimaan, `gso_max_seg` melaporkan payload maksimum per segmen (1 berarti tidak didukung), `set_tos_ecn` mengatur byte kelas trafik yang membawa bit ECN. Platform yang tidak mendukung menerima permintaan dan mempertahankan perilaku awal, pemanggil tidak perlu mendeteksi platform.
- Pengosongan non-blokir: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` secara ketat hanya mengembalikan `None` pada `WouldBlock` atau `EAGAIN`, hasil lainnya (termasuk error keras) di-*wrap* dalam `Some`, reaktor tidak akan menganggap error keras sebagai "sementara belum ada data" lalu retry. `send_gso` dan `try_send_gso` menolak dengan `InvalidSegSize` dan mengembalikan buffer saat panjang segmen 0; satu `try_send_gso` maksimal mencakup `BATCH_CAP` segmen, buffer yang lebih panjang dikirim ulang sesuai byte yang dikembalikan.

## Struktur Modul

- `src/lib.rs`: Deklarasi modul dan re-ekspor datar ke akar crate.
- `src/error.rs`: Cabang kegagalan `UdpError` yaitu `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, serta konversi ke `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch`, dan dua implementasi kepemilikan batch.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, guard close, dan semua jalur kirim/terima.
- `examples/udp_batch.rs`: Demo lengkap pengiriman batch 64 paket, pengosongan batch, dan pengiriman tersegmentasi.

## Contoh Penggunaan

Berikut contoh lengkap yang dapat dieksekusi sesuai `examples/udp_batch.rs`:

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

## Latar Belakang Desain

Tingkat throughput agregasi multi-path bergantung pada dua hal: berapa banyak datagram yang bisa diambil dalam satu wake-up, dan berapa banyak yang bisa diajukan dalam satu sistem call. Kirim/terima asinkron per-paket membayar satu wake-up state machine per paket pada hot burst; antarmuka batch memampatkan 64 datagram ke dalam satu sistem call, dikombinasikan dengan segmentasi hardware (GSO Linux, USO Windows, `sendmsg_x` macOS) dan penggabungan penerimaan (GRO/URO/`recvmsg_x`), byte yang dipindahkan per wake-up meningkat berkali lipat.

Kontainer batch karenanya dirancang dengan batas atas tetap. `BATCH_CAP` adalah konstanta waktu kompilasi, panjang tabel kedua kontainer tidak melampauinya, skala burst hanya di-konstrain di satu tempat. Batch kirim meletakkan payload dan alamat tujuan dalam dua tabel paralel, mengambil alamat per indeks tanpa perlu melompat antar struktur; batch terima menyediakan satu metadata per slot, alamat sumber, panjang payload, panjang segmen offload, dan bit ECN dikembalikan sekaligus.

Slot terima langsung berasal dari kelas 2KB pool in-kernel. MTU 1500 byte plus header protokol tepat muat dalam satu blok, blok pool direklaimas ulang antar burst, pada steady state penerimaan tidak menghasilkan alokasi heap. Slot di-zero saat diisi, sehingga seluruh kapasitas blok adalah byte terinisialisasi, penerimaan batch non-blokir dapat menyerahkan slice mentah ke kernel tanpa read tidak terinisialisasi.

Non-blokir dan asinkron berbagi handle batch yang sama, perbedaannya hanya pada semantik. Seri `try_` secara ketat mematuhi "hanya `WouldBlock`/`EAGAIN` yang menghasilkan `None`", reaktor tidak akan tertipu untuk retry saat menemui error nyata; antarmuka asinkron tetap menangani suspend dan wake. Pemanggil dapat mengosongkan dulu baru menunggu, menekan jumlah wake-up ke orde yang sama dengan jumlah burst.

Handle bersifat linear. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` menyerahkan pemilik tunggal, `close` dan `into_connected` mengambil secara by-value; destruksi melalui `sock_drop` melepaskan secara sinkron dengan alokasi nol di thread pemanggil, sedangkan `close().await` eksplisit menunggu penutupan asinkron oleh driver dan mengembalikan error, kedua jalur tidak membocorkan deskriptor.
