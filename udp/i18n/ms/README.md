[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Lapisan UDP hio. Di atas asas soket [hio_net](https://docs.rs/hio_net) dan kontrak pemacu datagram [hio_trait](https://docs.rs/hio_trait), ia menyediakan pengikatan kolam port, soket tersambung, hantar-terima belanjah 64 pakej, pengoptimuman muat turun segmentasi dan penggabungan, serta laluan pantas tanpa-sekatan yang tidak menukar koro pada saat puncak haba.

Tumpuan datagram mempunyai dua kelajuan. Antara muka serentak menangguhkan tugasan dan menunggu kemajuan teras sebelum dibangunkan semula; siri `try_` hanya membuat satu panggil sistem, dan apabila soket kosong, terus mengembalikan `None`. Set pemegang yang sama menyediakan kedua-duanya serentak, penggerak boleh menghantar berpuluh-puluh `try_` berturut-turut untuk mengosongkan gilir, dan hanya jatuh semula ke menunggu serentak apabila benar-benar kosong.

## Ciri-ciri teras

- Pool port berturut-turut: `UdpSock::bind_pool` mengikat port berturut-turut mengikut `cnt`. Apabila port `P` dinyatakan, `P, P+1, …` diikat secara berurutan; apabila port ialah 0, satu port sementara diikat dahulu, kemudian port yang dipilih oleh teras digunakan untuk mengikat slot susulan, maka port dalam pool sentiasa berturut-turut. Apabila port habis atau mana-mana slot gagal, semua soket yang telah diikat dilepaskan secara serentak, tanpa sebarang penerang ditinggalkan.
- Pengambilalihan pemegang dan pemborehan: `UdpSock::from_std` mengambil alih soket piawai yang telah diikat secara langsung, tidak membuka semula penerang, port dan keadaan teras yang dipilih pada fasa pemborehan dikekalkan seperti sedia; `from_unbound` mengambil alih pemegang yang belum didaftarkan. `connect` menetapkan lawan lalai, `into_connected` menyerahkan `ConnectedUdp` yang memegang pemegang yang sama, yang menyimpan alamat lawan, hantar-terima susulan tidak lagi perlu menghantar alamat.
- Belanjah sekali panggil sistem: `UdpSendBatch` menyimpan muatan dan alamat tujuan secara berpasangan dengan had `BATCH_CAP` (64), `UdpRecvBatch` menyediakan blok boleh-tulis dan satu meta bagi setiap slot. Kedua-duanya masing-masing melaksanakan kontrak pemilikan `UdpBatch` dan `UdpBatchMut`, kontena belanjah boleh dikembalikan dengan selamat semasa teras memegang muatan. Kiraan yang dikembalikan ialah bilangan pakej yang diterima teras, mungkin kurang daripada panjang gilir; `drain_front` membuang segmen depan yang telah dihantar ini, boleh terus menghantar bahagian baki, belanjah gilir kosong ditolak dengan `EmptyBatch` tanpa turun ke pemacu.
- Slot terima berkoleksi: `UdpRecvBatch::from_net_pool` pinjam blok darjat `SizeClass::K2` (2KB, satu bingkai Ethernet plus kepala protokol) dari `NetBufPool` dalam teras, pada puncak stabil hanya kumpulkan semula blok kolam, tidak lagi mengagihkan. Setiap slot diluruhkan sekali semasa pemuatan, `try_recv_batch` dengan itu boleh menyerahkan kapasiti keseluruhan blok kepada teras dengan selamat.
- Pengoptimuman muat turun: `set_gro` tukar padam penggabungan terima, `gso_max_seg` laporkan muatan segmen tunggal maksimum (1 bermaksud tidak disokong), `set_tos_ecn` tetapkan bait kelas trafik yang membawa bit ECN. Platform yang tidak menyokong menerima permintaan dan mengekalkan tingkah laku asal, pemanggil tidak perlu mengesan platform.
- Kosongkan tanpa-sekatan: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` secara ketat hanya mengembalikan `None` pada `WouldBlock` atau `EAGAIN`, hasil lain (termasuk ralat keras) semuanya dibungkus dalam `Some`, penggerak tidak akan menganggap ralat keras sebagai "sementara tiada data" dan cuba semula. `send_gso` dan `try_send_gso` menolak dan mengembalikan buffer apabila panjang segmen 0 dengan `InvalidSegSize`; satu `try_send_gso` meliputi maksimum `BATCH_CAP` segmen, buffer yang lebih panjang dihantar semula mengikut bilangan bait yang dikembalikan.

## Struktur modul

- `src/lib.rs`: pengisytiharan modul dan eksport semula rata akar crate.
- `src/error.rs`: cabang kegagalan `UdpError` iaitu `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, serta penukaran ke `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` dan dua pelaksanaan pemilikan belanjah.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, pengawal tutup dan semua laluan hantar-terima.
- `examples/udp_batch.rs`: demonstrasi lengkap hantaran belanjah 64 pakej, pengosongan belanjah dan penghantaran bersegmen.

## Contoh penggunaan

Contoh boleh-jalan lengkap di bawah sepadan dengan `examples/udp_batch.rs`:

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

## Latar belakang reka bentuk

Keluaran agregat laluan pelbagai bergantung kepada dua perkara: berapa banyak datagram yang boleh dibawa sekali terjaga, dan berapa banyak yang boleh dihantar sekali panggil sistem. Hantar-terima serentak pakej demi pakej pada puncak haba membayar satu penjagaan mesin keadaan bagi setiap pakej; antara muka belanjah menekan 64 datagram ke dalam satu panggil sistem, digandingkan dengan segmentasi perkakasan (GSO Linux, USO Windows, `sendmsg_x` macOS) dan penggabungan terima (GRO/URO/`recvmsg_x`), bilangan bait per penjagaan meningkat berlipat ganda.

Kontena belanjah dengan itu direka mengikut had tetap. `BATCH_CAP` adalah pemalar masa-kompilasi, panjang meja kedua-dua kontena tidak melampauinya, saiz puncak hanya dikekang di satu tempat. Belanjah hantaran meletakkan muatan dan alamat tujuan dalam dua meja selari, mengambil alamat mengikut indeks, tidak perlu lompatan antara struktur; belanjah terima menyediakan satu meta bagi setiap slot, alamat sumber, panjang muatan, panjang segmen muat turun dan bit ECN dibawa balik sekali.

Slot terima terus daripada darjat 2KB dalam kolam teras. MTU 1500 bait plus kepala protokol tepat muat dalam satu blok, blok kolam dikumpul semula berulang kali antara puncak, pada keadaan mantap terima tidak menghasilkan pengagihan tumpukan. Slot diluruhkan semasa pemuatan, kapasiti keseluruhan blok dengan itu adalah bait terkawal, terima belanjah tanpa-sekatan boleh menyerahkan potongan mentah kepada teras tanpa bacaan tidak terkawal.

Tanpa-sekatan dan serentak berkongsi set pemegang yang sama, perbezaan hanya dalam makna. Siri `try_` secara ketat mematuhi "hanya `WouldBlock`/`EAGAIN` yang `None`", penggerak tidak akan dikelirukan untuk cuba semula apabila berjumpa ralat sebenar; antara muka serentak terus memikul tangguh dan bangkit. Pemanggil boleh mengosongkan dahulu kemudian menunggu, menekan bilangan penjagaan ke tahap sebanding dengan bilangan puncak.

Pemegang adalah linear. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` menyerahkan pemilikan tunggal, `close` dan `into_connected` mengambil secara nilai; pemusnahan melalui `sock_drop` melakukan pelepasan serentak tanpa alokasi dalam benang pemanggil, `close().await` yang eksplisit menunggu penutupan asinkron pemacu dan mengembalikan ralat, kedua-dua laluan ini tidak membocorkan penerang.
