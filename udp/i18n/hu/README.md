[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

A hio UDP rétege. A [hio_net](https://docs.rs/hio_net) szocket-alap és a [hio_trait](https://docs.rs/hio_trait) datagram-vezérlő szerződése fölé épülve porttáras kötést, csatolt szoketteket, 64 csomagos batch adás-vételezést, segmentálási és egyesítési offload-hangolást, valamint nem blokkoló gyorsutat biztosít, amely forró burstok alatt nem vált koroutine-t.

A datagram-stack két sebességi szintet kínál. Az aszinkron interfész felfüggeszti a feladatot, és csak akkor ébreszti fel, amikor a kernel halad előre; a `try_` sorozat egyetlen rendszerhívást ad le, és üres szoketnél azonnal `None`-t ad vissza. Ugyanaz a handler mindkét módot biztosítja: a reaktor több tucat `try_`-vel egy-egy sorozatban kiürítheti a sorrendet, és csak valóban üres esetén tér vissza az aszinkron várakozáshoz.

## Főbb jellemzők

- Folyamatos portpool: a `UdpSock::bind_pool` a `cnt` alapján folyamatos portokat köt be. Ha a megadott port `P`, sorban a `P, P+1, …` portokat köt be; ha a port 0, először egy ideiglenes portot köt be, majd a kernel által kiválasztott porton folytatja a következő slotok bekötését, így a poolban a portok mindig folytonosak maradnak. Ha elfogytak a portok, vagy bármely slot bekötése sikertelen, a már bekötött socketeket mind szinkron módon felszabadítja, és nem marad leíró.
- Handler-átvétel és NAT-lyukasztás: az `UdpSock::from_std` közvetlenül átveszi a már kötött standard szoketet, nem nyitja újra a leíró; a lyukasztási fázisban kiválasztott port és a kernel állapota változatlanul megmarad. Az `from_unbound` a még nem regisztrált handle-eket veszi át. A `connect` rögzíti az alapértelmezett társoldali címet, az `into_connected` egy ugyanazzal a handlerrel rendelkező `ConnectedUdp`-t ad, amely tárolja a társoldali címet; a további adás-vételezésnél már nem kell címet megadni.
- Egyetlen rendszerhívásos batch-művelet: az `UdpSendBatch` a `BATCH_CAP` (64) felső határig páronként tárolja a terhelést és a célcímet, az `UdpRecvBatch` minden helyhez egy írható puffert és egy metaadat-jeget készít. Mindkettő a `UdpBatch` illetve a `UdpBatchMut` tulajdoníró szerződését valósítja, így a kernel a terhelés birtoklása alatt a batch konténer biztonságosan adható vissza. A visszatért számláló a kernel által elfogadott csomagok száma, ami kisebb lehet a sorrend hosszánál; a `drain_front` a már elküldött prefix eltávolítása után a maradék továbbadása lehetséges, üres sorrendnél a batch-adás `EmptyBatch`-tal utasítja el és nem adja tovább a driverné.
- Táras vevő helyek: az `UdpRecvBatch::from_net_pool` a kernelen belüli `NetBufPool`-ból `SizeClass::K2` (2 KB, egy ethernet keret protokoll-fejekkel) méretosztályú blokkokat kér; stabil burstok alatt csak a pool-blokkok recycling-ja történik, újabb allokáció nélkül. Minden hely betöltésekor egyszer nullázásra kerül, így a `try_recv_batch` biztonságosan átadhatja a teljes kapacitást a kernelnek.
- Offload-hangolás: a `set_gro` be- vagy kikapcsolja a vevőoldali egyesítést, a `gso_max_seg` a maximális egyes szegmens terhelést jelenti (1 = nem támogatott), a `set_tos_ecn` az ECN biteket hordozó forgalmi kategória bájtot állítja be. A nem támogató platformok elfogadják a kérést és a korábbi viselkedést őrzik meg, a hívónak nem kell platformot vizsgálnia.
- Nem blokkoló kiürítés: a `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` szigorúan csak `WouldBlock` vagy `EAGAIN` esetén ad vissza `None`-t; minden más eredmény (kemény hibák is) `Some`-ben csomagolva tér vissza, így a reaktor nem tekinti kemény hibát „ideiglenes ürességre" és nem újrapróbálkozáson jár. A `send_gso` és a `try_send_gso` 0 hosszúságú szegmensnél `InvalidSegSize`-tel utasít el és visszatéríti a puffert; egy `try_send_gso` hívás legfeljebb `BATCH_CAP` szegmenst fed le, a hosszabb puffer a visszaadott bájtöketszám szerint folytatódik.

## Modulstruktúra

- `src/lib.rs`: moduldeklarációk és a crate gyökér sík újratovábbítása.
- `src/error.rs`: az `UdpError` hibaelágazásai: `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, valamint a `std::io::Error`-ra való konverzió.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` és a két batch-tulajdoníró implementáció.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, lezáró őr és az összes adás-vételezési út.
- `examples/udp_batch.rs`: 64 csomagos batch-adás, batch-kiürítés és szegmentált adás teljes demója.

## Használati példa

Az alábbi teljes, futtatható példa az `examples/udp_batch.rs`-tel felel meg:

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

## Tervezési háttér

A többútvonalú aggregáció sávsélessége két dologtól függ: egy-egy ébredés hány datagramot visz el, és egy rendszerhívással hány adható le. Csomagonkénti aszinkron adás-vételezés forró burstok alatt csomagonként egy állapotevészt fizet; a batch interfész 64 datagramot présel egyetlen rendszerhívásba, hardveres szegmentálással (Linux: GSO, Windows: USO, macOS: `sendmsg_x`) és vevőoldali egyesítéssel (GRO/URO/`recvmsg_x`) párosítva – így egységnyi ébredésen átadott bájtöketszám többszörözni.

A batch-konténerek ezért fix felső határral lettek tervezve. A `BATCH_CAP` fordítási időbeli konstans, mindkét konténer tábla-hossza nem haladja meg; a burst-méret egy ponton van korlátozva. A batch-adás a terhelést és a célcímet két párhuzamos táblában tárolja, index szerinti cím-eléréssel, nincs ugrás a struktúrák között; a batch-vétel minden helyhez egy metaadat-jeget rendel, így forrás-cím, terhelési hossz, offload szegmishossz és ECN bitek egyben adódnak vissza.

A vevő helyek közvetlenül a kernel-en belüli pool 2 KB-os méretosztályából jönnek. 1500 bájtos MTU protokoll-fejekkkel pont egy blokkba fér; a pool-blokkok burstok között újrahasznosítva szolgálnak, stabil állapotban a vétel nem generál heap-allokációt. A helyek betöltéskor nullázva lesznek, így a teljes kapacitás inicializált bájtokból áll; a nem blokkoló batch-vétel nyers slice-ot adhat a kernelnek inicializálatlan olvasás nélkül.

A nem blokkoló és az aszinkron módok ugyanazokat a handle-eket használják, csak a szemantika tér el. A `try_` sorozat szigorúan betartja az elvet, hogy „csak `WouldBlock`/`EAGAIN` esetén `None`"; valós hiba esetén a reaktor nem tévedhetett újrapróbálkozásba. Az aszinkron interfész továbbra is a felfüggesztés és ébresztés feladatait látja el. A hívó előbb kiürítheti, majd várhat, így az ébredések száma a burstok számával arányos marad.

A fogantyú lineáris. A `bind`, `bind_with_cfg`, `bind_pool`, `from_std` és `from_unbound` egyetlen tulajdonost ad át, a `close` és az `into_connected` pedig értékben veszi át; a destruktur a `sock_drop`-on keresztül a hívó szálban, allokáció nélkül, szinkron módon felszabadítja, az explicit `close().await` pedig várja a driver aszinkron lezárását és hibát ad vissza – mindkét útvonalon nincs leíró-szivárgás.
