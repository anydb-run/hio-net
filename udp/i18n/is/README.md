[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

UDP-hluti hio. Hann byggir á sokkaundirstofni í [hio_net](https://docs.rs/hio_net) og skilvörpnum fyrir skilaboðadrif í [hio_trait](https://docs.rs/hio_trait), og veitir portpólabinding, tengda sokkar, lotupökkun og -útpökkun upp að 64 pakkum, stillingu á skiptingu og samsetningu (offloading), og óblokkerandi hraðleið sem ekki skiptir um koroutine við heit brot.

Skilaboðasstakið hefur tvo hraða. Asynkóna mótunin hleypur á verkefninu þar til kjarninn ber fram og vekur það; `try_`-öryggið ber einu skipti til kerfiskall, og mótun er `None` strax þegar sokkurinn er tómur. Sama viðfangstveittin veitir báðar, þannig að reactorinn getur sent nokkur `try_`-kall í röð til að hreinsa biðlista og aðeins snúið aftur í asynkóna bið þegar þessu er alveg tómt.

## Mikilvæg eiginleiki

- Gáttasafn með samfelldum gáttum: `UdpSock::bind_pool` bindur `cnt` samfelldar gáttir. Þegar gáttin `P` er tilgreind er bundið við `P, P+1, …` í röð; þegar gáttin er 0 er fyrst bundið við tímabundna gátt og síðan er haldið áfram að binda eftirfarandi pláss út frá gáttinni sem kjarninn valdi, þannig að gáttirnar í safninu eru alltaf samfelldar. Ef gáttirnar klárast eða binding einhvers plássar mislykkast er öllum sokkum sem þegar hefur verið bundið sleppt samstillt og engir lýsirar skiljast eftir.
- Viðfangstveita og NAT-holgrauttur: `UdpSock::from_std` tekur við staðlaðum sokkum sem eru þegar bundnir beint, án þess að endurnýta lýsinguna, og port og kjarnastað sem valdir var í holgrauttafarið er geymt eins og er; `from_unbound` tekur við viðfangi sem er enn ekki skráð. `connect` festir sjálfssögð gegnpart, `into_connected` gefur út `ConnectedUdp` sem heldur sömu viðfangstveitu, sem geymir gegnpartslóð og síðari sending og móttöku senda ekki lengur slóð.
- Lota með einu kerfiskalli: `UdpSendBatch` geymir farþega og ámarksslóð í pörum upp að `BATCH_CAP` (64), `UdpRecvBatch` undirbýr skrífæran búffer og einni upplýsingu fyrir hvern slöttu. Þau tveir skilgreina `UdpBatch` og `UdpBatchMut` eigedáðasamninga, þannig að lotaöskurnar geta örugglega snúið aftur á meðan kjarninn heldur farþeganum. Fylgitalan er fjöldi pakka sem kjarninn tekur við, sem getur verið minna en biðlistalengd; `drain_front` tekur þessari sendu frumhluta og getur síðan haldið áfram með afganginn, lotusending með tómum biðlista er hafnað með `EmptyBatch` án þess að senda niður í drif.
- Póllað móttökuslöttu: `UdpRecvBatch::from_net_pool` færi úr innri `NetBufPool` `SizeClass::K2` (2KB, einn Ethernet-rammi með tæknisvöllum) hluta, í stöðugri brot er aðeins pólluhlutum endurháð og ekki skiptur aftur. Hver slöttu er núllsett einu sinni við hleðslu, og `try_recv_batch` getur því örugglega leitt allan búfferkapasitet yfir í kjarnann.
- Offloading-stilling: `set_gro` snýr inn móttøkusamsetningu, `gso_max_seg` tilkynnar hámarkspakka fyrir eitt hlut (1 þýðir ekki studd), `set_tos_ecn` stillir straumurflokkbit sem ber ECN-bita. Vettur sem stóð ekki tekur við beiðninni og heldur upphaflegri hegðun, kallar þarf ekki að greina vett.
- Óblokkerandi hreinsun: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` skilja aðeins `None` við `WouldBlock` eða `EAGAIN`, öll önnur niðurstöður (með fastum villum) eru pakkaðar í `Some`, þannig að reactorinn mistekur ekki fasta villum fyrir „ekki neitt til baka" og reynir aftur. `send_gso` og `try_send_gso` hafna með `InvalidSegSize` og skila búfferi þegar hlutur er 0; einu `try_send_gso` skiptir mest `BATCH_CAP` hlut, lengri búffer er sendur áfram eftir skildum bitum.

## Einingarskipan

- `src/lib.rs`: Einingayfirlýsing og lágmarkur endurútgáfu við crate-rot.
- `src/error.rs`: Villustriki `UdpError` – `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` – og umbreyting á `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` og tvær lotu eigedáðaskilgreiningar.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, lúkinvörður og allir sending- og móttökuvegar.
- `examples/udp_batch.rs`: Fullkomin sýni af lotusendingu 64 pakka, lotuhreinsun og skiptingarsendingu.

## Notandasýni

Eftirfarandi fullkomið keyranlegt sýni samsvarar `examples/udp_batch.rs`:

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

## Höfundsígrunn

Gegnumflutur margleiðssamlagningar fer eftir tveimur hlutum: hversu mörg skilaboð einu vakna getur borin og hversu mikið einu kerfiskalli getur sent. Pakki-fyrir-pakki asynkón sending og móttöku kostar einu stöðuvélavakningu fyrir hvern pakk í heitum brot; lotumótunin þýst 64 skilaboð í eitt kerfiskall og, ásamt hugbúnaðarskiptingu (GSO í Linux, USO í Windows, `sendmsg_x` í macOS) og móttökusamsetningu (GRO/URO/`recvmsg_x`), fjöldi bita sem flytur á hverju vakningu vaxað margfalt.

Lotaöskurnar eru því höfðaðar að fastri hámarksgrænni. `BATCH_CAP` er ritskráð fasti, og langi báðra öskuranna ná ekki yfir hana, brotstærð er því takmörkuð á einum stað. Sendilota geymir farþega og ámarksslóð í tveimur samsíðum töflum, ámarkslöskunnur ferðast eftir vísitölu án þess að þurfa að fara milli eiginleika; móttöku-lota gefur hverju slöttu einni upplýsingu, upprunaslóð, farþegalengd, offloading-hlutur og ECN-bitur eru skildar á einu.

Móttökuslöttu kem beint úr innri pólsins 2KB hluta. 1500 bita MTU með tæknisvöllum passar nákvæmlega í einn hlut, pólluhlutur er endurhæfur á milli brota, og í jafnvægisstöðu myndar móttaka ekki hólpskiptingu. Slöttu er núllsett við hleðslu, þannig að allur hluturinn er stafræktir, og óblokkerandi lotumóttöku getur skilið ráðfæri yfir í kjarnann án óstafræktur lestri.

Óblokkerandi og asynkóna eiga sömu viðfangstveitur, munurinn er aðeinn í merkingunni. `try_`-öryggið fylgir strönglega reglunni „aðeins `WouldBlock`/`EAGAIN` gefur `None`", þannig að reactorinn verður ekki leiddur í að endurnýta þegar raunvillur á stað; asynkóna mótunin heldur áfram að sinna hleypingu og vakningu. Kallarinn getur fyrst hreint biðlistann og síðan biðið, þannig að vakningarnar lágmarkast í sama stigi og brot.

Handföngin eru línuleg. `bind`, `bind_with_cfg`, `bind_pool`, `from_std` og `from_unbound` skila einstökum eiganda, en `close` og `into_connected` taka handfangið eftir gildi; eyðingin fer fram í gegnum `sock_drop` og losar það samstillt á þræði kallandans án úthlutana. Aðeins þegar `close().await` er kallað beint er beðið eftir ósamstilltri lokun í reklinum og villu skilað, og hvorug leiðin veldur leka á lýsirum.
