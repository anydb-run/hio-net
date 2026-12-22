# hio_dns

Lapisan resolusi DNS untuk hio. Ia melengkapkan pertanyaan nama domain dalam masa pelaksanaan asinkron teras tunggal, tidak lagi menyerahkan pemanggilan blok serentak seperti `getaddrinfo` ke kolam benang. Soket daripada [hio_net](https://docs.rs/hio_net), kontrak pendorong penghantaran/penerimaan daripada [hio_trait](https://docs.rs/hio_trait).

Pakej pertanyaan ditulis ke dalam penyangga stak tetap, dan respons dianalisis pada pakej asal; hasil penguraian disimpan dalam cache mengikut TTL di dalam teras, dan pertanyaan serentak dengan nama yang sama hanya menghantar satu pakej rangkaian. Nama domain dwi-stak diurai secara selari mengikut RFC 8305 untuk `A` dan `AAAA`, kemudian senarai alamat berselang digunakan untuk lumba penubuhan sambungan.

Lalai hanya menggunakan UDP. Setelah fungsi `tcp` diaktifkan, ditambah `resolve_auto`, `connect_happy` dan `connect_happy_with`; respons yang terpotong secara automatik ditukar kepada pertanyaan TCP.

## Penilaian Prestasi

${ ./bench.md }

## Ciri-ciri teras

- Pengekodan/pemecodan tanpa timbun: `encode_query` menulis soalan ke dalam array tumpuan 1232 bait, disertai rekod EDNS0 OPT yang mengisytiharkan beban UDP 1232 bait; `decode_reply` membaca respons di tempat dan mengabaikan OPT. Pointer mampat hanya membenarkan lompatan ketat ke belakang, bilangan lompatan, sempadan sasaran, dan panjang nama mempunyai had; pointer gelung rosak akan menghasilkan `PointerLoop` atau `MalformedPkt`.
- Cache TTL padat: LRU berantai berkembar dengan had tetap, slot dikitar semula daripada senarai pautan kosong, cache tidak lagi membesar setelah mencapai had. Setiap entri merakam masa tamat tempoh mutlak, dan hook pembuangan 1 Hz akan membersihkan entri yang telah tamat.
- Penyatuan pertanyaan dalam proses: pertanyaan serentak dengan `(nama_domain, jenis)` yang sama berkongsi satu `Notify`, hanya pemanggil pertama yang mengakses rangkaian, manakala pemanggil yang lain membaca hasil yang sama selepas dibangunkan. Apabila pemimpin dibatalkan, hasil tamat masa juga akan diterbitkan, dan pemanggil kemudian tidak akan tersangkut secara kekal.
- Perlumbangan dua stak: bertanya `AAAA` dan `A` secara serentak. Apabila `A` berjaya dahulu, `AAAA` mendapat masa kejar 50 milisaat; apabila `AAAA` berjaya dahulu, `A` terus bertanya kerana selepas semua percubaan IPv6 gagal, hanya senarai IPv4 boleh digunakan sebagai cadangan. Apabila satu keluarga gagal atau kosong, keluarga lain terus menunggu sehingga masa tamat pertanyaan sendiri, tidak berputus asa awal akibat kegagalan satu keluarga. Semasa pembinaan sambungan, disusun secara bertukar IPv6, IPv4 dengan selang 250 milisaat; apabila percubaan tunggal dalam laluan gagal, alamat seterusnya dimulakan serta-merta; sambungan berjaya pertama akan membatalkan semua tugas yang kalah dan mengumpul semula soketnya.
- Dua laluan UDP dan TCP: respons biasa melalui UDP, soket pelayan nama dan buffer penerimaan dikaitkan semula mengikut pelayan; apabila ciri `tcp` diaktifkan dan pendorong melaksanakan `TcpDriver`, respons dengan flag pemotongan secara automatik diubah kepada pertanyaan TCP dengan pre-fix panjang dua bait.
- Konfigurasi sistem: `load_system_cfg` membaca `/etc/resolv.conf` dan `/etc/hosts` di Unix; di Windows membaca `%SystemRoot%\System32\drivers\etc\hosts`, dan sentiasa menambah alamat gelung balik untuk `localhost`. Apabila fail tiada, kembali kepada `127.0.0.1:53` dan jadual host kosong, kelakuan konsisten dalam persekitaran sandbox dan Miri.

## Susunan fail

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` dan perlindungan penunjuk mampat.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` dan `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, jadual slot LRU dan penyatuan pertanyaan dalam proses.
- `src/resolver/`: `Resolver`, bertanggungjawab untuk jadual host, cache, pertanyaan UDP dan cadangan TCP; `mod.rs` untuk keadaan berkongsi dan titik masuk pertanyaan tunggal, `future.rs` untuk jenis pemulangan sedia atau belum selesai, `udp.rs` dan `tcp.rs` masing-masing untuk dua laluan penghantaran.
- `src/eyeball.rs`: penyelang-selangan alamat, lumba penguraian dwi-stak dan lumba penubuhan sambungan.
- `examples/dns_resolve.rs`: demonstrasi lengkap penguraian, penyelang-selangan alamat dan lumba.

## Penggunaan dan antara muka

Contoh lengkap boleh jalankan di bawah sepadan dengan `examples/dns_resolve.rs`:

```rust
//! Menyelesaikan nama domain dua stak dan memulakan perlumbangan terhadap alamat yang diperoleh.
//!
//! Program berjalan di atas backend memori deterministik: satu tugasan berperan sebagai pelayan nama, resolver melalui simulasi
//! rangkaian menghantar dan menerima data gram sebenar, pelaksana menggerakkan jam simulasi. Oleh itu, urutan alamat yang dicetak di mana
//! mana-mana platform adalah konsisten.
//!
//! Apabila `--features tcp` diaktifkan, contoh juga akan melalui [`hio_dns::connect_happy`] untuk
//! dan membina sambungan: ia dahulu cuba semula respons UDP yang dipotong menggunakan TCP, kemudian menerapkan perlumbangan sambungan yang sama.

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

/// Port sambungan contoh.
const PORT: u16 = 8080;
/// TTL setiap respons yang dikembalikan oleh pelayan contoh.
const TTL: u32 = 60;

/// Membuka dan mengambil alih soket strim yang belum terikat.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Mengikat soket data gram pada port gelung balik sementara.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Membina perkataan flag respons, dengan pilihan menetapkan flag pemotongan.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Menggema soalan `query`, dengan satu jawapan alamat gelung balik.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT di hujung pertanyaan tidak akan digemakan ke dalam respons.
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

/// Menjawab `A` dengan `127.0.0.1`, menjawab `AAAA` dengan `::1`, sehingga gelung dibuang.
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

## Antara muka penguraian

`Resolver::resolve` mengambil nilai mengikut urutan jadual host, cache TTL, penggabungan dalam laluan, dan pertanyaan UDP, mengembalikan senarai alamat `AddrList` (`SmallVec<[IpAddr; 4]>`, satu hingga empat alamat biasa tidak menggunakan timbun) bagi jenis yang diminta. Nama domain diseragamkan kepada huruf kecil dan titik hujung dibuang; literal IP dikembalikan apa adanya.

`Resolver::resolve_one` adalah prob satu alamat serentak bagi jadual host yang sama: apabila nama telah dinormalkan dan entri tabel hanya memetakan satu alamat keluarga yang diminta, `IpAddr` dikembalikan secara langsung tanpa membina future, sesuai untuk pemanggil yang diketahui hanya memerlukan satu alamat; bagi keadaan lain, `None` dikembalikan dan `resolve` akan terus memeriksa cache serta rangkaian.

Ia mengembalikan `ResolveFuture`: padanan jadual host satu alamat melangkau normalisasi nama, hanya menyimpan satu alamat dan menyusunnya untuk dikembalikan pada pengedaran pertama; pencarian tabel dan penyusunan ini di-inline ke dalam pemanggil; padanan cache atau jadual host lain juga memberikan keputusan secara langsung pada pengedaran pertama; hanya pertanyaan yang benar-benar dimulakan yang menanggung kos pembungkusan dan penghantaran, dan mesin keadaan rangkaian dibungkus sebagai trait object, jenis future tidak lagi membawa parameter jenis konkritnya.

`Resolver::resolve_auto` tersedia apabila ciri `tcp` diaktifkan. Ia dahulu melalui laluan UDP yang sama, selepas menerima flag pemotongan secara automatik beralih kepada pertanyaan TCP, dan menulis hasil lengkap ke dalam cache yang sama; respons yang kernel memotong data gram berlebihan ke buffer sendiri, tanpa flag pemotongan tetapi tidak dapat diurai, juga beralih ke TCP.

`connect_happy` juga menguraikan alamat dwi-stak melalui `Resolver::resolve_auto`, oleh itu respons UDP yang terpotong akan terlebih dahulu dilengkapi melalui TCP, kemudian masuk ke lumba penubuhan sambungan.

`connect_happy_with` adalah bentuk umum bagi alur kerja yang sama: selain resolver, nama domain dan port, ia juga menerima `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, di mana pemanggil menentukan cara membina sambungan, dan pemenang dikembalikan bersama alamatnya. `connect_happy` hanyalah `dial` terbina masuk yang menggunakan `NetCore` untuk membuka dan mengambil alih aliran TCP.

Jam pada `Resolver<D, C = SystemClock>` boleh ditukar. `Resolver::new` menggunakan jam sistem dan cache lalai; `Resolver::with_cache` menerima `Rc<DnsCache<C>>` dengan jam tersuai, memudahkan ujian atau perkongsian hasil sedia ada; `core`, `cfg` dan `cache` masing-masing meminjam teras rangkaian, konfigurasi dan cache.

## Antara muka pengekodan dan penguraian

`QType` mewakili `A`, `AAAA`, atau `TXT`. `encode_query` menulis satu pertanyaan rekursif dengan EDNS0 OPT ke dalam array 1232 bait pemanggil dan mengembalikan panjang; `decode_reply` mengesahkan nombor urusan, bit respons, dan pointer mampat, mengekstrak flag pemotongan, TTL minimum, dan rekod alamat. `decode_txt_li` menganalisis rekod TXT bagi paket yang sama.

## Antara muka konfigurasi

`DnsCfg` menyimpan senarai pelayan nama, jadual hos, had masa setiap operasi, dan bilangan pusingan percubaan semula. Had masa lalai ialah 2 saat, dengan dua pusingan percubaan semula. `with_host_map` menerima mana-mana nilai yang boleh ditukar kepada `AddrList`; `HashMap<String, Vec<IpAddr>>` dan hasil `parse_host_file` boleh dihantar secara langsung.

`parse_resolv_conf` dan `parse_host_file` adalah fungsi penguraian teks tulen, tidak mengakses sistem fail. `load_system_cfg` membaca fail platform dan mengisi konfigurasi; apabila fail tidak wujud, pelayan gelung kembali dan jadual host kosong dipertahankan.

## Antara muka cache

`DnsCache<C = SystemClock>` menyimpan senarai alamat dengan `QueryKey` sebagai kunci. `new` menggunakan jam sistem, `with_clock` menerima jam tersuai; kedua-duanya akan memanggil `enable_reclaim` untuk mendaftarkan pengait pungutan 1 Hz apabila sudah berada dalam konteks teras. Pengait itu memegang rujukan lemah melalui `hio_exec::WeakReclaim`, tidak memanjangkan hayat cache, dan didaftarkan keluar semasa `Drop`. `insert` menulis mengikut TTL dalam unit saat, `get` membaca dan menyegarkan susunan LRU, `evict_expired` membersihkan entri luput serta-merta; `now_ns`, `len` dan `is_empty` digunakan untuk pemerhatian.

## Antara muka lumba

`interleave_addr_li` menghasilkan senarai alamat sasaran secara berselang mengikut IPv6, IPv4.

`race_resolve` menyelesaikan dua keluarga alamat secara serentak. Apabila `A` tiba dahulu, `AAAA` diberi masa pengejaran 50 milisaat; apabila `AAAA` tiba dahulu, `A` terus berjalan, mengekalkan senarai lalai IPv4. Apabila ciri `tcp` didayakan, `race_resolve_auto` turut disediakan, yang bertukar secara automatik kepada pertanyaan TCP apabila pengudungan UDP berlaku.

`race_connect` memulakan percubaan sambungan satu demi satu mengikut selang yang diberi, setelah keputusan pertama berjaya dikembalikan, tugas yang lain dibatalkan.

`connect_happy_with` tersedia apabila fungsi `tcp` diaktifkan, menggabungkan pekastriman, penjeratan alamat dan perlumbaan pembinaaan sambungan menjadi satu panggilan; pemanggil menyediakan `dial`, dan sambungan pemenang serta alamat pihak lawan dikembalikan. `connect_happy` adalah versi TCP terbina masuknya, yang secara langsung mengembalikan `D::Sock`.

## Perincian Penilaian Prestasi

${ ./bench/detail.md }
