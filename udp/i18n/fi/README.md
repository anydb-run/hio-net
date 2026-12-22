[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hion UDP-taso. Se rakentuu [hio_net](https://docs.rs/hio_net) pistorasiapohjan ja [hio_trait](https://docs.rs/hio_trait) datagrammi-ohjaimen sopimuksen varaan ja tarjoaa porttiryhmän liittämisen, kytketyt pistorasiat, 64 paketin erikoismääräisen lähetyksen ja vastaanoton, segmentointi- ja yhdistyspurkustuksen säädön sekä ei-lokkauttavan pikapolun, joka ei vaihda yhteisälyjä kuuman puhalluksen aikana.

Datagrammipinoon on kaksi nopeutta. Asynkroninen rajapinta pysäyttää tehtävän ja herättää sen vasta, kun ydellä on edistystä; `try_`-sarja suorittaa vain yhden järjestelmäkutsun ja palauttaa `None` heti, kun pistorasia on tyhjä. Samat kahvat tarjoavat molemmat: reaktori voi suorittaa kymmeniä `try_`-kutsuja peräkkäin ja tyhjentää jonon, ja turvautuu asynkroniseen odotukseen vain todella tyhjässä tilassa.

## Ominaispiirteet

- Jatkuva porttipooli: `UdpSock::bind_pool` sitoo peräkkäisiä portteja `cnt`-parametrin mukaisesti. Kun portti `P` on määritetty, sitoo peräkkäin `P, P+1, …`; kun portti on 0, sitoo ensin väliaikaisen portin ja jatkaa ydinkoneen valitsemalla portilla seuraavien paikkojen sitomisen, jolloin poolin portit ovat aina peräkkäisiä. Kun portit loppuvat tai jokin paikka epäonnistuu, kaikki sitotut soketit vapautetaan synkronisesti, eikä kuvausmerkintöjä jää jäljelle.
- Kahvan ottaminen haltuun ja reikäisku: `UdpSock::from_std` ottaa suoraan haltuun jo liitetyn standardipistorasian, ei avaa kuvausta uudelleen, ja reikäiskuvaiheessa valittu portti sekä ytimen tila säilyvät sellaisenaan; `from_unbound` ottaa haltuun rekisteröimättömän kahvan. `connect` kiinnittää oletusvastapuolen, ja `into_connected` luovuttaa saman kahvan haltuun ottavan `ConnectedUdp`:n, joka tallentaa vastapuolen osoitteen, minkä jälkeen lähetys ja vastaanotto eivät enää välitä osoitetta.
- Yhden järjestelmäkutsun erikoismääräinen käsittely: `UdpSendBatch` tallentaa hyötylataukset ja kohdeosoitteet parittain `BATCH_CAP`:n (64) ylärajaksi, ja `UdpRecvBatch` varaa jokaiselle slotille kirjoitettavan puskin ja metatiedon. Ne toteuttavat kummankin `UdpBatch`:n ja `UdpBatchMut`:n omistussopimuksen, joten erikoismääräinen astia voi palauttaa turvallisesti, vaikka ydin pitää ladatauksen hallinnassaan. Palautettu luku on ytimen hyväksymien paketien määrä, joka voi olla pienempi kuin jonon pituus; `drain_front` poistaa lähetetyn etuosan, jonka jälkeen jäljelle jäävän osan lähetys voi jatkua, ja tyhjän jonon erikoismääräinen lähetys hylätään `EmptyBatch`-virheellä eikä lähetetä ohjaimelle.
- Poolatut vastaanottoslotit: `UdpRecvBatch::from_net_pool` lainaa ytimen `NetBufPool`:sta `SizeClass::K2` (2 KB, yksi Ethernet-paketti protokollan otsakkeineen) koon luokan lohkoja. Stabiilissa puhalluksessa vain poolin lohkot kierrätetään, eikä uutta varausta tehdä. Jokainen sloti nollataan kerran asennettaessa, joten `try_recv_batch` voi turvallisesti antaa koko lohkon kapasiteetin ytimelle.
- Purkustuksen säätö: `set_gro` vaihtaa vastaanotusyhdistämisen päälle/pois, `gso_max_seg` ilmoittaa yksittäisen segmentin enimmäiskuorman (1 tarkoittaa, ettei tueta), ja `set_tos_ecn` asettaa ECN-bittiä kantavan liikennelautaluokan tavun. Alustat, jotka eivät tue toimintoa, hyväksyvät pyynnön ja säilyttävät alkuperäisen käyttäytymisen, joten kutsuva ei tarvitse alustaa tutkia.
- Ei-lokkauttava tyhjennys: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch` ja `try_send_gso` palauttavat `None`ati tarkasti vain, kun `WouldBlock` tai `EAGAIN` esiintyy; kaikki muut tulokset (myös kovavirheet) kääritään `Some`:en, joten reaktori ei tulkitsi kovavirhettä "dataa ei ole hetkessä" ja yritä uudelleen. `send_gso` ja `try_send_gso` hylkäävät `InvalidSegSize`-virheellä ja palauttavat puskin, kun segmentin pituus on 0; yhdessä `try_send_gso`-kutsussa käsitellään enintään `BATCH_CAP` segmenttia, ja pidempi pusku lähetetään jatkossa palautettujen tavujen mukaan.

## Moduulirakenne

- `src/lib.rs`: moduulien julkaisu ja craten juuren tasaiset uudelleenjulkaisut.
- `src/error.rs`: `UdpError`:n virhehaarat `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` sekä muunnos `std::io::Error`:n muotoon.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` ja kaksi erikoismääräistä omistustoteutusta.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, sulkuvartija sekä kaikki lähetys- ja vastaanotuspolut.
- `examples/udp_batch.rs`: 64 paketin erikoismääräinen lähetys, erikoismääräinen tyhjennys ja segmentoitu lähetys – täysi demonstraatio.

## Käyttöesimerkki

Seuraava täysi ajettava esimerkki vastaa tiedostoa `examples/udp_batch.rs`:

```rust
//! Moves a burst of datagrams through one batched system call and drains the
//! replies through the non-blocking path.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, net::Ipv4Addr, rc::Rc};

use hio_buf::{PooledBuf, SizeClass};
use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{DriverCfg, IoBufMut};
use hio_udp::{BATCH_CAP, UdpRecvBatch, UdpSendBatch, UdpSock};

/// Datagrams one burst moves.
const PKT_CNT: usize = BATCH_CAP;

/// Payload length of one datagram.
const PKT_LEN: usize = 64;

/// Segment payload size of the coalesced send.
const SEG_LEN: u16 = 256;

/// Bytes the coalesced send carries, spread over several segments.
const GSO_LEN: usize = SEG_LEN as usize * 4;

/// Rents one 2 KB pool block holding `len` bytes of `seq`.
fn payload_block(core: &NetCore<MockDriver>, seq: u8, len: usize) -> PooledBuf {
  let mut buf = core.pool().alloc_class(SizeClass::K2);
  for slot in &mut buf.as_uninit()[..len] {
    slot.write(seq);
  }
  // SAFETY: the loop above initialized exactly the first `len` bytes, which never
  // exceeds the block capacity.
  unsafe { buf.set_len(len) };
  buf
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Both sockets bind an ephemeral loopback port.
  let sender = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let receiver = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let peer = receiver.local_addr()?;

  exec.block_on(async move {
    // One batch queues one datagram per block rented from the core pool, and the
    // whole queue goes out in a single system call.
    let mut batch = UdpSendBatch::new();
    for seq in 0..PKT_CNT {
      batch.push(payload_block(&core, seq as u8, PKT_LEN), peer)?;
    }
    let (res, _batch) = sender.send_batch(batch).await;
    assert_eq!(res?, PKT_CNT);

    // The receiver drains the burst with one batched receive, then reads the
    // metadata of every datagram it published.
    let mut burst = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP);
    let cnt = receiver
      .try_recv_batch(&mut burst)
      .expect("a queued burst never waits")
      .expect("batched receive");
    assert_eq!(cnt, PKT_CNT);
    for idx in 0..cnt {
      let (payload, meta) = burst.pkt(idx).expect("published datagram");
      assert_eq!(payload.len(), meta.len);
      assert_eq!(meta.addr, sender.local_addr()?);
    }

    // A coalesced send splits one buffer into fixed segments, and the receiver
    // reports one metadata entry per datagram the kernel delivered.
    let payload = payload_block(&core, 0xA5, GSO_LEN);
    let (res, _buf) = sender.send_gso(payload, peer, SEG_LEN).await;
    assert_eq!(res?, GSO_LEN);
    let mut got = 0;
    while got < GSO_LEN {
      match receiver.try_recv_batch(&mut burst) {
        Some(Ok(seg_cnt)) => {
          for idx in 0..seg_cnt {
            let (part, _meta) = burst.pkt(idx).expect("published datagram");
            got += part.len();
          }
        }
        Some(Err(err)) => return Err(err.into()),
        None => break,
      }
    }
    assert_eq!(got, GSO_LEN);

    sender.close().await?;
    receiver.close().await?;
    println!("moved {PKT_CNT} datagrams in one batch and drained {got} segmented bytes");
    Ok::<_, Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## Suunnittelutausta

Monipoluisen aggregoinnin läpimeno riippuu kahdesta: kuinka monta datagrammia yksi herättäminen voi viedä mukaan ja kuinka monta järjestelmäkutsu voi lähettää. Paketti-paketin asynkroninen I/O maksaa kuuman puhalluksen aikana yhden tilakoneherätyksen per paketti. Erikoismääräinen rajapinta pakottaa 64 datagrammia yhteen järjestelmäkutsuun, ja yhdessä laitteistosegmentoinnin (Linuxin GSO, Windowsin USO, macOS:n `sendmsg_x`) ja vastaanotusyhdistämisen (GRO/URO/`recvmsg_x`) kanssa tavut per herätys kasvavat moninkertaisiksi.

Erikoismääräiset astiat on suunnitteltu kiinteän ylärajan mukaan. `BATCH_CAP` on käännösaikavakio, eikä kummankaan astian taulun pituus ylitä sitä – puhalluksen koko on rajoitettu vain yhdessä kohdassa. Lähetyserikoisteen ladataukset ja kohdeosoitteet ovat kahdessa rinnakkaisessa taulussa; osoite haetaan indeksillä ilman rakenteiden välistä siirtymää. Vastaanottoserikoisteelle jokaiselle slotille liitetään yksi metatieto, jolla lähteosoite, ladatauksen pituus, purkusegmentin pituus ja ECN-bitti tuodaan takaisin yhdessä.

Vastaanottoslotit tulevat suoraan ydinsisäisen poolin 2 KB -luokasta. 1500 tavun MTU protokollan otsakkeineen mahtuu täydellisesti yhteen lohkoon, poolin lohkot kierrätetään puhallusten välillä, ja stabiilissa tilassa vastaanotto ei synny heap-varauksia. Slotit nollataan asennettaessa, joten koko lohkon kapasiteetti koostuu alustetuista tavuista, ja ei-lokkauttava erikoismääräinen vastaanotto voi luovuttaa ra'an leikkauksen ytimelle ilman alustamattomia lukuja.

Ei-lokkauttava ja asynkroninen käytävät jakavat samat kahvat; ero on vain semantiikassa. `try_`-sarja noudattaa tiukasti sääntöä, että vain `WouldBlock`/`EAGAIN` tuottaa `None`:n, joten reaktori ei harhata uusintaa todellisessa virheessä; asynkroninen rajapinta jatkaa pysäyttämistä ja herättämistä. Kutsuva voi tyhjentää ensin ja odottaa sen jälkeen, mikä painaa herätysten määrän puhallusten määrän suuruusluokkaan.

Käsittelijä on lineaarinen. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` ja `from_unbound` luovuttavat ainoan omistajan, ja `close` sekä `into_connected` ottavat arvona; purkaminen tapahtuu `sock_drop`in kautta kutsun viivassa synkronisesti ilman allokointia, ja vain eksplisiittinen `close().await` odottaa ajurin asynkronista sulkemista ja palauttaa virheen. Kumpikaan polku ei vuoda kuvausmerkintöjä.
