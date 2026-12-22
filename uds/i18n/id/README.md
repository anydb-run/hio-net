[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Lapisan soket domain Unix untuk hio. Di atas antarmuka jalur `UdsDriver` dari [hio_trait](https://docs.rs/hio_trait), menyediakan stream terhubung, listener, dan setengah baca/tulis, mengumpulkan komunikasi dalam satu mesin seperti IPC lokal dan SSH Agent ke dalam loop event single-core.

Antarmuka hanya menerima `Path`, tidak mengekspos tipe deskriptor, struktur alamat, atau konstanta platform; semua kemampuan dasar didelegasikan ke driver, tidak ada satu baris pun kompilasi kondisional platform di dalam crate, dan tidak bergantung pada TCP, UDP, DNS, file, atau paket sinkron.

Handle dikelola berdasarkan kepemilikan: `connect`, `accept`, dan `accept_unbound` menyerahkan handle yang sudah atau belum terdaftar; `close().await` menunggu driver menyelesaikan penutupan dan mengembalikan error; dekonstruksi melepaskan handle secara sinkron tanpa alokasi di thread pemanggil melalui `sock_drop`. Dua bagian hasil pemecahan berbagi satu guard yang sama, dan koneksi baru ditutup saat bagian terakhir didekonstruksi, sehingga tidak diperlukan penghitung atomik maupun kunci.

## Fitur Utama

- Binding jalur dan jalur usang: `UnixListener::bind` dan `bind_with_backlog` hanya menyerahkan jalur ke `UdsDriver::uds_bind`. Apakah entri usang dapat dipulihkan ditentukan oleh driver; paket ini tidak pernah menghapus file secara buta, sehingga tidak akan menimpa soket yang sedang memantau atau file tidak terkait.
- Dua jenis loop accept: `accept_unbound` mengembalikan handle yang belum terdaftar, pemanggil dapat mengambil alih di core ini atau terlebih dahulu menyerahkannya ke strategi penempatan; `accept` mengambil alih di core ini; `serve` memproses koneksi secara serial di tempat; `serve_concurrent` menghasilkan satu task di core ini untuk setiap koneksi, sehingga pemroses lambat tidak akan menahan loop accept.
- Pemecahan peminjaman dan kepemilikan: `split` meminjamkan `ReadHalf` dan `WriteHalf` tanpa alokasi dan tanpa menambah penghitung referensi; `into_split` menyerahkan dua setengah kepemilikan yang masing-masing memegang guard bersama, sehingga baca dan tulis dapat dilakukan bersamaan di dua task, dan handle ditutup saat setengah terakhir berdestruksi. `OwnedReadHalf::reunite` menggabungkan kembali dua setengah dari satu stream yang sama menjadi `UnixStream`; pasangan lintas stream mengembalikan `ReuniteError` berisi dua setengah.
- Penyerahan handle opsional: ketika driver mengimplementasikan `UdsHandlePassDriver`, `send_with_handle` dan `recv_with_handle` mengirim/menerima deskriptor asli secara atomik dalam satu pesan, digunakan untuk menyerahkan file atau soket yang sudah terbuka ke proses di mesin yang sama.

## Struktur Modul

- `src/lib.rs`: deklarasi modul dan re-ekspor akar crate.
- `src/error.rs`: cabang kegagalan `UdsError` yaitu `Net`, `Io`, `Closed`, serta konversi ke `std::io::Error`.
- `src/stream.rs`: `UnixStream`, koneksi dan pengambilalihan, penutupan, pemindahan handle, serta pelepasan handle secara sinkron saat dekonstruksi.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG`, dan dua jenis loop accept.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, guard bersama internal, dan `ReuniteError`.
- `examples/uds_agent.rs`: demo request-response SSH Agent simulasi dengan frame berprefiks panjang.

## Contoh Penggunaan

Contoh lengkap dan dapat dijalankan di bawah ini sesuai dengan `examples/uds_agent.rs`, berjalan di atas backend memori deterministik dengan perilaku konsisten di semua platform:

```rust
//! Simulated SSH agent request and response over a Unix domain socket.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform. Every message is a `u32` big-endian length followed by
//! that many payload bytes, the framing a real agent uses.

use std::{error::Error, io, path::Path, rc::Rc};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{AsyncReadRent, AsyncWriteRent, DriverCfg};
use hio_uds::{UnixListener, UnixStream};

/// Length of the big-endian frame prefix.
const HEAD_LEN: usize = 4;

/// Payload of one simulated `SSH_AGENTC_SIGN_REQUEST`.
const REQUEST: &[u8] = b"sign this payload";

/// Local path of the simulated agent socket.
const AGENT_PATH: &str = "/tmp/hio_uds_agent_demo.sock";

/// Writes one length-prefixed frame.
async fn write_frame<S: AsyncWriteRent>(sink: &mut S, payload: &[u8]) -> io::Result<()> {
  let len = u32::try_from(payload.len()).expect("frame length fits u32");
  let mut framed = Vec::with_capacity(HEAD_LEN + payload.len());
  framed.extend_from_slice(&len.to_be_bytes());
  framed.extend_from_slice(payload);
  let (res, _buf) = sink.write_all(framed).await;
  res
}

/// Reads one length-prefixed frame.
async fn read_frame<S: AsyncReadRent>(src: &mut S) -> io::Result<Vec<u8>> {
  let (res, head) = src.read_exact(vec![0u8; HEAD_LEN]).await;
  res?;
  let len = usize::try_from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]))
    .expect("frame length fits usize");
  let (res, body) = src.read_exact(vec![0u8; len]).await;
  res?;
  Ok(body)
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // The path is bound once; the driver decides whether a stale entry may be
  // reclaimed, so a live agent is never replaced.
  let listener = UnixListener::bind(core.clone(), Path::new(AGENT_PATH))?;

  exec.block_on(async move {
    // The agent accepts one connection, answers the request and closes.
    let agent_task = spawn_local(async move {
      let mut agent = listener.accept().await?;
      let request = read_frame(&mut agent).await?;
      let mut response = vec![0x0e];
      response.extend_from_slice(&[0x42; 256]);
      write_frame(&mut agent, &response).await?;
      Ok::<_, io::Error>(request)
    });

    // The client connects and splits, so one direction writes while the other
    // reads the reply through the shared half.
    let client = UnixStream::connect(core, Path::new(AGENT_PATH)).await?;
    let (rd, wr) = client.into_split();
    let mut out = &wr;
    write_frame(&mut out, REQUEST).await?;
    let mut src = &rd;
    let response = read_frame(&mut src).await?;

    let request = agent_task.await??;
    assert_eq!(request, REQUEST);
    assert_eq!(response.len(), 257);
    println!("agent answered {} bytes", response.len());
    Ok::<(), io::Error>(())
  })?;
  Ok(())
}
```

## Latar Belakang Desain

Stream lokal tidak memiliki alamat jaringan, hanya satu jalur. Setelah alamat diseragamkan menjadi `Path`, pemanggil tidak perlu mengetahui tipe deskriptor, cara pengkodean `sockaddr_un`, atau konstanta platform; binding, listening, accept, dan koneksi semuanya berada di `UdsDriver`, sehingga tidak ada kompilasi kondisional platform di dalam crate.

Semantik jalur usang diserahkan ke driver, karena hanya driver yang mengetahui penyebab kegagalan binding di platform ini. macOS dan Linux dapat terlebih dahulu menggunakan satu koneksi probe untuk membedakan "tidak ada yang mendengarkan" dari "file masih digunakan", sementara aturan `AF_UNIX` di Windows pun berbeda; jika `hio_uds` melakukan `remove_file` sendiri, ia dapat menghapus jalur yang sedang memantau atau file tidak terkait.

Penutupan bersifat linear. `close().await` eksplisit menunggu driver menyelesaikan dan mengembalikan error; dekonstruksi melepaskan handle secara sinkron tanpa alokasi di thread pemanggil melalui `sock_drop`, tanpa bergantung pada executor, dan kedua jalur tidak akan membocorkan deskriptor. Pemecahan hanya terjadi dalam satu core: bagian pinjaman hanyalah dua referensi bersama; bagian kepemilikan menggunakan `Rc` untuk berbagi satu guard, dan pelepasan sinkron terjadi saat bagian terakhir didekonstruksi. Arah baca dan tulis masing-masing independen, tetapi lapisan ready hanya menyimpan satu penunggu per arah, sehingga dua task tidak dapat menunggu arah yang sama secara bersamaan.
