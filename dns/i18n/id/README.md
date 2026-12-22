# hio_dns

Lapisan resolusi DNS dari hio. Menyelesaikan penelusuran nama domain di dalam runtime asinkron single-core, tanpa lagi membuang pemanggilan sinkron bloking seperti `getaddrinfo` ke thread pool. Socket berasal dari [hio_net](https://docs.rs/hio_net), kontrak driver pengiriman-penerimaan berasal dari [hio_trait](https://docs.rs/hio_trait).

Paket kueri ditulis ke buffer stack tetap, respons diparsing di tempat pada paket aslinya; hasil parsing di-cache menurut TTL di dalam core, kueri konkuren dengan nama yang sama hanya mengirim satu paket jaringan. Domain dual-stack diparsing paralel `A` dan `AAAA` sesuai RFC 8305, lalu daftar alamat yang di-interleave digunakan untuk racing koneksi.

Secara default hanya menggunakan UDP. Setelah fitur `tcp` diaktifkan, ditambahkan `resolve_auto`, `connect_happy`, dan `connect_happy_with`; respons yang terpotong otomatis diubah menjadi kueri TCP.

## Evaluasi Kinerja

${ ./bench.md }

## Fitur Inti

- Enkoding-dekoding tanpa heap: `encode_query` menulis pertanyaan ke array stack 1232 byte, disertai catatan EDNS0 OPT yang menyatakan payload UDP 1232 byte; `decode_reply` membaca respons secara in-place dan melewatkan OPT. Pointer kompresi hanya diizinkan melompat mundur secara ketat; jumlah lompatan, batas target, dan panjang nama semuanya dibatasi, pointer loop jahat akan menghasilkan `PointerLoop` atau `MalformedPkt`.
- Cache TTL ringkas: LRU doubly-linked dengan kapasitas tetap, slot di-reuse dari free list, cache tidak bertambah setelah mencapai batas. Setiap entri merekam waktu kedaluwarsa absolut, hook reclamation 1 Hz akan menghapus entri yang sudah kedaluwarsa.
- Penggabungan kueri in-flight: kueri konkuren untuk `(domain, tipe)` yang sama berbagi satu `Notify`, hanya pemanggil pertama yang mengakses jaringan, pemanggil lainnya membaca hasil yang sama setelah diwakeup. Ketika leader dibatalkan, hasil timeout tetap dipublikasikan sehingga pemanggil kemudian tidak akan menggantung selamanya.
- Balapan dual-stack: query `AAAA` dan `A` secara bersamaan. Jika `A` berhasil lebih dulu, `AAAA` diberi waktu kejaran 50 milidetik; jika `AAAA` berhasil lebih dulu, `A` tetap melanjutkan query karena setelah semua upaya IPv6 gagal, hanya daftar IPv4 yang tersisa sebagai fallback. Jika satu keluarga gagal atau kosong, keluarga lain tetap menunggu hingga timeout query-nya sendiri, tidak menyerah lebih awal hanya karena satu keluarga gagal. Saat membangun koneksi, diurutkan selang-seling IPv6 lalu IPv4, dan percobaan dimulai dengan interval 250 milidetik; jika satu-satunya upaya in-flight gagal, segera memulai alamat berikutnya; koneksi pertama yang berhasil akan membatalkan semua tugas yang kalah dan mereklamasi socket-nya.
- Dua jalur UDP dan TCP: respons biasa melalui UDP, socket name server dan buffer penerimaan dipakai ulang per server; ketika fitur `tcp` diaktifkan dan driver mengimplementasikan `TcpDriver`, respons dengan flag truncation secara otomatis beralih ke query TCP dengan prefiks panjang dua byte.
- Konfigurasi sistem: `load_system_cfg` di Unix membaca `/etc/resolv.conf` dan `/etc/hosts`; di Windows membaca `%SystemRoot%\System32\drivers\etc\hosts`, dan selalu menambahkan alamat loopback untuk `localhost`. Jika file tidak ada, fallback ke `127.0.0.1:53` dan tabel host kosong; perilaku di lingkungan sandbox dan Miri tetap konsisten.

## Tata letak file

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply`, dan perlindungan pointer kompresi.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file`, dan `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, tabel slot LRU, dan penggabungan kueri in-flight.
- `src/resolver/`: `Resolver`, bertanggung jawab atas tabel host, cache, query UDP, dan fallback TCP; `mod.rs` untuk status bersama dan satu titik masuk query, `future.rs` untuk tipe pengembalian yang ready atau belum selesai, `udp.rs` dan `tcp.rs` masing-masing untuk dua jalur transfer.
- `src/eyeball.rs`: interleaving alamat, racing resolusi dual-stack, dan racing koneksi.
- `examples/dns_resolve.rs`: demo lengkap resolusi, interleaving alamat, dan racing.

## Penggunaan dan antarmuka

Berikut contoh lengkap yang dapat dieksekusi, sesuai dengan `examples/dns_resolve.rs`:

```rust
//! Menyelesaikan nama domain dual-stack dan memulai balapan untuk alamat yang dihasilkan.
//!
//! Program berjalan di backend memori deterministik: satu task berperan sebagai name server, resolver melalui simulasi
//! jaringan mengirim-menerima datagram nyata, eksekutor mendorong jam simulasi. Oleh karena itu urutan alamat yang dicetak di setiap
//! platform konsisten.
//!
//! Setelah `--features tcp` diaktifkan, contoh juga akan melakukan resolusi melalui [`hio_dns::connect_happy`]
//! dan membangun koneksi melalui [`hio_dns::connect_happy`]: terlebih dahulu mengulang balasan UDP yang terpotong via TCP, lalu menerapkan balapan koneksi yang sama.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  rc::Rc,
  time::Duration,
};

