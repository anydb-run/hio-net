# hio_net

Fondasi publik untuk stack jaringan hio. Bagian yang digunakan bersama oleh berbagai backend transmisi diletakkan pada lapisan yang sama: parsing in-place literal alamat, pool buffer yang dibuat secara lazy per core, builder opsi socket, serta handle socket linear yang belum diambil alih oleh core mana pun.

Antarmuka dirancang di sekitar event loop single-core. `NetCore<D>` memegang satu driver dan satu pool buffer, `Unbound<D>` mewakili soket yang sudah dikonfigurasi tetapi belum didaftarkan, `ToSockAddr` hanya menerjemahkan alamat numerik, tanpa resolusi nama domain.

## Penilaian Kinerja

${ ./bench.md }

## Ciri Utama

- Penerjemahan alamat tanpa alokasi: `to_sock_addr` dan `first_sock_addr` dari `ToSockAddr` menerjemahkan teks secara in-place menjadi `SocketAddr`, tanpa resolusi nama domain. `SingleAddrIter` menyimpan hasilnya dalam `Option<SocketAddr>` di stack; `size_hint`, `count`, dan `ExactSizeIterator::len` semuanya diturunkan dari satu field ini. Sudah diimplementasikan untuk `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]`, dan `&T`; teks tidak valid mengembalikan `NetError::InvalidAddr`, sumber kosong mengembalikan `NetError::EmptyAddr`.
- Pool buffer yang dibuat secara malas: `NetBufPool<D>` menggunakan dua `OnceCell` untuk masing-masing menyimpan pool yang ditangani driver dan pool arena lokal. `NetBufPool::new` dan `NetCore::new` hanya membuat slot kosong, tanpa mengalokasikan buffer; `driver_pool` baru meminta `NetDriver::buf_pool_new` pada pemanggilan pertama, kegagalan tidak dikaching, pemanggilan berikutnya akan mencoba ulang; `local_pool` baru membangun pool dengan `BufPool::with_cfg` pada pemanggilan pertama. `alloc(size)` memilih `SizeClass` terkecil yang dapat menampung `size`, `alloc_class(class)` langsung mengambil kelas ukuran yang ditentukan.
- Hook pemulihan 1 Hz: pool lokal, jika saat dibuat telah berada di dalam `hio_exec::CoreContext`, akan didaftarkan sebagai `ReclaimHook` melalui `hio_exec::try_register_reclaim`, kemudian tick pemulihan per detik eksekutor memanggil `on_reclaim` untuk membebaskan arena yang menganggur. `is_reclaim_registered` melaporkan hasil pendaftaran; jika belum masuk ke dalam konteks, pool tetap tidak terdaftar, sehingga pool dapat dibuat terlebih dahulu sebelum loop startup. `trim_idle_rss(now_ns)` secara manual memicu alur pemulihan yang sama saat pool sudah ada; pool yang belum dibuat tidak akan dibuat karenanya; hook di-unregister saat `NetBufPool` di-destruksi.
- Handle socket linear: `Unbound<D>` membungkus `NetDriver::UnboundSock`, dipindahkan melintasi thread berdasarkan nilai; `adopt` mengonsumsi handle dan memanggil `NetDriver::sock_adopt` pada target core, sehingga deskriptor yang sama tidak dapat didaftarkan dua kali. `OwnedSock<D>` adalah pemilik handle yang telah terdaftar, menyimpan handle di dalam `ManuallyDrop`, membebaskannya secara sinkron saat destruksi; `close` dan `into_parts` menyerahkan handle berdasarkan nilai ke callback penyelesaian driver atau wrapper lain. `SockOpt` adalah builder yang dapat disalin dari `SockCfg`, menyediakan `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size`, dan `with_v6_only`; dua metode pengaturan batch di antaranya langsung menggunakan ulang implementasi `SockCfg`. `NetCore<D>` menggunakan dua `Rc` untuk berbagi driver dan pool, `clone` hanya meningkatkan penghitung referensi.
- Kopling rendah tanpa sinkronisasi thread: crate ini hanya bergantung pada `hio_trait`, `hio_buf`, dan `hio_exec` selain `thiserror`, tidak bergantung pada `hio_sync`, `hio_dns`, atau crate protokol. `NetBufPool` menggunakan `PhantomData<*mut ()>` untuk mempertahankan `!Send + !Sync`; `NetCore<D>` mewarisi constraint yang sama melalui `Rc<NetBufPool<D>>` di dalamnya; melintasi thread hanya memindahkan kepemilikan `Unbound<D>`. Status internal pool diorganisasi oleh `Rc`, `Cell`, dan `RefCell`, tanpa instruksi atomik maupun lock.

## Tata Letak File

