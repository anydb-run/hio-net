[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

ស្រទាប់ TCP របស់ hio។ លើមូលដ្ឋានសុកេត [hio_net](https://docs.rs/hio_net) វាផ្តល់កន្សោងសុកេតលីនេអ៍ ម៉ាស្នីស្តាប់ ហូរដែលបានភ្ជាប់ និងពាក់កណ្តាលបំបែក ដោយរួបរួមការភ្ជាប់ ការតភ្ជាប់ ការទទួល និងការផ្ញើ ចូលក្នុងវដ្តព្រឹត្តិការណ៍ណូតែមួយ។

ផ្ទាំងប្រើត្រូវបានរចនាតាមគោលការណ៍ទទួលខុសត្រូវ៖ វិធីសាស្ត្រកំណត់បរិវ័ត្តិហើយផ្តល់កន្សោងវិញ `bind` `listen` `connect` បង្វែឃ្លាដៃតាមតម្លៃ ពាក់កណ្តាលទាំងពីរដែលបំបែកចែករំលាយកាត់ស្រូមតែមួយហើយបិទការភ្ជាប់ពេលពាក់កណ្តាលចុងក្រោយត្រូវបានដាច់។ សុកេតមួយដូច្នេះមិនត្រូវបានចុះកាត់ពីរដង ហើយរវាងពាក់កណ្តាលក៏មិនត្រូវការត្រាប់រាប់អាតូមិកឬដកសោទេ។

ការបិទមានផ្លូវពីរ៖ `close().await` ជាការបិទដោយច្បាស់លាស់ ដែលរង់ចាំឱ្យដ្រាយវើបញ្ចប់ ហើយប្រគល់កំហុសបិទ រីឯការបំផ្លាញវត្ថុរំដោះហែនដើលជាប់ស៊ីងក្រូនសតាម `sock_drop` នៅលើខ្សែស្រឡាយមេ ដោយគ្មានការបែងចែកមេម៉ូរី និងមិនរារាំងរង្វិលព្រឹត្តិការណ៍ឡើយ។

## លក់ស្នូល

- ការភ្ជាប់ដោយប្រើឡើងវិញសម្រាប់ hole punching៖ `TcpSock` ប្រើ `set_reuse_addr` និង `set_reuse_port` ដើម្បីកំណត់ជម្រើសប្រើឡើងវិញ ខណៈ `bind` បើកហែនដើល ហើយភ្ជាប់អាសយដ្ឋានមូលដ្ឋាន និង `connect` ភ្ជាប់ដោយផ្ទាល់លើហែនដើលដែលបានភ្ជាប់អាសយដ្ឋានរួច ដោយច្រកមូលដ្ឋាននៅដដែលទាំងមុន និងក្រោយការភ្ជាប់។ នៅពេលមិនទាន់បានភ្ជាប់អាសយដ្ឋាន `connect` នឹងបើកហែនដើលថ្មីសម្រាប់អាសយដ្ឋានបេក្ខជនមួយៗតាមលំដាប់ ហើយនៅពេលបរាជ័យ ហែនដើលនោះត្រូវរំដោះជាប់ស៊ីងក្រូនសជាមុន រួចសាកអាសយដ្ឋានបន្ទាប់; `connect_with` ឱ្យ payload ដំបូងត្រូវផ្ញើចេញជាមួយ handshake ហើយប្រគល់ប៊ផ្ហ័រវិញលើផ្លូវបរាជ័យទាំងអស់។
- ការស្តាប់ពីររបៀប៖ `TcpListener::bind_reused` បើកជម្រើសប្រើវិញអាសយដ្ឋាននិងក្រូចក្នុងពេលតែមួយ ណូជាងមួយអាចភ្ជាប់អាសយដ្ឋានដូចគ្នា ដោយមុខងារស៊ីស្ទែមចែកការភ្ជាប់ថ្មីទៅក្នុងជួររង់ចាំនីមួយៗ `TcpListener::bind` បើកជម្រើសប្រើវិញអាសយដ្ឋានតែមួយ សម្រាប់ម៉ាស្នីបម្រើដែលបានបើកវិញដើម្បីយកក្រូចដើមត្រឡប់វិញ។ `accept_unbound` បង្វែឃ្លាដៃដែលមិនទាន់ចុះកាត់ `accept` យកឯកតារវាងណូបច្ចុប្បន្ន `serve` ដំណើរការជាបន្តបន្ទាប់នៅក្នុងកន្លែងនោះ `serve_concurrent` បង្កើតកិច្ចការណូបច្ចុប្បន្នមួយសម្រាប់ការភ្ជាប់នីមួយៗ។ នៅពេលបើកលក់ `mesh` `serve_dispatch` បង្វែឃ្លាដៃដែលមិនទាន់ភ្ជាប់ទៅឱ្យ `SockCorePort` ហើយជម្រើសរៀបចំដាក់ផ្ញើទៅណូធ្វើការដែលមានផ្ទុកអប្បបរមា។
- ហូររាងតូច និងការទទួលគ្រប់គ្រង៖ `TcpStream` ពេលនៅស្ងាត់មិនរក្សាទុកខ្នាតផ្ទុកស៊ីស្ទែមទេ ឃ្លាដៃ កម្មវិធីចររួម និងម្ចាស់ទូទាត់ ព្រមទាំងខ្សែទទួលជម្រើសមួយ ចូលក្នុងស្ថានភាពមិនគ្មាន 128 បៃតួ។ `recv_managed` ខ្ចីខ្នាតពីទូទាត់កម្មវិធីចរ `AsyncReadManaged::fill_buf` និង `consume` អានផ្ទាល់លើខ្នាតនោះ ខ្សែទទួលអានរលត់ហើយស្នើទិវិញ។
- ការសរសេរ zero-copy តាមតម្រូវការ៖ `AsyncWriteRent::write` ប្រើផ្លូវផ្ញើធម្មតាជានិច្ច; `write_zc` ជ្រើសរើស zero-copy ដោយច្បាស់លាស់ ហើយនៅពេល payload ឈានដល់ `SEND_ZC_THRESHOLD`（4096 បៃ）វានឹងបញ្ជូនទៅការផ្ញើ zero-copy របស់ដ្រាយវើ រីឯ payload តូចជាងនៅតែត្រូវចម្លងចូលទៅខឺណែល ដើម្បីជៀសវាងការចំណាយលើសសម្រាប់ការចុះឈ្មោះ និងការហៅត្រឡប់ពេលបញ្ចប់លើស៊ុមតូចៗ។
- ពាក់កណ្តាលពីរពេញលេញទាំងពីរទិសគ្មានអាតូមិក៖ `split` ខ្ចី `ReadHalf` និង `WriteHalf` មិនបង្កើតកម្មវិធីក៏មិនបង្កើនត្រាប់រាប់យោគ `into_split` បង្វែពាក់កណ្តាលទទួលខុសត្រូវទាំងពីរ រាល់នីមួយៗមានការពាររួម ការអាន និងការសរសេរអាចដំណើរការមួយភ្លាម ឃ្លាដៃបិទពេលពាក់កណ្តាលចុងក្រោយត្រូវបានដាច់។ `OwnedReadHalf::reunite` មកលាយពាក់កណ្តាលទាំងពីររបស់ហូរដូចគ្នាត្រឡប់ `TcpStream` ហើយយកខ្សែទទួលដែលមិនទាន់ប្រើដាច់។ ការដាប់រួមរវាងហូរផ្សេងគ្នាបង្វែ `ReuniteError` ដែលមានពាក់កណ្តាលទាំងពីរ។

## កង់លក់

| លក់ | ស្ថានភាព | តួនាទី |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| ការងារបង្កើតលំនាំធម្មតា | គ្មានលក់ | ភ្ជាប់ស្វ័យប្រវត្តិ តភ្ជាប់ ស្តាប់ បំបែក និងទទួលផ្ញើ មិនអាស្រ័យលើ [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh` | មិនមែនលំនាំធម្មតា | បន្ថែម `TcpListener::serve_dispatch` និង `TcpError::Mesh` នាំ [hio_mesh](https://docs.rs/hio_mesh) អាស្រ័យ |

## រចនាសម្ព័ន្ធ ម៉ូឌុល

- `src/lib.rs`៖ ប្រកាសម៉ូឌុល និងបង្វែវិញនៅឫស crate។
- `src/error.rs`៖ ក្បែរបរាជ័យ `TcpError` គឺ `Net` `Io` `Closed` `ManagedPending` និង `Mesh` ព្រមទាំងការបំប្លែងទៅ `std::io::Error`។
- `src/sock.rs`៖ កន្សោង `TcpSock` និងដំណើរការភ្ជាប់ តភ្ជាប់។
- `src/listener.rs`៖ `TcpListener` `DEFAULT_BACKLOG` និងបីជំនួរទទួល។
- `src/stream.rs`៖ `TcpStream` `SEND_ZC_THRESHOLD` ខ្សែទទួលគ្រប់គ្រង និងការផ្ញើស្វ័យប្រវត្តិ។
- `src/split.rs`៖ `ReadHalf` `WriteHalf` `OwnedReadHalf` `OwnedWriteHalf` ការពាររួមក្នុង និង `ReuniteError`។
- `examples/tcp_echo.rs`៖ ឧទាហរណ៍ពេញលេញរបស់ការស្តាប់ប្រើវិញ ការភ្ជាប់បែបរៀបរន្ធារ ការឆ្លើយតបពាក់កណ្តាលបំបែក និងការអានគ្រប់គ្រង។

## ឧទាហរណ៍ប្រើ

ឧទាហរណ៍ពេញលេញដែលអាចដំណើរការខាងក្រោមត្រូវនឹង `examples/tcp_echo.rs`៖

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

## ខ្លឹមសាររចនា

កាត់ស្រូមអាចចុះកាត់បានតែមួយដង ដែនកំណត់នេះកំណត់រូបរាងផ្ទាំងប្រើ។ `bind` នៃ `TcpSock` បរិវ័ត្តិហើយផ្តល់ខ្លួនវាវិញ តម្លៃដែលបានភ្ជាប់ភ្ជាប់ម្តងទៀតបាន `InvalidInput` `listen` និង `connect` យកឃ្លាដៃតាមតម្លៃ អ្នកប្រើមិនអាចប្រើបន្ទាប់ពីបង្វែទេ។ ជំហានបីដែលត្រូវការសម្រាប់រៀបរន្ធារត្រូវបានរឹងនឹង ជម្រើសប្រើវិញ ភ្ជាប់អាសយដ្ឋានស្វ័យប្រវត្តិ តភ្ជាប់ទិសដៅទល់គូ។

នៅពេលម៉ាស្នីស្តាប់ភ្ជាប់អាសយដ្ឋានដូចគ្នា មុខងារស៊ីស្ទែមខ្លួនវាចែកការភ្ជាប់ថ្មីទៅជួររង់ចាំផ្សេងៗ ការចែករំលាយរវាងណូមិនបង្កើតការផ្ទេរទិន្នន័យម្តង។ `accept_unbound` បង្វែឃ្លាដៃដែលមិនទាន់ចុះកាត់ ជម្រើសរៀបចំដាក់ដូច្នេះអាចមើលឃើញអាសយដ្ឋានគោលដៅមុនពេលណូណាវាះយកឯកតា។ `serve_dispatch` បង្វែឃ្លាដៃផ្ទាល់ទៅឱ្យណូធ្វើការ បង្ខូតការចុះកាត់នៅណូទទួលសិនទើបផ្ទេរ។

ស្ទ្រីមពន្យារការប្រើប្រាស់ប៊ផ្ហ័រខឺណែល រហូតដល់ពេលត្រូវការពិតប្រាកដ។ ការទទួល managed ប្រើប្លុក pool ដើម្បីផ្ទុកទិន្នន័យនៃការអានម្តង ហើយនៅពេល window ត្រូវបានប្រើប្រាស់អស់ ប្លុកនឹងត្រូវប្រគល់វិញភ្លាមៗ ដោយការតភ្ជាប់ទំនេរមិនកាន់កាប់ប្លុកឡើយ; រីឯការអានធម្មតានៅតែខ្ចីប៊ផ្ហ័ររបស់អ្នកហៅ។ ការផ្ញើ zero-copy ត្រូវការចុះឈ្មោះមេម៉ូរី និងរង់ចាំឱ្យបញ្ចប់ ដូច្នេះការចំណាយលើសថេរនេះមិនសមរម្យសម្រាប់ payload តូចៗទេ។ ដោយហេតុនេះ `write_zc` ប្តូររវាង zero-copy និងការចម្លងតាម `SEND_ZC_THRESHOLD`; រីឯ `AsyncWriteRent::write` មិនចូលរួមក្នុងការប្តូរនេះទេ ហើយប្រើការផ្ញើធម្មតាជានិច្ច។

ការបំបែកកើតឡើងតែក្នុងស្នូលតែមួយប៉ុណ្ណោះ។ ផ្នែកពាក់កណ្ដាលដែលខ្ចីមិនកាន់កាប់ចំនួនយោងទេ; រីឯផ្នែកពាក់កណ្ដាលដែលមានកម្មសិទ្ធិប្រើ `Rc` ដើម្បីចែករំលែកអ្នកការពារតែមួយ ហើយនៅពេលផ្នែកពាក់កណ្ដាលចុងក្រោយត្រូវបំផ្លាញ វានឹងរំដោះជាប់ស៊ីងក្រូនស។ ទិសដៅអាន និងសរសេរ មានភាពឯករាជ្យដាច់ដោយឡែកពីគ្នា ប៉ុន្តែស្រទាប់ readiness រក្សាទុកអ្នករង់ចាំតែមួយសម្រាប់ទិសដៅនីមួយៗ ហើយភារកិច្ចពីរមិនអាចរង់ចាំលើទិសដៅដូចគ្នាក្នុងពេលតែមួយបានទេ។ អ្នកការពាររំដោះហែនដើលជាប់ស៊ីងក្រូនសតាម `sock_drop` នៅលើខ្សែស្រឡាយហៅ ដោយមិនបង្កើតភារកិច្ច មិនពឹងផ្អែកលើអ្នកប្រតិបត្តិ និងមិនបណ្តាលឱ្យមានការលេចធ្លាយធនធានឡើយ។
