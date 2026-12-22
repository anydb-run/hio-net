# hio_net

Asas bersama stack rangkaian hio. Ia meletakkan bahagian yang dikongsi oleh semua backend penghantaran pada lapisan yang sama: penguraian literal alamat secara setempat, kolam penyangkut yang dicipta secara malas mengikut teras, pembina pilihan soket, serta pemegang soket linear yang belum diambil alih oleh mana-mana teras.

Antarmuka direka di sekeliling kitaran acara teras tunggal. `NetCore<D>` memegang satu pendorong dan satu kolam buffer, `Unbound<D>` mewakili soket yang telah dikonfigurasi tetapi belum didaftarkan, dan `ToSockAddr` hanya menguraikan alamat nombor, tanpa pertanyaan nama domain.

## Penilaian Prestasi

${ ./bench.md }

## Ciri-ciri teras

- Penguraian alamat tanpa alokasi: `to_sock_addr` dan `first_sock_addr` dalam `ToSockAddr` menguraikan teks secara in-place kepada `SocketAddr`, tanpa penguraian nama domain. `SingleAddrIter` menyimpan hasil dalam `Option<SocketAddr>` pada stack; `size_hint`, `count` dan `ExactSizeIterator::len` kesemuanya diterbitkan daripada satu medan ini. Sudah dilaksanakan `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` dan `&T`; teks tidak sah mengembalikan `NetError::InvalidAddr`, sumber kosong mengembalikan `NetError::EmptyAddr`.
- Kolam buffer malas: `NetBufPool<D>` menggunakan dua `OnceCell` untuk menyimpan kolam kendali pendorong dan kolam arena tempatan masing-masing. `NetBufPool::new` dan `NetCore::new` hanya mewujudkan slot kosong, tidak mengalokasikan buffer; `driver_pool` hanya meminta kepada `NetDriver::buf_pool_new` pada panggilan pertama, kegagalan tidak dikumpulkan, panggilan seterusnya mencuba semula; `local_pool` hanya membina kolam menggunakan `BufPool::with_cfg` pada panggilan pertama. `alloc(size)` memilih `SizeClass` terkecil yang mampu menampung `size`, `alloc_class(class)` terus mengambil kelas saiz yang dinyatakan.
- Hook pamungkas 1 Hz: Kolam tempatan, jika telah berada dalam `hio_exec::CoreContext` semasa ciptaan, akan didaftarkan melalui `hio_exec::try_register_reclaim` sebagai `ReclaimHook`; tick pamungkas setiap saat eksekutor kemudian memanggil `on_reclaim` untuk membebaskan arena bebas. `is_reclaim_registered` melaporkan hasil pendaftaran; jika tidak berada dalam konteks, kolam kekal tidak didaftarkan, membolehkan kolam dicipta sebelum gelung permulaan. `trim_idle_rss(now_ns)` mencetuskan secara manual alur pamungkas yang sama apabila kolam telah wujud; kolam yang belum dicipta tidak akan dicipta akibat ini; `NetBufPool` membatalkan pendaftaran hook semasa penghapusan.
- Pemegang soket linear: `Unbound<D>` membungkus `NetDriver::UnboundSock`, dipindah secara nilai merentasi thread; `adopt` menggunakan pemegang dan memanggil `NetDriver::sock_adopt` pada teras sasaran, pemapar yang sama oleh itu tidak boleh didaftarkan dua kali. `OwnedSock<D>` adalah pemilik pemegang yang telah didaftarkan, menyimpan pemegang dalam `ManuallyDrop`, dibebaskan secara selaras semasa penghapusan; `close` dan `into_parts` menyerahkan pemegang secara nilai kepada callback lengkap pendorong atau pembungkusan lain. `SockOpt` adalah pembina boleh salinan bagi `SockCfg`, menyediakan `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` dan `with_v6_only`; dua kaedah tetapan berpusat di antaranya terus mengguna semula pelaksanaan `SockCfg`. `NetCore<D>` menggunakan dua `Rc` untuk berkongsi pendorong dan kolam, `clone` hanya meningkatkan kiraan rujukan.
- Penyepaduan rendah dan tiada sinkronisasi thread: crate ini bergantung hanya pada `hio_trait`, `hio_buf` dan `hio_exec` selain `thiserror`, tidak bergantung pada `hio_sync`, `hio_dns` atau crate protokol. `NetBufPool` menggunakan `PhantomData<*mut ()>` untuk mengekalkan `!Send + !Sync`; `NetCore<D>` mewarisi kekangan yang sama melalui `Rc<NetBufPool<D>>` di dalamnya; hanya pemilikan `Unbound<D>` yang dipindah merentasi thread. Keadaan dalam kolam disusun oleh `Rc`, `Cell` dan `RefCell`, tiada arahan atomik dan kunci.

## Susun Atur Fail

