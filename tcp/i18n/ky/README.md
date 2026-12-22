[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio'дун TCP катламы. Ал [hio_net](https://docs.rs/hio_net) сокет негизинин үстүндө сызыктуу сокет конструкторун, күзөтүүчүнү, байланышкан агымды жана бөлүнгөн жарым бөлүктөрдү камсыз кылып, байлоону, байланыштууну, кабыл алууну жана жөнөтүүнү бир ядролуу окуя циклине топтойт.

Интерфейстер ээлик боюнча долбоорлонушкан: конфигурация ыкмалары конструкторду алып кайтарып берет, `bind`, `listen`, `connect` башкармачаларды маани боюнча өткөрөт, бөлүнгөн эки жарым бөлүк бир эле деSCRIPTOR'ду бөлүшүп, акыркы жарым бөлүк жок болгондо байланышты жабышат. Ошондуктан бир сокет эки жолу катталбайт, жарым бөлүктөрдүн ортосунда атомдук саноо же блок колдонулбайт.

Жабуу эки жол менен иштейт: так `close().await` драйвердин иши аяктаганын күтүп, жабуу катасын кайтарат; бузуу болсо `sock_drop` аркылуу башкы кычкылдамада нөл бөлүү менен синхрондуу түрдө буйрутманы бошотуп, окуя циклин тоспогондой болот.

## Негизги өзгөчөлүктөр

- Кесүүчүлүк түрдөгү кайра колдонуу байлам: `TcpSock` `set_reuse_addr`, `set_reuse_port` менен кайра колдонуу опцияларын орнотот, `bind` жергиликтүү адресди ачып байлайт, `connect` байланган буйрутмада түздөн-туз туташат, жергиликтүү порт туташуудан мурунда жана кийин өзгөрбөйт. Байланбаганда, `connect` талапкер адресдер боюнча кезек менен жаңы буйрутмаларды ачат, кеткен кетимсинин артынан алгач синхрондуу бошотуп, кийинкиге аракет кылат; `connect_with` биринчи жүктөмөнү кол бериш менен алып чыгарат жана бардык кеткен жолдордо буферди кайтарат.
- Эки режимдүү күзөтүү: `TcpListener::bind_reused` дарек жана порт кайра колдонууну бир учурда иштетет, бир нече ядро бир эле адреске байлана алат, ядро жаңы байланыштарды ар биринин кезегине бөлүштүрөт; `TcpListener::bind` дарек кайра колдонууну гана иштетет, кайра башталган сервер баштапкы портту түз алып келүү үчүн. `accept_unbound` катталбаган башкармачаны кайтарат, `accept` бул ядродо кабыл алат, `serve` жеринде түз иштетет, `serve_concurrent` ар бир байланыш үчүн бир ядролук тапшырманы жаратат. `mesh` өзгөчөлүгү иштелгенде, `serve_dispatch` байланбаган башкармачаны `SockCorePort`'ко өткөрөт, жайгаштыруу стратегиясы эң жеңил иштеген иш ядросуна жөнөтөт.
- Тыгыз агым жана башкарылган кабыл алуу: `TcpStream` боштукта ядро буферин кармоойт, башкармача, бөлүшүлгөн драйвер жана коллекция ээси жана милдеттүү эмес кабыл алуу терезеси 128 байттан ашпай турган абалга жайгашат. `recv_managed` драйвер коллекциясынан блок алат, `AsyncReadManaged::fill_buf` жана `consume` түздөн-түз ошол блоктон окуйт, терезе бошоткондо кайтарат.
- Керек болгондо нөл-копия жазуу: `AsyncWriteRent::write` ар дайым кадимки жөнөтүү жолу менен иштейт; `write_zc` так нөл-копияны тандоо менен, жүктөм `SEND_ZC_THRESHOLD` (4096 байт) жеткенде драйвердин нөл-копия жөнөтүүсүнө өткөрөт, кичине жүктөмдөр дагы эле ядрого копияланат, кичинекай кадрлар үчүн каттоо жана аяктоо колбээктин баасын төлөөдөн сактануу үчүн.
- Нөлдүк атомдук эки жарым толук дуплекс: `split` `ReadHalf` жана `WriteHalf` унайт, бөлмө жаткырбайт жана саноо кобушун көбөйтпөйт; `into_split` бөлүшүлгөн коргоочуну картай турган эки ээлик жарым бөлүгүн чыгарат, окуу жана жазуу бир учурда жүрөт, башкармача акыркы жарым бөлүк жок болгондо жабылат. `OwnedReadHalf::reunite` бир эле агымдын эки жарым бөлүгүн `TcpStream`'ге бириктирет жана колдонулбаган кабыл алуу терезесин алып келет; агым аралык жупташуу эки жарым бөлүктүү `ReuniteError` кайтарат.

## Өзгөчөлүк жетектөө

| Өзгөчөлүк     | Абаалы   | Кызматы                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Терс курулуш | Өзгөчөлүктүү эмес | Жергиликтүү байлоо, байланыш, күзөтүү, бөлүү жана жөнөтүү/кабыл алуу, [hio_mesh](https://docs.rs/hio_mesh)'төн көз каранды эмес                          |
| `mesh`   | Терс эмес | `TcpListener::serve_dispatch` жана `TcpError::Mesh` кошулат, [hio_mesh](https://docs.rs/hio_mesh) көз карандылыгы кирет |

## Модул түзүлүшү

- `src/lib.rs`: модул аныктоолору жана crate тамынан кайра экспорт.
- `src/error.rs`: `TcpError`'нун ийгиликсиз бутагы `Net`, `Io`, `Closed`, `ManagedPending` жана `Mesh`, ошондой эле `std::io::Error`'го өтүү.
- `src/sock.rs`: `TcpSock` конструктору жана байлоо, байланыш агымы.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` жана үч кабыл алуу цикли.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, башкарылган кабыл алуу терезеси жана адептеген жөнөтүү.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ички бөлүшүлгөн коргоочу жана `ReuniteError`.
- `examples/tcp_echo.rs`: кайра колдонуу күзөтүү, тешик каюу байлоо, жарым бөлүк эхо жана башкарылган окуунун толук демосу.

## Колдонуу мисалдары

Төмөндөгү толук иштүү мисал `examples/tcp_echo.rs`'ка туура келет:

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

## Долбоорлук фон

ДеSCRIPTOR бир гана жолу катталышы мүмкүн, бул чектөө интерфейс формасын аныктайт. `TcpSock`'түн `bind` өзүн алып кайтарып берет, байланган маани кайра байланса `InvalidInput` берет; `listen` жана `connect` башкармачаны маани боюнча алып кетишет, чакыруучу өткөрүп бергенден кийин колдоого албайт. Тешик каюу үчүн керек болгон үч кадам кайра колдонуу опциясы, жергиликтүү адресди байлоо жана карама-каршы тарап менен байланышуу катары бекемделет.

Күзөтүүчү бир эле адреске байланганда, ядро жаңы байланыштарды ар түрдүү кезектерге бөлүштүрүүнү камсыз кылат, ядролор аралык бөлүштүрүү бир жолу маалымат көчүрүү чыгымын чыгарбайт. `accept_unbound` катталбаган башкармачаны кайтарат, жайгаштыруу стратегиясы каалаган ядро кабыл алганга чейин максат адресин көрө алат; `serve_dispatch` башкармачаны түздөн-түз иш ядросуна өткөрөт, кабыл алуучу ядродо каттоодон кийин көчүрүүнү жокко чыгарат.

Акын ядро буферин чындыгында керек болгонго чейин кечиктирет. Башкарылган кабыл алуу жуп блогу менен бир жолку окууну ташылат, терезе аяктаганда дароо кайтарат, бош туташуу блоктарды ээлебейт; кадимки окуу чакыруучунун буферин кайра колдонуп улантылат. Нөл-копия жөнөтүү жадатты каттоону жана аяктоону күтүүнү талап кылат, туруктуу чыгымдар кичине жүктөмдөргө түшсө арзан эмес, ошондуктан `write_zc` нөл-копия менен копиялоо ортосунда `SEND_ZC_THRESHOLD` боюнча алмаштырат; `AsyncWriteRent::write` ошол алмашууга катышпайт, ар дайым кадимки жөнөтүү менен иштейт.

Бөлүү бир ядронун ичинде гана болот. Сунуш жарымы референция эсепти ээлебейт; мülк ээлиги жарымы `Rc` аркылуу бир сактагычты бөлүштүрөт, акыркы жарым бузулганда синхрондуу бошотулат. Окуу, жазуу багыттары бири-биринен көз карандысыз, бирок даярдык деңгээлинде ар бир багытта бир гана күтүүчү сакталат, эки жобо бир багытты бир убакта күтө албайт. Сактагыч `sock_drop` аркылуу чакыруучу кычкылдамада синхрондуу түрдө буйрутманы бошотуп, жоболорду бөлбөйт, аткаруучуга көз каранды эмес жана агып чыкпайт.
