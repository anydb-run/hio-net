[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

የhio የTCP ገጽ። በ [hio_net](https://docs.rs/hio_net) የሶኬት መሠረት ላይ መስመራዊ ሶኬት ገንቢ፣ ማዳሪያ፣ የተገናኘ ፍሰት እና የተካፈሉ ጫላትን ያቀርባል፤ ማገናዘብ፣ መገናኘት፣ መቀበል እና ማድረስን ወደ ግንዛ-ኮር የወረፋ ዙር ያጠርጥራል።

መስገሩ በቅንጦት ላይ ተመሰሪ ነው፦ የአማራጭ ዘዴዎች ገንቢውን ይቀበላሉ እና ይመልሳሉ፣ `bind`፣ `listen`፣ `connect` ህኒሎችን በቅድመ-ዋጋ ያስተላልፋሉ፣ የተካፈሉት ሁለት ጫላት አንድ መግለጫ ይካፈላሉ እና የመጨረሻው ጫላ ሲጠፋ መገናኘቱ ይቁራል። አንድ ሶኬት ስለዚህ ሁለት ጊዜ አይመዝገብም፣ በጫላዎች መካከልም የአቶሚክ ሒሳብ ወይም መግዙ አያስፈልግም።

ግዚፍ ሁለት መንገዶች አሉት፡፡ ግልጽ `close().await` ድራይቨሩ ያበቃ እንጂ ይጠብቃል እና የግዚፍ ስህተት ይመልሳል፤ አሽከርቫት ደግሞ በ `sock_drop` በዋናው ገጽ ዜሮ-ማከሰብ በቀጥታ ወገን ይለቃል፣ የክሪፍ ስርዓተን አያያዝም።

## ዋና ዋና ባሕሮች

- የጎድፈ ዳግመ-ጣቀሻ ጥገና፡ `TcpSock` በ `set_reuse_addr` እና `set_reuse_port` ዳግመ-ጣቀሻ አማራጮችን ያዋቀራል፣ `bind` አገልጋይ ጣቀሻ ይከፍታል እና ይጣቀሻል፣ `connect` በከዚህ በፊት ታጣቀሻው ወገን ላይ በቀጥታ ይገናኛል፣ አገልጋይ ፖርት በግንኙነት ከፊት እና ከዚያም አይለወጥም። ከሳይጣቀሻ ሲሆን፣ `connect` የተጠቀሱ አማራጭ ጣቀሾችን በቢዝ አዳዲስ ወገኖችን ይከፍታል፣ ያልተሳካው መጀመሪያ በቀጥታ ይለቃል ከዚያ ቀጣዩን ይሞክራል፤ `connect_with` የመጀመሪያውን ቁሳጭ ከእጅ-ተቀያሪ ጋር ያወጣል፣ እና በሁሉም ዓጸረፍ መንገዶች ላይ የመሠረት ጎባ ይመልሳል።
- የሁለት-ሞድ ማዳን፡ `TcpListener::bind_reused` አድራሻ እና ፖርት ደጋፎን በአንድ ጊዜ ያብራል፣ ብዙ ኮሮች አንድ አድራሻ ሊያያዙ ይችላሉ፣ ፒንታል አዳዲስ መገናኘቶችን ወደ ራሱ ቅጥሎች ያካፍላል፤ `TcpListener::bind` አድራሻ ደጋፎን ብቻ ያብራል፣ ደጋፋ ማሳሪያ የመጀመሪያውን ፖርት በቀጥታ ለመውሰድ ይረዳል። `accept_unbound` አልተመዘገበ ህኒል ይመልሳል፣ `accept` በዚህ ኮር ይቀበላል፣ `serve` በአካባቢው ተከታቅሽ ይቀዳድማል፣ `serve_concurrent` ለእያንዳንዱ መገናኘት የዚህ ኮር ወረፋ ይሥጣል። `mesh` ባሕር ሲታገዝ፣ `serve_dispatch` አልተያያዙ ህኒሎችን `SockCorePort` ይሰጣል፣ የሰደድ ፖለቲካ ወደ ትንሹን ጭነት ያላቸውን የሥራ ኮር ይላካል።
- የተጠበቀ ፍሰት እና የተቆጣጠመ መቀበል፡ `TcpStream` በአልፎ ሲሆን የፒንታል ቡፋር አይይዝም፣ ህኒል፣ የተጋራ አመራሪ እና የጋሪ ባለቤት እና ከፍተኛ የመቀበያ መስቀል ከ128 ባይታ ያነሰ ሁኔታ ውስጥ ይገባሉ። `recv_managed` ከአመራሪ ጋሪ ገጽ ይታወሃል፣ `AsyncReadManaged::fill_buf` እና `consume` በቀጥታ በዚያ ገጽ ላይ ያንባቡ፣ መስቀሉ ሲያልቅ ወዲያው ይመልሳል።
- በፍላጎት ዜሮ-ጭማሪ ጻጻ፡ `AsyncWriteRent::write` ሁልጊዜ ጥቅል-ግብይት መላኪያ መንገድ ይመራል፤ `write_zc` በግልጽ ዜሮ-ጭማሪ ይምረጣል፣ ቁሳጭ `SEND_ZC_THRESHOLD` (4096 ባይት) ሲረዳ ድራይቨሩ ዜሮ-ጭማሪ መላኪያ ላይ ይተዋል፣ ትንሽ ቁሳጆች ደግሞ ወደ ኪነል ይገላባጣሉ፣ ለንዑሉ ፍሬ ለመለዋዋጭ እና ለማጠናቀቂያ ተመላሽ የሚፈጠረ ጭግፈታ ለማስወገድ።
- ዜሮ-አቶሚክ ሁለት-ጫላ ሙሉ-ገጽ፡ `split` `ReadHalf` እና `WriteHalf`ን በምስጎታ ይሰጣል፣ ገጽ ሳይገናዝብም የመጠቀሚያ ሒሳብ አይጨምርም። `into_split` ሁለት የቅንጦት ጫላትን ይሰጣል፣ እያንዳንዱ የተጋራ ጠባቂ ይይዛል፣ ማንበብ እና መጻጠፍ በአንድ ጊዜ ሊጠና ይችላሉ፣ ህኒሉ የመጨረሻው ጫላ ሲጠፋ ይቁራል። `OwnedReadHalf::reunite` አንድ ፍሰት ሁለት ጫላትን ወደ `TcpStream` ይመልሳል፣ እና ላልተጠቀመ የመቀበያ መስቀል ይወስዳል፤ ብዙ-ፍሰት ግንኙነት ሲፈጸም ሁለት ጫላትን ያሳይባል `ReuniteError` ይመልሳል።

## የባሕር ጌት

| ባሕር      | ሁኔታ  | ተጠቃሂ ፋይዳ                                                                                        |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| ቅድመ-ግንዛ | ያለ ባሕር | የቦታ ማያያዝ፣ መገናኘት፣ ማዳን፣ ማካፈል እና ማቀበል/ማድረስ፣ በ [hio_mesh](https://docs.rs/hio_mesh) ላይ አይመሰረትም                           |
| `mesh`   | ካልሆነ ቅድመ-ግንዛ | `TcpListener::serve_dispatch` እና `TcpError::Mesh` ይጨምራል፣ [hio_mesh](https://docs.rs/hio_mesh) ግሌ ያስገባል |

## ሞጁል መዋቅር

- `src/lib.rs`፡ ሞጁል ማድላል እና crate ሥር ዳግም ማስተላለፊያ።
- `src/error.rs`፡ `TcpError` የከላ ግንኙነቶች `Net`፣ `Io`፣ `Closed`፣ `ManagedPending` እና `Mesh`፣ እና ወደ `std::io::Error` ለውጥ።
- `src/sock.rs`፡ `TcpSock` ገንቢ እና ማያያዝ፣ መገናኘት ሂደት።
- `src/listener.rs`፡ `TcpListener`፣ `DEFAULT_BACKLOG` እና ሦስት ዓይነት የመቀበያ ዙረዎች።
- `src/stream.rs`፡ `TcpStream`፣ `SEND_ZC_THRESHOLD`፣ የተቆጣጠመ የመቀበያ መስቀል እና የተስተጓጎ ማድረስ።
- `src/split.rs`፡ `ReadHalf`፣ `WriteHalf`፣ `OwnedReadHalf`፣ `OwnedWriteHalf`፣ ውስጣዊ የተጋራ ጠባቂ እና `ReuniteError`።
- `examples/tcp_echo.rs`፡ ደጋፎ ማዳን፣ የመፍጠፍ ማያያዝ፣ የተካፈለ ጫላ ተጣራ እና የተቆጣጠመ ማንበብ ሙሉ ማሳያ።

## የጥቅም ምሳሌ

የሚከተለው ሙሉ የሚሥራ ምሳሌ ከ `examples/tcp_echo.rs` ይገጥማል፦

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

## የግንባታ መነሻ

መግለጫ አንድ ጊዜ ብቻ መመዝገብ ይችላል፣ ይህ ገደብ መስገሩን ቅርፊዝ ይወስናል። `TcpSock` ን `bind` በመጠቀም ይመልሳል፣ ተያይዞ ያለ ዋጋ እንደገና ሲያያዝ `InvalidInput` ይመለሳል፤ `listen` እና `connect` ህኒሎችን በቅድመ-ዋጋ ይወስዳሉ፣ ጠቋሚው ከግባት በኋላ መጠቀም አይችልም። ማፍጠፍ የሚጠበቁት ሦስት ደረጃዎች ወደ ደጋፎ አማራጮች፣ የቦታ አድራሻ ማያያዝ፣ ሌላ ጎን መገናኘት ተጠቁሰዋል።

ማዳሪያዎች አንድ አድራሻ ሲያያዙ፣ ፒንታል አዳዲስ መገናኘቶችን ወደ የተለያዩ ቅጥሎች ማካፈል ይጠበቅባል፣ ከኮር-ገባ ግሌ ማካፈል የማህደረ ማጓጓዣ አይፈጥርም። `accept_unbound` አልተመዘገበ ህኒል ይመልሳል፣ የሰደድ ፖለቲካ ስለዚህ ከማንኛውም ኮር መቀበል ያለፈ ጊዜ የግብ አድራሻን ማየት ይችላል፤ `serve_dispatch` ህኒሉን በቀጥታ ወደ የሥራ ኮር ይሰጣል፣ በመቀበያ ኮር መመዝገብ ከፊት ከዚያ ማጓጓዣን ያስወግዳል።

ሸግ ህሊኩድ ታሪክን እስከ እውነተኛ ፍላጎት ድረስ ያመላል። ጣቀሾ የመቀባበት የጠርያ ቁሳጭ አንድ ማንበብን ይወስዳል፣ መስኮቱ ከጠቀመ በኋላ ለንታይ ይመልሳል፣ ነፃ የግንኙነት ቁሳጭ አይይዝም፤ ጥቅል ማንበብ የሚተካ ኃላፊ ህሊኩድ ታሪክን ይጠቀማል። ዜሮ-ጭማሪ መላኪያ የመለዋዋጭ ህሊኩድ እና ማጠናቀቂያ ማጠበቅ ይፈልጋል፣ ቋሚ ጭግፈታ በትንሹ ቁሳጭ ላይ አይጠቅምም፣ ስለዚህ `write_zc` በ `SEND_ZC_THRESHOLD` መሠረት በዜሮ-ጭማሪ እና በመገላባጥ ይቀያይራል፤ `AsyncWriteRent::write` በዚህ ምላሽ አይሳተፍም፣ ሁልጊዜ ጥቅል መላኪያ ይጠቀማል።

መክፈል በቀንድ ገደብ ውስጥ ብቻ ይከሰታል። የተለቀቀው ገጽ ማጣቀሻ ቁጥር አይይዝም፤ የባህሪ ገጽ `Rc` በመጠቀም አንድን መጠብቅ ይጋራል፣ የመጨረሻው ገጽ ከአሽከርቫት ሲሆን በቀጥታ ይለቃል። ማንበብና ጻጻ አቅጣጫዎች እያንዳንዳቸው ነጻ ይሆናሉ፣ ነገር ግን የቀረበነት ደረጃ እያንዳንዱን አቅጣጫ አንድ ቀጥታ-ሂዳሽ ብቻ ይጠብቃል፣ ሁለት ተግባራት በአንድ አቅጣጫ ሁለቱም በአንድ ጊዜ ማጠብ ይችላሉ። መጠብቅ በ `sock_drop` በሚተካ ገጽ በቀጥታ ወገን ይለቃል፣ ተግባር አይመደብም፣ ላይሪ ኢክሴኩተር ላይ አይተኩርም፣ እንዲሁም አይፈሰስም።
