[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Lapisan soket domain Unix untuk hio. Ia menyediakan aliran tersambung, pendengar, dan separuh baca/tulis di atas antara muka laluan `UdsDriver` dalam [hio_trait](https://docs.rs/hio_trait), memasukkan komunikasi dalam mesin yang sama seperti IPC tempatan dan SSH Agent ke dalam gelung peristiwa teras tunggal.

Antara muka hanya mengiktiraf `Path`, tidak mendedahkan jenis penerang, struktur alamat, atau pemalar platform; keupayaan peringkat bawah sepenuhnya dilimpahkan kepada pemandu, tiada sebaris kompilatan bersyarat platform dalam crate, dan tidak bergantung pada TCP, UDP, DNS, fail, atau paket serentak.

Handle diuruskan mengikut pemilikan：`connect`、`accept` dan `accept_unbound` menyerahkan handle yang telah didaftarkan atau belum didaftarkan，`close().await` menunggu pemandu melengkapkan penutupan dan memulangkan ralat，manakala penghancuran menggunakan `sock_drop` untuk membebaskan secara serentak dengan sifar alokasi pada benang panggil。Dua separuh yang dipecahkan berkongsi pengawal yang sama；sambungan hanya ditutup apabila separuh terakhir dihancurkan，maka tiada kira atomik atau kunci diperlukan。

## Ciri-ciri Teras

- Pengikatan laluan dan laluan usang: `UnixListener::bind` dan `bind_with_backlog` hanya menyerahkan laluan kepada `UdsDriver::uds_bind`. Sama ada entri usang boleh dipulihkan diputuskan oleh pemandu; pakej ini tidak pernah memadamkan fail secara membuta, jadi tidak akan menimpa soket yang sedang mendengar atau fail yang tidak berkaitan.
- Dua gelung penerimaan: `accept_unbound` memulangkan pegangan yang belum didaftarkan; pemanggil boleh mengambil alih dalam teras semasa atau menyerahkan dahulu kepada dasar penempatan; `accept` mengambil alih dalam teras semasa; `serve` memproses sambungan secara bersiri di tempat; `serve_concurrent` menerbitkan satu tugas teras semasa untuk setiap sambungan, maka pemproses perlahan tidak akan menghalang gelung penerimaan.
- Pinjaman dan pemecahan pemilikan: `split` meminjamkan `ReadHalf` dan `WriteHalf` tanpa peruntukan atau penambahan kiraan rujukan; `into_split` menyerahkan dua separuh pemilikan yang masing-masing memegang penjaga bersama, baca dan tulis boleh dilakukan serentak dalam dua tugas, dan pegangan ditutup apabila separuh terakhir dimusnahkan. `OwnedReadHalf::reunite` menggabungkan semula dua separuh dari aliran yang sama kembali menjadi `UnixStream`, pasangan merentas aliran memulangkan `ReuniteError` yang membawa dua separuh.
- Penyampaian pegangan pilihan: apabila pemandu melaksanakan `UdsHandlePassDriver`, `send_with_handle` dan `recv_with_handle` menghantar dan menerima penerang asli secara atomik dalam satu mesej, untuk menyerahkan fail atau soket yang telah dibuka kepada proses dalam mesin yang sama.

## Struktur Modul

- `src/lib.rs`: pengesahan modul dan eksport semula akar crate.
- `src/error.rs`: cabang kegagalan `UdsError` iaitu `Net`, `Io`, `Closed`, serta penukaran kepada `std::io::Error`.
- `src/stream.rs`：`UnixStream`、sambungan dan pengambilalihan、penutupan、pemindahan handle、serta pelepasan handle secara serentak semasa penghancuran。
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG`, dan dua gelung penerimaan.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, penjaga bersama dalaman, dan `ReuniteError`.
- `examples/uds_agent.rs`: demo permintaan-balasan SSH Agent tiruan dengan bingkai berawalan panjang.

## Contoh Penggunaan

Contoh lengkap yang boleh dieksekusi di bawah sepadan dengan `examples/uds_agent.rs`, dijalankan pada pakej belakang memori deterministik, berprestasi konsisten merentas platform:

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

## Latar Belakang Reka Bentuk

Aliran tempatan tiada alamat rangkaian, hanya ada satu laluan. Selepas alamat diseragamkan kepada `Path`, pemanggil tidak perlu tahu jenis penerang, cara pengekodan `sockaddr_un`, atau pemalar platform; pengikatan, pendengaran, penerimaan, dan sambungan kesemuanya terletak pada `UdsDriver`, jadi tiada kompilatan bersyarat platform dalam crate.

Semantik laluan usang diserahkan kepada pemandu kerana hanya pemandu yang mengetahui sebab kegagalan pengikatan pada platform ini. macOS dan Linux boleh menggunakan sambungan uji sekali untuk membezakan 'tiada yang mendengar' daripada 'fail masih digunakan', manakala peraturan `AF_UNIX` Windows berbeza pula; jika `hio_uds` sendiri menjalankan `remove_file`, ia mungkin memadamkan laluan yang sedang mendengar atau fail yang tidak berkaitan.

Penutupan bersifat linear。`close().await` secara eksplisit menunggu pemandu melengkapkan dan memulangkan ralat；penghancuran melalui `sock_drop` membebaskan handle secara serentak dengan sifar alokasi pada benang panggil，tidak bergantung pada penggerak，dan kedua-dua laluan tidak membocorkan pengantara。Pengpecahan hanya berlaku dalam teras tunggal：separuh pinjaman hanyalah dua rujukan berkongsi；separuh pemilikan menggunakan `Rc` untuk berkongsi satu pengawal，dan pembebasan serentak berlaku apabila separuh terakhir dihancurkan。Arah baca dan tulis masing-masing bebas，tetapi lapisan kesiapan hanya menyimpan satu pemedai bagi setiap arah，dan dua tugasan tidak boleh menunggu arah yang sama secara serentak。
