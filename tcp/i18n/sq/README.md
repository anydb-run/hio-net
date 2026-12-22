[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Shtresa TCP e hio. Mbi bazën e soketeve të [hio_net](https://docs.rs/hio_net) ofron ndërtues soketi linear, dëgjues, rrjedha të lidhura dhe gjysma të ndarë, duke i mbledhur lidhjen, bashkëlidhjen, marrjen dhe dërgimin brenda një cikli ngjarjesh me një bërës.

Interfasi është i projektuar rreth posedimit: metodat e konfigurimit konsumojnë dhe kthejnë ndërtuesin, `bind`, `listen`, `connect` kalojnë dorezat sipas vlerës, dy gjysmat e ndara ndajnë të njëjtin deskriptor dhe lidhja mbyllet kur gjysma e fundit anulohet. E njëjta soker kështu nuk regjistrohet dy herë dhe nuk kërkon numërim atomik ose kyç midis gjysmave.

Mbyllja ka dy rrugë: thirrja e shprehshme `close().await` pret përfundimin e drajverit dhe kthen gabimin e mbylljes, ndërsa destruktori, përmes `sock_drop`, liron sinkronisht dorezën në fijen kryesore me zero alokime, pa bllokuar ciklin e ngjarjeve.

## Veçorit kryesore

- Lidhja me ripërdorim për hole punching: `TcpSock` përdor `set_reuse_addr` dhe `set_reuse_port` për të caktuar opsionet e ripërdorimit, `bind` hap një dorezë dhe e lidh me adresën lokale, ndërsa `connect` lidhet drejtpërdrejt nëpërmjet dorezës tashmë të lidhur; porta lokale mbetet e pandryshuar para dhe pas lidhjes. Kur doreza nuk është e lidhur, `connect` hap nga një dorezë të re për secilën adresë kandidate; në rast dështimi, doreza lirohet fillimisht sinkronisht përpara se të provohet adresa tjetër. `connect_with` bën që ngarkesa e parë të dërgohet bashkë me shtrëngimin e duarve dhe kthen buffer-in në të gjitha rrugët e dështimit.
- Dëgjim me dy mode: `TcpListener::bind_reused` aktivizon përsërdorjen e adresit dhe portit njëherësh, shumë bërës mund të lidhen në të njëjtin adres, bërësi i shpërndan lidhjet e reza në radhatë të përcaktuara; `TcpListener::bind` aktivizon vetëm përsërdorjen e adresit, që serveri i rinisur ta marrë portin e vjetër. `accept_unbound` kthen doreza jo të regjistruara, `accept` e merr mbi bërësin aktual, `serve` i trajton serialisht në vend, `serve_concurrent` çon një detyrë për bërës për çdo lidhje. Kur aktivizohet veçoria `mesh`, `serve_dispatch` e dërgon dorezën jo të regjistruar te `SockCorePort`, ku politika e vendosjes e dërgon te bërësi më i lehtë.
- Rrjedha kompakte dhe marrje e menaxhuar: `TcpStream` nuk mban bufera bërësi kur është bosh, doreza, shtypësi i përbashkët dhe zotëria e kollektit me një dritare opsionale marrjeje bien nën 128 byte gjendje. `recv_managed` merr bllok nga kollekti i shtypësit, `AsyncReadManaged::fill_buf` dhe `consume` lexojnë direkt në atë bllok, dritara kthehet menjëherë pasi boshësohet.
- Shkrimi pa kopjim sipas nevojës: `AsyncWriteRent::write` ndjek gjithmonë rrugën e zakonshme të dërgimit; `write_zc` zgjedh shprehimisht dërgimin pa kopjim dhe, kur ngarkesa arrin `SEND_ZC_THRESHOLD` (4096 bajte), ia kalon drajverit për dërgim pa kopjim. Ngarkesat më të vogla kopjohen ende në kernel, për të shmangur koston shtesë të regjistrimit dhe të callback-it të përfundimit për kuadrot e vegjël.
- Dy gjysma full-duplex pa operacione atomike: `split` jep `ReadHalf` dhe `WriteHalf` me huam, pa alokim dhe pa rritur numrin e referencave; `into_split` dorëzon dy gjysma me pronësi, secila mban një mbrojtës të përbashkët, leximi dhe shkruarja mund të kryhen njëkohësisht, doreza mbyllet kur gjysma e fundit anulohet. `OwnedReadHalf::reunite` bashkon dy gjysmat e së njëjtës rrjedhe te `TcpStream`, duke marrë edhe dritaren e pamirëpërdorur; çiftimi midis rrjedhesh kthen `ReuniteError` me dy gjysma.

## Kontrolli i veçorive

| Veçoria | Gjendja | Funksioni |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Ndërtimi parazgjedhës | Pa veçori | Lidhje lokale, bashkëlidhje, dëgjim, ndarje dhe marrje/dërgim, pa varësi nga [hio_mesh](https://docs.rs/hio_mesh) |
| `mesh` | Jo parazgjedhës | Shton `TcpListener::serve_dispatch` dhe `TcpError::Mesh`, fut varësinë [hio_mesh](https://docs.rs/hio_mesh) |

## Struktura e moduleve

- `src/lib.rs`: Deklarimet e moduleve dhe re-eksportimet e rrënjës së crate.
- `src/error.rs`: Hapat e dështimit të `TcpError` `Net`, `Io`, `Closed`, `ManagedPending` dhe `Mesh`, si dhe konvertimi te `std::io::Error`.
- `src/sock.rs`: Ndërtuesi `TcpSock` dhe procesi i lidhjes dhe bashkëlidhjes.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` dhe tre lloje cikle pranimi.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, dritara e marrjes së menaxhuar dhe dërgim i përshtatshëm.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, mbrojtësi i përbashkët i brendshëm dhe `ReuniteError`.
- `examples/tcp_echo.rs`: Shfaqje e plotë e dëgjimit të përsërdorur, lidhjes me hapje rrugësh, gjysmave të ndara dhe leximit të menaxhuar.

## Shembull përdorimi

Shembull plotësisht i ekzekutueshëm që korrespondon me `examples/tcp_echo.rs`:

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

## Sfondi i dizajnit

Deskriptori mund të regjistrohet vetëm një herë, kjo kufizim përcakton formën e interfazit. `bind` i `TcpSock` konsumon dhe kthen veten, vlera e lidhur përsëri jep `InvalidInput`; `listen` dhe `connect` e marrin dorezën sipas vlerës, thirrësi nuk mund ta përdorë më pas dorëzimin. Hapat e hapjes rrugësh fiksohen si opsione përsërdorjeje, lidhje lokale dhe bashkëlidhje me kundërshtarin.

Kur dëgjuesi lidh të njëjtin adres, bërësi i shpërndan lidhjet e reza në radha të ndryshme, ndarja midis bërësve nuk kërkon asnjë transport të të dhënave. `accept_unbound` kthen doreza jo të regjistruara, politika e vendosjes kështu mund ta shohë adresin qëllim përpara se ndonjë bërës të e mori; `serve_dispatch` e dërgon dorezën direkt te bërësi i punës, duke shmangur udhëtimin e regjistrimit te bërësi i marrjes dhe migrimit.

Rrjedha i shtyn buffer-at e kernel-it derisa të nevojiten vërtet. Marrja e menaxhuar përdor një bllok pishine për një operacion leximi; ai kthehet menjëherë sapo dritarja konsumohet plotësisht dhe lidhjet inactive nuk zënë asnjë bllok. Leximet e zakonshme vazhdojnë të marrin hua buffer-in e thirrësit. Dërgimi pa kopjim kërkon regjistrimin e kujtesës dhe pritjen e përfundimit; kostoja fikse nuk justifikohet për ngarkesat e vogla, ndaj `write_zc` kalon midis dërgimit pa kopjim dhe kopjimit sipas `SEND_ZC_THRESHOLD`. `AsyncWriteRent::write` nuk merr pjesë në këtë kalim dhe ndjek gjithmonë rrugën e zakonshme të dërgimit.

Ndarja bëhet vetëm brenda një bërthame të vetme. Gjysmat e marra hua nuk mbajnë numërues referencash; gjysmat me pronësi ndajnë një mbrojtës përmes `Rc`, i cili liron sinkronisht dorezën kur shkatërrohet gjysma e fundit. Drejtimet e leximit dhe të shkrimit janë të pavarura nga njëra-tjetra, por shtresa e gatishmërisë mban vetëm një pritës për secilin drejtim, ndaj dy detyra nuk mund të presin njëkohësisht për të njëjtin drejtim. Mbrojtësi liron dorezën sinkronisht në fijen thirrëse përmes `sock_drop`, pa alokuar detyra, pa u varur nga ekzekutori dhe pa shkaktuar rrjedhje.
