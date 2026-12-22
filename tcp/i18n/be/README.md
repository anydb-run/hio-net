[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Узровень TCP для hio. Паверх сокетнай асновы [hio_net](https://docs.rs/hio_net) ён прапануе лінейны будаўнік сокетаў, праслухоўвальнік, падлучаны паток і падзеленыя паловы, аб’ядноўваючы прывязку, падключэнне, прыём і адпраўку ў адноядравым цыкле падзей.

Інтэрфейс пабудаваны вакол валодання: метады канфігурацыі спажываюць будаўнік і вяртаюць яго, `bind`, `listen` і `connect` перадаюць дэскрыптар па значэнні, дзве паловы пасля падзелу выкарыстоўваюць адзін і той жа дэскрыптар і закрываюць злучэнне пры знішчэнні апошняй паловы. Таму адзін і той жа сокет ніколі не рэгіструецца двойчы, а паміж паловамі не патрабуюцца атамарныя лічыльнікі або блакіроўкі.

Замыканне мае два шляхі: яўнае `close().await` чакае завяршэння драйверам і вяртае памылку закрыцця, дэструктар жэ праз `sock_drop` у асноўным паволі сінхронна вызваляе рукі без алокацыі, не блакіруючы цыкл падзеяў.

## Асноўныя асаблівасці

- Празбіванцкае пераўжыванне прывязкі: `TcpSock` наладавае опцыі пераўжывання праз `set_reuse_addr` і `set_reuse_port`, `bind` адкрывае і прывязвае лакальны адрас, `connect` злучаецца непасрэдна па ўжо прывязанай рукі — лакальны порт застаецца нязменным і да, і пасля злучэння. Калі прывязка не выканана, `connect` па чарзе адкрывае новыя рукі па кандыдатых-адрасах, кожную няўдалую спробу сінхронна вызваляе перад наступнай; `connect_with` перадае першую нагрузку разам з рукісцем і вяртае буфер на ўсіх шляхах няўдачы.
- Двухрэжымнае праслухоўванне: `TcpListener::bind_reused` адначасова ўключае паўторнае выкарыстанне адраса і порта, таму некалькі ядраў могуць прывязвацца да аднаго і таго ж адраса, а ядро размяркоўвае новыя злучэнні па іх уласных чэргах; `TcpListener::bind` уключае толькі паўторнае выкарыстанне адраса, каб перазапушчаны сервер мог адразу вярнуць сабе ранейшы порт. `accept_unbound` вяртае яшчэ не зарэгістраваны дэскрыптар, `accept` перадае яго пад кіраванне бягучага ядра, `serve` апрацоўвае злучэнні паслядоўна на месцы, а `serve_concurrent` стварае асобную задачу на бягучым ядры для кожнага злучэння. Пры ўключанай магчымасці `mesh` `serve_dispatch` перадае непрывязаны дэскрыптар у `SockCorePort`, а палітыка размяшчэння накіроўвае яго на рабочае ядро з найменшай нагрузкай.
- Кампактны паток і кіраваны прыём: калі `TcpStream` простойвае, ён не валодае буферамі ядра; дэскрыптар, агульныя драйвер і ўладальнік пула, а таксама неабавязковае акно прыёму змяшчаюцца ў стане памерам менш за 128 байтаў. `recv_managed` арэндуе блок з пула драйвера, а `AsyncReadManaged::fill_buf` і `consume` чытаюць непасрэдна з гэтага блока; як толькі акно прачытана да канца, блок адразу вяртаецца.
- Запіс без капіравання паводле патрэбы: `AsyncWriteRent::write` заўсёды ідзе звычайным шляхам адпраўкі; `write_zc` яўна выбірае запіс без капіравання — калі нагрузка дасягае `SEND_ZC_THRESHOLD` (4096 байтаў), яна перадаецца запісам без капіравання ў драйверы, меншыя нагрузкі ўсё яшчэ капіруюцца ў ядро, каб пазбегнуць выдаткаў на рэгістрацыю і зваротныя выклікі завяршэння для малых кадраў.
- Поўнадуплексны падзел на дзве паловы без атамарных аперацый: `split` вяртае запазычаныя `ReadHalf` і `WriteHalf`, не вылучаючы памяць і не павялічваючы лічыльнік спасылак; `into_split` аддае дзве паловы з валоданнем, кожная з якіх трымае агульны ахоўны аб’ект, чытанне і запіс могуць выконвацца адначасова, а дэскрыптар зачыняецца пры знішчэнні апошняй паловы. `OwnedReadHalf::reunite` зноў аб’ядноўвае дзве паловы аднаго патока ў `TcpStream` і пераносіць у яго яшчэ не спажытае акно прыёму; пры спробе аб’яднаць паловы розных патокаў вяртаецца `ReuniteError` з абедзвюма паловамі.

## Умоўнае ўключэнне магчымасцей

| Магчымасць | Стан | Прызначэнне |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Прадвызначаная зборка | Без магчымасцей | Лакальная прывязка, падключэнне, праслухоўванне, падзел, прыём і адпраўка без залежнасці ад [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh` | Не ўключана па змаўчанні | Дадае `TcpListener::serve_dispatch` і `TcpError::Mesh`, уводзіць залежнасць ад [hio_mesh](https://docs.rs/hio_mesh) |

## Структура модуля

- `src/lib.rs`: аб’яўленні модуляў і паўторныя экспарты з каранёвага модуля крэйта.
- `src/error.rs`: варыянты памылак `TcpError` — `Net`, `Io`, `Closed`, `ManagedPending` і `Mesh`, а таксама ператварэнне ў `std::io::Error`.
- `src/sock.rs`: будаўнік `TcpSock` і працэдуры прывязкі ды падключэння.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` і тры цыклы прыняцця злучэнняў.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, кіраванае акно прыёму і адаптыўная адпраўка.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, унутраны агульны ахоўны аб’ект і `ReuniteError`.
- `examples/tcp_echo.rs`: поўная дэманстрацыя праслухоўвання з паўторным выкарыстаннем, прывязкі для прабіцця, эха з выкарыстаннем падзеленых палоў і кіраванага чытання.

## Прыклад выкарыстання

Наступны поўны прыклад, які можна запусціць, адпавядае `examples/tcp_echo.rs`:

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

## Падставы праектавання

Дэскрыптар можна зарэгістраваць толькі адзін раз, і гэта абмежаванне вызначае форму інтэрфейса. `bind` у `TcpSock` спажывае аб’ект і вяртае яго; паўторная прывязка ўжо прывязанага значэння дае `InvalidInput`; `listen` і `connect` забіраюць дэскрыптар па значэнні, таму пасля перадачы выклікаючы код больш не можа ім карыстацца. Тры крокі, неабходныя для прабіцця, замацаваны ў выглядзе ўстаноўкі опцый паўторнага выкарыстання, прывязкі лакальнага адраса і падключэння да процілеглага боку.

Калі праслухоўвальнікі прывязаны да аднаго адраса, ядро размяркоўвае новыя злучэнні па розных чэргах, таму размеркаванне нагрузкі паміж ядрамі не патрабуе ніводнага перамяшчэння даных. `accept_unbound` вяртае яшчэ не зарэгістраваны дэскрыптар, таму палітыка размяшчэння можа ўбачыць мэтавы адрас да таго, як любое ядро возьме яго пад кіраванне; `serve_dispatch` непасрэдна перадае дэскрыптар рабочаму ядру, выключаючы прамежкавы цыкл рэгістрацыі на прымаючым ядры з наступнай міграцыяй.

Патока адкладвае буферы ядра да сапраўднай неабходнасці. Управяваемае атрымванне выкарыстоўвае блакі пула для аднаго чытання, акно павяртае іх адразу пасля спажывання, нязменныя падключэнні не заўважаюць блакоў; звычайнае чытанне працягвае карыстацца буферам выклікатэля. Запіс без капіравання патрабуе рэгістрацыі памяці і чакання завяршэння, фіксаваныя выдаткі на малых нагрузках неапраўданыя, таму `write_zc` перамяжаецца паміж запісам без капіравання і капіраваннем паводле `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` не ўдзельнічае ў гэтым пераключэнні і заўсёды ідзе звычайным шляхам адпраўкі.

Разбітка адбываецца толькі ў межах аднаго ядра. Заёмная паўчыста не трымае лічыльнік ссылак; уласніцкая паўчыста дзяліць аднаго ахоўніка праз `Rc`, апошняя паўчыста пры дэструкцыі сінхронна вызваляе яго. Напрамкі чытання і запісу незалежныя, але ў слаёў гатоўнасці для кожнага напрамку трымаецца толькі адзін чакальнік, два заданні не могуць адначасова чакаць адно і тое ж напрамкі. Ахоўнік праз `sock_drop` вызваляе рукі сінхронна на паволі выклікаючым, не стварае задач, не залежыць ад выканаўцы і не ўцякае.
