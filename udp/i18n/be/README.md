[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

UDP-слой hio. Будуецца на сокэтнай аснове [hio_net](https://docs.rs/hio_net) і кантракце датаграмаднага драйвера [hio_trait](https://docs.rs/hio_trait); прадастаўляе сартаванне парт-пула, злучаныя сокэты, пакетны абмен да 64 пакетаў, наладку афладу сегментацыі і аб'яднання, а таксама неблакіруючы хуткі шлях без пераключэння каратын пры гарачых сплесках.

Датаграмадны стек працуе на дзвюх хуткасцях. Асіnxронны інтэрфейс прыпыняе задачу і чакае, пакуль ядро не робіць прагрэс, потым прабуджае; серыя `try_` робіць толькі адзін выклік сістэмы і неадкладна вяртае `None`, калі сокэт пусты. Адзін і той жа набор хэндлаў прадастаўляе абодва рэжымы адначасова; рэактар можа паслядоўна адправіць дзясяткі `try_`, каб ачоліць чаргу, і толькі калі яна сапраўды пустыя, пераходзіць на асіnxроннае чаканне.

## Асноўныя характарыстыкі

- Паслядоўны пул портаў: `UdpSock::bind_pool` паводле `cnt` прымацоўвае паслядоўныя порты. Пры зададзеным порце `P` паслядоўна прымацоўвае `P, P+1, …`; пры порце 0 спачатку прымацоўвае часовы порт, затым з портам, абраным ядзерам, працягвае прымацоўваць наступныя слоты, таму порты ў пулу заўсёды паслядоўныя. Пры вычарпванні портаў або няўдачы любога слота ўсе прымацаваныя сакеты аддаюцца сінкранізавана, без заставання дэскрыптараў.
- Прыём хэндлаў і пробіванне: `UdpSock::from_std` непасрэльна прымае ўжо сартаваны стандартны сокэт, не адкрываючы дэскрыптар нанова; парт, абраны ў фазе пробівання, і стан ядра захоўваюцца нязменнымі. `from_unbound` прымае незарэгістраваныя хэндлы. `connect` фіксуе суперніка па змаўчанні, `into_connected` перадае `ConnectedUdp`, які трымае тое ж хэндл і захоўвае адрас суперніка; наступны абмен больш не перадае адрас.
- Пакетная апрацоўка з адным выклікам сістэмы: `UdpSendBatch` захоўвае нагрузку і адрас прызначэння парамі з верхнім лімітам `BATCH_CAP` (64); `UdpRecvBatch` гатуе для кожнай слоты запісвальны буфер і запіс метаданных. Абодва адпаведна рэалізоўваюць кантракты ўласнасці `UdpBatch` і `UdpBatchMut`; пакуль ядро трымае нагрузку, пакетны кантэйнер можа бяспечна вярнуцца. Вярнутая колькасць — колькасць пакетаў, прынятых ядром, яна можа быць меншай за даўжыню чаргі; пасля `drain_front`, які выдаляе ўжо адпраўлены прэфікс, можна працягнуць адпраўку астатняй часткі, пакетная адпраўка з пустой чаргі адхіляецца як `EmptyBatch` без перадачы ў драйвер.
- Пулаваныя слоты прыёму: `UdpRecvBatch::from_net_pool` бярэ блкі з унутранага ядзернага `NetBufPool` катэгорыі `SizeClass::K2` (2 КБ, адзін Ethernet-франт разам з пратакальнымі загалоўкамі); пры стабільных сплесках перапрацоўваюцца толькі блкі пула без дадатковага выдзялення. Кожны слот пры загрузцы абнуляецца адзін раз, таму `try_recv_batch` можа бяспечна падаць усю ёмістасць блока ядру.
- Наладка афладу: `set_gro` уключае/выключае аб'яднанне прыёму, `gso_max_seg` паведамляе максімальную нагрузку на сегмент (1 азначае, што не падтрымліваецца), `set_tos_ecn` задае байт класа трафіку, які нясе біты ECN. Платформы без падтрымкі прымаюць запыт і захоўваюць папярняе паводзіны; выклікальнаму баку не трэба вызначаць платформу.
- Неблакіруючы зліў: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` строга вяртаюць `None` толькі пры `WouldBlock` або `EAGAIN`; усе астатнія вынікі (у тым ліку жорсткія памылкі) афармляюцца ў `Some`, таму рэактар не лічыць жорсткую памылку «зачасовым адсутнасцю даных» і не паўтарае. `send_gso` і `try_send_gso` пры даўжыні сегмента 0 адхіляюць з `InvalidSegSize` і вяртаюць буфер; адзін выклік `try_send_gso` пакрывае не больш за `BATCH_CAP` сегментаў, даўжэйшыя буферы працягваюцца паводле вярнутай колькасці байтаў.

## Структура модуляў

- `src/lib.rs`: дэкларацыі модуляў і плоскае экспартаванне ў карані crate.
- `src/error.rs`: памылковыя галіны `UdpError` — `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` — а таксама ператварэнне ў `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` і дзве рэалізацыі пакетнай уласнасці.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, вартальнік закрыцця і ўсе шляхі адпраўкі і прыёму.
- `examples/udp_batch.rs`: поўная ілюстрацыя пакетнай адпраўкі 64 пакетаў, пакетнага зліву і сегментнай адпраўкі.

## Прыклады ўжывання

Наводны поўнафункцыйны прыклад адпавядае `examples/udp_batch.rs`:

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

## Кантэкст праектавання

Прапускная здольнасць мнагаўдаковага агульнення залежыць ад двух фактараў: колькі датаграм адно пробуджэнне можа перанесці і колькі можа быць падана за адзін выклік сістэмы. Пакетнае асіnxроннае адпраўленне і прыём пры гарачых сплесках плаціць адно пробуджэнне станавога аўтамата на кожны пакет; пакетны інтэрфейс упакоўвае 64 датаграм у адзін выклік сістэмы, і разам з апаратным сегментаваннем (GSO ў Linux, USO ў Windows, `sendmsg_x` у macOS) і аб'яднаннем прыёму (GRO/URO/`recvmsg_x`) колькасць перанесеных байтаў на адно пробуджэнне расце ў некалькі разоў.

Таму пакетныя кантэйнеры праектуюцца з фіксаваным верхнім лімітам. `BATCH_CAP` — канстанта часу кампіляцыі; даўжыня табліц абодвух кантэйнераў не перавышае яе, маштаб сплеска абмяжоўваецца ў адным месцы. Пакетная адпраўка трымае нагрузку і адрас прызначэння ў двух паралельных табліцах; адрас бярца па індексе без пераходаў паміж структурамі. Пакетны прыём прызначае кожнай слоты адну запіс метаданных — зыходны адрас, даўжыня нагрузкі, даўжыня афладнага сегмента і біты ECN вяртаюцца адначасова.

Слоты прыёму прамойчы бярцца з 2 КБ катэгорыі ўнутранага ядзернага пула. MTU 1500 байтаў разам з пратакальнымі загалоўкамі дакладна ўмяшчаецца ў адзін блок; блкі пула паўторна перапрацоўваюцца паміж сплескамі, у стацыйным рэжыме прыём не стварае выдзяленняў у кучы. Слоты пры загрузцы абнуляюцца, таму ўся ёмістасць блока складаецца з ініцыялізаваных байтаў; неблакіруючы пакетны прыём можа падаць сырыя зрэзы ядру без чытання неініцыялізаваных даных.

Неблакіруючы і асіnxронны рэжымы дзеляць адзін і той жа набор хэндлаў; адрозне толькі ў семантыцы. Серыя `try_` строга выконвае правіла «толькі `WouldBlock`/`EAGAIN` вяртае `None`»; рэактар, сустрэўшы сапраўдную памылку, не будзе хібна яе прымаць за «зачасовыя даных няма» і не будзе паўтараць; асіnxронны інтэрфейс працягвае адказваць за прыпыненне і пробуджэнне. Выклікальны бака можа спачатку ачоліць, а потым чакаць, зніжаючы колькасць пробуджэнняў да таго ж парадку, што і колькасць сплескаў.

Удавары лінейныя. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` перадаюць унікальнае ўласніцтва; `close` і `into_connected` бяруць па значэнні. Разбурэнне праз `sock_drop` сінкранізавана аддавае з нулявым алкававаннем у нітцы выкліку; яўны `close().await` чакае асінарнае закрыццё драйвера і вяртае памылку. Ні адна з двух сцежак не цячэ дэскрытары.