use hio_buf::{LocalBuf, LocalBufMut};
#[cfg(feature = "tcp")]
use hio_dns::connect_happy;
use hio_dns::{
  DnsCfg, EDNS_OPT_LEN, MAX_PKT_LEN, QType, Resolver, interleave_addr_li, race_connect,
};
use hio_exec::Executor;
use hio_mock::{MockDriver, MockSock};
use hio_net::{NetCore, SockOpt};
use hio_trait::{Domain, DriverCfg, IoResult, SockType, TcpDriver, UdpDriver};

/// Port koneksi contoh.
const PORT: u16 = 8080;
/// TTL untuk setiap respons yang dikembalikan oleh server contoh.
const TTL: u32 = 60;

/// Membuka dan mengambil alih socket stream yang belum terikat.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Mengikat socket datagram pada port loopback sementara.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Membentuk kata flag respons, opsional mengatur flag truncation.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Memantulkan pertanyaan dari `query` dengan satu jawaban alamat loopback.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT di akhir query tidak akan dipantulkan ke dalam respons.
  let question = &query[..query.len() - EDNS_OPT_LEN];
  let mut out = question.to_vec();
  out[2..4].copy_from_slice(&reply_flag(false, 0).to_be_bytes());
  out[6..8].copy_from_slice(&1u16.to_be_bytes());
  out[8..12].fill(0);
  let qtype_off = question.len() - 4;
  let qtype = u16::from_be_bytes([question[qtype_off], question[qtype_off + 1]]);
  out.extend_from_slice(&[0xC0, 0x0C]);
  out.extend_from_slice(&qtype.to_be_bytes());
  out.extend_from_slice(&1u16.to_be_bytes());
  out.extend_from_slice(&TTL.to_be_bytes());
  match ip {
    IpAddr::V4(v4) => {
      out.extend_from_slice(&4u16.to_be_bytes());
      out.extend_from_slice(&v4.octets());
    }
    IpAddr::V6(v6) => {
      out.extend_from_slice(&16u16.to_be_bytes());
      out.extend_from_slice(&v6.octets());
    }
  }
  out
}