- `src/lib.rs`: deklarasi modul, dokumentasi tingkat crate, constraint lint global, dan re-eksport di akar crate.
- `src/error.rs`: cabang kegagalan `NetError`, alias `Result<T>`, dan konversi ke `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter`, dan semua implementasi sumber alamat.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP`, dan `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>`, dan `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, `ReuniteError<R, W>` generik, serta dua makro `forward_half!` dan `split_io!`; implementasi trait baca/tulis untuk setengah bagian pinjaman/kepemilikan TCP dan UDS dibangun dengan memanfaatkan makro-makro tersebut.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent`, dan `DEFAULT_BACKLOG`, dipakai bersama oleh listener TCP dan UDS. Loop serial hanya berakhir saat penerimaan gagal; kegagalan prosesor hanya memengaruhi koneksinya sendiri; `serve_with` menyerahkan setiap kegagalan prosesor ke callback.
- `examples/net_base.rs`: demo lengkap penerjemahan alamat, pool buffer yang dibuat secara malas, dan soket tidak terikat.

## Penggunaan dan Antarmuka

Berikut contoh lengkap yang dapat dijalankan, sesuai dengan `examples/net_base.rs`:

```rust
//! Parse alamat socket secara in-place, pinjam buffer pool yang dibuat secara lazy, dan ambil alih socket linear yang belum terikat pada satu core.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Parse sumber teks dan nilai, tanpa menyentuh heap.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Literal teks di-parse secara in-place: tidak melakukan query DNS, juga tidak menghasilkan string perantara. IPv4 dan IPv6
  // literal berbagi pintu masuk yang sama.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Nilai alamat dan port sudah ada di memori; sumber tuple hanya membungkusnya menjadi `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Buat dua pool saat penggunaan pertama, dan ambil alih satu socket yang belum terikat.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` membungkus pool yang belum diinisialisasi: dua pool cadangan belum ada, sehingga konstruksi kernel
  // tidak mengalokasikan storage buffer apa pun.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Arena pool baru dibuat saat pinjaman lokal pertama. Karena saat ini berada dalam konteks kernel yang sudah masuk, pool juga mendaftarkan
  // hook pemulihan 1 Hz-nya.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` memilih kelas ukuran terkecil yang mampu menampung ukuran yang diminta.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Pool terima yang dikelola driver dibuat oleh backend saat pinjaman pertama, lalu di-cache; hasil kegagalan pembuatan tidak di-cache.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Opsi adalah builder yang dapat disalin, membungkus `SockCfg` dari kontrak.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` adalah handle linear: adopsi akan mengonsumsinya dan mendaftarkannya ke core saat ini, sehingga deskriptor yang sama tidak dapat
  // diambil alih dua kali.
  let sock = unbound.adopt(core.driver())?;
  println!("adopted socket: {sock:?}");
  Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
  parse_demo()?;
  core_demo()?;
  Ok(())
}
```

## Latar Belakang Desain

Std `ToSocketAddrs` menyerahkan teks ke resolusi domain, yang mungkin mengalokasikan, mungkin memblokir, dan mengikat parsing numerik dengan resolusi nama pada jalur yang sama. `hio_net` hanya menangani alamat numerik: teks diserahkan secara in-place ke `SocketAddr::parse`, string domain dibiarkan untuk `hio_dns` di lapisan atas. `ToSockAddr` menggunakan trait untuk menyatukan sumber berupa teks, `SocketAddr`, tuple alamat dan port, serta array; kode protokol tidak perlu membedakan jenis sumber yang diberikan oleh pemanggil; `SingleAddrIter` memungkinkan hasil tunggal dikembalikan dalam bentuk iterator, tanpa perlu boxing atau mengalokasikan `Vec`.

Pilihan pool buffer bergantung pada apakah koneksi benar-benar menggunakan penerimaan yang ditangani. Program yang hanya mengirim-menerima soket biasa tidak perlu pool driver, program yang hanya melakukan sedikit analisis protokol juga tidak perlu arena besar. Dua `OnceCell` menunda waktu pembuatan hingga peminjaman pertama; `NetBufPool::new` sendiri tidak menghasilkan alokasi heap, `NetCore::new` hanya mengalokasikan satu `Rc` untuk handle bersama; hasil kegagalan `driver_pool` tidak dituliskan ke slot, menghindari satu kesalahan transien membuat pool tidak tersedia secara permanen. Pool driver dialokasikan oleh backend berdasarkan jumlah blok tetap, pool lokal memetakan arena berdasarkan kelas ukuran; keduanya memiliki fungsi berbeda sehingga tidak saling memicu.

Arena mengembang saat lonjakan lalu lintas, dan setelah lonjakan berakhir blok idle masih menduduki halaman terpetakan. Setiap core sudah memiliki tick reklaimasi dari executor; pool cukup didaftarkan sebagai `ReclaimHook`, tidak perlu membawa timer atau thread latar belakang sendiri; granularitas satu detik sudah cukup untuk mereklamasi memori idle tanpa menjadikan reklaimasi itu sendiri sebagai beban. Reklaimasi digantungkan pada executor, bukan pada pool: penentuan idle memiliki sumber clock yang terunifikasi, pool tidak perlu memegang timer, dan tidak perlu berasumsi berada di dalam loop yang sedang berjalan.

Deskriptor soket hanya dapat didaftarkan sekali; `Unbound` menggunakan `adopt` berbasis konsumsi untuk menuliskan constraint ini ke dalam sistem tipe: handle ditransfer berdasarkan nilai, setelah diambil alih nilai aslinya tidak lagi ada. Status pool milik satu core; `!Send + !Sync` pada `NetBufPool` menjadikan berbagi lintas thread sebagai error kompilasi; lintas core hanya memindahkan `Unbound`, dan handle mentah yang dipegangnya bersifat `Send`. Dengan demikian tidak diperlukan penghitung atomik atau kunci; kebenaran dijamin oleh kepemilikan, bukan primitive sinkronisasi.

## Rincian Penilaian Kinerja

${ ./bench/detail.md }
