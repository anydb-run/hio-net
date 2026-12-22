[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio-ի TCP շերտը։ [hio_net](https://docs.rs/hio_net) սոկետների հիմքի վրա այն ընձեռում է գծային սոկետների կառուցիչ, մեկնաբանիչ, միացված հոսք ու բաժանված կեսեր՝ կապելը, միացնելը, ընդունելը և ուղարկելը հավաքելով մեկ միկրոշերտի իրադարձային ցիկլում։

Ինտերֆեյսը սեփականատիրության տրամաբանությամբ է դիզայնված։ Հարուցման մեթոդները սպառում և վերադարձնում են կառուցիչը, `bind`-ը, `listen`-ը, `connect`-ը ձեռոցիքները արժեքով են փոխանցում, բաժանված երկու կեսերը կիսում են նույն վերլուծիչը, և միացումը բացվում է, երբ վերջին կեսը փախցվում է։ Նույն սոկետը հետևաբար երկու անգամ չի գրանցվում, կեսերի միջև ատոմային հաշվիչ կամ փական անհրաժեշտ չէ։

Անջատումը ունի երկու ուղիներ. զգալի `close().await`-ը սպասում է դրայվերի ավարտին և վերադարձնում անջատման սխալը, իսկ դեստրուկտորը `sock_drop`-ի միջոցով գլխավոր թред-ում զրո վիճակմամբ սինխրոն ազատում է հաշվիչը՝ չարգելելով իրադարձությունների ցիկլը։

## Հիմնական առանձնահատկություններ

- Խփումային վերաօգտագործման կապում. `TcpSock`-ը `set_reuse_addr` և `set_reuse_port`-ով հայտարարում է վերաօգտագործման տարբերանքներ, `bind`-ը բացում և կապում է տեղական հասցեն, `connect`-ը անմիջականորեն կապվում է արդեն կապված հաշվիչի վրա, տեղական շրջագիծը չի փոխվում կապից առաջ և հետո։ Անկապված դեպքում `connect`-ը թերական հասցեները մեկ առ մեկ բացում է նոր հաշվիչներ, ձախողվածը սկզբում սինխրոն ազատվում է, ապա փորձվում է հաջորդը. `connect_with`-ը առաջին բեռը հաշմանդիրի հետ միասին դուրս է բերում և բոլոր ձախողման ուղիներում վերադարձնում զանգվածատարը։
- Երկու ռեժիմի մեկնաբանում՝ `TcpListener::bind_reused`-ը միաժամանակ թելադրում է հասցեի և կայանի օգտագործումը, մի քանի միկրոշերտեր կարող են կապվել նույն հասցեին, միջուկը նոր միացումները բաշտում է իրենց ցուցակներում։ `TcpListener::bind`-ը թելադրում է միայն հասցեի օգտագործումը, որպեսզի վերագործարկվող սերվերը ուղղակի վերցնի իր սկզբնական կայանը։ `accept_unbound`-ը վերադարձնում է դեռևս չգրանցված ձեռոցիք, `accept`-ը ընդունում է իր միկրոշերտում, `serve`-ը հաջորդական մշակում է տեղում, `serve_concurrent`-ը յուրաքանչյուր միացման համար մեկ խնդիր է ստեղծում իր միկրոշերտում։ `mesh` առանձնահատկությունը ակտիվացնելիս `serve_dispatch`-ը չկապված ձեռոցիքը փոխանցում է `SockCorePort`-ին, իսկ տեղավորման ռազմավարությունն ուղարկում է ամենաթեթև բեռի խմբաշերտի միկրոշերտին։
- Կարճ հոսք ու հսկվող ընդունում՝ `TcpStream`-ը պարապույտ վիճակում չի պահում միջուկի հաշվարար, ձեռոցիքը, ընդհանուր գրավորն ու պուլի սեփականատերը, ինչպես նաև տարաձայն ընդունման պատուհանը բավարարվում են 128 բայթից քիչ վիճակով։ `recv_managed`-ը շինծորում է բլոկ գրավորի պուլից, `AsyncReadManaged::fill_buf`-ը և `consume`-ը ուղղակի կարդում են այդ բլոկից, պատուհանը դատարկվելուց հետո անմիջապես վերադարձվում է։
- Ըստ անհրաժեշտության զրո ցեղման գրում. `AsyncWriteRent::write`-ը միշտ գնում է սովորական ուղարկման ուղիով, `write_zc`-ը զգալի ընտրում է զրո ցեղման, իսկ երբ բեռը հասնում է `SEND_ZC_THRESHOLD`-ի (4096 բայթ), հանձնում է դրայվերի զրո ցեղման ուղարկմանը. ավելի փոքր բեռները շարունակում են ցեղանվում ժապավենի մեջ, խուսափելով փոքր շրջանների համար գրանցման և ավարտի հետադար�ի հաշվարկի ծախսերից։
- Զրո ատոմային, երկու կեսի ամբողջական բիդիրեկցիոնալ՝ `split`-ը փոխարկում է `ReadHalf` և `WriteHalf`, չի ապահովում նոր տարածք, չի ավելացնում ցուցիչների հաշվիչը։ `into_split`-ը տալիս է երկու սեփականատիրական կես, որոնք յուրաքանչյուրը կիրառում են ընդհանուր պաշտպանը, ընթերցումն ու գրումը կարող են միաժամանակ կատարվել, ձեռոցիքը բացվում է, երբ վերջին կեսը փախցվում է։ `OwnedReadHalf::reunite`-ը նույն հոսքի երկու կեսերը միավորում է հետ `TcpStream`-ի մեջ և տանում է դեռևս անօգտագործված ընդունման պատուհանը։ Հոսքերի միջև զույգավորման դեպքում վերադարձվում է `ReuniteError` երկու կեսերով։

## Առանձնահատկությունների դեղնաբաշխում

| Առանձնահատկություն | Կարգավիճակ | Ֆունկցիա                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Վառեդ փաթեթ | Առանձնահատկություններ չկան | Թեղական կապում, միացում, մեկնաբանում, բաժանում և փոխանակում, առանց [hio_mesh](https://docs.rs/hio_mesh) կախվածության                          |
| `mesh`   | Ոչ վառեդ | Ավելացնում է `TcpListener::serve_dispatch` և `TcpError::Mesh`, ներառում [hio_mesh](https://docs.rs/hio_mesh) կախվածությունը |

## Մոդուլների կառուցվածք

- `src/lib.rs`՝ մոդուլների հայտարարում և crate-ի արմատի վերափոխարկում։
- `src/error.rs`՝ `TcpError`-ի ձախողման ճյուղեր՝ `Net`, `Io`, `Closed`, `ManagedPending` և `Mesh`, ինչպես նաև `std::io::Error`-ի փոխարկում։
- `src/sock.rs`՝ `TcpSock` կառուցիչ և կապման, միացման ցիկլեր։
- `src/listener.rs`՝ `TcpListener`, `DEFAULT_BACKLOG` և երեք ընդունման ցիկլ։
- `src/stream.rs`՝ `TcpStream`, `SEND_ZC_THRESHOLD`, հսկվող ընդունման պատուհան և հարմարվող ուղարկում։
- `src/split.rs`՝ `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ներսի ընդհանուր պաշտպան և `ReuniteError`։
- `examples/tcp_echo.rs`՝ օգտագործող մեկնաբանման, ոսեղաբեկման կապման, բաժանված կեսերի էխո և հսկվող ընթերցման ամբողջական ցուցադրություն։

## Օգտագործման օրինակներ

Ստորև բերված ամբողջական գործող օրինակը համապատասխանում է `examples/tcp_echo.rs`-ին՝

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

## Դիզայնի համատեքստ

Վերլուծիչը կարող է գրանցվել միայն մեկ անգամ, այս սահմանափակումը որոշում է ինտերֆեյսի ձևը։ `TcpSock`-ի `bind`-ը սպառում և վերադարձնում է ինքնին, արդեն կապված արժեքի նորից կապելը հանգեցնում է `InvalidInput`-ի։ `listen`-ը և `connect`-ը ձեռոցիքները արժեքով են վերցնում, կանչողը շարժումից հետո չի կարողանում շարունակել օգտագործել։ Ոսեղաբեկման համար անհրաժեշտ երեք քայլերը ֆիքսված են որպես օգտագործման ընտրանքներ, տեղական հասցեի կապում, հակառակ կողմի միացում։

Երբ մեկնաբանիչը կապվում է նույն հասցեին, միջուկը պատասխանատու է նոր միացումների բաշտման համար տարբեր ցուցակների միջև, միկրոշերտերի միջև բաժանումը չի ստեղծում տվյալների փոխադրում։ `accept_unbound`-ը վերադարձնում է դեռևս չգրանցված ձեռոցիք, տեղավորման ռազմավարությունը հետևաբար կարող է տեսնել նպատակային հասցեն, քանի որ նաև մի միկրոշերտ չի ընդունում։ `serve_dispatch`-ը ձեռոցիքն ուղղակի փոխանցում է աշխատող միկրոշերտին, խուսափելով նախ ընդունող միկրոշերտում գրանցելու և ապա փոխադրելու մեկ երթից։

Հոսքը ժապավենի զանգվածատարը հետաձգում է մինչև իսկապես անհրաժեշտ լինելը։ Վերավորված ընդունումը ավազանի բլոկով կրում է մեկ կարդում, ալվարկը սպառելուց իսկույն վերադարձվում է, անտիվ կապը չի զբաղեցնում բլոկ. սովորական կարդումը շարունակում է փառըզնել կանչողի զանգվածատարը։ Ձրո ցեղման ուղարկումը պահանջում է իշխանության գրանցում և ավարտի սպասում, հաստատուն ծախսերը փոքր բեռներին ընկնելը ժամանուփոխ չէ, ուստի `write_zc`-ը `SEND_ZC_THRESHOLD`-ի հիման վրա փոխում է զրո ցեղման և ցեղման միջև. `AsyncWriteRent::write`-ը չի մասնակցում այդ փոխարինմանը և միշտ գնում է սովորական ուղարկմամբ։

Բաժանումը տեղի է ունենում միայն մեկ թред-ի ներսում։ Փառըզտված կեսը չունի ցիտալեման հաշվիչ. սեփականատիրական կեսը `Rc`-ով կիսում է մեկ պաշտպան, և վերջին կեսի դեստրուկտորի ժամանակ սինխրոն ազատվում է։ Ընթերցման և գրման ուղղությունները ինքնուրույն են, բայց պատրաստի շերտում յուրաքանչյուր ուղղություն պահում է միայն մեկ սպասող, երկու առաջադրանք չի կարող միաժամանակ սպասել նույն ուղղությանը։ Պաշտպանը `sock_drop`-ի միջոցով կանչող թред-ում սինխրոն ազատում է հաշվիչը, չի վիճակում առաջադրանքներ, չի կախվում աշխատապետից և չի ներծծվում։