/// Menjawab `A` dengan `127.0.0.1`, menjawab `AAAA` dengan `::1`, hingga loop dibuang.
async fn serve(driver: Rc<MockDriver>, sock: MockSock) {
  loop {
    let (res, buf) = driver
      .udp_recv_from(&sock, LocalBufMut::with_cap(MAX_PKT_LEN))
      .await;
    let Ok((n, src)) = res else {
      continue;
    };
    let query = &buf.as_slice()[..n];
    let qtype_off = query.len() - 4 - EDNS_OPT_LEN;
    let qtype = u16::from_be_bytes([query[qtype_off], query[qtype_off + 1]]);
    let ip = if qtype == QType::Aaaa.code() {
      IpAddr::V6(Ipv6Addr::LOCALHOST)
    } else {
      IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let pkt = reply_pkt(query, ip);
    let _ = driver
      .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
      .await;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let (server, nameserver) = bind_udp(&core)?;
  let _server_task = exec.spawn(serve(Rc::clone(&driver), server));

  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(1);
  let resolver = Resolver::new(core.clone(), cfg);

  let listener = open_stream(&core)?;
  core
    .driver()
    .tcp_bind(&listener, SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)))?;
  core.driver().tcp_listen(&listener, 16)?;

  exec.block_on(async {
    let v4_li = resolver.resolve("example.com", QType::A).await?;
    let v6_li = resolver.resolve("example.com", QType::Aaaa).await?;
    println!("A    {v4_li:?}");
    println!("AAAA {v6_li:?}");

    let addr_li = interleave_addr_li(&v6_li, &v4_li, PORT);
    println!("race {addr_li:?}");
    let dial_core = core.clone();
    let sock = race_connect(addr_li, Duration::from_millis(250), move |addr| {
      let core = dial_core.clone();
      async move {
        let unbound =
          core.open_unbound(Domain::from_addr(addr), SockType::Stream, &SockOpt::new())?;
        let sock = unbound.adopt(core.driver())?;
        core.driver().tcp_connect(&sock, addr).await?;
        Ok(sock)
      }
    })
    .await?;
    println!("connected {:?}", core.driver().tcp_peer_addr(&sock)?);
    drop(sock);

    #[cfg(feature = "tcp")]
    {
      let (sock, peer) = connect_happy(&resolver, "example.com", PORT).await?;
      println!("happy {peer:?}");
      drop(sock);
    }
    Ok::<(), Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## Antarmuka Resolusi

`Resolver::resolve` mengambil nilai secara berurutan dari tabel host, cache TTL, penggabungan in-flight, dan query UDP, mengembalikan daftar alamat `AddrList` (`SmallVec<[IpAddr; 4]>` untuk tipe yang diminta, satu hingga empat alamat biasa tidak menggunakan heap). Nama domain di-normalisasi ke huruf kecil dan titik diakhiri dihapus; literal IP langsung mengembalikan dirinya sendiri.

`Resolver::resolve_one` adalah probe satu alamat sinkron untuk tabel host yang sama: jika nama sudah dinormalisasi dan entri hanya memetakan satu alamat keluarga yang diminta, langsung mengembalikan `IpAddr` tanpa membangun future, cocok untuk pemanggil yang sudah tahu hanya membutuhkan satu alamat; kasus lain mengembalikan `None`, dan `resolve` melanjutkan pengecekan cache dan jaringan.

Mengembalikan `ResolveFuture`: hit tabel host satu alamat melewati normalisasi nama, hanya menyimpan satu alamat dan merakitnya saat polling pertama, pencarian tabel dan perakitan ini di-inline ke pemanggil; hit cache atau tabel host lain juga langsung memberikan hasil saat polling pertama; hanya query yang benar-benar dikirim yang menanggung overhead boxing dan transfer, dan state machine jaringan di-box sebagai trait object, sehingga tipe future tidak lagi membawa parameter tipe konkritnya.

`Resolver::resolve_auto` tersedia ketika fitur `tcp` diaktifkan. Pertama melalui jalur UDP yang sama, setelah menerima flag truncation secara otomatis beralih ke query TCP, dan menulis hasil lengkap ke cache yang sama; respons yang di-trim kernel ke buffer-nya sendiri sehingga tidak membawa flag truncation namun tidak dapat di-parse, juga beralih ke TCP.

`connect_happy` juga melalui `Resolver::resolve_auto` untuk resolving alamat dual-stack, sehingga respons UDP yang terpotong akan dilengkapi lewat TCP terlebih dahulu, lalu masuk ke racing koneksi.

`connect_happy_with` adalah bentuk umum dari alur yang sama: selain resolver, nama domain, dan port, ia juga menerima `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, di mana pemanggil yang menentukan cara membuat koneksi, dan pemenang beserta alamatnya dikembalikan. `connect_happy` hanyalah `dial` bawaan yang membuka dan mengambil alih aliran TCP melalui `NetCore`.

`Resolver<D, C = SystemClock>` memungkinkan penggantian clock. `Resolver::new` menggunakan clock sistem dan cache default; `Resolver::with_cache` menerima `Rc<DnsCache<C>>` dengan clock kustom, memudahkan pengujian atau berbagi hasil yang sudah ada; `core`, `cfg`, dan `cache` masing-masing meminjam core jaringan, konfigurasi, dan cache.

## Antarmuka Enkoding/Dekoding

`QType` merepresentasikan `A`, `AAAA`, atau `TXT`. `encode_query` menulis query rekursif dengan EDNS0 OPT ke dalam array 1232 byte milik pemanggil dan mengembalikan panjangnya; `decode_reply` memverifikasi nomor transaksi, bit respons, dan pointer kompresi, mengekstrak flag truncation, TTL minimum, dan record alamat. `decode_txt_li` mem-parsing record TXT dari paket yang sama.

## Antarmuka Konfigurasi

`DnsCfg` menyimpan daftar nameserver, tabel host, timeout sekali, dan jumlah putaran retry. Timeout default 2 detik, dua putaran retry. `with_host_map` menerima nilai apa pun yang dapat dikonversi ke `AddrList`; hasil `HashMap<String, Vec<IpAddr>>` maupun `parse_host_file` dapat langsung dimasukkan.

`parse_resolv_conf` dan `parse_host_file` adalah fungsi parsing teks murni, tidak mengakses sistem file. `load_system_cfg` membaca file platform dan mengisi konfigurasi; jika file tidak ada, server loopback dan tabel host kosong tetap dipertahankan.

## Antarmuka Cache

`DnsCache<C = SystemClock>` menyimpan daftar alamat dengan `QueryKey` sebagai kunci. `new` menggunakan clock sistem, `with_clock` menerima clock kustom; keduanya memanggil `enable_reclaim` untuk mendaftarkan hook reclamation 1 Hz saat sudah masuk ke konteks core. Hook memegang referensi lemah melalui `hio_exec::WeakReclaim`, tidak memperpanjang umur cache, dan dicabut saat `Drop`. `insert` menulis berdasarkan TTL per detik, `get` membaca dan menyegarkan urutan LRU, `evict_expired` segera membersihkan entri yang kedaluwarsa; `now_ns`, `len`, dan `is_empty` digunakan untuk observasi.

## Antarmuka Racing

`interleave_addr_li` menghasilkan daftar alamat target secara selang-selang IPv6 dan IPv4.

`race_resolve` melakukan resolusi dua keluarga alamat secara paralel. Jika `A` tiba lebih dulu, `AAAA` mendapat waktu kejar 50 milidetik; jika `AAAA` tiba lebih dulu, `A` tetap berjalan dan daftar fallback IPv4 dipertahankan. Setelah fitur `tcp` diaktifkan, `race_resolve_auto` juga tersedia, yang secara otomatis jatuh kembali ke kueri TCP saat UDP terpotong.

`race_connect` memulai percobaan koneksi satu per satu dengan interval yang ditentukan, setelah hasil pertama yang berhasil dikembalikan, tugas-tugas lainnya dibatalkan.

`connect_happy_with` tersedia ketika fitur `tcp` diaktifkan, menggabungkan resolusi, interleaving alamat, dan balapan koneksi menjadi satu panggilan, di mana pemanggil menyediakan `dial`, dan mengembalikan koneksi pemenang beserta alamat peer. `connect_happy` adalah versi TCP bawaannya, yang secara langsung mengembalikan `D::Sock`.

## Rincian Evaluasi Kinerja

${ ./bench/detail.md }
