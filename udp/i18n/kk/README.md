[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio жүйесінің UDP қабаты. Ол [hio_net](https://docs.rs/hio_net) сокеттерінің негізі мен [hio_trait](https://docs.rs/hio_trait) дейтаграмма драйверінің келісімі үстінде порттар пуліне байлауды, қосылған сокеттерді, 64 пакеттік топтамалы жіберіп-қабылдауды, сегменттеу мен біріктіру оффлоадын баптауды, сондай-ақ қарқынды трафик толқыны кезінде корутиналарды ауыстырмайтын блоктамайтын жылдам жолды ұсынады.

Дейтаграмма стегінің екі жылдамдығы бар. Асинхронды интерфейс тапсырманы кідіртіп, ядрода ілгерілейтін өзгеріс болғанда оятады; `try_` тобы тек бір жүйелік шақыру орындайды және сокетте дерек болмаса, бірден `None` қайтарады. Бір тұтқалар екі режимді де ұсынады, сондықтан реактор алдымен ондаған `try_` шақыруын қатарынан орындап, кезекті босатып, тек ол шынымен бос болғанда ғана асинхронды күтуге өте алады.

## Негізгі мүмкіндіктер

- Тізбекті порт пулы: `UdpSock::bind_pool` `cnt` бойынша үздіксіз порттарды байланыстырады. Порт `P` көрсетілгенде ретімен `P, P+1, …` байланыстырылады; порт 0 болса, алдымен уақытша порт байланыстырылып, содан кейін ядро таңдаған порттан бастап қалған орындар жалғаспалы байланыстырылады, сондықтан пул ішіндегі порттар әрқашан үздіксіз болады. Порттар таусылса немесе кез келген орын сәтсіз болса, байланысқан барлық сокеттер синхронды түрде босатылып, дескриптор қалдырмайды.
- Тұтқаны иемдену және NAT тесу: `UdpSock::from_std` байланған стандартты сокетті тікелей иемденеді, дескрипторды қайта ашпайды, тесу кезеңінде таңдалған порт пен ядро күйі өзгеріссіз сақталады; `from_unbound` әлі тіркелмеген тұтқаны иемденеді. `connect` әдепкі қарсыласты бекітеді, ал `into_connected` сол тұтқаны ұстайтын `ConnectedUdp` береді; ол қарсылас мекенжайын сақтайды, сондықтан кейінгі жіберіп-қабылдау кезінде мекенжай қайта берілмейді.
- Бір жүйелік шақырумен топтамалы өңдеу: `UdpSendBatch` `BATCH_CAP` (64) шегіне дейін жүктеме мен мекенжайды жұптап сақтайды, ал `UdpRecvBatch` әр слот үшін жазуға болатын буфер мен метадеректер жазбасын дайындайды. Екеуі `UdpBatch` және `UdpBatchMut` меншік келісімдерін тиісінше іске асырады, сондықтан ядро жүктемені ұстап тұрғанда топтама контейнері қауіпсіз түрде орала алады. Қайтарылатын сан — ядро қабылдаған пакеттер саны, ол кезек ұзындығынан аз болуы мүмкін; `drain_front` жіберілген осы префиксті алып тастағаннан кейін қалған бөлікті жіберуге болады, ал бос кезекті топтамамен жіберу `EmptyBatch` арқылы қабылданбайды және драйверге берілмейді.
- Пулденген қабылдау слоттары: `UdpRecvBatch::from_net_pool` ядродағы `NetBufPool` пулінен `SizeClass::K2` (2 КБ, бір Ethernet кадры мен хаттама тақырыптары) өлшем класының блоктарын алады. Тұрақты трафик толқындарында тек пул блоктары қайта пайдаланылады, жаңа жад бөлінбейді. Әр слот жүктелгенде бір рет нөлденеді, сондықтан `try_recv_batch` блоктың барлық сыйымдылығын ядроға қауіпсіз бере алады.
- Оффлоадты баптау: `set_gro` қабылдауды біріктіруді қосып-өшіреді, `gso_max_seg` бір сегменттегі ең үлкен жүктемені хабарлайды (1 мәні қолдау жоқтығын білдіреді), ал `set_tos_ecn` ECN биттерін сақтайтын трафик класы байтын орнатады. Мұны қолдамайтын платформалар сұранысты қабылдап, бұрынғы әрекетін сақтайды, сондықтан шақырушының платформаны алдын ала тексеруінің қажеті жоқ.
- Блоктамай босату: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` тек `WouldBlock` немесе `EAGAIN` жағдайында ғана `None` қайтарады, ал қалған нәтижелердің бәрі (қатты қателерді қоса) `Some` ішінде оралады, сондықтан реактор қатты қатені «деректер әзірге жоқ» деп қате түсініп, қайталамайды. `send_gso` және `try_send_gso` сегмент ұзындығы 0 болса, сұранысты `InvalidSegSize` арқылы қабылдамай, буферді қайтарады; бір `try_send_gso` шақыруы ең көбі `BATCH_CAP` сегментті қамтиды, ал ұзын буферлер қайтарылған байт санына сүйене отырып, жалғасты жіберіледі.

## Модуль құрылымы

- `src/lib.rs`: модуль декларациялары және crate түбіріндегі жалпақ қайта экспорттау.
- `src/error.rs`: `UdpError` қатесінің `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` нұсқалары және `std::io::Error` түріне түрлендіру.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` және топтамалық меншік келісімдерінің екі іске асырылуы.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, жабу күзетшілері және жіберіп-қабылдаудың барлық жолдары.
- `examples/udp_batch.rs`: 64 пакетті топтамамен жіберуді, топтамалы босатуды және сегменттеп жіберуді толық көрсететін демонстрация.

## Пайдалану мысалы

Төмендегі толық орындалатын мысал `examples/udp_batch.rs` файліне сәйкес келеді:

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

## Жобалаудың негізі

Көп жолды агрегациялаудың өткізу қабілеті екі нәрсеге байланысты: бір ояту кезінде қанша дейтаграмма өңделетініне және бір жүйелік шақырумен қаншасы берілетініне. Пакет бойынша асинхронды жіберіп-қабылдау қарқынды трафик толқыны кезінде әр пакет үшін күй автоматын бір рет оятуды талап етеді, ал топтамалы интерфейс 64 дейтаграмманы бір жүйелік шақыруға біріктіреді. Жабдықтық сегменттеу (Linux жүйесіндегі GSO, Windows жүйесіндегі USO, macOS жүйесіндегі `sendmsg_x`) және қабылдауды біріктіру (GRO/URO/`recvmsg_x`) арқылы бір оятуға тасымалданатын байт саны бірнеше есе артады.

Сондықтан топтама контейнерлері бекітілген жоғарғы шекпен жобаланған. `BATCH_CAP` — компиляция кезеңіндегі константа, екі контейнердің кесте ұзындығы да одан аспайды, ал трафик толқынының көлемі тек бір жерде шектеледі. Жіберу топтамасы жүктеме мен мекенжайды екі параллель кестеге орналастырып, мекенжайды индекс бойынша алады, сондықтан құрылымдар арасында өтудің қажеті жоқ; қабылдау топтамасы әр слотқа бір метадеректер жазбасын бекітеді, сонда бастапқы мекенжай, жүктеме ұзындығы, оффлоад сегментінің ұзындығы және ECN биттері бірден қайтарылады.

Қабылдау слоттары тікелей ядро пуліның 2 КБ өлшем класынан алынады. Хаттама тақырыптары қосылған 1500 байттық MTU дәл бір блокқа сыяды, пул блоктары трафик толқындары арасында қайта-қайта айналымға түседі, сондықтан тұрақты режимде қабылдау үймеге жад бөлуді талап етпейді. Слоттар жүктелгенде нөлденеді, сондықтан блоктың барлық сыйымдылығы инициализацияланған байттардан тұрады, ал блоктамайтын топтамалы қабылдау инициализацияланбаған жадты оқу қаупісіз шикі слайсты ядроға бере алады.

Блоктамайтын және асинхронды интерфейстер бір тұтқаларды пайдаланады, айырмашылық тек семантикада. `try_` тобы «тек `WouldBlock`/`EAGAIN` ғана `None` болады» ережесін қатаң сақтайды, сондықтан реактор нақты қатеге тап болғанда оны қайталау керек деп қате түсінбейді; асинхронды интерфейс кідірту мен оятуды жүзеге асыра береді. Шақырушы алдымен кезекті босатып, содан кейін күте алады, осылайша ояту санын трафик толқындарының санымен бір тәртіпке дейін азайтады.

Хендл сызықтық. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` жалғыз иесін тапсырады, `close` мен `into_connected` мәні бойынша алады; деконструктор `sock_drop` арқылы шақырушы тасымалдаушыда нөлдік бөлумен синхронды түрде босатылады, ал нақты `close().await` ғана драйвердің асинхронды жабылуын күтіп қатені қайтарады — екі жол да дескрипторды ағызып тастамайды.
