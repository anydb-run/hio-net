[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio-ның TCP қабаты. Ол [hio_net](https://docs.rs/hio_net) сокет негізін жоғарыда сызықты сокет құрылымдаушысын, тыңдайтынды, жалғанған ағынды және бөлінген жартыларды ұсынып, байланыстыру, жалғану, қабылдау мен жіберуді жекелеген ядролық оқиға цикліне жинайды.

Интерфейс иемдену бойынша жобаланды: конфигурация әдістері құрылымдаушыны қабылдап оны қайтарады, `bind`, `listen`, `connect` дескрипторды мәне беру арқылы қабылдайды, бөлінген екі жарты бір сипаттаманы бөлісіп, соңғы жарты жоқталғанда қосылыс жабылады. Осылайша, бір сокет екі рет тіркелмейді, жартылар арасында атомдық санағыш немесе қалт баспана қажет емес.

Жабу екі жолмен жүреді: айқын `close().await` драйвердің аяқталуын күтіп жабу қатесін қайтарады, ал деструктор `sock_drop` арқылы негізгі жіпте нөлдік бөлумен синхронды түрде дескрипторды босатады, оқиға циклін блоктамайды.

## Негізгі ерекшеліктер

- NAT перу тәсіліндегі қайта пайдалану байланысуы: `TcpSock` `set_reuse_addr`, `set_reuse_port` арқылы қайта пайдалану параметрлерін қояды, `bind` жергілікті мекенжайды ашып байланыстырады, `connect` байланысқан аңқышта тікелей қосылады, жергілікті порт қосылу алдында да, соңында да өзгеріссіз қалады. Байланыспаған жағдайда `connect` талап етілген мекенжайларды біреу-біреу жаңа аңқыштар ашып қосылады; сәтсіз болған аңқыш алдымен синхронды түрде босатылып, келесісіне тырысады; `connect_with` алғашқы жүкті қол алысумен бірге жібереді, барлық сәтсіз жолдарда буферді қайтарады.
- Қос режимді тыңдау: `TcpListener::bind_reused` мекенжай мен порттың қайта пайдалануын бір мезгілде қосады, бірнеше ядро бір мекенжайға байлана алады, ядро жаңа қосылыстарды әр тізімге бөледі; `TcpListener::bind` тек мекенжайды қайта пайдалануды қосады, қайта іске қосылған сервер бастапқы портты тікелей қайтарып алу үшін арналады. `accept_unbound` тіркелмеген дескрипторды қайтарады, `accept` осы ядрода қабылдайды, `serve` орында тізбекті өңдейді, `serve_concurrent` әр қосылысқа осы ядрода ерек тапсырма туындайды. `mesh` мүмкіндігі қосылғанда, `serve_dispatch` байланбаған дескрипторды `SockCorePort`-қа тапсырады, орналасу саясаты оны ең жеңіл жүктемеге ие жұмыс ядросына жібереді.
- Тығыз ағын және басқармалы қабылдау: `TcpStream` бос кезде ядролық буфер ұстамайды, дескриптор, бөлісілетін драйвер мен пул иесі және міндетті емес қабылдау терезесі 128 байттан аз күйге сыйады. `recv_managed` драйвер пулынан блок жалдайды, `AsyncReadManaged::fill_buf` мен `consume` сол блокты тікелей оқиды, терезе босақай буфер қайтарылды.
- Қажеттілік бойынша нөлдік көшіру жазу: `AsyncWriteRent::write` әрқашана кәдімгі жіберу жолымен жүреді; `write_zc` нақты түрде нөлдік көшіруді таңдайды, жүк `SEND_ZC_THRESHOLD` (4096 байт) деңгейіне жеткенде драйвердің нөлдік көшіру жіберуіне береді, кішірек жүктер әлі де ядроға көшіріледі, кіші кадрлар үшін тіркеу мен толу қайтару функциясының шығынын төлеудің алдын алады.
- Нөл атомдық екі жартылық толық дуплекс: `split` `ReadHalf` пен `WriteHalf`-ты пайдалануға береді, бөліп бермеген де сипаттама санын арттырмайды; `into_split` екі иемдік жартыны ортақ сақшыны өзін ұстаған күйінде тапсырады, оқу мен жазу бір мезгілде жүре алады, дескриптор соңғы жарты жоқталғанда жабылады. `OwnedReadHalf::reunite` бір ағынның екі жартысын `TcpStream`-ге қайта біріктіріп, әлі пайдаланбаған қабылдау терезесін алып барады; ағын арасындағы жұптық қос жартылы `ReuniteError` қайтарады.

## Мүмкіндіктер бағдарламасы

| Мүмкіндік     | Күй   | Рөлі                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Тапсырмалы құрастыру | Мүмкіндіксіз | Жерлі байланыстыру, жалғану, тыңдау, бөлу және қабылдау-жіберу, [hio_mesh](https://docs.rs/hio_mesh)-ке тәуелсіз                          |
| `mesh`   | Тапсырмалы емес | `TcpListener::serve_dispatch` пен `TcpError::Mesh` қосылады, [hio_mesh](https://docs.rs/hio_mesh) тәуелділігі енгізіледі |

## Модуль құрылымы

- `src/lib.rs`: модуль декларациялары және crate тамыры қайта экспорттауы.
- `src/error.rs`: `TcpError` сәтсіз тармақтары `Net`, `Io`, `Closed`, `ManagedPending` және `Mesh`, сондай-ақ `std::io::Error`-ға айналдыру.
- `src/sock.rs`: `TcpSock` құрылымдаушысы және байланыстыру, жалғану ағыны.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` және үш қабылдау циклдері.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, басқармалы қабылдау терезесі және бейімді жіберу.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ішкі ортақ сақшы және `ReuniteError`.
- `examples/tcp_echo.rs`: қайта пайдалану тыңдау, тесу арқылы байланыстыру, бөлінген жартыларды қайталау және басқармалы оқудың толық демонстрациясы.

## Пайдалану мысалдары

Төмендегі толық орындалатын мысал `examples/tcp_echo.rs`-қа сәйкес:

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

## Жобалау тарихы

Сипаттама бір ғана рет тіркеле алады, бұл шектеу интерфейс пішінін анықтайды. `TcpSock`-тың `bind` өзін қабылдап қайтарады, байланған мәнді қайта байлау `InvalidInput` береді; `listen` мен `connect` дескрипторды мәне беру арқылы қабылдайды, шақырушы тапсырыс беруден кейін қолдана алмайды. Тесу үшін қажетті үш қадам қайта пайдалану параметрі, жерлі мекенжайды байлау, қарсы тарапқа жалғану ретінде бекітілді.

Тыңдайтын бір мекенжайға байланғанда, ядро жаңа қосылыстарды әртүрлі тізімдерге бөлуді қамтамасыз етеді, ядро арасындағы үлестіру бір дерек көшіруін тудырмайды. `accept_unbound` тіркелмеген дескрипторды қайтарады, орналасу саясаты сондықтан кез келген ядро қабылдамас бұрын мақсат мекенжайын көре алады; `serve_dispatch` дескрипторды тікелей жұмыс ядросына тапсырады, алдымен қабылдау ядросында тіркеп қайта көшіру қарымын жояды.

Ағын ядро буферлерін шынымен қажет болғанға дейін кейінге қалдырады. Басқарылатын қабылдау пул блоғымен бір рет оқуды жүзеге асырады, терезе деректері тұтынылған соң блоқ бірден қайтарылады, бос қосылыс блоқты иелемейді; кәдімгі оқу шақырушының буферін жалғау бойынша жүреді. Нөлдік көшіру жіберу жадыны тіркеуді және толуын күтуді қажет етеді, тұрақты шығын кіші жүктерге тигенде пайдасыз, `write_zc` сондықтан `SEND_ZC_THRESHOLD` бойынша нөлдік көшіру мен көшіру арасында ауысады; `AsyncWriteRent::write` осы ауысқа қатыспайды, әрқашана кәдімгі жіберу жолымен жүреді.

Бөлу тек бір ядро ішінде жүреді. Жалған жартысы сілтеме санатқышын ұстамайды; иелену жартысы `Rc` арқылы бір қорғаушыны бөліседі, соңғы жарты деструкцияланғанда синхронды түрде босатылады. Оқу, жазу бағыттары өзара тәуелсіз, бірақ дайындық қабатасында әр бағытта бір күтуші ғана сақталады, екі тапсырма бір бағытты бір мезетте күте алмайды. Қорғаушы `sock_drop` арқылы шақыру шіпараінде синхронды түрде аңқышты босатады, тапсырма бөлмейді, орындаушыға тәуелді емес, жады ағыны болмайды.
