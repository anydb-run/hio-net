[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio-ի Unix տիրույթի փոստնապանակների շերտը։ Այն [hio_trait](https://docs.rs/hio_trait)-ի `UdsDriver` ուղու ինտերֆեյսի վրա տրամադրում է միացված հոսքեր, լսողներ և կարդալ/ստեղծել կեսեր, ընդամայնացնելով տեղական IPC, SSH Agent և նմանատիպ նույն մեքենայի ներսում կատարվող հաղորդակցությունները մեկ միցուլի իրադարձ ցիկլի մեջ։

Ինտերֆեյսը ճանաչում է միայն `Path`-ը, չի բացահանում նկարագրիչների տեսակներ, հասցեների կառուցվածքներ կամ հատույթի հաստատուններ, հիմնական ունակությունները ամբողջությամբ վստահված են վարորդին, crate-ում չկա հատույթային պայմանական կոմպիլյացիայի տող, ինչպես նաև չի կախված TCP-ից, UDP-ից, DNS-ից, ֆայլերից կամ սինխրոն փաթեթներից։

Բռնակները կառավարվում են սեփականության իրավունքի սկզբունքով․ `connect`, `accept` և `accept_unbound` վերադարձնում են գրանցված կամ դեռ չգրանցված բռնակներ, `close().await` սպասում է, մինչև դրայվերը ավարտի փակումը, և վերադարձնում է սխալը, իսկ ոչնչացման դեպքում `sock_drop`-ի միջոցով բռնակը համաժամանակյա ազատվում է կանչող հոսքում՝ առանց հիշողության հատկացման։ Տրոհումից ստացված երկու կեսերը համօգտագործում են նույն պահապանը, և միացումը փակվում է միայն վերջին կեսի ոչնչացման ժամանակ, ուստի ատոմար հաշվարկի կամ կողպեքների կարիք չկա։

## Հիմնական առանձնահատկություններ

- Ուղու կապում և հնացած ուղիներ, `UnixListener::bind`-ը և `bind_with_backlog`-ը ուղին ընդամայնը հանձնում են `UdsDriver::uds_bind`-ին։ Հնացած ընդմատերի վերագործված լինելու հնարավորությունը որոշվում է վարորդի կողմից, այս փաթեթը երբեք անժեստապես չի ջնջում ֆայլեր, ուստի չի պատում լսող փոստնապանակ կամ անկապ ֆայլեր։
- Երկու ընդունման ցիկլեր, `accept_unbound`-ը վերադարձնում է դեռ չգրանցված կարապանակ, կանչողը կարող է ընդունել ընթացիկ միցուլում կամ նախ հանձնել տեղավորման ռազմավարությանը, `accept`-ը ընդունում է ընթացիկ միցուլում, `serve`-ը սեղմ ձևով մշակում է միացումները, `serve_concurrent`-ը յուրաքանչյուր միացման համար ստեղծում է ընթացիկ միցուլի ընդառեկում, դանդաղ մշակիչները չեն դանդաղեցնում ընդունման ցիկլը։
- Վարձք և սեփականության տրանշում, `split`-ը վարձում է `ReadHalf` և `WriteHalf`, չի ապագայնում հիշողություն, չի ավելացնում նշանակումների հաշվիչ, `into_split`-ը հանձնում է երկու սեփականության կես, յուրաքանչյուրը պարունակում է կիսված պահապան, կարդալը և ստեղծելը կարող են միաժամանակ տեղի ունենալ երկու ընդառեկումներում, կարապանակը փակվում է վերջին կեսի վերացման ժամանակ։ `OwnedReadHalf::reunite`-ը նույն հոսքի երկու կեսերը վերադարձնում է `UnixStream`, խաչընկերացման դեպքում վերադարձվում է `ReuniteError`՝ երկու կեսերով։
- Ընտրական կարապանակների փոխանցում, երբ վարորդը իրականացնում է `UdsHandlePassDriver`-ը, `send_with_handle`-ը և `recv_with_handle`-ը մեկ տեղեկանքում ատոմարորեն ուղարդում և ստանում են տեղական նկարագրիչներ, որպեսզի բացված ֆայլեր կամ փոստնապանակներ փոխանցվեն նույն մեքենայի պրոցեսներին։

## Մոդուլների կառուցվածք

- `src/lib.rs`, մոդուլների ճշտումներ և crate արմատի վերատեղափոխումներ։
- `src/error.rs`, `UdsError`-ի ձախողման ճյուղեր՝ `Net`, `Io`, `Closed`, ինչպես նաև `std::io::Error` փոխարկում։
- `src/stream.rs`․ `UnixStream`, միացում և ստանձնում, փակում, բռնակների փոխանցում, ինչպես նաև բռնակների համաժամանակյա ազատում ոչնչացման ժամանակ։
- `src/listener.rs`, `UnixListener`, `DEFAULT_BACKLOG` և երկու ընդունման ցիկլեր։
- `src/split.rs`, `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, ներքին կիսված պահապան և `ReuniteError`։
- `examples/uds_agent.rs`, երկարությամբ նախաշարված կադրերով SSH Agent հարցման-պատասխանի ցուցադրություն։

## Օգտագործման օրինակ

Ցանկի ամբողջական գործարկելի օրինակը համապատասխանում է `examples/uds_agent.rs`-ին, աշխատում է պատվական հիշողության հինտրի ֆունկցիա վրա, բոլոր հատույթներում նույն կերպ է իմաստավորվում,

```rust
//! Simulated SSH agent request and response over a Unix domain socket.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform. Every message is a `u32` big-endian length followed by
//! that many payload bytes, the framing a real agent uses.

use std::{error::Error, io, path::Path, rc::Rc};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{AsyncReadRent, AsyncWriteRent, DriverCfg};
use hio_uds::{UnixListener, UnixStream};

/// Length of the big-endian frame prefix.
const HEAD_LEN: usize = 4;

/// Payload of one simulated `SSH_AGENTC_SIGN_REQUEST`.
const REQUEST: &[u8] = b"sign this payload";

/// Local path of the simulated agent socket.
const AGENT_PATH: &str = "/tmp/hio_uds_agent_demo.sock";

/// Writes one length-prefixed frame.
async fn write_frame<S: AsyncWriteRent>(sink: &mut S, payload: &[u8]) -> io::Result<()> {
  let len = u32::try_from(payload.len()).expect("frame length fits u32");
  let mut framed = Vec::with_capacity(HEAD_LEN + payload.len());
  framed.extend_from_slice(&len.to_be_bytes());
  framed.extend_from_slice(payload);
  let (res, _buf) = sink.write_all(framed).await;
  res
}

/// Reads one length-prefixed frame.
async fn read_frame<S: AsyncReadRent>(src: &mut S) -> io::Result<Vec<u8>> {
  let (res, head) = src.read_exact(vec![0u8; HEAD_LEN]).await;
  res?;
  let len = usize::try_from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]))
    .expect("frame length fits usize");
  let (res, body) = src.read_exact(vec![0u8; len]).await;
  res?;
  Ok(body)
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // The path is bound once; the driver decides whether a stale entry may be
  // reclaimed, so a live agent is never replaced.
  let listener = UnixListener::bind(core.clone(), Path::new(AGENT_PATH))?;

  exec.block_on(async move {
    // The agent accepts one connection, answers the request and closes.
    let agent_task = spawn_local(async move {
      let mut agent = listener.accept().await?;
      let request = read_frame(&mut agent).await?;
      let mut response = vec![0x0e];
      response.extend_from_slice(&[0x42; 256]);
      write_frame(&mut agent, &response).await?;
      Ok::<_, io::Error>(request)
    });

    // The client connects and splits, so one direction writes while the other
    // reads the reply through the shared half.
    let client = UnixStream::connect(core, Path::new(AGENT_PATH)).await?;
    let (rd, wr) = client.into_split();
    let mut out = &wr;
    write_frame(&mut out, REQUEST).await?;
    let mut src = &rd;
    let response = read_frame(&mut src).await?;

    let request = agent_task.await??;
    assert_eq!(request, REQUEST);
    assert_eq!(response.len(), 257);
    println!("agent answered {} bytes", response.len());
    Ok::<(), io::Error>(())
  })?;
  Ok(())
}
```

## Կառուցվածքի համատեքստ

Տեղական հոսքերը չունեն ցանցային հասցեներ, միայն ուղի են ունենում։ Հասցեների համատեղումը `Path`-ի վրա իրականացնելուց հետո կանչողը չի պետք իմանա նկարագրիչների տեսակները, `sockaddr_un`-ի հայեցակարգը կամ հատույթի հաստատունները, կապում, լսում, ընդունում և միացումը ամբողջությամբ վստահված են `UdsDriver`-ին, ուստի crate-ում չկա հատույթային պայմանական կոմպիլյացիա։

Հնացած ուղիների իմաստաբանությունը վստահված է վարորդին, քանի որ միայն վարորդը գիտե այս հատույթի կապի ձախողման պատճառները։ macOS-ը և Linux-ը կարող են նախ պատուհանի միացմամբ տարբերել «մարդ չի լսում» և «ֆայլը դեռ օգտագործվում է», Windows-ի `AF_UNIX` կանոնները նույնպես տարբեր են, `hio_uds`-ը ինքնուրույն `remove_file` կատարելու դեպքում կարող է ջնջել լսվող ուղի կամ անկապ ֆայլ։

Փակման գործընթացը գծային է։ Բացահայտ `close().await` սպասում է, մինչև դրայվերը ավարտի փակումը, և վերադարձնում է սխալը. ոչնչացման դեպքում `sock_drop`-ի միջոցով բռնակը համաժամանակյա ազատվում է կանչող հոսքում՝ առանց հիշողության հատկացման և առանց կախվածության կատարողից. երկու ուղիներում էլ նկարագրիչներ չեն արտահոսում։ Տրոհումը տեղի է ունենում միայն մեկ միջուկի սահմաններում․ փոխառված կեսերը պարզապես երկու համօգտագործվող հղումներ են. տիրապետող կեսերը `Rc`-ի միջոցով համօգտագործում են մեկ պահապան, որը համաժամանակյա ազատվում է վերջին կեսի ոչնչացման ժամանակ։ Կարդալու և գրելու ուղղություններն անկախ են միմյանցից, սակայն պատրաստության շերտը յուրաքանչյուր ուղղության համար պահում է միայն մեկ սպասող, ուստի երկու առաջադրանք չեն կարող միաժամանակ սպասել նույն ուղղությանը։
