[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Vrstva UDP v hio. Nad socketovým základom z [hio_net](https://docs.rs/hio_net) a kontraktom datagramového ovládača z [hio_trait](https://docs.rs/hio_trait) poskytuje viazanie fondu portov, pripojené sockety, dávkové odosielanie a prijímanie 64 paketov, ladenie odťaženia segmentácie a zlučovania, ako aj neblokujúcu rýchlu cestu, ktorá pri intenzívnych zábleskoch neprepína korutiny.

Datagramový zásobník má dve rýchlosti. Asynchrónne rozhranie pozastaví úlohu a zobudí ju, keď jadro dosiahne pokrok; séria `try_` vykoná iba jedno systémové volanie a ak je socket prázdny, okamžite vráti `None`. Rovnaká sada popisovačov poskytuje oboje, takže reaktor môže najprv za sebou zavolať niekoľko desiatok volaní `try_` a vyprázdniť frontu, a až keď je skutočne prázdna, prejsť späť na asynchrónne čakanie.

## Hlavné vlastnosti

- Kontinuálny portový pool: `UdpSock::bind_pool` podľa `cnt` viaže po sebe idúce porty. Pri zadanom porte `P` sa postupne viažu `P, P+1, …`; ak je port 0, najprv sa viaže dočasný port, potom sa portmi vybranými jadrom obsadia ďalšie sloty a porty v pooli tak zostávajú vždy po sebe idúce. Pri vyčerpaní portov alebo zlyhaní ktoréhokoľvek slotu sa všetky viazané sokety synchronne uvoľnia a nezanechajú žiadne deskriptory.
- Prevzatie popisovača a prebíjanie NAT: `UdpSock::from_std` priamo prevezme už viazaný štandardný socket bez opätovného otvorenia deskriptora; port vybraný počas prebíjania NAT a stav jadra zostanú nezmenené. `from_unbound` prevezme zatiaľ neregistrovaný popisovač. `connect` nastaví predvoleného partnera a `into_connected` poskytne `ConnectedUdp`, ktorý drží rovnaký popisovač. Ten uchová adresu partnera, takže pri ďalšom odosielaní a prijímaní sa adresa už neodovzdáva.
- Dávkové spracovanie jediným systémovým volaním: `UdpSendBatch` ukladá dvojice úžitkového zaťaženia a cieľových adries s horným limitom `BATCH_CAP` (64), zatiaľ čo `UdpRecvBatch` pripraví pre každý slot zapisovateľnú vyrovnávaciu pamäť a jednu položku metadát. Obe implementujú kontrakty vlastníctva `UdpBatch` a `UdpBatchMut`, takže kontajner dávky sa môže bezpečne vrátiť, kým jadro drží úžitkové zaťaženie. Vrátený počet predstavuje počet paketov prijatých jadrom a môže byť menší ako dĺžka fronty; `drain_front` odstráni túto už odoslanú prednú časť a zvyšok je možné odosielať ďalej. Dávkové odoslanie prázdnej fronty sa odmietne chybou `EmptyBatch` a neodovzdá sa ovládaču.
- Prijímacie sloty z fondu: `UdpRecvBatch::from_net_pool` si z fondu `NetBufPool` v jadre požičiava bloky triedy `SizeClass::K2` (2 KB, jeden ethernetový rámec s protokolovými hlavičkami), takže pri stabilnom toku zábleskov sa iba recyklujú bloky fondu a nevykonávajú sa nové alokácie. Každý slot sa pri vložení raz vynuluje, takže `try_recv_batch` môže jadru bezpečne odovzdať celú jeho kapacitu.
- Ladenie odťaženia: `set_gro` zapína a vypína zlučovanie pri príjme, `gso_max_seg` uvádza maximálne úžitkové zaťaženie jedného segmentu (1 znamená, že nie je podporované) a `set_tos_ecn` nastaví bajt triedy prenosu obsahujúci bity ECN. Nepodporované platformy požiadavku prijmú a zachovajú pôvodné správanie, takže volajúci nemusí platformu zisťovať.
- Neblokujúce vyprázdňovanie: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch` a `try_send_gso` vracajú `None` striktne iba pri `WouldBlock` alebo `EAGAIN`; všetky ostatné výsledky (vrátane tvrdých chýb) sú zapuzdrené v `Some`, takže reaktor nebude tvrdé chyby považovať za „dočasne žiadne dáta“ a skúšať to znova. `send_gso` a `try_send_gso` pri nulovej dĺžke segmentu odmietnu požiadavku chybou `InvalidSegSize` a vrátia vyrovnávaciu pamäť; jedno volanie `try_send_gso` pokryje najviac `BATCH_CAP` segmentov a pri dlhšej vyrovnávacej pamäti sa zvyšok odosiela podľa vráteného počtu bajtov.

## Štruktúra modulov

- `src/lib.rs`: deklarácie modulov a ploché re-exporty v koreňovom module crate.
- `src/error.rs`: varianty chýb `UdpError` `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` a konverzia na `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` a dve implementácie vlastníctva dávok.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, strážca zatvorenia a všetky cesty odosielania a prijímania.
- `examples/udp_batch.rs`: kompletná ukážka dávkového odoslania 64 paketov, dávkového vyprázdňovania a segmentovaného odosielania.

## Príklad použitia

Nasledujúci úplný spustiteľný príklad zodpovedá `examples/udp_batch.rs`:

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

## Pozadie návrhu

Priepustnosť agregácie viacerých ciest závisí od dvoch vecí: koľko datagramov je možné spracovať pri jednom zobudení a koľko ich je možné odovzdať jedným systémovým volaním. Asynchrónne odosielanie a prijímanie po paketoch vyžaduje pri intenzívnych zábleskoch pre každý paket jedno zobudenie stavového automatu; dávkové rozhranie natlačí 64 datagramov do jedného systémového volania a v kombinácii s hardvérovou segmentáciou (GSO v Linuxe, USO vo Windowse, `sendmsg_x` v macOS) a zlučovaním pri príjme (GRO/URO/`recvmsg_x`) mnohonásobne zvýši počet bajtov prenesených na jedno zobudenie.

Kontajnery dávok sú preto navrhnuté s pevným horným limitom. `BATCH_CAP` je konštanta známa pri kompilácii, dĺžky tabuliek oboch kontajnerov ho neprekračujú a veľkosť záblesku má obmedzenie len na jednom mieste. Odosielacia dávka ukladá úžitkové zaťaženie a cieľové adresy v dvoch paralelných tabuľkách a adresy vyberá podľa indexu, takže netreba preskakovať medzi štruktúrami; prijímacia dávka priraďuje každému slotu jednu položku metadát a naraz vracia zdrojovú adresu, dĺžku úžitkového zaťaženia, dĺžku segmentu pre odťaženie a bity ECN.

Prijímacie sloty pochádzajú priamo z veľkostnej triedy 2 KB fondu v jadre. MTU 1500 bajtov plus protokolová hlavička sa presne zmestí do jedného bloku; bloky fondu sa medzi zábleskami opakovane recyklujú, takže príjem v ustálenom stave nevytvára alokácie na halde. Sloty sa pri vložení vynulujú, takže celá ich kapacita pozostáva z inicializovaných bajtov a neblokujúci dávkový príjem môže jadru odovzdať surový rez bez čítania neinicializovanej pamäte.

Neblokujúce a asynchrónne operácie používajú rovnakú sadu popisovačov, líšia sa iba sémantikou. Séria `try_` striktne dodržiava pravidlo, že `None` znamená iba `WouldBlock`/`EAGAIN`, takže pri skutočnej chybe reaktor nebude nesprávne pokúšať operáciu zopakovať; asynchrónne rozhranie naďalej zabezpečuje pozastavenie a zobudenie. Volajúci môže najprv vyprázdniť frontu a až potom čakať, čím zníži počet zobudení na úroveň rádovo zodpovedajúcu počtu zábleskov.

Úchyt je lineárny. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` odovzdávajú jedinečného vlastníka, `close` a `into_connected` berú hodnotou; deštruktor prostredníctvom `sock_drop` synchronne uvoľní bez akejkoľvek alokácie vo volajúcom vlákne, explicitné `close().await` čaká na asynchrónné ukončenie ovládača a vráti chybu – žiadna z dvoch dráh nespôsobuje únik deskriptorov.
