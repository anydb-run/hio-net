[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio UDP sluoksnis. Remiantis [hio_net](https://docs.rs/hio_net) lizdų pagrindu ir [hio_trait](https://docs.rs/hio_trait) duomenų paketų variklio sutartimi, jis teikia priekločių grupių prisijungimą, prijungtus lizdus, 64 paketų grupinį siuntimą ir gavimą, segmentavimo bei sujungimo iškrovos optimizavimą ir neblokruojantį greitąjį kelią, kuriame karštoje spūstyje korutinės neperjungiamos.

Duomenų paketų stakas turi du greičius. Asinchroninis interface sustabdo užduotį ir laukia, kol branduolys padarys pažangą, tada pabunda; `try_` šeima atlieka tik vieną sistemos šaukimą, kai lizdas tuščias, nedelsdama grąžina `None`. Tas pats rankenių rinkinys teikia abu metodus, reaktorius gali iškart atlikti keliasdešimt `try_` šaukimų, kad ištuštintų eilę, ir tik tada, kai ji tikrai tuščia, pereina prie asinchroninio laukimo.

## Pagrindinės savybės

- Nuoseklų prievadų rinkinys: `UdpSock::bind_pool` pagal `cnt` riša nuoseklas prievadas. Nurodžius prievadą `P`, iš eilės rišamos `P, P+1, …`; kai prievadas lygus 0, pirmiausia rišamas laikinas prievadas, o tada branduolio pasirinktais prievadais toliau užpildomi vėlesni slotai, todėl rinkinyje esantys prievadai visada būna nuoseklūs. Kai prievadai išnaudojami arba kuriam nors slotui nepavyksta, visi jau sujungti lizdai sinchroniškai atleidžiami, jokių aprašiklių n lieka.
- Rankenių perėmimas ir NAT skverbimas: `UdpSock::from_std` tiesiogiai perima jau prisijungusį standartinį lizdą, be deskriptoriaus perkūrimo, NAT skverbimo etape pasirinkta prieklotė ir branduolio būsena išlaikomi nepakitę; `from_unbound` perima dar neregistruotą rankenę. `connect` fiksuoja numatytąjį priešingąjį galą, `into_connected` perduoda tą pačią rankenę turintį `ConnectedUdp`, kuris saugo priešingo galo adresą, tolesniame siuntime ir gavime adresas nebeatimamas.
- Vieno sistemos šaukimo grupinis apdorojimas: `UdpSendBatch` pagal `BATCH_CAP` (64) ribą poromis saugo apkrovą ir tikslinį adresą, `UdpRecvBatch` kiekvienam laukui paruoša vienetą rašomojo buferio ir vieną metaduomenų įrašą. Abu atitinka atitinkamai `UdpBatch` ir `UdpBatchMut` savininkos sutartis, kol branduolys laiko apkrovą, grupiniai konteineriai gali saugiai grąžinti. Grąžintas skaičius yra branduolio priimta paketų dalis, kuri gali būti mažesnė už eilės ilgį; `drain_front` pašalina šią išsiųstą priešakinę dalį, po kurios galima tęsti likusią dalį, tuščios eilės grupinio siuntimo atveju `EmptyBatch` atmetamas ir nenaudėtinamas varikliui.
- Grupinių gavo laukų pool'as: `UdpRecvBatch::from_net_pool` iš branduolio `NetBufPool` skolina `SizeClass::K2` (2KB, vienas Etherneto rėmelis su protokolo antraštemis) kategorijos blokus, stabilioje spūstyje grąžinami tik pool'ų blokai, naujų neskuriamas. Kiekvienas laukas įkėlimo metu nuliuojamas vieną kartą, todėl `try_recv_batch` gali saugiai perduoti visą bloko talpą branduoliui.
- Iškrovos optimizavimas: `set_gro` įjungia gavimo sujungimą, `gso_max_seg` atskleidžia didžiausią vieno segmento apkrovą (1 reiškia, kad nepalaikoma), `set_tos_ecn` nustato srauto klasės baitą su ECN bitais. Nepalaikančiose platformose prašymas priimamas, bet elgesys lieka nepakitęs, šaukiantis platformos nemato.
- Neblokruojantis ištuštavimas: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` griežtai grąžina `None` tik esant `WouldBlock` ar `EAGAIN`, kiti rezultatai (įskaitant kietas klaidas) visada supakuojami į `Some`, reaktorius tikros klaidos nesupranta kaip „dar nėra duomenų" ir nebandytų iš naujo. `send_gso` ir `try_send_gso` kai segmento ilgis 0, atmetami su `InvalidSegSize` ir grąžinamas buferis; viename `try_send_gso` šaukime aptariama ne daugiau kaip `BATCH_CAP` segmentų, ilgesnis buferis tęsiamas pagal grąžintą baitų skaičių.

## Modulio struktūra

- `src/lib.rs`: modulių deklaracijos ir crate šaknies plokščias pertvarkymas.
- `src/error.rs`: `UdpError` klaidų šakos `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` ir konvertavimas į `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` ir du grupinės savininkos realizacijos.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, uždarymo sargai ir visi siuntimo bei gavimo keliai.
- `examples/udp_batch.rs`: 64 paketų grupinio siuntimo, grupinio ištuštavimo ir segmentuoto siuntimo pilnas pavyzdys.

## Naudojimo pavyzdžiai

Toliau pateikiamas pilnas veikiančias pavyzdys atitinka `examples/udp_batch.rs`:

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

## Projektavimo kontekstas

Daugkelių maršrutų agreguotojo srauto dydis priklauso nuo dviejų dalykų: kiek duomenų paketų galima nusinešti per vieną pabudimą ir kiek jų per vieną sistemos šaukimą. Pakas po pakas asinchroninis siuntimas ir gavimas karštoje spūstyje kiekvienam paketui apmoka korutinio pabudimo kainą, grupinis interface 64 duomenų paketus įsuteikia vienam sistemos šaukimui, kartu su aparatiniais segmentavimu (Linux GSO, Windows USO, macOS `sendmsg_x`) ir gavimo sujungimu (GRO/URO/`recvmsg_x`), per pabudimą pernešamų baitų skaičius kartais didėja.

Grupiniai konteineriai todėl projektuojami su fiksuota riba. `BATCH_CAP` yra kompiliacijos metu konstanta, abiejų konteinerių lentelės ilgio neviršija, spūsties mastas apribotas vienoje vietoje. Siuntimo grupė apkrovą ir tikslinį adresą laiko dviejose lygiagretių lentelėse, adresą atimamas pagal indeksą, be struktūrinio šuolio; gavimo grupė kiekvienam laukui suteikia vieną metaduomenų įrašą, šaltinio adresas, apkrovos ilgis, iškrovos segmento ilgis ir ECN bitai atnešami viename grąžinime.

Gavimo laukai tiesiogiai ateina iš branduolio pool'ų 2KB kategorijos. 1500 baitų MTU su protokolo antraštemis tiksliai telpa viename bloke, pool'ų blokai tarp spūsčių kartotinai grąžinami, stabilioje būsenoje gavimas nesukelia eilutės skyrimo. Laukas įkėlimo metu nuliuojamas, visas bloko talpa yra su inicializuoti bajtai, neblokruojantis grupinis gavimas gali perduoti žalią skirstyną branduoliui be neinitializuoto skaitymo.

Neblokruojantis ir asinchroninis dalijasi tuo pačiu rankenių rinkiniu, skirtumas tik semantika. `try_` šeima griežtai laikosi „tik `WouldBlock`/`EAGAIN` yra `None`", reaktorius sutikęs tikrą klaidą nesuklysta ir nebandytų iš naujo; asinchroninis interface toliau atlieka sustabdymą ir pabudimą. Šaukiantis gali pirmiausia ištuštinti ir tada laukti, pabudimų skaičių sumažinant iki spūsčių dažnio.

Rankos yra tiesinio tipo. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` perduoda vienintelį savininką; `close` ir `into_connected` paima pagal reikšmę; dekonstrukcija per `sock_drop` paskambinančiame grioviame atleidžia sinchroniškai be jokio atminties skyrimo, o išskirtinis `close().await` palaukia draiverio asinchroninio uždarymo ir grąžina klaidą – jokių aprašiklių neprorimta nei viena keliu.
