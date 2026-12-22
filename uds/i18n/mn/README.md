[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio-ийн Unix домен сокетын давхарга. Энэ нь [hio_trait](https://docs.rs/hio_trait) -ийн `UdsDriver` замын интерфэсийн дээр холбогдсон урсгал, ярьсан болон уншлал/бичлэгийн хагсуудыг дэвшүүлнэ; локал IPC, SSH Agent зэрэг нэгэн машин доторх хэлэлцээг нэг цөмийн үйл явдлын циклд нэгтгэнэ.

Интерфэс нь зөвхөн `Path`-ыг хүлээдэг; тодорхойлогчийн төрөл, хаягийн бүтэц, платформын тогтмолуудыг гадна харуулдаггүй; доод давхаргын бүх чадварыг драйварт үйлчлүүлдэг, crate-д платформ нөхцөл бүрдэл нэг мөр ч байхгүй, мөн TCP, UDP, DNS, файл, синхрон пакет-д хамааралгүй.

Хэндлүүдийг эрхийн дагуу удирдана: `connect`, `accept` болон `accept_unbound` нь бүртгэлтэй эсвэл бүртгэгээгүй хэндл гаргаж өгдөг, `close().await` нь драйв хаалтыг дуусгах хүлээж алдаа буцаадаг, деструктор нь `sock_drop`-ийн туслалцаар дуудлага хулгасан дээр аллокацгүй синхрон чөлөөлөхөөр хэрэгжүүлдэг. Хуваасан хоёр хагас нь нэг хамгаалагчийг хуваалцдаг, сүүлийн хагас деструктор болж үйлдэхэд л холбоо хаагддаг тул атомын тоолуур эсвэл зөөвчлэх шаардлагагүй.

## Үндсэн онцлог

- Зам холбох болон хуучирсан зам: `UnixListener::bind` ба `bind_with_backlog` зөвхөн замыг `UdsDriver::uds_bind`-д оруулна. Хуучирсан тэмдэглэлийг буцаан хэрэглэж болох эсэхийг драйвар шийднэ; энэ пакет ямар ч файлыг гадна хасахгүй тул ярьсан сокет эсвэл холбоогүй файл-ыг дарахгүй.
- Хоёр төрлийн хүлээх мөр: `accept_unbound` бүртгэлгүй хандалгыг буцаана; дуудлагч өөрийн цөмд авч болохыг эсвэл эхний ээлжинд байршуулалтын бодлоготой өгч болно; `accept` өөрийн цөмд авна; `serve` газар дээр дарааллаар холболтыг боловсруулна; `serve_concurrent` бүр холболтод нэг цөмийн даац үүсгэнэ, удаан боловсруулагч хүлээх мөр хоцруулахгүй.
- Базарлал болон эзэмшлийн хуваалт: `split` `ReadHalf` ба `WriteHalf`-ыг базарлаад өгнө, тохируулдаггүй, санхүүгийн тоолуур нэмэхгүй; `into_split` хоёр тусдаа эзэмшилтэй, нийтлэг харгуучитай эзэмшилт хагсыг гаргана; унших ба бичих хоёр даацад зэрэгцэн явагдаж болно, хандалг сүүлийн хагс дүргэн үед хаагдана. `OwnedReadHalf::reunite` нэг ижил урсгалын хоёр хагсыг `UnixStream` болгон элхэнэ; урсгал хоорондын хослол бүрэн хоёр хагстай `ReuniteError` буцаана.
- Сонгогдох хандалга дамжуулалт: драйвар `UdsHandlePassDriver` хэрэгжүүлэхэд `send_with_handle` ба `recv_with_handle` нэг мессежид атомжуулан анхны тодорхойлогчийг илгээж авна; нээлттэй файл эсвэл сокетийг нэгэн машин дээрх процестод өгөхөд ашиглагдана.

## Модулийн бүтэц

- `src/lib.rs`: модулиаар зарлах ба crate-ын гол цэг дээр дахин гаргах.
- `src/error.rs`: `UdsError`-ийн алдаагийн салбарууд `Net`, `Io`, `Closed` болон `std::io::Error`-тэй хөрвүүлэлт.
- `src/stream.rs`: `UnixStream`, холболт болон эзлэх, хаах, хэндл шилжүүлэх, мөн деструктор үед хэндл синхрон чөлөөлөх.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` болон хоёр төрлийн хүлээх мөр.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, дотоод нийтлэг харгууч болон `ReuniteError`.
- `examples/uds_agent.rs`: урт дарааллалтай хүрээлэгчийн загварчлан SSH Agent хүсэлт-хариу демонстраци.

## Хэрэглээгийн жишээ

Доорх бүрэн ажиллах жишээ нь `examples/uds_agent.rs`-д тулбуурласан, тодорхой дурсамжтай санах ойн доод давхарг дээр ажиллах ба бүх платформ дээр ижил үзүүлэх:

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

## Зарлалын үндэслэл

Локал урсгалд сүлжээний хаяг байхгүй, зөвхөн нэг зам байна. Хаягийг нэгтгэж `Path` болгосны дараа дуудлагч тодорхойлогчийн төрөл, `sockaddr_un`-ийн кодлолтын арга, платформын тогтмолуудыг мэдэх шаардлагагүй; холбох, ярьсан, хүлээх, холбох бүх зүйл `UdsDriver` дээр булна, тул crate-д платформ нөхцөл бүрдэл байхгүй.

Хуучирсан замын утга тайлбарыг драйварт өгсөн нь драйвар л платформ дээр холболт алдаагийн шалтгааныг мэддэг тул. macOS ба Linux нэг эсвэх холболт болгон "ярьсан хүн алга" бол "файл ашиглагдаж байна" гэдгийг ялгах боломжтой; Windows-ийн `AF_UNIX` дүрэм өөр байдаг; `hio_uds` өөрөө `remove_file` болгох тусам ярьсан зам эсвэл холбоогүй файл хасах эрсдэлтэй.

Хаах нь шугаман чанартай. Тодорхой `close().await` нь драйв хаалтыг дуусгах хүлээж алдаа буцаадаг; деструктор нь `sock_drop`-ийн туслалцаар дуудлага хулгасан дээр аллокацгүй синхрон хэндл чөлөөлөх, гүйцэтгэгчээс хаарааталгүй, хоёр замаас аль ч дэскриптөр алдагдахгүй. Хуваах нь зөвхөн нэг цэгц дотор явагдана: зээлдсэн хагас нь хоёр хуваасан зургийн, эрхийн хагас нь `Rc`-ээр нэг хамгаалагчийг хуваалцдаг, сүүлийн хагас деструктор болж үйлдэхэд синхрон чөлөөлөх. Унших, бичих чиглэлүүд тус тусдаа, гэхдээ бэлэн давхарга нь чиглэл бүрт нэг хүлээгч л хадгалдаг, хоёр даалгавар ижил чиглэлд зэрэгцээнд хүлээж чадахгүй.
