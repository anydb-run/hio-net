[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Қабати TCP дар hio. Дар асоси сохтори сокетҳои [hio_net](https://docs.rs/hio_net) сохтброни пайдарпаии сокетҳо, гӯшкунандагон, ҷараёнҳои пайвастшуда ва нимҳиссаҳои тақсимшударо пешниҳуд мекунад, ки пайвасти, пайванди, гирифт ва фиристоданро дар ҳалқаи ягонаи ҳодисаҳо дар як ядро ҷамъ мекунад.

Интерфейс дар асоси хосият тарҳрезӣ шудааст: усулҳои танзимкунанда сохтбронро истеъмол карда бармегардонанд, `bind`, `listen`, `connect` дастгоҳҳоро бо қимат мегузаронанд, ду нимҳиссаи тақсимшуда як мураҷиъаро тақсим мекунанд ва вақте охирин нимҳисса вайрон шавад, пайванд пӯшида мешавад. Бинобар ин, як сокет ду маротиба сабт намешавад, байни нимҳиссаҳо ҳам ҳисобкунии атомӣ ё қулф лозим нест.

Пӯшидан ду масир дорад: `close().await`-и возеҳ то анҷом ёфтани амалиёти драйвер интизор мешавад ва хатои пӯшиданро бармегардонад, вале деструктор тавассути `sock_drop` дескрипторро дар риштаи асосӣ, бе ягон ҷудокунии хотира ва ба таври синхронӣ озод мекунад, бидуни он ки ҳалқаи рӯйдодҳоро банд кунад.

## Хусусиятҳои асосӣ

- Бастани такроркорӣ бо усули hole punching: `TcpSock` бо `set_reuse_addr` ва `set_reuse_port` параметрҳои истифодаи такрориро танзим мекунад, `bind` дескриптор мекушояд ва онро ба суроғаи маҳаллӣ мебандад, `connect` тавассути дескриптори аллакай басташуда бевосита пайвастшавиро барқарор мекунад ва порти маҳаллӣ пеш ва пас аз пайвастшавӣ тағйир намеёбад. Вақте ки дескриптор баста нашудааст, `connect` барои ҳар суроғаи номзад дескриптори нав мекушояд; агар кӯшиш ноком шавад, аввал ҳамон дескриптор ба таври синхронӣ озод карда мешавад ва пас суроғаи навбатӣ санҷида мешавад. `connect_with` имкон медиҳад, ки бори аввалин ҳамроҳи дастфишӯрӣ фиристода шавад, ва буферро дар ҳамаи масирҳои нокомӣ бармегардонад.
- Гӯшкунии дунавъа: `TcpListener::bind_reused` ҳам адрес ва ҳам пorti такрорро фаъол мекунад, ядроҳои зиёд метавонанд ба як адрес пайваст шаванд, ядро пайвандҳои навро ба навҳои худ ҷудо мекунад; `TcpListener::bind` танҳо такрори адресро фаъол мекунад, то сервери барқароршуда порти аслӣро боз гирад. `accept_unbound` дастгоҳи сабт нашударо бармегардонад, `accept` дар ядраи ҷорӣ ба қобилият мерасад, `serve` ҷойи худ ҷараённок мекунад, `serve_concurrent` барои ҳар пайванд як вазифаро дар ядраи ҷорӣ мекушояд. Бо фаъолшавии хусусияти `mesh`, `serve_dispatch` дастгоҳи сабт нашударо ба `SockCorePort` супорад, ки сиёсати ҷойгиркунӣ онро ба ядраи кории камбозор мефиристад.
- Ҷараёни ихтисоршуда ва гирифтани бандӣ: `TcpStream` ҳангоми бекорӣ буferи ядро надорад, дастгоҳ, драйвери тақсимшуда ва соҳиби пул ва як пастрои интихобии гирифт дар ҳолати камтар аз 128 байт ҷамъ шудаанд. `recv_managed` блокро аз пули драйвер иҷора мегирад, `AsyncReadManaged::fill_buf` ва `consume` бевосита дар ҳамон блок мехонанд, вақте пастро холӣ шуд, онро бармегардонад.
- Навиштани бе нусхабардорӣ ба талабот: `AsyncWriteRent::write` ҳамеша аз масири оддии фиристодан истифода мебарад; `write_zc` бе нусхабардориро ба таври возеҳ интихоб мекунад ва вақте ки бор ба `SEND_ZC_THRESHOLD` (4096 байт) мерасад, онро ба фиристодани бе нусхабардории драйвер месупорад; борҳои хурдтар ҳанӯз ба ядро нусхабардорӣ мешаванд, то барои кадрҳои хурд аз хароҷоти сабт ва даъвати бозгаштии анҷомёбӣ канорагирӣ шавад.
- Ду-нимҳиссаи пурмуомамо бо нулӣ-атомӣ: `split` `ReadHalf` ва `WriteHalf`-ро иҷора мекунад, на ҷудокунад ва на ҳисоби ишораатро зиёд накунад; `into_split` ду нимҳиссаи хосиятӣ супорад, ки ҳар яке муҳофизи тақсимшударо дорад, хондан ва навиштан ҳамзамон имкон доранд, дастгоҳ вақте охирин нимҳисса вайрон шавад пӯшида мешавад. `OwnedReadHalf::reunite` ду нимҳиссаи ҳамон ҷараёнро ба `TcpStream` бармегардонад ва пастрои нагирифташударо бо бармегирад; ҷуфтшавии байни ҷараёнҳо `ReuniteError`-ро бо ду нимҳисса бармегардонад.

## Танзими хусусиятҳо

| Хусусият | Вазъият | Таъсир |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Сохтнокни иловагӣ | Бе хусусият | Пайвасти, пайванди, гӯшкуни, тақсим ва гирифт-фиристоди маҳаллӣ, вобастагӣ ба [hio_mesh](https://docs.rs/hio_mesh) нест |
| `mesh` | Не иловагӣ | Иловакунии `TcpListener::serve_dispatch` ва `TcpError::Mesh`, воридкунии вобастагӣ ба [hio_mesh](https://docs.rs/hio_mesh) |

## Сохтори модулҳо

- `src/lib.rs`: эълони модулҳо ва бозбардории решаи crate.
- `src/error.rs`: шохаҳои хатои `TcpError` — `Net`, `Io`, `Closed`, `ManagedPending` ва `Mesh`, инчунин гузариш ба `std::io::Error`.
- `src/sock.rs`: сохтброни `TcpSock` ва раванди пайваст ва пайванд.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` ва се навъи ҳалқаи қабул.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, пастрои гирифтаи бандӣ ва фиристоди мусоид.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, муҳофизи дохилии тақсимшуда ва `ReuniteError`.
- `examples/tcp_echo.rs`: намоиши пурраи гӯшкунии такрорӣ, пайвасти сӯрохӣ, баргардони ҷавоб бо нимҳиссаҳои тақсимшуда ва хондани бандӣ.

## Намунаи истифода

Намунаи пурраи иҷрошавандаи зер мувофиқи `examples/tcp_echo.rs` мебошад:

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

## Заминаи тарҳрезӣ

Мураҷиъ танҳо як маротиба сабт мешавад, ин маҳдудият шакли интерфейсро муайян мекунад. `bind`-и `TcpSock` худро истеъмол карда бармегардонад, қимати пайвастшуда агар дубора пайваст шавад `InvalidInput` медиҳад; `listen` ва `connect` дастгоҳро бо қимат мегиранд, ҷони коркардкунанда баъд аз супоридан онро истифода наметавонад. Се қадаме ки барои сӯрох лозим аст, ба имконияти такрор, пайвасти адреси маҳаллӣ ва пайвасти ҷанбе табдил ёфтааст.

Вақте гӯшкунанда ба як адрес пайваст мешавад, ядро масъули ҷудокунии пайвандҳои нав ба навҳои гуногун аст, тақсимот байни ядроҳо ҳеҷ гузариши маълумотро ба амал намеорад. `accept_unbound` дастгоҳи сабт нашударо бармегардонад, бинобар ин сиёсати ҷойгиркунӣ пеш аз он ки ядраи ягон гирифта бошад, метавонад адреси ҳадафро бинад; `serve_dispatch` дастгоҳро бевосита ба ядраи корӣ супорад, ки сафари аввал сабт дар ядраи гирифт ва сипас интиқолро нест мекунад.

Ҷараён ҷудокунии буферҳои ядроро то вақте, ки онҳо воқеан лозим шаванд, ба таъхир меандозад. Қабули идорашаванда бо блоки ҳавз як амалиёти хонданро иҷро мекунад; баъд аз пурра истеъмол шудани тиреза блок фавран баргардонида мешавад ва пайвастҳои бекор ягон блокро ишғол намекунанд; хондани оддӣ буфери даъваткунандаро ба қарз гирифтан идома медиҳад. Фиристодани бе нусхабардорӣ сабти хотира ва интизории анҷомёбиро талаб мекунад, аз ин рӯ хароҷоти собит барои борҳои хурд муносиб нест; бинобар ин `write_zc` мувофиқи `SEND_ZC_THRESHOLD` байни фиристодани бе нусхабардорӣ ва нусхабардорӣ гузариш мекунад; `AsyncWriteRent::write` дар ин гузариш иштирок намекунад ва ҳамеша аз масири оддии фиристодан истифода мебарад.

Тақсимшавӣ танҳо дар дохили як ядро рӯй медиҳад. Нимҳои қарзгиранда шуморандаи истинодҳоро нигоҳ намедоранд; нимҳои дорои моликият як нигоҳбонро тавассути `Rc` муштарак истифода мебаранд ва ҳангоми нобудсозии охирин ним нигоҳбон ба таври синхронӣ озод карда мешавад. Самтҳои хондан ва навиштан аз ҳамдигар мустақиланд, аммо қабати омодагӣ барои ҳар самт танҳо як интизорро нигоҳ медорад ва ду вазифа наметавонанд ҳамзамон як самтро интизор шаванд. Нигоҳбон тавассути `sock_drop` дескрипторро дар риштаи даъваткунанда ба таври синхронӣ озод мекунад: вазифа ҷудо намекунад, ба иҷрокунанда вобаста нест ва ба гумшавии захираҳо оварда намерасонад.
