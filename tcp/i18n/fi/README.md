[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio:n TCP-taso. [hio_net](https://docs.rs/hio_net):n sokettiperustan päällä se tarjoaa lineaarisen sokettirakentajan, kuuntelijan, yhdistetyt virrat ja jaotetut puoliskot, ja tiivistää sitoutuksen, yhteyden, vastaanoton ja lähetyksen yhteen ydintä käyttävään tapahtumakiertoon.

Rajapinta on suunniteltu omistuksen periaatteella: määrittelymenetelmät kuluttavat ja palauttavat rakentajan, `bind`, `listen` ja `connect` siirtävät käsittelytappia arvona, ja jaotetut kaksi puoliskoa jakavat saman deskriptorin ja sulkaisevat yhteyden kun viimeinen puolisko tuhoutuu. Samaa sokettia ei siten rekisteröidä kahdesti, eikä puoliskoiden välillä tarvita atomilaskuria eikä lukkoa.

Sulkemisessa on kaksi polkua: eksplisiittinen `close().await` odottaa ajurin valmistumista ja palauttaa sulkemisvirheen, kun taas tuhoaminen vapauttaa käsitteen ilman allokointia synkronisesti päälangalla `sock_drop`:n kautta eikään estä tapahtelikiötä.

## Ydintoiminnot

- Rei'itystyyppinen uudelleenkäyttö-sitominen: `TcpSock` määrittää uudelleenkäyttöasetukset `set_reuse_addr`- ja `set_reuse_port`-valinnoilla, `bind` avaa ja sitoo paikallisen osoitteen, ja `connect` yhdistää suoraan jo sitoutuneelle käsittelle, jolloin paikallinen portti ei muutu yhdistämisen aikana. Kun ei sitota, `connect` avaa uudet käsitteet ehdokasosoitteista yksi kerrallaan; epäonnistunut vapautetaan synkronisesti ennen seuraavaa yritystä. `connect_with` vie ensimmäisen kuorman käsipainin mukana ja palauttaa puskurin kaikilla virhepoluilla.
- Kaksimoodinen kuuntelu: `TcpListener::bind_reused` ottaa käyttöön sekä osoitteen että portin uudelleenkäytön, jolloin useat ytimet voivat sitoa saman osoitteen ja ydinjakoa uudet yhteydet omille jonoihinsa; `TcpListener::bind` ottaa käyttöön vain osoitteen uudelleenkäytön, jotta uudelleenkäynnistetty palvelin voi hankkia alkuperäisen portin suoraan. `accept_unbound` palauttaa rekisteröimättömän käsittelytappia, `accept` siirtää yhteyden tämän ydille, `serve` käsittelee paikallaan sarjauksessa, ja `serve_concurrent` luo jokaiselle yhteydelle yhden ydintehtävän. Kun `mesh`-ominaisuus on käytössä, `serve_dispatch` siirtää sitoutamattoman käsittelytappia `SockCorePort`:ille, ja sijoittamistrategia lähettää sen vähiten kuormitetulle työydille.
- Kevyt virrat ja hallittu vastaanotto: `TcpStream` ei pidä ydinpuskuria käyttämättömänä; käsittelytappi, jaettu ajuri ja poolin omistaja sekä valinnainen vastaanottokonema mahtuvat alle 128 tavun tilaan. `recv_managed` lainaa lohkoja ajuripoolista, `AsyncReadManaged::fill_buf` ja `consume` lukevat suoraan kyseiseltä lokolta, ja konema palautetaan kun se on tyhjennetty.
- Tarpeelliseen perustuva nollakopiointi-kirjoitus: `AsyncWriteRent::write` käyttää aina normaalia lähetyspolkua; `write_zc` valitsee eksplisiittisesti nollakopiointia – kun kuorma saavuttaa `SEND_ZC_THRESHOLD`:n (4096 tavua), ajurin nollakopiointi hoitaa lähetys; pienemmät kuormat kopioidaan edelleen ydineen, jotta pienillä kehille ei makseta rekisteröinnin ja valmiutekutsujen lisäkustannusta.
- Atomittomat kaksoispuoliskot täydessä kaksoisvirrassa: `split` lainaa `ReadHalf`:n ja `WriteHalf`:n ilman allokaatiota tai viitatemäärän kasvattamista; `into_split` luovuttaa kaksi omistuspuoliskoa, joista jokainen pitää jaettua vartijaa, luku ja kirjoitus voivat edetä samanaikaisesti, ja käsittelytappi suljetaan kun viimeinen puolisko tuhoutuu. `OwnedReadHalf::reunite` yhdistää saman virtauksen kaksi puoliskoa takaisin `TcpStream`:iin, ja ottaa mukaan vielä käyttämättömän vastaanottokoneman; virtausten väliset parit palauttavat `ReuniteError`:n sisältäen molemmat puoliskot.

## Ominaisuuskäytöt

| Ominaisuus     | Tila   | Toiminta                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Oletusrakennus | Ei ominaisuutta | Paikallinen sitominen, yhteys, kuuntelu, jako ja lähetys/vastaus, ei [hio_mesh](https://docs.rs/hio_mesh)-riippuvuutta                          |
| `mesh`   | Ei oletus | Lisää `TcpListener::serve_dispatch`:n ja `TcpError::Mesh`:n, [hio_mesh](https://docs.rs/hio_mesh)-riippuvuus |

## Moduulirakenne

- `src/lib.rs`: Moduulideklaraatiot ja crate-juurien uudelleeneksportointi.
- `src/error.rs`: `TcpError`:n epäonnistumisharat `Net`, `Io`, `Closed`, `ManagedPending` ja `Mesh` sekä `std::io::Error`:n muunnos.
- `src/sock.rs`: `TcpSock`-rakentaja ja sitomis- ja yhteyskuljetus.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` ja kolme vastaanottosykliä.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, hallittu vastaanottokonema ja soveltuva lähetys.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, sisäinen jaettu vartija ja `ReuniteError`.
- `examples/tcp_echo.rs`: Täydellinen esitys uudelleenkäyttö-kuuntelusta, reikäpohjaisesta sitomisesta, jaotettujen puoliskoiden peilauksesta ja hallitusta lukemisesta.

## Käyttöesimerkki

Seuraava täysin suoritettava esimerkki vastaa tiedostoa `examples/tcp_echo.rs`:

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

## Suunnittelutausta

Deskriptorit voidaan rekisteröidä vain kerran, ja tämä rajoite määrää rajapinnan muodon. `TcpSock`:n `bind` kuluttaa ja palauttaa itsensä, ja jo sitoutettu arvo sitouttaessaan antaa `InvalidInput`:in; `listen` ja `connect` ottavat käsittelytappia arvona, ja kutsuja ei voi käyttää sitä siirron jälkeen. Reikäpohjaisuuden tarvitsemat kolme vaihetta on kiinnitetty uudelleenkäyttöasetukseksi, paikallisen osoitteen sitomiseksi ja toisen osapuolen yhteydeksi.

Kun kuuntelijat sitovat saman osoitteen, ydin jakaa uudet yhteydet eri jonoihin, ja ydinten välinen jakaminen ei aiheuta data siirtoa. `accept_unbound` palauttaa rekisteröimättömän käsittelytappia, joten sijoittamistrategia näkee kohdeosoitteen ennen kuin mikään ydin ottaa valtaannottomuuden; `serve_dispatch` siirtää käsittelytappia suoraan työydille, välttäen vastaanottoydintä rekisteröinnin ja siirron välivaiheen.

Virtaus siirtää ydinpuskurin käytön vasta oikeasti tarpeelliseen hetkeen. Hallittu vastaanottaminen käyttää poolilohkoa yhden lukun välityksellä ja palauttaa sen heti, kun ikkuna on kulutettu; tyhjät yhteydet eivät vie lohkkoa. Normaali luku lainaa edelleen kutsujan puskuria. Nollakopiointi-lähetys vaatii muistin rekisteröintiä ja valmiutta odottelua, ja kiinteä alkuhinnasto pienillä kuormilla on epäedullinen, joten `write_zc` vaihtaa nollakopiointiin ja kopiointiin `SEND_ZC_THRESHOLD`:n mukaan; `AsyncWriteRent::write` ei osallistu tähän vaihtoon vaan käyttää aina normaalia lähetyspolkua.

Jakaminen tapahtuu vain yhden ytimen sisällä. Lainattu puoli ei pidä viitealennusta; omistava puoli jakaa yhden vartiijan `Rc`:llä, ja viimeisen puolen purkuvaiheessa vartiija vapautetaan synkronisesti. Luku- ja kirjoitussuunnat ovat itsenäisiä, mutta valmiustaso pitää kutakin suuntaa kohti vain yhden odottajan – kaksi tehtävää ei voi odottaa samaa suuntaa samanaikaisesti. Vartiija vapautetaan `sock_drop`:n kautta synkronisesti kutsuvatimellä, ilman tehtävien jakamista, ilman suorittimen riippuvuutta, eikä se vuoda.
