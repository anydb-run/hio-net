[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio-இன் TCP அடுக்கு. [hio_net](https://docs.rs/hio_net)-இன் சாக்கெட் அடித்தளத்தின் மீது நேரியல் சாக்கெட் உருவாக்கி, லிஸனர், இணைக்கப்பட்ட ஸ்ட்ரீம்கள் மற்றும் பிரிக்கப்பட்ட அரைப்பகுதிகளை இது வழங்குகிறது; பிணைத்தல், இணைத்தல், பெறுதல் மற்றும் அனுப்புதல் ஆகியவற்றை ஒற்றைக் கோர் நிகழ்வுச் சுழற்சியில் கொண்டுவருகிறது.

இடைமுகம் உரிமையை மையமாகக் கொண்டு வடிவமைக்கப்பட்டுள்ளது: கட்டமைப்பு முறைகள் உருவாக்கியை உட்கொண்டு திருப்பித் தருகின்றன; `bind`, `listen`, `connect` ஹேண்டில்களை மதிப்பின் மூலம் கடத்துகின்றன. பிரிக்கப்பட்ட இரு அரைப்பகுதிகளும் ஒரே டெஸ்கிரிப்டரைப் பகிர்ந்துகொண்டு, இறுதி அரைப்பகுதி அழிக்கப்படும்போது இணைப்பை மூடுகின்றன. எனவே ஒரே சாக்கெட் இருமுறை பதிவுசெய்யப்படாது; அரைப்பகுதிகளுக்கு இடையே அணுவக எண்ணிக்கைகளோ பூட்டுகளோ தேவையில்லை.

மூடலுக்கு இரண்டு பாதைகள் உள்ளன: வெளிப்படையான `close().await`, இயக்கி முடிக்கும் வரை காத்திருந்து மூடல் பிழையைத் திருப்பித் தருகிறது; அழிப்பானோ `sock_drop` வழியாக முதன்மை நூலில் எந்த ஒதுக்கீடும் இன்றி ஹாண்டிலை ஒத்திசைவாக விடுவிக்கிறது, நிகழ்வு சுழற்சியைத் தடுக்காது.

## முக்கிய அம்சங்கள்

- துளையிடலுக்கான மறுபயன்பாட்டுப் பிணைப்பு: `TcpSock`, `set_reuse_addr`, `set_reuse_port` மூலம் மறுபயன்பாட்டு விருப்பங்களை அமைக்கிறது; `bind` ஹாண்டிலைத் திறந்து உள்ளூர் முகவரியுடன் பிணைக்கிறது; `connect` ஏற்கனவே பிணைக்கப்பட்ட ஹாண்டிலில் நேரடியாக இணைக்கிறது; இணைப்புக்கு முன்னும் பின்னும் உள்ளூர் போர்ட் மாறாமல் இருக்கிறது. பிணைக்கப்படாதிருக்கும்போது, `connect` வேட்பாளர் முகவரிகள் ஒவ்வொன்றுக்கும் புதிய ஹாண்டிலைத் திறக்கிறது; தோல்வியடைந்த முயற்சியின் ஹாண்டிலை முதலில் ஒத்திசைவாக விடுவித்த பின் அடுத்ததை முயற்சிக்கிறது; `connect_with` முதல் தரவுக்கனை கைகுலுக்கலுடன் சேர்த்து அனுப்புகிறது, மேலும் அனைத்துத் தோல்விப் பாதைகளிலும் இடையகத்தைத் திருப்பித் தருகிறது.
- இருமுறை இணைப்புக் கேட்பு: `TcpListener::bind_reused` முகவரி மற்றும் போர்ட் மறுபயன்பாட்டை ஒரேசமயம் இயக்குகிறது; பல கோர்கள் ஒரே முகவரியைப் பிணைக்க முடியும்; புதிய இணைப்புகளைக் கர்னல் அவற்றின் தனித்தனி வரிசைகளுக்குப் பிரித்தனுப்புகிறது. `TcpListener::bind` முகவரி மறுபயன்பாட்டை மட்டும் இயக்குகிறது; மறுதொடக்கமான சேவையகங்கள் தங்கள் அசல் போர்ட்டை நேரடியாக மீண்டும் பெற இதுபயன்படுகிறது. `accept_unbound` இன்னும் பதிவுசெய்யப்படாத ஹேண்டிலைத் திருப்பித் தருகிறது; `accept` அதை இக்கோரில் கையேற்கிறது; `serve` அதே இடத்தில் தொடர் வரிசையில் செயலாக்குகிறது; `serve_concurrent` ஒவ்வொரு இணைப்புக்கும் இக்கோரில் ஒரு பணியை உருவாக்குகிறது. `mesh` அம்சம் இயக்கப்பட்டால், `serve_dispatch` பிணைக்கப்படாத ஹேண்டிலை `SockCorePort`-இடம் ஒப்படைக்கிறது; இடமமைப்புக் கொள்கை அதைச் சுமை குறைந்த பணியாளர் கோருக்கு அனுப்புகிறது.
- சுருக்கமான ஸ்ட்ரீம்களும் நிர்வகிக்கப்படும் பெறுதலும்: `TcpStream` செயலற்றிருக்கும்போது கர்னல் இடையகத்தை வைத்திருக்காது; ஹேண்டில், பகிரப்பட்ட இயக்கி மற்றும் குள உரிமையாளர், ஒரு விருப்ப பெறுதல் சாளரம் ஆகிய அனைத்தும் 128 பைட்டுகளுக்குக் குறைவான நிலையினுள் அடங்கும். `recv_managed` இயக்கிக் குளத்திலிருந்து தொகுதிகளைக் குத்தகைக்குப் பெறுகிறது; `AsyncReadManaged::fill_buf` மற்றும் `consume` அத்தொகுதியில் நேரடியாக வாசிக்கின்றன; சாளரம் முழுமையாக வாசிக்கப்பட்டவுடன் தொகுதி திருப்பித் தரப்படுகிறது.
- தேவைக்கேற்ப பூஜ்ய-நகல் எழுதல்: `AsyncWriteRent::write` எப்போதும் வழக்கமான அனுப்பல் பாதையைப் பயன்படுத்துகிறது; `write_zc` பூஜ்ய-நகலை வெளிப்படையாகத் தேர்ந்தெடுக்கிறது. தரவுக்கன் `SEND_ZC_THRESHOLD`-ஐ (4096 பைட்டுகள்) அடையும்போது, அதை இயக்கியின் பூஜ்ய-நகல் அனுப்பலுக்கு வழங்குகிறது; சிறிய தரவுக்கன்கள் இன்னும் கர்னலுக்குள் நகலெடுக்கப்படுகின்றன, இதனால் சிறிய ஃப்ரேம்களுக்குப் பதிவு மற்றும் நிறைவு அழைப்புகளின் மேல்செலவை ஏற்படுத்துவதைத் தவிர்க்கிறது.
- அணுவகச் செயல்களற்ற இரு-அரை முழு-டுப்ளெக்ஸ்: `split`, `ReadHalf` மற்றும் `WriteHalf`-ஐக் கடனாக வழங்குகிறது; நினைவொதுக்கீடு செய்யாது, குறிப்பெண்ணிக்கையையும் அதிகரிக்காது. `into_split` ஒவ்வொன்றும் பகிரப்பட்ட பாதுகாவலனை வைத்திருக்கும் இரண்டு உரிமையுடைய அரைப்பகுதிகளை வழங்குகிறது; வாசித்தலும் எழுதுதலும் ஒரேசமயம் நடக்கலாம்; இறுதி அரைப்பகுதி அழிக்கப்படும்போது ஹேண்டில் மூடப்படுகிறது. `OwnedReadHalf::reunite` ஒரே ஸ்ட்ரீமின் இரு அரைப்பகுதிகளையும் மீண்டும் `TcpStream` ஆக இணைத்து, இன்னும் பயன்படுத்தப்படாத பெறுதல் சாளரத்தையும் அதனுடன் கொண்டுவருகிறது; வெவ்வேறு ஸ்ட்ரீம்களைச் சேர்ந்த அரைப்பகுதிகளை இணைத்தால், இரு அரைப்பகுதிகளையும் கொண்ட `ReuniteError` திருப்பித் தரப்படுகிறது.

## அம்சக் கட்டுப்பாடு

| அம்சம் | நிலை | செயல்பாடு |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| இயல்புநிலை உருவாக்கம் | அம்சங்கள் இல்லை | உள்ளூர் பிணைப்பு, இணைத்தல், கேட்பு, பிரித்தல், பெறுதல் மற்றும் அனுப்புதல்; [hio_mesh](https://docs.rs/hio_mesh)-ஐச் சார்ந்திருக்காது |
| `mesh` | இயல்புநிலையல்லாதது | `TcpListener::serve_dispatch` மற்றும் `TcpError::Mesh`-ஐச் சேர்க்கிறது; [hio_mesh](https://docs.rs/hio_mesh) சார்புநிலையைச் சேர்க்கிறது |

## தொகுதி அமைப்பு

- `src/lib.rs`: தொகுதி அறிவிப்புகள் மற்றும் கிரேட் வேரிலிருந்து மறு-ஏற்றுமதிகள்.
- `src/error.rs`: `TcpError`-இன் `Net`, `Io`, `Closed`, `ManagedPending`, `Mesh` ஆகிய தோல்வி மாறிகள் மற்றும் `std::io::Error` ஆக மாற்றும் வழிமுறை.
- `src/sock.rs`: `TcpSock` உருவாக்கி மற்றும் பிணைத்தல், இணைத்தல் செயல்முறைகள்.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` மற்றும் மூன்று வகையான இணைப்பேற்புச் சுழற்சிகள்.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, நிர்வகிக்கப்படும் பெறுதல் சாளரம் மற்றும் தகவமைப்பு அனுப்புதல்.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, உள்ளகப் பகிரப்பட்ட பாதுகாவலன் மற்றும் `ReuniteError`.
- `examples/tcp_echo.rs`: மறுபயன்பாட்டுக் கேட்பு, துளையிடல் வகைப் பிணைப்பு, பிரிக்கப்பட்ட அரைப்பகுதிகள் மூலம் எதிரொலித்தல் மற்றும் நிர்வகிக்கப்படும் வாசிப்பு ஆகியவற்றின் முழுமையான செய்முறை விளக்கம்.

## பயன்பாட்டு எடுத்துக்காட்டு

பின்வரும் முழுமையான, இயக்கக்கூடிய எடுத்துக்காட்டு `examples/tcp_echo.rs` உடன் பொருந்துகிறது:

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

## வடிவமைப்புப் பின்னணி

ஒரு டெஸ்கிரிப்டரை ஒரே முறை மட்டுமே பதிவுசெய்ய முடியும்; இந்தக் கட்டுப்பாடு இடைமுகத்தின் வடிவத்தைத் தீர்மானிக்கிறது. `TcpSock`-இன் `bind` தன்னை உட்கொண்டு திருப்பித் தருகிறது; ஏற்கனவே பிணைக்கப்பட்ட மதிப்பை மீண்டும் பிணைத்தால் `InvalidInput` கிடைக்கிறது. `listen` மற்றும் `connect` ஹேண்டிலை மதிப்பின் மூலம் எடுத்துக்கொள்கின்றன; ஒப்படைத்த பிறகு அழைப்பாளர் அதைத் தொடர்ந்து பயன்படுத்த முடியாது. துளையிடலுக்குத் தேவையான மூன்று படிகள் மறுபயன்பாட்டு விருப்பங்கள், உள்ளூர் முகவரியைப் பிணைத்தல், எதிர்முனையுடன் இணைத்தல் என நிலைப்படுத்தப்பட்டுள்ளன.

லிஸனர்கள் ஒரே முகவரியைப் பிணைக்கும்போது, புதிய இணைப்புகளை வெவ்வேறு வரிசைகளுக்குப் பிரித்தனுப்புவதைக் கர்னல் கவனித்துக்கொள்கிறது; கோர்களுக்கு இடையே சுமையைப் பகிர்வது ஒரு தரவு நகர்வைக்கூட உருவாக்காது. `accept_unbound` இன்னும் பதிவுசெய்யப்படாத ஹேண்டிலைத் திருப்பித் தருகிறது; எனவே எந்தக் கோரும் அதை ஏற்குமுன் இலக்கு முகவரியை இடமமைப்புக் கொள்கை பார்க்க முடியும். `serve_dispatch` ஹேண்டிலை நேரடியாகப் பணியாளர் கோரிடம் ஒப்படைக்கிறது; முதலில் பெறும் கோரில் பதிவுசெய்து பின்னர் இடமாற்றும் சுற்றுப்பயணத்தைத் தவிர்க்கிறது.

ஸ்ட்ரீம், கர்னல் இடையகங்களை உருவாக்குவதை உண்மையாகத் தேவைப்படும் வரை தாமதப்படுத்துகிறது. மேலாண்மை செய்யப்பட்ட பெறுதலில், ஒரு வாசிப்புக்கு நினைவகக் குளத்தின் தொகுதி பயன்படுத்தப்படுகிறது; சாளரம் முழுவதும் பயன்படுத்தப்பட்டவுடன் அது உடனடியாகத் திருப்பித் தரப்படுகிறது; செயலற்ற இணைப்புகள் எந்தத் தொகுதியையும் ஆக்கிரமிக்காது; வழக்கமான வாசிப்புகள் அழைப்பாளரின் இடையகத்தைத் தொடர்ந்து கடனாகப் பயன்படுத்துகின்றன. பூஜ்ய-நகல் அனுப்பலுக்கு நினைவகத்தைப் பதிவுசெய்து, நிறைவுக்குக் காத்திருக்க வேண்டும்; இதன் நிலையான மேல்செலவு சிறிய தரவுக்கன்களில் பயனளிக்காது. எனவே, `write_zc`, `SEND_ZC_THRESHOLD` அடிப்படையில் பூஜ்ய-நகலுக்கும் நகலெடுப்புக்கும் இடையில் மாறுகிறது; `AsyncWriteRent::write` இந்த மாற்றத்தில் பங்கேற்காது, எப்போதும் வழக்கமான அனுப்பலையே பயன்படுத்துகிறது.

பிரித்தல் ஒரே செயலி மையத்துக்குள் மட்டுமே நடைபெறும். கடனாகப் பெறப்பட்ட அரைப்பகுதிகள் குறிப்பெண்ணிக்கையை வைத்திருக்காது; உரிமை அரைப்பகுதிகள் `Rc` மூலம் ஒரே காவலனைப் பகிர்ந்துகொள்கின்றன; கடைசி அரைப்பகுதி அழிக்கப்படும்போது அது ஒத்திசைவாக விடுவிக்கப்படுகிறது. வாசிப்பு மற்றும் எழுதல் திசைகள் ஒன்றுக்கொன்று சுயாதீனமானவை; ஆனால் தயார்நிலை அடுக்கு ஒவ்வொரு திசைக்கும் ஒரே ஒரு காத்திருப்பவரை மட்டுமே வைத்திருக்கும்; இரண்டு பணிகள் ஒரே திசையில் ஒரே நேரத்தில் காத்திருக்க முடியாது. காவலன் `sock_drop` வழியாக அழைக்கும் நூலிலேயே ஹாண்டிலை ஒத்திசைவாக விடுவிக்கிறது; பணியை ஒதுக்காது, செயல்படுத்தியைச் சார்ந்திருக்காது, கசிவும் ஏற்படுத்தாது.
