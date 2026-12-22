[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Tabaka la TCP la hio. Juu ya msingi wa soketi wa [hio_net](https://docs.rs/hio_net), linaandaa mjenzi wa soketi wa mstari, msikilizaji, mtiririko uliounganishwa na mizungu iliyogawanywa, ikifunga ubaki, muunganiko, upokezi na utoaji ndani ya duaradufu ya tukio ya kiini kimoja.

Kiingilio kinabuniwa kulingana na umiliki: michakato ya usanidi hutumia na kurudisha mjenzi, `bind`, `listen`, `connect` hupitisha vifunguo kwa thamani, mizungu miwili iliyoagawanywa hushiriki desekipita ile ile na kufunga uwasilishaji pale mzunguo mwisho anapouachwa. Soketi ile ile hivyo haijilajiri mara mbili, na hakuna hesabu ya atomiki au vidhibiti zinazohitajika kati ya mizungu.

Kufunga kuna njia mbili: inukuu ya `close().await` inasubiri driver kumaliza na kurudi kosa la kufunga; ukatolewa ni kupitia `sock_drop` kwenye mfululizo mkuu, inatoa handle kwa usambazaji sifuri sambamba, bila kuchoka mzunguko wa tukio.

## Sifa Kuu

- Uingiliaji wa kufungua njia: `TcpSock` inatumia `set_reuse_addr`, `set_reuse_port` kupanga chaguzi za uingiliaji, `bind` inafungua na kuunganisha makala ya ndani, `connect` inaunganisha moja kwa moja kwenye handle iliyokutanishwa, makala ya ndani haijibadiliki kabla na baada ya muunganiko. Ikiwa haijatanishwa, `connect` inafungua handle mpya kwa kila anuwai ya makala; ile iliyoshindwa inatolewa sambamba kabla ya kujaribu ifuatayo; `connect_with` inaruhusu mkoba wa kwanza kutoroka pamoja na mkutano, na kurejesha buffer katika njia zote za kushindwa.
- Uwazi wa hali mbili: `TcpListener::bind_reused` huwasha kutumia tena anwani na kiwambatu pamoja, viziini vingi vinaweza kubaki kwenye anwani ile ile, kati ikasambaza muunganiko mapya kwenye safu zao tofauti; `TcpListener::bind` huwasha kutumia tena anwani tu, kwa server iliyofunguliwa tena ikirudi kiwambatu chake cha asili moja kwa moja. `accept_unbound` hurudisha kifungo chisijorejeshwa, `accept` huchukua katika kiini hiki, `serve` hushughulikia kwa mfululo mahaliapo, `serve_concurrent` hutengeneza kazi moja ya kiini hiki kwa kila muunganiko. Baada ya kuwasha sifa ya `mesh`, `serve_dispatch` hapeleka kifungo chisijobaki kwa `SockCorePort`, na mkakati wa uwekaji hufikisha kiini cha utendaji chenye mzigo mdogo zaidi.
- Mtiririko wa ukomo na upokezi uliosimamiwa: `TcpStream` haidhiari buffer ya kati ikiwa chache, kifungo, mtendaji shirika na mwanamke wa pozi na dirishiji la upokezi la chaguo winaingizwa katika hali yenye chini ya baiti 128. `recv_managed` haimua bloki kutoka kwenye pozi ya mtendaji, `AsyncReadManaged::fill_buf` na `consume` hujipenda moja kwa moja kwenye bloki hiyo, dirishiji likipanda linarudishwa mara moja.
- Andika bila kunakili kulingana na mahitaji: `AsyncWriteRent::write` daima inatumia njia ya kawaida ya kutuma; `write_zc` inachagulia bila kunakili kwa wazi, inapokosa na mkoba unafikia `SEND_ZC_THRESHOLD` (baiti 4096) inamaliza kwa kutuma bila kunakili kwa driver, mikoba midogo bado inakopwa kwenye kiini, ikiikuta gharama ya usajili na mpingo wa kukamilika kwa frame ndogo.
- Nusu-mwili mbili ya mshikamano bila atomiki: `split` hupa `ReadHalf` na `WriteHalf` bila kutoa mahali pa kufanya au kuongeza hesabu ya marejeleo; `into_split` hutoa nusu-mwili mbili zikiwa na umiliki zikiwa na mlinzi wa pamoja mmoja mmoja, kusoma na kuandika vinaweza kufanyika kwa pamoja, kifungo hufunguliwa pale nusu-mwili ya mwisho inapouachwa. `OwnedReadHalf::reunite` huingizilia nusu-mwili mbili za mtiririko mmoja kurudi `TcpStream`, ikipea dirishiji la upokezi lisilotumiwa bado; kubinafisi kwa mtiririko tofauti hurudisha `ReuniteError` yenye nusu-mwili mbili.

## Usimamizi wa Sifa

| Sifa     | Hali   | Kazi                                                                                                    |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Ujenzi wa chaguo-msingi | Hakuna sifa | Uubaki wa ndani, muunganiko, uwazi, uagawanyaji na upokezi/utoaji, haiategemei [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh`   | Si ya chaguo-msingi | Huongeza `TcpListener::serve_dispatch` na `TcpError::Mesh`, huingiza utegemezi wa [hio_mesh](https://docs.rs/hio_mesh) |

## Muundo wa Moduli

- `src/lib.rs`: Tenga za moduli na kutolewa tena kiatomo cha crate.
- `src/error.rs`: Mawingi ya kushindwa ya `TcpError`: `Net`, `Io`, `Closed`, `ManagedPending` na `Mesh`, pamoja na mabadiliko hadi `std::io::Error`.
- `src/sock.rs`: Mjenzi wa `TcpSock` na mirimo ya ubaki na muunganiko.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` na mizunguko mitatu ya kupokea.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, dirishiji la upokezi uliosimamiwa na utoaji wenye uingizwaji.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, mlinzi wa pamoja wa ndani na `ReuniteError`.
- `examples/tcp_echo.rs`: Onyesho kamili la uwazi wa kutumia tena, kubaki kwa mtindo wa piga tundu, mifumo ya nusu-mwili iliyoagawanywa na kusoma uliosimamiwa.

## Mifano ya Matumizi

Mfano kamili wa kuchakatwa zifuatao huwa na `examples/tcp_echo.rs`:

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

## Mazingira ya Ubunifu

Desekipita inaweza kurejeshwa mara moja tu, kikomo hiki kinaamua umbo la kiingilio. `bind` ya `TcpSock` hutumia na kurudisha yenyewe, thamani iliyobakiwa ikibakiwa tena inapata `InvalidInput`; `listen` na `connect` huchukua kifungo kwa thamani, mpita hawezi kuendelea kutumia baada ya kuhamishwa. Hatua tatu zinazohitajika kwa piga tundu zimekamatishwa kama chaguo za kutumia tena, kubaki anwani ya ndani, na kuunganisha upande mwingine.

Msikilizaji akibaki anwani ile ile, kati ni mhusika wa kusambaza muunganiko mapya kwenye safu tofauti, ushirikiano wa viziini haviunda usafirishaji wa data. `accept_unbound` hurudisha kifungo chisijorejeshwa, mkakati wa uwekaji hivyo unaweza kuona anwani ya lengo kabla ya kiini chochote kuchukua; `serve_dispatch` hapeleka kifungo moja kwa moja kiini cha utendaji, kutoridi safari ya kukodisha kwenye kiini cha upokezi kwanza kisha kuhamisha.

Mishonga inasogoa buffer za kiini hadi wakati wa lazima. Umpukaji uliokaliwa unatumia sehemu za pol kuteleza ukuzia mmoja, dirisha likichakua mara moja linarejesha, muunganiko ulio tu haijashika sehemu; ukuzia wa kawaida unaelekea kuburuta buffer ya aliyeita. Kutuma bila kunakili linahitaji kumbukumbu iliyosajiliwa na kusubiri ukamilisho, gharama thabiti kwenye mikoba midogo si ya faida, `write_zc` kwa hivyo inabadilisha kati ya kutuma bila kunakili na kunakili kwa `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` haishiriki mabadiliko hayo, daima inatumia njia ya kawaida ya kutuma.

Kugawanyika kinafanyika tu ndani ya kiini kimoja. Nusu iliyoburuliwa haichuki hesabu ya marejeleo; nusu ya umiliki inatumia `Rc` kushiriki mkofi mmoja, wakati nusu ya mwisho inavunja inatolewa sambamba. Mwelekeo wa kusoma na kuandika ni huru, lakini tabaka la kuwaji linalisha msikilizaji mmoja kwa kila mwelekeo, kamari mbili haziwezi kusubiri mwelekeo mmoja wakati mmoja. Mkofi inatoa handle kwenye mfululizo wa aliyeita kupitia `sock_drop` sambamba, haiuzi kazi, haiategemei mtekelezaji, na haitoki.
