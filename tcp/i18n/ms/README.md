[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Layer TCP bagi hio. Di atas asas soket [hio_net](https://docs.rs/hio_net), ia menyediakan pembina soket linear, pendengar, aliran terhubung dan separuh terpecah, serta memasukkan pengikatan, penyambungan, penerimaan dan penghantaran ke dalam gelung peristiwa nukleus tunggal.

Antarmuka direka mengikut kepunyaan: kaedah konfigurasi memakan dan mengembalikan pembina, `bind`, `listen`, `connect` mengedarkan pemegang mengikut nilai, dua separuh yang dipecahkan berkongsi penggambara yang sama dan menutup sambungan apabila separuh terakhir musnah. Soket yang sama oleh itu tidak akan didaftarkan dua kali, dan antara separuh juga tidak memerlukan kiraan atom atau kunci.

Penutupan mempunyai dua laluan: `close().await` eksplisit menunggu penggerak selesai lalu mengembalikan ralat penutupan, manakala pemusnahan (destructor) melepaskan pemegang secara bersepadu dengan sifar alokasi melalui `sock_drop` pada benang utama, tanpa menyekat gelung peristiwa.

## Ciri Inti

- Ikatan semula guna gaya hentian: `TcpSock` menetapkan pilihan semula guna melalui `set_reuse_addr` dan `set_reuse_port`; `bind` membuka dan mengikat alamat tempatan; `connect` menyambung terus pada pemegang yang telah diikat, dan port tempatan kekal tidak berubah sebelum dan selepas penyambungan. Jika tidak diikat, `connect` membuka pemegang baharu satu demi satu mengikut alamat calon; pemegang yang gagal dilepaskan secara bersepadu dahulu sebelum cuba yang seterusnya. `connect_with` menghantar muatan pertama bersama jabat tangan, dan mengembalikan buffer pada semua laluan kegagalan.
- Pengendaraan dwimodu: `TcpListener::bind_reused` mengaktifkan guna semula alamat dan port serentak, beberapa nukleus boleh mengikat alamat yang sama, teras mengagihkan sambungan baharu ke barisan masing-masing; `TcpListener::bind` hanya mengaktifkan guna semula alamat, untuk pelayan yang dimulakan semula mengambil port asal secara terus. `accept_unbound` mengembalikan pemegang yang belum didaftarkan, `accept` mengambil alih di nukleus ini, `serve` memproses secara bersiri di tempat, `serve_concurrent` menghasilkan satu tugasan nukleus bagi setiap sambungan. Setelah ciri `mesh` diaktifkan, `serve_dispatch` menyerahkan pemegang yang belum terikat kepada `SockCorePort`, dan dasar penempatan menghantarnya ke nukleus kerja yang paling ringan muatannya.
- Aliran padat dan penerimaan terurus: `TcpStream` tidak memegang buffar teras apabila menganggur; pemegang, pendorong berkongsi dan pemilik kolam serta satu tingkap penerimaan pilihan dimuat ke dalam keadaan kurang daripada 128 bait. `recv_managed` meminjam blok dari kolam pendorong, `AsyncReadManaged::fill_buf` dan `consume` membaca terus pada blok tersebut, tingkap dikembalikan serta-merta apabila habis dibaca.
- Penulisan salinan sifar atas permintaan: `AsyncWriteRent::write` sentiasa melalui laluan penghantaran biasa; `write_zc` memilih mod salinan sifar secara eksplisit — apabila muatan mencapai `SEND_ZC_THRESHOLD` (4096 bait), ia diserahkan kepada penghantaran salinan sifar penggerak; muatan yang lebih kecil masih disalin ke teras bagi mengelakkan kos pendaftaran dan panggilan balik penguat untuk bingkai kecil.
- Dua separuh dwiarah penuh tanpa atom: `split` meminjamkan `ReadHalf` dan `WriteHalf`, tidak mengalokasikan dan tidak menambah kiraan rujukan; `into_split` menyerahkan dua separuh kepunyaan yang masing-masing memegang penjaga berkongsi, baca dan tulis boleh dijalankan serentak, pemegang ditutup apabila separuh terakhir musnah. `OwnedReadHalf::reunite` menyatukan semula dua separuh dari aliran yang sama kembali kepada `TcpStream`, dan mengambil tingkap penerimaan yang belum dimakan; pasangan lintas aliran mengembalikan `ReuniteError` dengan dua separuh.

## Kawalan Ciri

| Ciri     | Status | Fungsi                                                                                                 |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Bina lalai | Tiada ciri | Pengikatan tempatan, penyambungan, pengendaraan, pemisahan dan hantar terima, tidak bergantung kepada [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh`   | Bukan lalai | Menambah `TcpListener::serve_dispatch` dan `TcpError::Mesh`, memperkenalkan kebergantungan [hio_mesh](https://docs.rs/hio_mesh) |

## Struktur Modul

- `src/lib.rs`: Pengumuman modul dan pengeksportan semula punca crate.
- `src/error.rs`: Cawangan kegagalan `TcpError` iaitu `Net`, `Io`, `Closed`, `ManagedPending` dan `Mesh`, serta penukaran ke `std::io::Error`.
- `src/sock.rs`: Pembina `TcpSock` dan alur pengikatan serta penyambungan.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` dan tiga gelung penerimaan.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, tingkap penerimaan terurus dan penghantaran adaptif.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, penjaga berkongsi dalaman dan `ReuniteError`.
- `examples/tcp_echo.rs`: Demonstrasi lengkap pengendaraan guna semula, pengikatan gaya penembusan, gema separuh terpecah dan pembacaan terurus.

## Contoh Penggunaan

Contoh lengkap boleh laksanakan berikut sepadan dengan `examples/tcp_echo.rs`:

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

## Latar Belakang Reka Bentuk

Penggambara hanya boleh didaftarkan sekali; kekangan ini menentukan bentuk antarmuka. `bind` bagi `TcpSock` memakan dan mengembalikan dirinya sendiri, nilai yang telah diikat mengikat semula mendapat `InvalidInput`; `listen` dan `connect` mengambil pemegang mengikut nilai, pihak pemanggil tidak dapat terus menggunakannya selepas pengalihan. Tiga langkah yang diperlukan untuk penembusan diperkukuh sebagai pilihan guna semula, pengikatan alamat tempatan, dan penyambungan hujung lawan.

Apabila pendengar mengikat alamat yang sama, teras bertanggungjawab mengagihkan sambungan baharu ke barisan berbeza; pengagihan lintas nukleus tidak menghasilkan satu pemindahan data. `accept_unbound` mengembalikan pemegang yang belum didaftarkan, maka dasar penempatan dapat melihat alamat sasaran sebelum sebarang nukleus mengambil alih; `serve_dispatch` menyerahkan pemegang terus ke nukleus kerja, menjimatkan perjalanan pergi-balik mendaftar di nukleus penerimaan terlebih dahulu sebelum dipindahkan.

Aliran menunda buffer teras sehingga benar-benar diperlukan. Penerimaan berpusat menggunakan blok kolam untuk memikul satu pembacaan; sebaik tetingkap menghabiskan, blok dipulangkan serta-merta, dan sambungan rehat tidak memegang blok. Pembacaan biasa terus meminjam buffer pihak pemanggil. Penghantaran salinan sifar memerlukan pendaftaran memori dan menunggu penguat; kos tetap pada muatan kecil tidak berbaloi, maka `write_zc` bertukar antara salinan sifar dan salin mengikut `SEND_ZC_THRESHOLD`. `AsyncWriteRent::write` tidak terlibat dalam pertukaran ini dan sentiasa melalui laluan penghantaran biasa.

Pembahagian hanya berlaku di dalam satu teras. Separuh pinjaman tidak memegang kiraan rujukan; separuh pemilikan berkongsi satu pengawal melalui `Rc`, dan apabila separuh terakhir dimusnahkan, pelepasan bersepadu berlaku. Arah baca dan tulis masing-masing berdikari, tetapi lapisan bersedia hanya menyimpan satu penunggu bagi setiap arah — dua tugasan tidak boleh menunggu arah yang sama secara serentak. Pengawal dilepaskan secara bersepadu pada benang pemanggil melalui `sock_drop`, tanpa mengaluksikan tugasan, tanpa bergantung pada pelaksana, dan tidak akan bocor.
