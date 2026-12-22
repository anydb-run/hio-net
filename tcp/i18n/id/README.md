[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Lapis TCP hio. Di atas fondasi soket [hio_net](https://docs.rs/hio_net), menyediakan pembangun soket linear, listener, stream terhubung, dan setengah-split, serta menyatukan bind, connect, receive, dan send ke dalam event loop single-core.

Antarmuka dirancang berdasarkan kepemilikan: metode konfigurasi mengonsumsi dan mengembalikan builder, `bind`, `listen`, `connect` meneruskan handle by value, dua setengah-split berbagi deskriptor yang sama dan koneksi ditutup saat setengah terakhir dimusnahkan. Soket yang sama karenanya tidak akan didaftarkan dua kali, dan tidak diperlukan penghitung atomik atau lock di antara setengah-split.

Penutupan memiliki dua jalur: `close().await` eksplisit menunggu driver selesai dan mengembalikan error penutupan, sedangkan destruksi melalui `sock_drop` melepaskan handle secara sinkron tanpa alokasi di thread utama, tanpa memblokir event loop.

## Fitur Utama

- Binding reuse gaya hole-punching: `TcpSock` menggunakan `set_reuse_addr` dan `set_reuse_port` untuk mengatur opsi reuse, `bind` membuka dan mengikat alamat lokal, `connect` langsung terhubung pada handle yang sudah terikat, dan port lokal tetap tidak berubah sebelum maupun sesudah koneksi. Saat belum terikat, `connect` membuka handle baru satu per satu sesuai alamat kandidat, dan percobaan yang gagal melepaskan handle secara sinkron terlebih dahulu sebelum mencoba kandidat berikutnya; `connect_with` membawa payload pertama keluar bersama handshake serta mengembalikan buffer pada semua jalur kegagalan.
- Listener dual-mode: `TcpListener::bind_reused` mengaktifkan reuse alamat dan port secara bersamaan, multi-core dapat mengikat alamat yang sama, kernel mendistribusikan koneksi baru ke antrean masing-masing; `TcpListener::bind` hanya mengaktifkan reuse alamat, sehingga server yang restart dapat langsung mengambil kembali port aslinya. `accept_unbound` mengembalikan handle yang belum didaftarkan, `accept` mengambil alih di core lokal, `serve` memproses secara serial di tempat, `serve_concurrent` menurunkan satu task core lokal untuk setiap koneksi. Setelah fitur `mesh` diaktifkan, `serve_dispatch` menyerahkan handle yang belum terikat ke `SockCorePort`, dan strategi penempatan mengirimnya ke core kerja dengan beban paling ringan.
- Stream ringkas dan penerimaan terkelola: `TcpStream` tidak memegang buffer kernel saat idle; handle, driver bersama dan pemilik pool, serta jendela penerimaan opsional ditempatkan dalam state berukuran kurang dari 128 byte. `recv_managed` meminjam block dari pool driver, `AsyncReadManaged::fill_buf` dan `consume` langsung membaca di block tersebut, jendela dikembalikan begitu isi baca habis.
- Penulisan zero-copy sesuai kebutuhan: `AsyncWriteRent::write` selalu melalui jalur pengiriman biasa; `write_zc` secara eksplisit memilih zero-copy dan menyerahkannya ke pengiriman zero-copy driver saat payload mencapai `SEND_ZC_THRESHOLD` (4096 byte), sedangkan payload yang lebih kecil tetap disalin ke kernel, sehingga menghindari biaya registrasi dan callback penyelesaian untuk frame kecil.
- Half-duplex penuh dual-half tanpa atomik: `split` meminjamkan `ReadHalf` dan `WriteHalf` tanpa alokasi dan tanpa menambah penghitung referensi; `into_split` menyerahkan dua setengah kepemilikan yang masing-masing memegang guard bersama, baca dan tulis dapat berlangsung bersamaan, handle ditutup saat setengah terakhir dimusnahkan. `OwnedReadHalf::reunite` menyatukan kembali dua setengah dari stream yang sama menjadi `TcpStream`, dan membawa serta jendela penerimaan yang belum dikonsumsi; pasangan lintas-stream mengembalikan `ReuniteError` yang memuat kedua setengah.

## Feature Gate

| Fitur     | Status   | Fungsi                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Build default | Tanpa fitur | Bind, connect, listen, split, dan I/O lokal, tidak bergantung pada [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Non-default | Menambahkan `TcpListener::serve_dispatch` dan `TcpError::Mesh`, memperkenalkan dependensi [hio_mesh](https://docs.rs/hio_mesh) |

## Struktur Modul

- `src/lib.rs`: deklarasi modul dan re-ekspor root crate.
- `src/error.rs`: cabang kegagalan `TcpError` yaitu `Net`, `Io`, `Closed`, `ManagedPending`, dan `Mesh`, serta konversi ke `std::io::Error`.
- `src/sock.rs`: builder `TcpSock` dan alur bind serta connect.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG`, dan tiga loop penerimaan.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, jendela penerimaan terkelola, dan pengiriman adaptif.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, guard bersama internal, dan `ReuniteError`.
- `examples/tcp_echo.rs`: demonstrasi lengkap untuk listener reuse, bind bergaya hole-punching, split-half echo, dan pembacaan terkelola.

## Contoh Penggunaan

Contoh lengkap yang dapat dijalankan di bawah sesuai dengan `examples/tcp_echo.rs`:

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

## Latar Desain

Deskriptor hanya dapat didaftarkan sekali, dan batasan ini menentukan bentuk antarmuka. `bind` dari `TcpSock` mengonsumsi dan mengembalikan dirinya sendiri; mengikat nilai yang sudah terikat menghasilkan `InvalidInput`; `listen` dan `connect` mengambil handle by value, pihak pemanggil tidak dapat menggunakannya kembali setelah penyerahan. Tiga langkah yang diperlukan untuk hole-punching dikristalkan menjadi opsi reuse, mengikat alamat lokal, dan koneksi ke peer.

Ketika listener mengikat alamat yang sama, kernel bertanggung jawab mendistribusikan koneksi baru ke antrean berbeda; pembagian cross-core tidak menghasilkan satu kali pemindahan data. `accept_unbound` mengembalikan handle yang belum didaftarkan, sehingga strategi penempatan dapat melihat alamat target sebelum core mana pun mengambil alih; `serve_dispatch` menyerahkan handle langsung ke core kerja, menghindari round-trip register di core penerima lalu migrasi.

Stream menunda penggunaan buffer kernel hingga benar-benar diperlukan. Penerimaan terkelola menggunakan blok pool untuk menampung satu kali pembacaan, blok segera dikembalikan setelah window habis dikonsumsi, dan koneksi idle tidak memegang blok; pembacaan biasa tetap meminjam buffer pemanggil. Pengiriman zero-copy memerlukan registrasi memori dan menunggu penyelesaian, overhead tetapnya tidak sepadan jika dibebankan pada payload kecil, sehingga `write_zc` beralih antara zero-copy dan penyalinan berdasarkan `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` tidak ikut dalam peralihan tersebut dan selalu melalui pengiriman biasa.

Pemisahan hanya terjadi di dalam satu core. Bagian pinjaman tidak memegang reference count; bagian kepemilikan menggunakan `Rc` untuk berbagi satu guard, dan saat bagian terakhir dihancurkan, pelepasan dilakukan secara sinkron. Arah baca dan tulis independen satu sama lain, tetapi lapisan readiness hanya menyimpan satu waiter untuk setiap arah, sehingga dua task tidak dapat menunggu arah yang sama secara bersamaan. Guard melepaskan handle secara sinkron di thread pemanggil melalui `sock_drop`, tanpa mengalokasikan task, tanpa bergantung pada executor, dan tidak akan bocor.
