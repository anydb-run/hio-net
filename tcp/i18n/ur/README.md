[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio کی ٹی سی پی لیض۔ یہ [hio_net](https://docs.rs/hio_net) کے سوکیٹ فاونڈیشن کے اوپر لکیری سوکیٹ بلڈر، لسنر، کنکٹڈ سٹریمز اور اسپلٹ ہالفز فراہم کرتا ہے، اور بائنڈنگ، کنیکٹنگ، ریسپا اور سینڈنگ کو سنگل کور ایونٹ لوپ میں سمیٹ لیتا ہے۔

انٹرفیس ملکیت کے اصول پر ڈیزائن کیا گیا ہے: کنفیگریشن میتھڈز بلڈر کو کنسوم کر کے دوبارہ واپس کرتے ہیں، `bind`، `listen`، `connect` ہینڈل کو بال قدرے منتقل کرتے ہیں، اسپلٹ ہونے والے دونوں ہالفز ایک ہی ڈیسکریپٹر شیئر کرتے ہیں اور آخری ہالف کی ڈیپسشن پر کنکشن بند ہو جاتا ہے۔ اسی لیے ایک سوکیٹ دو بار رجسٹر نہیں ہوتا، اور ہالفز کے درمیان ایٹامک کاؤنٹر یا لاک کی ضرورت بھی نہیں پڑتی۔

بند کرنے کے دو راستے ہیں: صریح `close().await` ڈرائیور کی تکمیل کا انتظار کرتا ہے اور بند ہونے کی خرابی واپس کرتا ہے، جبکہ destructor میں `sock_drop` کے ذریعے مرکزی تھریڈ پر بغیر کسی الوکیشن کے ہم آہنگ طریقے سے ہینڈل آزاد ہوتا ہے، ایونٹ لوپ کو نہیں روکتا۔

## بنیادی خصوصیات

- ہول پنچنگ اسلوب کی ری یوز بائنڈنگ: `TcpSock` `set_reuse_addr` اور `set_reuse_port` سے ری یوز آپشنز سیٹ کرتا ہے، `bind` مقامی ایڈریس کھول کر بائنڈ کرتا ہے، `connect` پہلے سے بائنڈ شدہ ہینڈل پر براہِ راست کنیکٹ کرتا ہے، مقامی پورٹ کنیکٹ سے پہلے اور بعد دونوں میں برقرار رہتا ہے۔ جب بائنڈ نہ ہو، تو `connect` ہر امیدوار ایڈریس کے لیے ایک نیا ہینڈل کھولتا ہے، ناکام ہونے پر پہلے ہم آہنگ طور پر آزاد کر کے اگلا کوشش کرتا ہے؛ `connect_with` پہلا لوڈ ہینڈشییک کے ساتھ لے کر نکالتا ہے اور ہر ناکام راستے پر بفر واپس کرتا ہے۔
- ڈوئل موڈ لسننگ: `TcpListener::bind_reused` ایڈریس اور پورٹ دونوں کی ری یوز فعال کرتا ہے، متعدد کورز ایک ہی ایڈریس پر بائنڈ کر سکتے ہیں، کورنیل نئے کنکشنز کو اپنے اپنے کوئلوں میں تقسیم کرتا ہے؛ `TcpListener::bind` صرف ایڈریس ری یوز فعال کرتا ہے، ری اسٹارٹڈ سرور کے لیے اصل پورٹ واپس لینے کے۔ `accept_unbound` ابھی رجسٹر نہ ہونے والا ہینڈل واپس کرتا ہے، `accept` اس کور پر تحمّل کرتا ہے، `serve` جگہ پر سیریل پروسیسنگ کرتا ہے، `serve_concurrent` ہر کنکشن کے لیے اس کور پر ایک ٹاسک اسپان کرتا ہے۔ `mesh` فیچر آن ہونے پر، `serve_dispatch` غیر بائنڈ ہینڈل `SockCorePort` کو ہاتھ میں دیتا ہے، اور پلاسمنٹ پالیسی اسے سب سے کم لوڈڈ ورکر کور پر بھیج دیتا ہے۔
- کمپیکٹ سٹریم اور منیجڈ ریسپا: `TcpStream` آئیڈل ہونے پر کورنل بفرز نہیں رکھتا، ہینڈل، شیئرڈ ڈرائیور اور پول اوئر، اور ایک آپشنل ریسپا ونڈو 128 بائٹ سے کم اسٹیٹ میں سما جاتی ہے۔ `recv_managed` ڈرائیو پول سے بلاک کرائے پر لیتا ہے، `AsyncReadManaged::fill_buf` اور `consume` اسی بلاک پر براہِ راست پڑھتے ہیں، ونڈو خالی ہوتے ہی واپس کی جاتی ہے۔
- ضرورت پر زیرو-کاپی لکھائی: `AsyncWriteRent::write` ہمیشہ معمولی بھیجی راستے سے چلتا ہے؛ `write_zc` صریح طور پر زیرو-کاپی منتخب کرتا ہے، جب لوڈ `SEND_ZC_THRESHOLD` (4096 بائٹس) تک پہنچتا ہے تو ڈرائیور کی زیرو-کاپی بھیجی کے حوالے کرتا ہے، چھوٹے لوڈ ابھی بھی کورنل میں کاپی ہوتے ہیں، تاکہ چھوٹے فریمز کے لیے رجسٹریشن اور تکمیلی کال بیک کا خرچہ نہ ادا پڑے۔
- زیرو ایٹامک ڈوئل ہالف فل ڈوپلیکس: `split` `ReadHalf` اور `WriteHalf` قرض دیتا ہے، کوئی ایلوکیشن نہیں ہوتی اور ریفرنس کاؤنٹ بھی نہیں بڑھتا؛ `into_split` دو ملکیت والے ہالفز دیتا ہے جن میں سے ہر ایک شیئرڈ گارڈ رکھتا ہے، ریڈ اور رائٹ ایک ساتھ چل سکتے ہیں، ہینڈل آخری ہالف کی ڈیپسشن پر بند ہوتا ہے۔ `OwnedReadHalf::reunite` ایک ہی سٹریم کے دونوں ہالفز کو `TcpStream` میں واپس جوڑ دیتا ہے، اور ابھی کونسم نہ ہونے والی ریسپا ونڈو اپنے ساتھ لے جاتا ہے؛ کراس سٹریم پیئرنگ دونوں ہالفز سمیت `ReuniteError` واپس کرتی ہے۔

## فیچر گٹس

| فیچر     | حیثیت   | کردار                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| ڈیفالٹ بلڈ | کوئی فیچر نہیں | مقامی بائنڈنگ، کنیکٹنگ، لسننگ، اسپلٹنگ اور ریسپا/سینڈنگ، [hio_mesh](https://docs.rs/hio_mesh) پر انحصار نہیں                          |
| `mesh`   | غیر ڈیفالٹ | `TcpListener::serve_dispatch` اور `TcpError::Mesh` شامل، [hio_mesh](https://docs.rs/hio_mesh) انحصار متعارف |

## ماڈیول ڈھانچہ

- `src/lib.rs`: ماڈیول ڈیکلیاریشنز اور کریٹ روٹ ری ایکسپورٹ۔
- `src/error.rs`: `TcpError` کے ناکامی کے برانچز `Net`، `Io`، `Closed`، `ManagedPending` اور `Mesh`، اور `std::io::Error` تک کنورژن۔
- `src/sock.rs`: `TcpSock` بلڈر اور بائنڈنگ، کنیکٹنگ فلوز۔
- `src/listener.rs`: `TcpListener`، `DEFAULT_BACKLOG` اور تین طرح کے ایکسیپٹ لوپ۔
- `src/stream.rs`: `TcpStream`، `SEND_ZC_THRESHOLD`، منیجڈ ریسپا ونڈو اور ایڈاپٹو سینڈنگ۔
- `src/split.rs`: `ReadHalf`، `WriteHalf`، `OwnedReadHalf`، `OwnedWriteHalf`، اندرونی شیئرڈ گارڈ اور `ReuniteError`۔
- `examples/tcp_echo.rs`: ری یوزڈ لسننگ، پنچڈ-ہول بائنڈنگ، اسپلٹ ہالف ایکو اور منیجڈ ریڈنگ کی مکمل ڈیمو۔

## استعمال کا مثال

درج ذیل مکمل قابلِِ چلاندگی والا مثال `examples/tcp_echo.rs` کے مطابق ہے:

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

## ڈیزائن کا پس منظر

ڈیسکریپٹر صرف ایک بار رجسٹر ہو سکتا ہے، یہ پابندی انٹرفیس کی شکل طے کرتی ہے۔ `TcpSock` کا `bind` خود کو کنسوم کر کے دوبارہ واپس کرتا ہے، پہلے سے بائنڈ شدہ قدر کا دوبارہ بائنڈ `InvalidInput` دیتا ہے؛ `listen` اور `connect` ہینڈل کو بال قدرے لیتے ہیں، کالر کو منتقلی کے بعد اسے استعمال کرنے کا راستہ نہیں رہتا۔ پنچڈ کے لیے تین ضروری مرحلے ری یوز آپشنز، مقامی ایڈریس کی بائنڈنگ، اور کمانڈ ایڈریس سے کنیکٹ کی شکل میں قفل کر دیے گئے ہیں۔

جب لسنرز ایک ہی ایڈریس پر بائنڈ کرتے ہیں تو کورنیل نئے کنکشنز کو مختلف کوئلوں میں تقسیم کرنے کا ذمہ دار ہوتا ہے، کراس کور لوڈ شیئرنگ سے کوئی بھی ڈیٹا ٹرانسفر پیدا نہیں ہوتا۔ `accept_unbound` ابھی رجسٹر نہ ہونے والا ہینڈل واپس کرتا ہے، پلاسمنٹ پالیسی اس طرح سے کسی بھی کور کے تحمّل سے پہلے ہی مقصد ایڈریس دیکھ سکتا ہے؛ `serve_dispatch` ہینڈل براہِ کورنل ورکر کور پر دیتا ہے، رجسٹر کر کے منتقل کرنے کی رفت و آفت سے بچا جاتا ہے۔

اسٹریم کورنل بفر کو واقعی ضرورت آنے تک مؤخر کرتی ہے۔ مانیجڈ وصولی پول بلاکس کے ذریعے ایک پڑھائی رکھتی ہے، ونڈو ختم ہوتے ہی فوراً واپس کر دیا جاتا ہے، غیر فعال کنکشن بلاک نہیں لیتا؛ معمولی پڑھائی ابھی بھی کال کرنے والے کا بفر قرض لیتی ہے۔ زیرو-کاپی بھیجی کو میموری رجسٹریشن اور تکمیل کا انتظار ضروری ہے، مقررہ خرچہ چھوٹے لوڈز پر جائز نہیں، اسی لیے `write_zc` `SEND_ZC_THRESHOLD` پر زیرو-کاپی اور کاپی کے درمیان سوئچ کرتا ہے؛ `AsyncWriteRent::write` اس سوئچ میں شامل نہیں، ہمیشہ معمولی بھیجی راستے سے چلتا ہے۔

سپلیٹنگ صرف ایک کور کے اندر ہوتی ہے۔ قرضی آدھا ریفرنس کاؤنٹ نہیں رکھتا؛ ملکیت والا آدھا `Rc` سے ایک گارڈ شیئر کرتا ہے، آخری آدھے کے destructor پر ہم آہنگ طور پر آزاد ہوتا ہے۔ پڑھنے اور لکھنے کی سمتیں الگ الگ ہیں، لیکن ریڈی لےپ ہر سمت میں صرف ایک منتظر رکھتی ہے، دو ٹاسک ایک ہی سمت کا منتظر نہیں ہو سکتے۔ گارڈ `sock_drop` کے ذریعے کال کرنے والے تھریڈ پر ہم آہنگ طریقے سے ہینڈل آزاد کرتا ہے، کوئی ٹاسک نہیں بناتا، ایکسیوٹر پر انحصار نہیں کرتا، اور نہ ہی لیک ہوتا ہے۔
