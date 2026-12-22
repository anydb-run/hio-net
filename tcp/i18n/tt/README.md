[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio-ның TCP катламы. Ул [hio_net](https://docs.rs/hio_net) сокет нигезе өстендә сызыклы сокет төзүче, тыңлаучы, тоташтырылган агым һәм бүленгән ярты өлешләр тәкъдим итә, бәйләүне, тоташуны, кабул итүне һәм җибәрүне бер үзәкле вакыйгалар циклына җыя.

Интерфейс милек хокукына нигезләнеп эшләнгән: көйләү ысуллары төзүчене ашый һәм кайтара, `bind`, `listen`, `connect` дескрипторларны кыйммәт буенча ала, бүлеп алынган ике ярты өлеш бер үк дескрипторны уртак куллана һәм соңгы ярты өлеш деструкцияләнгәндә тоташуны яба. Шуның өчен бер сокет ике тапкыр теркәлми, ярты өлешләр арасында атомар санагыч та, йозак та кирәкми.

Ябуда ике юнәлеш бар: ачык `close().await` драйверның тәмамлануын көтә һәм ябу хатасын кайтара, деструктор исә `sock_drop` аша төп агымда нуль бүлү белән синхрон рәвештә хэндлне азат итә, вакыйга циклыны тоткарламый.

## Төп үзенчәлекләр

- Тишек ясау ысулындагы кабатланучы бәйләү: `TcpSock` `set_reuse_addr`, `set_reuse_port` аша кабатлану параметрларын куя, `bind` уңай тараф адресын ача һәм бәйли, `connect` алдән бәйле булган хэндл өстеннән турыдан-туры тоташа, уңай порт тоташудан алда да, аннан соң да үзгәрми. Бәйле булмаганда, `connect` һәр кандидат адрес өчен яңа хэндл ача, уңышсыз булганын башта синхрон рәвештә азат итә, аннары киләсенгә өлгерә; `connect_with` беренче йөкне кул алышу белән бергә чыгарга бирә, һәм барлык җиңү юлларында буферне кире кайтара.
- Ике режимлы тыңлау: `TcpListener::bind_reused` адресны да, портны да янә куллануны бер үк вакытта кабызып, берничә үзәкнең бер үк адресны бәйләвенә мөмкинлек бирә, ядро яңа тоташуларны аларның үз чиратларына бүлә; `TcpListener::bind` адресны янә куллануны гына кабыза, янәдән эшләтеп җибәрелгән серверның элекке портын турыдан-туры кире алуы өчен. `accept_unbound` әле теркәлмәгән дескриптор кайтара, `accept` аны хәзерге үзәктә үз карамагына ала, `serve` тоташуны урында эзмә-эз эшкәртә, `serve_concurrent` һәр тоташу өчен хәзерге үзәктә аерым бурыч барлыкка китерә. `mesh` үзенчәлеге кабызылганда, `serve_dispatch` бәйләнмәгән дескрипторны `SockCorePort`-ка тапшыра, урнаштыру стратегиясе аны йөке иң аз булган эшче үзәккә җибәрә.
- Компакт агым һәм идарә ителүче кабул итү: буш торганда `TcpStream` ядро буферларын тотмый; дескриптор, уртак кулланылучы драйвер белән пул иясе һәм бер теләсә нинди кабул итү тәрәзәсе 128 байттан да кечерәк халәткә сыя. `recv_managed` драйвер пулыннан блокны арендага ала, `AsyncReadManaged::fill_buf` һәм `consume` турыдан-туры шул блоктан укыйлар, тәрәзәдәге мәгълүмат укылып беткәч, ул кире кайтарыла.
- Кертәдән нуль күчәр язу: `AsyncWriteRent::write` һәрвакыт гадәти җибәрү юлыннан бара; `write_zc` ачык рәвештә нуль күчәр сайлый, йөк `SEND_ZC_THRESHOLD` (4096 байт) дәрәҗәсенә җиткәндә драйверның нуль күчәр җибәрүенә тапшыра, кечкенә йөкләр әле дә үзәккә күчә, кечкенә рамлар өчен теркәлү һәм тәмамланыш кире язуы чыгымыннән саклана.
- Атомар операцияләрсез ике ярты өлешле тулы дуплекс: `split` `ReadHalf` һәм `WriteHalf`ны бурычка бирә, бүлеп бирмәй һәм сылтама санагычын арттырмый; `into_split` уртак саклаучыны аерым тотучы ике милекче ярты өлешне кайтара, уку һәм язу бер үк вакытта бара ала, дескриптор соңгы ярты өлеш деструкцияләнгәндә ябыла. `OwnedReadHalf::reunite` бер үк агымның ике яртысын кире `TcpStream`-ка берләштерә һәм әле кулланылмаган кабул итү тәрәзәсен дә ала; агымнар арасында парлаштыру ике ярты өлешне үз эченә алган `ReuniteError` кайтара.

## Үзенчәлекләрне шартлы кабызу

| Үзенчәлек | Халәт | Бурычы |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Гадәти төзелеш | Үзенчәлекләрсез | Локаль бәйләү, тоташу, тыңлау, бүлү һәм кабул итү/җибәрү, [hio_mesh](https://docs.rs/hio_mesh)-ка бәйле түгел |
| `mesh` | Гадәти түгел | `TcpListener::serve_dispatch` һәм `TcpError::Mesh` өсти, [hio_mesh](https://docs.rs/hio_mesh) бәйләнешен кертә |

## Модульләр төзелеше

- `src/lib.rs`: модуль игъланнары һәм crate тамырының янә экспортлары.
- `src/error.rs`: `TcpError`ның `Net`, `Io`, `Closed`, `ManagedPending` һәм `Mesh` хата тармаклары, шулай ук `std::io::Error`-га үзгәртү.
- `src/sock.rs`: `TcpSock` төзүче, бәйләү һәм тоташу агымнары.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` һәм кабул итү циклларының өч төре.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, идарә ителүче кабул итү тәрәзәсе һәм адаптив җибәрү.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, эчке уртак саклаучы һәм `ReuniteError`.
- `examples/tcp_echo.rs`: янә куллану белән тыңлау, тишек ачу өчен бәйләү, бүленгән ярты өлешләр аша эхолау һәм идарә ителүче укуның тулы демонстрациясе.

## Куллану мисалы

Түбәндәге тулы, эшләп куярга мөмкин мисал `examples/tcp_echo.rs` файлына туры килә:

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

## Проектлау нигезләре

Дескрипторны бер генә тапкыр теркәргә мөмкин, бу чикләү интерфейс формасын билгели. `TcpSock`ның `bind` ысуы үзен ашый һәм кайтара, бәйләнгән кыйммәтне янәдән бәйләү `InvalidInput` бирә; `listen` һәм `connect` дескрипторны кыйммәт буенча ала, шуңа күрә чакыручы тапшырганнан соң аны куллана алмый. Тишек ачу өчен кирәкле өч адым янә куллану параметрларын кую, локаль адресны бәйләү һәм каршы якка тоташу тәртибенә беркетелгән.

Тыңлаучылар бер үк адресны бәйләгәндә, яңа тоташуларны төрле чиратларга бүлеүне ядро башкара, үзәкләр арасында йөкне бүлешү бер тапкыр да мәгълүмат күчерүне таләп итми. `accept_unbound` әле теркәлмәгән дескриптор кайтара, шуңа күрә урнаштыру стратегиясе теләсә нинди үзәк аны карамагына алганчы ук максат адресын күрә ала; `serve_dispatch` дескрипторны турыдан-туры эшче үзәккә тапшыра, башта кабул итүче үзәктә теркәп, аннан соң күчерү йөрүеннән коткара.

Агым үзәк буферларын чыннан да кирәк булганчыга кадәр соңга калдыра. Үзәкләнгән алу пул блоклары белән бер укылуны ташый, тереза кулланып бетерелгәч тирәгә бирелә, буш тоташмалар блок алмый; гадәти укыу саеручы буферен кире кабулавын дәвам итә. Нуль күчәр җибәрү тискәле теркәлү һәм тәмамланышны көтүне таләп итә, даимый чыгым кечкенә йөкләр өчен оңгырмасыз, `write_zc` шуңа күрә `SEND_ZC_THRESHOLD` буенча нуль күчәр һәм күчәр арасында сайлый; `AsyncWriteRent::write` шуңа катнашмый, һәрвакыт гадәти җибәрү юлыннан бара.

Аеру бары тик бер үзәк эчендә генә бара. Сирәкләнгән яры ишара санын тотмый; иялек яры `Rc` аша бер сакчыны уртак куллана, соңгы яр җимерелгәч синхрон рәвештә азат итә. Уку, язу юнәлешләре үз-үзлегенә бәйсез, әмма әзерлек катламы һәр юнәлеш өчен бары тик бер көтеп торучыны саклый, ике эш бер юнәлештә бер үк вакытта көтеп торырга алмый. Сакчы `sock_drop` аша чакыру агымында синхрон рәвештә хэндлне азат итә, эш бүлми, үрештергечкә бәйле түгел, һәм агып китми.
