[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio-ийн TCP давхарга. Энэ нь [hio_net](https://docs.rs/hio_net) socket үндсэн дээр шулуун socket бүтээгч, соноруулагч, холбогдсон гүйлгээ болон хуваасан салбаруудыг санал болгож, холбогдлох, холбох, хүлээн авах болон ичээх үйлдлүүдийг нэг бүхний үйл явц хэлбэрээр нэгтгэнэ.

Холбогдох загвар нь эзэмшилийн загвараар бүтээгдсэн: тохиргооны арга нь бүтээгчийг ашигласан后 дахин буцаадаг, `bind`, `listen`, `connect` нь утгаар socket-ийг шилжүүлдэг, хуваасан хоёр салбар нэг дурдагчлалт агуулдаг бөгөөд сүүлийн салбар устгагдах үед холбогдлох ажиллагааг зогсоодог. Ингээж нэг socket хоёр удаа бүртгэгдэхгүй, салбаруудын хооронд атом тоолох эсвэл цэгцэх шаардлагагүй.

Хаахад хоёр зам бий: тодорхой `close().await` нь драйвэр гүйцэхийг хүлээж хаах алдааг буцааж өгдөг, харин устгагч нь `sock_drop`-ээр гол хэлхээ дээр тусгай санамжгүй синхрон хандал чөлөөлж, үйл явдлын эргэлтийг түрхэхгүй.

## Үндсэн шинж чанарууд

- Нат нэвтрүүлэх аргаар дахин ашиглах баайн: `TcpSock` нь `set_reuse_addr`, `set_reuse_port`-оор дахин ашиглахийн үйлдлүүдийг тохируулдаг, `bind` нь нээж бүтэн газрын хаягийг баайн хийдэг, `connect` нь баайн хийсэн хандал дээр шууд холбох бөгөөд бүтэн порт холболтын өмнө дараа өөрчлөгдөхгүй. Баайн хийгээгүй үед `connect` нь сонголт хаягуудыг нэгнээр нэг шинэ хандал нээдэг, алдаасан нь түрүүнд синхрон чөлөөлж дараахыг оролдоно; `connect_with` нь эхний ачаалалыг хийршийтэй хамт гаргаж, бүх алдаа замыг буцаахад бафферийг буцаана.
- Хоёр горимын сонорол: `TcpListener::bind_reused` нь хаяг болон портын дахин хэрэглэхийг зэргийн нэгэнтээ идгэх бөгөөд олон бүхний дээр нэг хаягыг холбогдлох боломжтой, kernel нь шинэ холбогдлолыг тус тусдаа queue-д хуваана; `TcpListener::bind` нь хаягын дахин хэрэглэхийг л идгэж, сэргээгдсэн серверийн портуудыг шууд авахад ашиглагдана. `accept_unbound` нь х еще бүртгэгдээгүй socket-ийг буцаана, `accept` нь одоогийн бүхний дээр хүлээн авдаг, `serve` нь орчныдоо дарааллаар боловсруулдаг, `serve_concurrent` нь холбогдлол бүрд одоогийн бүхний дээр нэг даалгавар үүсгэдэг. `mesh` онцлогийг идгэхэд `serve_dispatch` нь холбогдоогүй socket-ийг `SockCorePort`-д шилжүүлэх бөгөөд суурилалтын стратеги нь ачаалал багатай ажын бүхний руу чиглүүлнэ.
- Янзаг гүйлгээ ба зөвлөмжлөгдсөн хүлээн авах: `TcpStream` нь ач холбогдолгүй үед kernel-ийн багажийг эзэмшдэггүй, socket, хуваагдсан driver ба pool эзэмшигч болон сонгогдмол хүлээн авах цонхыг 128 байтад хүрэхгүй төлөвт хийнэ. `recv_managed` нь driver pool-аас зүйл зээлж, `AsyncReadManaged::fill_buf` ба `consume` нь тухайн зүйл дээр шууд уншдаг, цонх уншигдах үед даруй буцаана.
- Шаардлагатай үедээ тэг-хуулбар бичих: `AsyncWriteRent::write` үргэлж дундаз илгээх замаар явдаг; `write_zc` нь тэг-хуулбарыг тодорхой сонгож, ачаалал `SEND_ZC_THRESHOLD` (4096 бит) дээр хүрэхэд драйвэрийн тэг-хуулбар илгээлд шилжүүлдэг, жижиг ачаалалыг мөн л цонхилд хуулбарлаж, жижиг рамд бүртгэл ба гүйцэтгэл дуудлагын зардлыг төлөөхөөс сэргийлнэ.
- Атомгүй хоёр хуваасан бүрэн дундчаал: `split` нь `ReadHalf` ба `WriteHalf`-ийг зээлж, санал болгохгүй хэвийн тоолох нэмэхгүй; `into_split` нь хуваагдсан хамгаалалттай эзэмшилтэй хоёр салбарыг шилжүүлж, унших ба ичээх зэрэгцүүлэн хийж болдог, socket сүүлийн салбар устгагдах үед зогсдог. `OwnedReadHalf::reunite` нь нэг гүйлгээний хоёр салбарыг дахин `TcpStream` болгон нэгтгэж, хэрэглээгүй хүлээн авах цонхыг авч явна; гүйлгээгээр хооронд нь хослох нь хоёр салбартай `ReuniteError` буцаана.

## Онцлогийн хаалт

| Онцлог   | Төлөв   | Үүрэг                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Албан ёсны бүтээл | Онцлоггүй | Орон нутгийн холбогдлох, холбох, сонорол, хуваах ба хүлээн авах/ичээх, [hio_mesh](https://docs.rs/hio_mesh)-д хамааралгүй                          |
| `mesh`   | Албан ёснаас өөр | `TcpListener::serve_dispatch` ба `TcpError::Mesh` нэмэх, [hio_mesh](https://docs.rs/hio_mesh) хамаарлыг оруулах |

## Модуль бүтэц

- `src/lib.rs`：модульийн мэдэгдэл ба crate үндсэн дахь дахин гаргалт.
- `src/error.rs`：`TcpError`-ийн амжилтгүй салаа `Net`, `Io`, `Closed`, `ManagedPending` ба `Mesh`, мөн `std::io::Error` руу хөрвүүлэх.
- `src/sock.rs`：`TcpSock` бүтээгч ба холбогдлох, холбогдлолын явц.
- `src/listener.rs`：`TcpListener`, `DEFAULT_BACKLOG` ба гурван төрлийн зөвшөөрөх давталт.
- `src/stream.rs`：`TcpStream`, `SEND_ZC_THRESHOLD`, зөвлөмжлөгдсөн хүлээн авах цонх ба дасан зохицох ичээх.
- `src/split.rs`：`ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, дотоодын хуваагдсан хамгаалалт ба `ReuniteError`.
- `examples/tcp_echo.rs`：дахин хэрэглэх сонорол, нүдний нүдэр хэлбэрийн холбогдлох, хуваасан салбаруудын хуулбарлах ба зөвлөмжлөгдсөн унших бүрэн үзүүлэлт.

## Хэрэглэх жишээ

Доорх бүрэн ажиллагаатай жишээ `examples/tcp_echo.rs`-т харьяалагдана:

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

## Төсөлгөөгүүр

Дурдагчлалт нэг л удаа бүртгэгдэж болох бөгөөд энэ хязгаарлалт холбогдох загварыг тодорхойлно. `TcpSock`-ийн `bind` нь өөрийгөө ашигласан后 буцаадаг, холбогдсон утга дахин холбогдлох үед `InvalidInput` авна; `listen` ба `connect` нь socket-ийг утгаар авч, дуудагч хэрэглэгч шилжүүлснээс хойш үргэлжлүүлэн ашиглаж чадахгүй. Нүдний нүдэр шаардах гурван алхам нь дахин хэрэглэх сонголт, орон нутгийн хаяг холбогдлох, холбогдлох зэрэг хэлбэрээр хадгалагдана.

Соноруулагч нэг хаяг дээр холбогдлох үед kernel нь шинэ холбогдлолыг өөр queue-д хуваах үүрэгтэй, бүхний хоорондын хуваалт нь нэг удаагийн мэдээлэл шилжүүлэхийг үгүйсгэнэ. `accept_unbound` нь еще бүртгэгдээгүй socket-ийг буцаах тул суурилалтын стратеги аль аль бүхний хүлээн авахын өмнө чиглэл хаягийг харж чадна; `serve_dispatch` нь socket-ийг шууд ажын бүхний руу шилжүүлж, хүлээн авах бүхний дээр бүртгүүлээд шилжүүлэх явцыг хэрэглэхгүй.

Урсгал нь цонхилын бафферийг түгээмэл шаардагдах хүртэл хойшлуулдаг. Удирдлагатай хүлээн авалт нь номхооны блокийг нэг уншлагад ашигладаг, цонх дуусан хэрэглэгдэвэл шууд буцаана, амраа холболт блок эзлэхгүй; дундаз уншлага нь дуудагчийн бафферийг зээлдэг хэвээр. Тэг-хуулбар илгээл нь санах ойн бүртгэл шаардаж гүйцэтгэлийг хүлээдэг, тогтмол зардал жижиг ачаалалд тоогүй тул `write_zc` нь `SEND_ZC_THRESHOLD`-ээр тэг-хуулбар ба хуулбарын хооронд хуваадаг; `AsyncWriteRent::write` нь тухайн хуваалтад оролцохгүй, үргэлж дундаз илгээлээр явдаг.

Хуваалт нь зөвхөн нэг цэнхэрт л болдог. Зээлсэн тал нь ишлэл тоолол хадгалахгүй; эзэмшилтэй тал нь `Rc`-ээр нэг хамгаалалыг хуваалцдаг, сүүлийн тал устгагдвал синхрон чөлөөлнө. Унших, бичих чиглэл тус бүр тусдаа боловч бэлэн байдал чиглэл бүрд зөвхөн нэг хүлээгч хадгалдаг, хоёр ажил ижил чиглэлийг зэрэг хүлээхгүй. Хамгаалал нь `sock_drop`-ээр дуудсан хэлхээ дээр синхрон хандал чөлөөлж, ажил санамжлахгүй, гүйцэтгэгчдээ үл хамаарна, сунгиалтгүй.