- `src/lib.rs`: penyataan modul, dokumentasi peringkat crate, kekangan lint global dan pengeksportan semula akar crate.
- `src/error.rs`: cabang kegagalan `NetError`, nama alias `Result<T>` dan penukaran kepada `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` dan semua pelaksanaan sumber alamat.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` dan `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` dan `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, `ReuniteError<R, W>` am, serta dua makro `forward_half!` dan `split_io!`; pelaksanaan trait pinjam/kewalian separuh dan baca/tulis untuk TCP dan UDS dikongsikan oleh makro ini.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` dan `DEFAULT_BACKLOG`, dikongsi oleh pendengar TCP dan UDS. Gelung siri tamat hanya apabila penerimaan gagal; kegagalan pemproses hanya menjejaskan sambungannya sendiri; `serve_with` menyerahkan setiap kegagalan pemproses kepada callback.
- `examples/net_base.rs`: demonstrasi lengkap penguraian alamat, kolam buffer malas dan soket tak terikat.

## Penggunaan dan Antaramuka

Contoh lengkap boleh dilaksanakan di bawah sepadan dengan `examples/net_base.rs`:

```rust
//! Mentraktir alamat soket secara setempat, meminjam penyangkut kolam yang dicipta secara malas, dan mengambil alih soket linear tidak terikat pada satu teras.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Mentraktir sumber teks dan nilai, tidak menyentuh tumpukan.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Literal teks ditraktir secara setempat: tiada pertanyaan DNS, tiada rentang string perantaraan. IPv4 dan IPv6
  // literal berkongsi entri yang sama.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Nilai alamat dan port telah wujud dalam memori; sumber tupel hanya membungkusnya menjadi `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Mencipta dua kolam pada penggunaan pertama, dan mengambil alih satu soket tidak terikat.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` membungkus kolam yang belum dipermulaan: dua kolam sanderaan belum wujud, maka pembinaan teras
  // tidak mengagihkan sebarang stor penyangkut.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Arena kolam hanya dicipta pada pinjam tempatan pertama. Kerana pada ketika ini berada dalam konteks teras yang telah dimasuki, kolam juga akan mendaftarkan
  // hook pamungkas 1 Hz-nya.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` memilih kelas saiz terkecil yang mampu memuat saiz yang diminta.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Kolam penerimaan yang diuruskan oleh pendorong dicipta oleh backend pada pinjam pertama, kemudian dikangkakan; hasil kegagalan ciptaan tidak dikangkakan.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Pilihan adalah pembina boleh salinan, membungkus `SockCfg` kontrak.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` adalah pemegang linear: pengambilan akan mengkonsumsinya dan mendaftarkannya ke teras semasa, maka pemapar yang sama tidak boleh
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

## Latar belakang reka bentuk

`ToSocketAddrs` dalam pustaka piawai menyerahkan teks kepada pemecahan nama domain, mungkin mengalokasi, mungkin menghalang, dan mengikat pemecahan nilai dengan pemecahan nama pada laluan yang sama. `hio_net` hanya menangani alamat numerik: teks diserahkan secara setempat kepada `SocketAddr::parse`, rentang nama domain ditinggalkan kepada `hio_dns` pada lapisan atas. `ToSockAddr` menggunakan trait untuk menyatukan sumber seperti teks, `SocketAddr`, tupel alamat dan port, serta array; kod protokol tidak perlu membezakan jenis yang diberikan oleh pemanggil; `SingleAddrIter` membolehkan satu hasil dikembalikan dalam bentuk pengulang, tanpa perlu membungkus atau mengagihkan `Vec`.

Pilihan kolam buffer bergantung kepada sama ada sambungan benar-benar menggunakan penerimaan kendali. Program yang hanya menghantar dan menerima soket biasa tidak memerlukan kolam pendorong, dan program yang hanya melakukan sedikit penguraian protokol juga tidak memerlukan arena besar. Dua `OnceCell` menangguhkan waktu penciptaan kepada pinjaman pertama; `NetBufPool::new` sendiri tidak menghasilkan alokasi tumpukan, `NetCore::new` hanya mengalokasikan satu `Rc` untuk pemegang berkongsi; hasil kegagalan `driver_pool` tidak ditulis ke dalam slot, mengelakkan kesilapan sekelip mata menjadikan kolam tidak boleh digunakan secara kekal. Kolam pendorong dialokasikan oleh backend mengikut bilangan blok tetap, kolam tempatan memetakan arena mengikut kelas saiz, kedua-duanya mempunyai kegunaan berbeza, jadi tidak mencetuskan satu sama lain.

Arena berkembang semasa lonjakan trafik, dan selepas lonjakan tamat, blok kosong masih menduduki halaman petuaan. Setiap teras telah mempunyai tick kumpul semula eksekutor; kolam hanya perlu didaftarkan sebagai `ReclaimHook`, tidak perlu membawa pengangka atau benang latar; grain satu saat sudah cukup untuk mengumpulkan semula memori kosong tanpa menjadikan kumpul semula itu sendiri sebagai beban. Kumpul semula digantung pada eksekutor, bukan pada kolam: penentuan kosong mempunyai sumber jam yang seragam, kolam sendiri tidak perlu memegang pengangka, dan tidak perlu mengandaikan ia berada dalam mana-mana kitaran berjalan.

Peneles soket hanya boleh didaftarkan sekali; `Unbound` menggunakan `adopt` gaya pengorbanan untuk menulis kekangan ini ke dalam sistem jenis: pemegang dipindah mengikut nilai, selepas diambil alih nilai asal tidak lagi wujud. Status kolam dimiliki teras tunggal; `!Send + !Sync` pada `NetBufPool` menjadikan perkongsian merentasi benang ralat kompilasi; merentasi teras hanya memindah `Unbound`, pemegang asal yang dipegangnya ialah `Send`. Dengan ini tiada kiraan atomik atau kunci diperlukan; ketepatan dijamin oleh pemilikan, bukan primitif penyegerakan.

## Butiran Penilaian Prestasi

${ ./bench/detail.md }
