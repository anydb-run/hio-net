[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio:n Unix-domain-pistorasi-kerros. Se tarjoaa [hio_trait](https://docs.rs/hio_trait):n `UdsDriver`-polun rajapinnan päällä liitetyt virtaukset, kuuntelijat sekä luku- ja kirjoituspuolet ja vie paikallisen IPC:n, SSH-agentin ja vastaavan samalla koneella tapahtuvan viestinnän yhden ytimen tilausykeliin.

Rajapinta tuntee vain `Path`:n eikä paljasta kuvaustyyppiä, osoiterakennetta tai alustusvakioita; peruskyvyt delegoidaan kokonaan ajurille, crateissa ei ole yhtään alustakohtaista ehdollista käännöstä, eikä se riipu TCP:stä, UDP:stä, DNS:stä, tiedostoista tai synkronoivista pakkauksista.

Käytteleitä hallitaan omistuksen perusteella: `connect`, `accept` ja `accept_unbound` luovuttavat rekisteröidyn tai vielä rekisteröimättömän käytteleyden, `close().await` odottaa, että ajuri on sulkemisen valmis, ja palauttaa virheen, ja purkaja vapauttaa käytteleen synkronisesti kutsuvalla säieniä ilman muistiovutuksia `sock_drop`in kautta. Jaettujen kahden puoliskon välillä jaetaan sama vartija, ja yhteys suljetaan vasta viimeisen puoliston purkautuessa, joten atomilaskentaa tai lukitusta ei tarvita.

## Ominaispiirteet

- Polun sitoutus ja vanhentuneet polut: `UnixListener::bind` ja `bind_with_backlog` antavat polun ainoastaan `UdsDriver::uds_bind`:ille. Vanhentuneen kohdan jälleenkäyttö riippuu ajurista; tämä paketti ei koskaan poista tiedostoa sokeasti, joten se ei ylikirjoita kuuntelua olevaa pistorasiaa tai vieraata tiedostoa.
- Kaksi vastaanottosykliä: `accept_unbound` palauttaa vielä rekisteröimättömän kahvan, jonka kutsuja voi ottaa nykyiselle ytimelle tai luovuttaa ensin sijoitussääntöön; `accept` ottaa nykyiselle ytimelle; `serve` käsittelee yhteydet peräkkäin samassa paikassa; `serve_concurrent` luo jokaiselle yhteydelle oman ytimen tehtävän, joten hidas käsittelijä ei hidasta vastaanottosykliä.
- Lainat ja omistuksen jako: `split` lainaa `ReadHalf`in ja `WriteHalf`in ilman muistipaikkausta tai viittauslaskurin kasvattamista; `into_split` luovuttaa kaksi puolta, jotka kummassakin on oma yhteinen vahti, joiden luku ja kirjoitus voivat toimia kahdessa tehtävässä samanaikaisesti, ja kahva sulkeutuu, kun viimeinen puoli puretaan. `OwnedReadHalf::reunite` yhdistää saman virtauksen kaksi puolta takaisin `UnixStream`:iksi; erivirtausten paritus palauttaa `ReuniteError`in, jossa on kaksi puolta.
- Mahdollinen kahvan siirto: kun ajuri toteuttaa `UdsHandlePassDriver`:n, `send_with_handle` ja `recv_with_handle` siirtävät natiiviä kuvausta atomisesti yhdessä viestissä, jotta avattu tiedosto tai pistorasia voidaan luovuttaa samalla koneella toimivalle prosessille.

## Moduulirakenne

- `src/lib.rs`: moduulideklaraatiot ja crate-juurin uudelleenviennit.
- `src/error.rs`: `UdsError`in virhehaarat `Net`, `Io`, `Closed` sekä muunnokset `std::io::Error`iin.
- `src/stream.rs`: `UnixStream`, yhteydet ja siirrot, sulkeminen, käytteleyden siirto sekä käytteleyden synkroninen vapautus purkautuessa.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` ja kaksi vastaanottosykliä.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, sisäinen yhteinen vahti ja `ReuniteError`.
- `examples/uds_agent.rs`: pituusehtoisia kehysteitä käyttävä SSH-agentin pyynton vastauksen demo.

## Käyttöesimerkki

Seuraava täysin ajettava esimerkki vastaa tiedostoa `examples/uds_agent.rs`. Se ajetaan deterministisellä muistipohjaisella backendillä, ja sen käyttäytyminen on sama kaikilla alustoilla:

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

## Suunnittelutausta

Paikallisissa virtauksissa ei ole verkko-osoitetta, ainoastaan polku. Kun osoite yhdenmukaistetaan `Path`:ksi, kutsujan ei tarvitse tietää kuvaustyyppiä, `sockaddr_un`:in koodausmenetelmää tai alustusvakioita; sitoutus, kuuntelu, vastaanottaminen ja yhteys kaikki delegoidaan `UdsDriver`:ille, joten crateissa ei ole alustakohtaista ehdollista käännöstä.

Vanhentuneiden polkujen semantiikka jätetään ajurille, koska vain ajuri tietää alustakohtaiset sitoutusvirheet. macOS ja Linux voivat ensin erottaa "kukaan ei kuuntele" -tilanteen "tiedostoa käytetään yhä" -tilanteen tutkintayhteydellä, ja Windowsin `AF_UNIX`-säännöt poikkeavat; jos `hio_uds` suorittaisi `remove_file`:n itse, se saattoi poistaa kuuntelua olevan polun tai vieraan tiedoston.

Sulku on lineaarinen. Eksplisiittinen `close().await` odottaa, että ajuri on valmis, ja palauttaa virheen; purkaja vapauttaa käytteleen synkronisesti kutsuvalla säieniä ilman muistiovutuksia `sock_drop`in kautta, ei riipu suorituksesta, eikä kumpikaan polku vuoda kuvaajia. Jakautuminen tapahtuu vain yhdessä ytimessä: lainattu puolisko on vain kaksi yhteistä viitettä; omistava puolisko jakaa yhden vartijan `Rc`:n avulla, ja viimeisen puoliston purkautuessa vapautus on synkroninen. Lukemisen ja kirjoittamisen suunnat ovat itsenäisiä, mutta valmiuskerros pitää kullakin suunnalla vain yhden odottajan, eikä kaksi tehtävää voi odottaa samaa suuntaa samanaikaisesti.
