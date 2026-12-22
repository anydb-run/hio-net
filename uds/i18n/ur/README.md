[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio کی Unix ڈومین سوکیٹ تہہ۔ یہ [hio_trait](https://docs.rs/hio_trait) کے `UdsDriver` پیتھ انٹرفیس کے اوپر کنیکٹڈ اسٹریمز، لسنرز اور ریڈ/رائیٹ نیم حصے فراہم کرتا ہے، تاکہ مقامی IPC، SSH ایجنٹ وغیرہ جیسے ایک ہی مشین کے اندر کی مکالمے کو سنگل کور ایونٹ لوپ میں ضم کیا جا سکے۔

انٹرفیس صرف `Path` کو مانتا ہے، ڈیسکرپٹر ٹائپس، ایڈریس اسٹرکچرز یا پلیٹ فارم کانسٹنٹس کو ظاہر نہیں کرتا؛ زیرِ زمین صلاحیتیں سب ڈرائیور پر سپرد ہیں، کیوریٹ میں کوئی پلیٹ فارم مشروط کمپلی کیشن نہیں ہے، اور نہ TCP، UDP، DNS، فائلیں یا سنکرونس پیکج پر انحصار ہے۔

ہینڈلز کو ملکیت کے مطابق مانیج کیا جاتا ہے: `connect`، `accept` اور `accept_unbound` پہلے سے رجسٹرڈ یا ابھی رجسٹرڈ نہ ہوئے ہینڈلز دیتے ہیں؛ `close().await` ڊرائیور کے بند ہونے کا انتظار کرتا ہے اور خطا واپس کرتا ہے؛ ڈیسٹرکٹر `sock_drop` کے ذریعے کالنگ تھریڈ پر زیرو-الوکیشن سینکرونیس ریلیز کرتا ہے۔ دو ٹکڑوں کو ایک ہی گارڈ شیئر ہوتا ہے، آخری ٹکڑا ٹوٹنے پر ہی کنکشن بند ہوتا ہے، لہٰذا ایٹومک کاؤنٹ یا لاک کی ضرورت نہیں۔

## بنیادی خصوصیات

- پیتھ بائنڈنگ اور پرانی پیتھ: `UnixListener::bind` اور `bind_with_backlog` صرف پیتھ کو `UdsDriver::uds_bind` پر سپرد کرتے ہیں۔ پرانی انٹری کی بازیابی ممکن ہے یا نہیں یہ ڈرائیور طے کرتا ہے، یہ پیک کبھی اندھا ہوئے فائلیں نہیں مٹاتا، اس لیے فعال لسننگ سوکیٹ یا غیر متعلقہ فائل پر نہیں چڑھتا۔
- دو قسم کی ایکسپٹ لوپس: `accept_unbound` رجسٹر نہ ہونے والا ہینڈل واپس کرتا ہے، کالر موجودہ کور پر اسے سنبھال سکتا ہے یا پہلے پلسمینٹ اسٹریٹیجی کو دے سکتا ہے؛ `accept` موجودہ کور پر سنبھالتا ہے؛ `serve` کنکشنز کو مقامی ترتیب سے پروسیس کرتا ہے؛ `serve_concurrent` ہر کنکشن کے لیے ایک کور ٹاسک پیدا کرتا ہے، سست پروسیسرز ایکسپٹ لوپ کو نہیں روکتے۔
- بریو اور مالکانیت اسپلیٹ: `split` `ReadHalf` اور `WriteHalf` کو بریو دیتا ہے، الیوکیشن نہیں کرتا، ریفرنس کاؤنٹ نہیں بڑھاتا؛ `into_split` دو الگ مالکانیت والے نیم حصے دیتا ہے جن میں سے ہر ایک شیئرڈ گارڈ رکھتا ہے، ریڈ اور رائیٹ دو الگ ٹاسکس میں ہم وقت ہو سکتے ہیں، ہینڈل آخری نیم حصہ ختم ہونے پر بند ہوتا ہے۔ `OwnedReadHalf::reunite` ایک ہی اسٹریم کے دو نیم حصوں کو `UnixStream` میں واپس ملا دیتا ہے، غیر متعلقہ اسٹریمز کے لیے دونوں نیم حصوں والا `ReuniteError` واپس آتا ہے۔
- اختیاری ہینڈل پاسنگ: جب ڈرائیور `UdsHandlePassDriver` کو امپلیمنٹ کرتا ہے، `send_with_handle` اور `recv_with_handle` ایک میسج میں اٹامک طور پر نیٹو ڈیسکرپٹرز بھیجتا اور لبھتا ہے، جس کا مقصد اوپن فائل یا سوکیٹ کو ہی مشین والے پروسز کو دینا ہے۔

## ماڈول ساخت

- `src/lib.rs`: ماڈول اعلان اور کیوریٹ روٹ ری ایکسپورٹ۔
- `src/error.rs`: `UdsError` کے ناکامی شعبے `Net`، `Io`، `Closed`، اور `std::io::Error` میں تبدیلی۔
- `src/stream.rs` میں: `UnixStream`، کنکشن اور ٹیک اوور، بند کرنا، ہینڈل پاس کرنا، اور ڈیسٹرکشن کے وقت سینکرونیس ہینڈل ریلیز۔
- `src/listener.rs`: `UnixListener`، `DEFAULT_BACKLOG` اور دو قسم کی ایکسپٹ لوپس۔
- `src/split.rs`: `ReadHalf`، `WriteHalf`، `OwnedReadHalf`، `OwnedWriteHalf`، اندرونی شیئرڈ گارڈ اور `ReuniteError`۔
- `examples/uds_agent.rs`: لمبائی پیش لگام فریمز والا فرضی SSH ایجنٹ درخواست/جواب ڈیمو۔

## استعمال کا نمونہ

مندرجہ مکمل چلانے والا نمونہ `examples/uds_agent.rs` کے مطابق ہے، متعیناتی میموری بیک اینڈ پر چلتا ہے، تمام پلیٹ فارمز پر ایک جیسا رویہ ظاہر کرتا ہے:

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

## ڈیزائن پس منظر

مقامی اسٹریمز کے پاس نیٹ ورک ایڈریس نہیں ہوتی، صرف ایک پیتھ ہوتی ہے۔ ایڈریس کو `Path` میں یکساں بنانے کے بعد، کالرز کو ڈیسکرپٹر ٹائپ، `sockaddr_un` کی انکوڈنگ یا پلیٹ فارم کانسٹنٹس کی بات نہیں جانی؛ بائنڈ، لسن، ایکسپٹ اور کنیکٹ سب `UdsDriver` پر آتے ہیں، کیوریٹ میں اس لیے کوئی پلیٹ فارم مشروط کمپلی کیشن نہیں۔

پرانی پیتھ کے معنی ڈرائیور پر چھوڑنے کی وجہ یہ ہے کہ صرف ڈرائیور کو معلوم ہے کہ اس پلیٹ فارم پر بائنڈ کیوں ناکام ہوتی ہے۔ macOS اور Linux پہلے ایک تجرباتی کنکشن سے "کوئی سننے والا نہیں" اور "فائل ابھی استعمال میں ہے" میں فرق کر سکتے ہیں، Windows کا `AF_UNIX` اصول مختلف ہے؛ اگر `hio_uds` خود `remove_file` کرے تو فعال لسننگ پیتھ یا غیر متعلقہ فائل مٹ سکتی ہے۔

بند کرنا لینیئر ہے۔ ظاہری `close().await` ڊرائیور کے مکمل ہونے کا انتظار کرتا ہے اور خطا واپس کرتا ہے؛ ڈیسٹرکٹر `sock_drop` کے ذریعے کالنگ تھریڈ پر زیرو-الوکیشن سینکرونیس ہینڈل ریلیز کرتا ہے، ایگزیکوٹر پر انحصار نہیں کرتا، اور دونوں راستوں سے ڈیسکریپٹر لیک نہیں ہوتا۔ ٹوٹنا صرف ایک کوورے اندر ہوتا ہے: بقوں والے حصے صرف دو شیئرڈ ریفرنسز ہیں؛ ملکیت والے حصے `Rc` سے ایک گارڈ شیئر کرتے ہیں، آخری حصہ ٹوٹنے پر سینکرونیس ریلیز ہوتا ہے۔ ریڈ اور لکھنے کی سمت الگ الگ ہیں، لیکن ریڈی لیول میں ہر سمت صرف ایک انتظار کنندہ رکھتا ہے، دو ٹاسک ایک ہی سمت پر ایک ساتھ انتظار نہیں کر سکتے۔
