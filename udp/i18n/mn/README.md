[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio-ийн UDP давхарга. [hio_net](https://docs.rs/hio_net)-ийн сокет суурь болон [hio_trait](https://docs.rs/hio_trait)-ийн датаграм драйв гэрээний дээр суурьслэн, порт цугуулсан холболт, холбогдсон сокет, 64 датаграмын давхарга хүлээж авах-илгээх, сегментлэл болон нийлүүлэх оффлоад тохиргоо, мөн халуун цочуулалт үед корогор солихгүй блоктоггүй хурдан замаар хангаж байна.

Датаграм стэк нь хоёр хурдастай. Асинхрон интерфейс нь үйлдлийг түр зогсоож, kernel-д ямар нэгэн дүнгэр гарч байтал сэргээх; `try_` гэрэг нь зөвхөн нэг системийн дуудлага хийж, сокет хоосон үед шууд `None` буцаана. Нэг handle нь хоёр талыг ижээгдэх үед илгэж байдаг: реактив утас нь эхлээд олон `try_` дараадаан ашиглаж дарааллыг хоосолж, жинхэнэ хоосон үед л асинхрон гэрэхэд буцаж илгэнэ.

## Үндсэн онцлог

- Үргэлжлэнгийн порт цэс: `UdpSock::bind_pool` нь `cnt`-ийн дагуу үргэлжлэнгийн порт холбоно. Порт `P`-ийг заасан үед дараалан `P, P+1, …` холбогдох; порт 0 байх үед эхлээд түр хугацааны порт холбож, дараа нь kernel-ээр сонгогдсон портоор дараах зайнуудыг үргэлжлүүлэн холбох тул цэс доторх порт хэзээ ч үргэлжлэнэг байна. Порт дууссан эсвэл аливаа зайд алдаа гарсан үед холбогдсон бүх сокет синхрон чөлөөлөгдөнө, дескриптор үлдэхгүй.
- Handle гүйцэтгэх болон NAT нугал цохих: `UdpSock::from_std` нь бөглөсөн стандарт сокетийг шууд хянаж, дескрипторийг дахин нээхгүй, нугал цохих шугаманд сонгосон порт болон kernel-ын дундаж дүнгэр үнэлмээтэй хадгалагдана; `from_unbound` нь бүртгэгдээгүй handle-ийг хянаж болно. `connect` нь тохирох талыг тогтооно, `into_connected` нь ижил handle-ийг хадгалах `ConnectedUdp`-ийг өгнө, хойш нь тухайн талын хаягийг хадгална, дараах хүлээж авах-илгээх үед хаягийг илгээхгүй.
- Нэг системийн дуудлагатай давхарга боловсруулалт: `UdpSendBatch` нь `BATCH_CAP` (64)-ийн хязгаараар ачаалал болон зорилтын хаягийг хослан хадгална, `UdpRecvBatch` нь бүх зайд бичих боломжтой буфер болон мета өгөгдлийг бэлдэнэ. Хувиараа `UdpBatch` болон `UdpBatchMut` эзэн гэрээний бүх шаардлыг гүйцэтгэнэ, kernel-д ачаалал хадгалагдах үед давхарга контайнерийг аюулгүй буцааж болно. Буцаасан тоо нь kernel-ын хүлээсэн датаграмын тоо бөгөөд дарааллын уртаас бага байж болно; `drain_front` нь илгээсэн урд хэсгийг хасаж дараах хэсгийг үргэлжлүүлэн илгээх боломж олгоно, хоосон дарааллын давхарга илгээлт нь `EmptyBatch`-ээр хориглосон бөгөөд драйв руу дамжуулахгүй.
- Цугуулгатай хүлээж авах зай: `UdpRecvBatch::from_net_pool` нь kernel дотоодын `NetBufPool`-ээс `SizeClass::K2` (2KB, нэг ethernet frame болон protocol тугтай) шийдэлд блокуудыг зээлдэнэ, тогтмол цочуулалт үед цугуулгын блокуудыг л буцааж цуглуулж, дахин тохируулалт хийхгүй. Бүх зай бичлэх үед нэг удаа таслал хийх тул `try_recv_batch` нь бүх өгөгдлийн боломжийг kernel-д аюулгүй болгож болно.
- Оффлоад тохиргоо: `set_gro` нь хүлээж авах нийлүүлэлтийг идэвхжүүлэх/цэнхэрлэх үйлдэл, `gso_max_seg` нь нэг сегментийн хамгийн их ачааллыг мэдэгдэнэ (1 нь дэмжлэггүй гэсэн утгатай), `set_tos_ecn` нь ECN бит агуулсан урсгалын төрлийн битийг тохируулна. Дэмжлэггүй платформ нь хүсэлтийг хүлээж авч, эхний дүнгэр хадгалах тул дуудлагч нь платформ хайрлах шаардлагагүй.
- Блоктоггүй хоослох: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` нь `WouldBlock` эсвэл `EAGAIN` үед л `None` буцаана, бусад дүнгэрүүд (цэрэг алдаа багтаасан) нь `Some`-д хамрагдана, реактив утас нь цэрэг алдааг "толгой үед өгөгдөл байхгүй" гэж үзэн дахин оролдохгүй. `send_gso` болон `try_send_gso` нь сегментийн урт 0 үед `InvalidSegSize`-ээр хориглосон бөгөөд буферыг буцаана; нэг `try_send_gso` нь дотор нь `BATCH_CAP` сегментийг хамрах хязгаартай, илүү урт буфер нь буцаасан байдлын уртаар үргэлжлүүлэн илгээх үйлдлээр хангагдана.

## Модулийн бүтэц

- `src/lib.rs`: Модулийн тунгалаг болон crate-ийн гүвэрт далайдах.
- `src/error.rs`: `UdpError`-ийн алдаа хэсгүүд `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, болон `std::io::Error` руу шилжих.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` болон хоёр давхарга эзэн гэрээний гүйцэтгэл.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, хаалт цэвэрлэгч болон бүх хүлээж авах-илгээх зам.
- `examples/udp_batch.rs`: 64 датаграм давхарга илгээх, давхарга хоослох болон сегмент илгээх бүрэн жишээ.

## Ашиглах жишээ

Доорх бүрэн ажиллуулах жишээ нь `examples/udp_batch.rs`-тэй тууштай байна:

```rust
//! Moves a burst of datagrams through one batched system call and drains the
//! replies through the non-blocking path.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, net::Ipv4Addr, rc::Rc};

use hio_buf::{PooledBuf, SizeClass};
use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{DriverCfg, IoBufMut};
use hio_udp::{BATCH_CAP, UdpRecvBatch, UdpSendBatch, UdpSock};

/// Datagrams one burst moves.
const PKT_CNT: usize = BATCH_CAP;

/// Payload length of one datagram.
const PKT_LEN: usize = 64;

/// Segment payload size of the coalesced send.
const SEG_LEN: u16 = 256;

/// Bytes the coalesced send carries, spread over several segments.
const GSO_LEN: usize = SEG_LEN as usize * 4;

/// Rents one 2 KB pool block holding `len` bytes of `seq`.
fn payload_block(core: &NetCore<MockDriver>, seq: u8, len: usize) -> PooledBuf {
  let mut buf = core.pool().alloc_class(SizeClass::K2);
  for slot in &mut buf.as_uninit()[..len] {
    slot.write(seq);
  }
  // SAFETY: the loop above initialized exactly the first `len` bytes, which never
  // exceeds the block capacity.
  unsafe { buf.set_len(len) };
  buf
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Both sockets bind an ephemeral loopback port.
  let sender = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let receiver = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let peer = receiver.local_addr()?;

  exec.block_on(async move {
    // One batch queues one datagram per block rented from the core pool, and the
    // whole queue goes out in a single system call.
    let mut batch = UdpSendBatch::new();
    for seq in 0..PKT_CNT {
      batch.push(payload_block(&core, seq as u8, PKT_LEN), peer)?;
    }
    let (res, _batch) = sender.send_batch(batch).await;
    assert_eq!(res?, PKT_CNT);

    // The receiver drains the burst with one batched receive, then reads the
    // metadata of every datagram it published.
    let mut burst = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP);
    let cnt = receiver
      .try_recv_batch(&mut burst)
      .expect("a queued burst never waits")
      .expect("batched receive");
    assert_eq!(cnt, PKT_CNT);
    for idx in 0..cnt {
      let (payload, meta) = burst.pkt(idx).expect("published datagram");
      assert_eq!(payload.len(), meta.len);
      assert_eq!(meta.addr, sender.local_addr()?);
    }

    // A coalesced send splits one buffer into fixed segments, and the receiver
    // reports one metadata entry per datagram the kernel delivered.
    let payload = payload_block(&core, 0xA5, GSO_LEN);
    let (res, _buf) = sender.send_gso(payload, peer, SEG_LEN).await;
    assert_eq!(res?, GSO_LEN);
    let mut got = 0;
    while got < GSO_LEN {
      match receiver.try_recv_batch(&mut burst) {
        Some(Ok(seg_cnt)) => {
          for idx in 0..seg_cnt {
            let (part, _meta) = burst.pkt(idx).expect("published datagram");
            got += part.len();
          }
        }
        Some(Err(err)) => return Err(err.into()),
        None => break,
      }
    }
    assert_eq!(got, GSO_LEN);

    sender.close().await?;
    receiver.close().await?;
    println!("moved {PKT_CNT} datagrams in one batch and drained {got} segmented bytes");
    Ok::<_, Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## Дизайн суурь

Олон зам нийлүүлэх урсгалын эрчим нь хоёр зүйлээс хамаарна: нэг сэргээлтэд хэдэн датаграм татан авч болох, мөн нэг системийн дуудлагаар хэдэн хүлээж авах-илгээх үйлдэл хийх болох юм. Датаграм тус бүр асинхрон хүлээж авах-илгээх нь халуун цочуулалт үед датаграм бүрд нэг дундаж дүнгэр сэргээлт хийнэ, давхарга интерфейс нь 64 датаграмыг нэг системийн дуудлагад дарж, хэрэгслийн сегментлэл (Linux-ын GSO, Windows-ын USO, macOS-ын `sendmsg_x`) болон хүлээж авах нийлүүлэлт (GRO/URO/`recvmsg_x`)-тэй хослохоор, нэг сэргээлтийн хамтын урсгалын хэмжээ олон тоогоор нэмэгдэнэ.

Давхарга контайнерийг ийм байдлаар тогтмол хязгаартай загслагдсан. `BATCH_CAP` нь compile-time тогтмол юм, хоёр контайнерын хүснэгтийн урт үүнийг хэтэрч байхгүй, цочуулалтын хэмжээ нь зөвхөн нэг газар хязгаарлагдана. Илгээх давхарга нь ачаалал болон зорилтын хаягийг хоёр параллель хүснэгтэд хадгалж, индексээр хаяг авдаг, бүтэцийн хооронд цохилт хийх шаардлагагүй; хүлээж авах давхарга нь бүх зайд мета өгөгдлийг хувьсааж, эх хаяг, ачааллын урт, оффлоад сегментийн урт болон ECN битийг нэг үед буцааж авна.

Хүлээж авах зай нь шууд kernel дотоодын цугуулгын 2KB шийдлээс ирнэ. 1500 byte MTU болон protocol туг нь зөвхөн нэг блокт орно, цугуулгын блок нь цочуулалт хооронд дахин дахин цуглуугдана, тогтмол дүнгэр хүлээж авах нь heap-д шинэ тохируулалт үүсгэхгүй. Зай нь бичлэх үед таслагдана, бүх өгөгдлийн боломж нь ижигдсэн байдаг тул, блоктоггүй давхарга хүлээж авах нь kernel-д жинхэнэ slice-ийг өгөхдөө ижигдээгүй уншилтгүй болно.

Блоктоггүй болон асинхрон нь ижил давхарга handle-ийг хуваалцана, ялгаа нь зөвхөн semantic л байна. `try_` гэрэг нь "тогтмол `None` нь `WouldBlock`/`EAGAIN`-д л" гэсэн дүрэмийг наранг дурдаж мөрлөнө, реактив утас нь жинхэнэ алдаа үед дахин оролдох байдлаар зэрэгдэхгүй; асинхрон интерфейс нь гэрэх болон сэргээх үүрэг гүйцэтгэнэ. Дуудлагч нь эхлээд хоосолсон дараа гэрэхдээ, сэргээлтийн тоог цочуулалтын тоотой ижил эрэмбэд шигжүүлнэ.

Хандалт нь шугаман шинжтэй. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` нь цорын ганц эзэмшигчийг гаргаж өгнө, `close` ба `into_connected` нь утгаар нь авч хослоно; задлага `sock_drop`-ийн аяар дуудлага хийсэн хэлтэст албан сэлбэгчгүй синхрон чөлөөлөгдөнө, тайлбарлагдсан `close().await` л драйврын асинхрон хаалтыг хүлээж алдаа буцааж өгнө, хоёр замаар нь дескриптор гэмтэхгүй.
