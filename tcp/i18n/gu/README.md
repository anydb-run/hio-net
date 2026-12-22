[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio નું TCP સ્તર. તે [hio_net](https://docs.rs/hio_net) ના સોકેટ પ્લેટફોર્મ પર રેખીય સોકેટ બિલ્ડર, લિસ્ટનર, કનેક્ટેડ સ્ટ્રીમ અને સ્પ્લિટ અર્ધ-ભાગો પ્રદાન કરે છે, બાઇન્ડિંગ, કનેક્શન, રિસિવ અને સેન્ડને સિંગલ-કોર ઇવેન્ટ લૂપમાં સમાવે છે.

ઇન્ટરફેસ મલિકી પ્રમાણે ડિઝાઇન કરાયેલ છે: કન્ફિગરેશન પદ્ધતિઓ બિલ્ડરનું સેવન કરી પાછું ફેરફે છે, `bind`, `listen`, `connect` હેન્ડલ મૂલ્ય દ્વારા પસાર કરે છે, સ્પ્લિટ થયેલા બે અર્ધ-ભાગો સમાન ડિસ્ક્રિપ્ટર શેર કરે છે અને છેલ્લો અર્ધ-ભાગ ડિસ્ટ્રોય થયે ત્યારે કનેક્શન બંધ થાય છે. એક જ સોકેટ તેથી બે વાર રિજિસ્ટર થતો નથી, અને અર્ધ-ભાગો વચ્ચે એટોમિક કાઉન્ટ કે લોકની પણ જરૂર નથી.

બંધ કરવા માટે બે રસ્તા છે: સ્પષ્ટ `close().await` ડ્રાઇવર પૂર્ણ થાય ત્યાં સુધી રાહ જોઈને ક્લોઝરર પાછું આપે છે, વિનાશ તો `sock_drop` દ્વારા મુખ્ય થ્રેડ પર શૂન્ય-અલોકેશન સામંતરિક રીતે હેન્ડલ મુક્ત કરે છે, ઈવેન્ટ લૂપને રોકતું નથી.

## મુખ્ય લક્ષણો

- પંચ-થ્રૂ રીયુઝ બાઇન્ડિંગ: `TcpSock` `set_reuse_addr`, `set_reuse_port` વડે રીયુઝ ઓપ્શન સેટ કરે છે, `bind` લોકલ ઍડ્રેસ ખોલીને બાઇન્ડ કરે છે, `connect` પહેલેથી બાઇન્ડ થયેલ હેન્ડલ પર સીધું કનેક્ટ કરે છે, લોકલ પોર્ટ કનેક્શન પહેલાં અને પછી બંને બાજુ અચળ રહે છે. બાઇન્ડ થયેલું ન હોય ત્યારે, `connect` ઉમેદવાર ઍડ્રેસ પ્રત્યેકે નવો હેન્ડલ ખોલે છે, અસફળ પ્રયાસ પહેલાં સામંતરિક રીતે મુક્ત કરીને પછી આગળના ઍડ્રેસ પર પ્રયાસ કરે; `connect_with` પ્રથમ પેલોડને હેન્ડશેક સાથે બહાર લઈ જાય છે, અને દરેક અસફળ પથ પર બફર પાછું આપે છે.
- ડ્યુઅલ-મોડ લિસ્ટનિંગ: `TcpListener::bind_reused` એડ્રેસ અને પોર્ટ રિયુઝ બંને સક્રિય કરે છે, અનેક કોર્સે સમાન એડ્રેસ પર બાઇન્ડ કરી શકે છે, કર્નલ નવા કનેક્શનોને દરેકની કતારમાં વિભાજિત કરે છે; `TcpListener::bind` માત્ર એડ્રેસ રિયુઝ સક્રિય કરે છે, રિસ્ટાર્ટ થયેલા સર્વરને મૂળ પોર્ટ પાછો મેળવવા માટે. `accept_unbound` એન રિજિસ્ટરેડ હેન્ડલ પાછો આપે છે, `accept` વર્તમાન કોરમાં ઉત્ક્રાંતિ કરે છે, `serve` સ્થાન પર ક્રમશઃ પ્રક્રિયા કરે છે, `serve_concurrent` દરેક કનેક્શન માટે વર્તમાન કોર ટાસ્ક ડેરિવ કરે છે. `mesh` ફીચર સક્રિય કર્યા પછી, `serve_dispatch` અબાઇન્ડેડ હેન્ડલને `SockCorePort` ને સોંપે છે, અને પ્લેસમેન્ટ સ્ટ્રેટેજી તેને સૌથી ઓછી લોડ વાળા વર્ક કોર પર મોકલે છે.
- કમ્પેક્ટ સ્ટ્રીમ અને મેનેજ્ડ રિસિપિંગ: `TcpStream` આઈડલ સમયે કર્નલ બફર રાખતું નથી, હેન્ડલ, શેર્ડ ડ્રાઈવર અને પૂલ ઓનરર તથા વૈકલ્પિક રિસિવિંગ વિન્ડો 128 બાઈટથી ઓછા સ્ટેટમાં ઢાળાય છે. `recv_managed` ડ્રાઈવર પૂલમાંથી બ્લોક ભાડે લે છે, `AsyncReadManaged::fill_buf` અને `consume` તે બ્લોક પર સીધું વંચન કરે છે, વિન્ડો ખાલી વંચાયે ત્યારે પાછું અપાય છે.
- જરૂર પ્રમાણે ઝીરો-કોપી લેખન: `AsyncWriteRent::write` હંમેશા સામાન્ય સેન્ડ પથ વડે જાય છે; `write_zc` સ્પષ્ટ રીતે ઝીરો-કોપી પસંદ કરે છે, પેલોડ `SEND_ZC_THRESHOLD` (4096 બાઇટ) સુધી પહોંચે ત્યારે ડ્રાઇવરના ઝીરો-કોપી સેન્ડ પર સોંપે છે, નાના પેલોડ હજુ કર્નલમાં કોપી થાય છે, જેથી નાના ફ્રેમ માટે રજિસ્ટ્રેશન અને કમ્પ્લિશન કૉલબેકનો ખર્ચ ટાળાય.
- ઝેરો-એટોમિક ડ્યુઅલ-અર્ધ ફૂલ-ડૂપ્લેક્સ: `split` `ReadHalf` અને `WriteHalf` ઉધાર આપે છે, એલોકેશન ન કરે અને રિફરન્સ કાઉન્ટ વધારતું નથી; `into_split` બે મલિકી અર્ધ-ભાગો આપે છે જે દરેક શેર્ડ ગાર્ડ ધરાવે છે, વંચન અને લેખન એકસાથે થઈ શકે છે, હેન્ડલ છેલ્લા અર્ધ-ભાગ ડિસ્ટ્રોય થયે ત્યારે બંધ થાય છે. `OwnedReadHalf::reunite` એક જ સ્ટ્રીમના બે અર્ધ-ભાગોને `TcpStream` માં ભેગા કરે છે, અને અપચ્છાવિત રિસિવિંગ વિન્ડોને પણ લઈ જાય છે; ક્રોસ-સ્ટ્રીમ જોડાણ બે અર્ધ-ભાગો ધરાવતા `ReuniteError` પરત કરે છે.

## ફીચર ગેટિંગ

| ફીચર     | સ્થિતિ   | કાર્ય                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| ડિફોલ્ટ બિલ્ડ | કોઈ ફીચર નથી | લોકલ બાઇન્ડિંગ, કનેક્શન, લિસ્ટનિંગ, સ્પ્લિટ અને રિસિવ/સેન્ડ, [hio_mesh](https://docs.rs/hio_mesh) પર નિર્ભર નથી                          |
| `mesh`   | નોન-ડિફોલ્ટ | `TcpListener::serve_dispatch` અને `TcpError::Mesh` ઉમેરે છે, [hio_mesh](https://docs.rs/hio_mesh) આધારિતતા ઉમેરે છે |

## મોડ્યુલ સ્ટ્રક્ચર

- `src/lib.rs`: મોડ્યુલ ઘોષણા અને ક્રેટ રૂટ રિ-એક્સપોર્ટ.
- `src/error.rs`: `TcpError` ની નિષ્ફળતા શાખાઓ `Net`, `Io`, `Closed`, `ManagedPending` અને `Mesh`, તથા `std::io::Error` માં કન્વર્ઝન.
- `src/sock.rs`: `TcpSock` બિલ્ડર અને બાઇન્ડિંગ, કનેક્શન પ્રવહ.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` અને ત્રણ પ્રકારના ઍક્સેપ્ટ લૂપ.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, મેનેજ્ડ રિસિવિંગ વિન્ડો અને એડેપ્ટિવ સેન્ડિંગ.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, આંતરિક શેર્ડ ગાર્ડ અને `ReuniteError`.
- `examples/tcp_echo.rs`: રિયુઝ લિસ્ટનિંગ, હોલ-પંચિંગ બાઇન્ડિંગ, સ્પ્લિટ અર્ધ-ભાગ ઇકો અને મેનેજ્ડ રિડનું સંપૂર્ણ ડેમો.

## વપરાશ ઉદાહરણ

નીચેનું સંપૂર્ણ ચલાવવાયેલ ઉદાહરણ `examples/tcp_echo.rs` ના સમાન છે:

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

## ડિઝાઇન પેઠા

ડિસ્ક્રિપ્ટર માત્ર એક વાર રિજિસ્ટર થઈ શકે છે, આ મર્યાદા ઇન્ટરફેસનો આકાર નક્કી કરે છે. `TcpSock` નું `bind` પોતે સેવન કરી પાછું ફેરફાવે છે, પહેલેથી બાઇન્ડેડ મૂલ્ય પર ફરી બાઇન્ડિંગ કરવાથી `InvalidInput` મળે છે; `listen` અને `connect` હેન્ડલ મૂલ્ય દ્વારા લઈ જાય છે, કૉલર હસ્તાંતરણ પછી વાપરી શકતો નથી. હોલ-પંચિંગ માટેના ત્રણ પગલાં રિયુઝ વિકલ્પો, લોકલ સોરસના દિશા બાઇન્ડિંગ, અને કોઈ-સાઈડ કનેક્શન તરીકે સ્થિર થયા છે.

લિસ્ટનર સમાન એડ્રેસ પર બાઇન્ડ થયેલ પર, કર્નલ નવા કનેક્શનોને અલગ કતારોમાં વિભાજિત કરવાની જવાબદારી ધરાવે છે, ક્રોસ-કોર વિભાજન કોઈ ડેટા મુવેમેન્ટ ઉત્પન્ન કરતું નથી. `accept_unbound` એન રિજિસ્ટરેડ હેન્ડલ પાછું આપે છે, તેથી પ્લેસમેન્ટ સ્ટ્રેટેજી કોઈ પણ કોર ઉત્ક્રાંતિ પહેલાં લક્ષ્ય એડ્રેસ જોઈ શકે છે; `serve_dispatch` હેન્ડલ સીધો વર્ક કોરને આપે છે, સ્વીકાર કોર પર પહેલાં રિજિસ્ટર કરીને ફરી સ્થાનાંતરિત કરવાની યાત્રાને બચાવે છે.

સ્ટ્રીમ કર્નલ બફરને ખરેખરી જરૂર પડે ત્યાં સુધી પછાડે છે. મેનેજ્ડ રિસિવિંગ પૂલ બ્લૉક વડે એક વાર વાંચન ટેકે છે, વિન્ડો ખાલી થતાં તાબડાબાબ પાછું આપે છે, આઇડલ કનેક્શન બ્લૉક ઓક્યુપાય કરતું નથી; સામાન્ય રીડ કોલરના બફર હજુ ઉધાર લે છે. ઝીરો-કોપી સેન્ડ માટે મેમરી રજિસ્ટર કરવી અને કમ્પ્લિશનની રાહ જોવી પડે છે, નિશ્ચિત ઓવરહેડ નાના પેલોડ પર ટાંકે તે યોગ્ય નથી, તેથી `write_zc` `SEND_ZC_THRESHOLD` પર ઝીરો-કોપી અને કોપી વચ્ચે સ્વિચ કરે છે; `AsyncWriteRent::write` આ સ્વિચિંગમાં ભાગ લેતું નથી, હંમેશા સામાન્ય સેન્ડ વડે જાય છે.

સ્પ્લિટ માત્ર એકલ કોરમાં જ થાય છે. ઉધાર લેવાયેલો અડધો ભાગ રેફરન્સ કાઉન્ટ ધરાવતો નથી; ઓનરશિપ અડધો ભાગ `Rc` વડે એક ગાર્ડ શેર કરે છે, છેલ્લો અડધો ભાગ વિનાશ થાય ત્યારે સામંતરિક રીતે મુક્ત થાય છે. રીડ, વ્રાઇટ દિશાઓ અલગ-અલગ સ્વતંત્ર છે, પરંતુ રેડિનેસ લેયર દરેક દિશા માટે માત્ર એક વેઇટર રાખે છે, બે ટાસ્ક એક જ દિશા પર એક સાથે રાહ ન જોઈ શકે. ગાર્ડ `sock_drop` દ્વારા કોલિંગ થ્રેડ પર સામંતરિક રીતે હેન્ડલ મુક્ત કરે છે, ટાસ્ક અલોકેટ કરતું નથી, એક્ઝિક્યુટર પર આધારિત નથી, અને લીક થતું નથી.
