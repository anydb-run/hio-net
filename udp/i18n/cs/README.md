[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

UDP vrstva knihovny hio. Stojí na soketové základně [hio_net](https://docs.rs/hio_net) a smluvě datagramového ovladače [hio_trait](https://docs.rs/hio_trait) a nabízí vázání portového poolu, připojené sokety, dávkové odesílání a přijímání 64 paketů, optimalizaci segmentačního a slučovacího offloadu a neblokující rychlou cestu pro horké výboje bez přepínání koregu.

Datagramový protokol má dvě rychlosti. Asynchronní rozhraní zavěší úlohu a probudí se až, když jádro udělá pokrok; série `try_` provede pouze jedno systémové volání a vráti `None` okamžitě, když je soket prázdný. Stejný handle poskytuje obojí – reaktor může nejprve zařadit desítky `try_` volání pro vyprázdnění fronty a teprve při skutečném prázdném stavu přepnout na asynchronní čekání.

## Hlavní vlastnosti

- Kontinuální portový pool: `UdpSock::bind_pool` dle `cnt` navazuje kontinuální porty. Je-li zadaný port `P`, navážou se postupně `P, P+1, …`; je-li port 0, nejprve se naváže dočasný port a pak se portem vybraným jádrem navazují zbývající sloty, takže porty v poolu jsou vždy spolu souvislé. V případě vyčerpání portů nebo neúspěchu libovolného slotu se všechny navázané sokety synchronicky uvolní a nezbude žádný deskriptor.
- Převzetí handle a punching: `UdpSock::from_std` přímo převzatoji již spárovaný standardní soket bez nového otevření deskriptoru; porty a stav jádra vybrané v fázi punching zůstávají beze změny. `from_unbound` převzatoji neprohlášený handle. `connect` pevně určí výchozí protistranu, `into_connected` předá `ConnectedUdp` držící tentýž handle, který ukládá adresu protistrany – další odesílání a přijímání pak adresu už nepřenášejí.
- Dávkování s jedním systémovým voláním: `UdpSendBatch` ukládá náklad a cílovou adresu v párech s horním limitem `BATCH_CAP` (64), `UdpRecvBatch` pro každý slot připravuje zápisovou bufer a jeden záznam metadat. Obojí implementuje vlastnickou smlouvu `UdpBatch` respektive `UdpBatchMut` – kontejner dávek může bezpečně vrátit, i když jádro stále drží náklad. Vrácený počet je počet paketů přijatých jádrem a může být menší než délka fronty; `drain_front` odebere odeslanou předponu a lze pokračovat se zbytkem, dávkové odeslání prázdné fronty je odmítnuto jako `EmptyBatch` a nepředává se dál do ovladače.
- Poolované přijímací sloty: `UdpRecvBatch::from_net_pool` zapůjčuje bloky řádu `SizeClass::K2` (2 KB, jeden Ethernet rám včetně protokolových hlaviček) z jádrového `NetBufPool`; při stabilních výbojích se recyclinguje pouze poolový blok, bez další alokace. Každý slot se při naplnění jednou vynuluje, `try_recv_batch` proto může bezpečně předat celou kapacitu bloku jádru.
- Optimalizace offloadu: `set_gro` přepíná přijímací slučování, `gso_max_seg` hlásí maximální velikost nákladu jednoho segmentu (1 znamená nepodporováno), `set_tos_ecn` nastaví třídní byte nosící bit ECN. Na nepodporovaných platformách se požadavek přijme a zachová se původní chování – volající strana nemusí platformu detekovat.
- Neblokující vyprázdnění: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` vráti `None` striktně pouze při `WouldBlock` nebo `EAGAIN`; všechny ostatní výsledky (včetně tvrdých chyb) jsou zabalené v `Some`, takže reaktor nepřeklepe tvrdou chybu za „dočasně žádná data" a nezkouší to znovu. `send_gso` a `try_send_gso` při nulové délce segmentu odmítají s `InvalidSegSize` a vrací bufer; jedno `try_send_gso` pokrývá nejvýše `BATCH_CAP` segmentů, delší bufer se dále odesílá podle vráceného počtu bajtů.

## Struktura modulu

- `src/lib.rs`: deklarace modulů a plochý reexport kořenové crate.
- `src/error.rs`: odvětví selhání `UdpError` – `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` – a přeměna na `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` a dvě vlastní dávkové implementace.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, zavírací guard a všechny cesty odesílání a přijímání.
- `examples/udp_batch.rs`: kompletní ukázka dávkového odeslání 64 paketů, dávkového vyprázdnění a segmentovaného odesílání.

## Příklad použití

Následující kompletní spustitelný příklad odpovídá `examples/udp_batch.rs`:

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

## Pozadí návrhu

Propustnost vícestupňové agregace závisí na dvou věcech: kolik datagramů lze za jedno probuzení odnést a kolik lze za jedno systémové volání podat. Podle-paketu asynchronní odesílání a přijímání při horkých výbojích platí za každý paket jedno probuzení stavového mechanizmu; dávkové rozhraní vtlačí 64 datagramů do jednoho systémového volání, v kombinaci s hardwarovou segmentací (GSO na Linuxu, USO na Windowsu, `sendmsg_x` na macOS) a přijímacím slučováním (GRO/URO/`recvmsg_x`) se počet bajtů přenesených za jedno probuzení násobí.

Dávkové kontejnery jsou proto navrženy s pevným horním limitem. `BATCH_CAP` je konstanta kompilačního období, délka tabulek obou kontejnerů tento limit nepřesahuje, velikost výboje je omezena na jediném místě. Odesílací dávka umístí náklad a cílovou adresu do dvou paralelních tabulek – adresa se bere podle indexu, není třeba skákat mezi strukturami; přijímací dávka dává každému slotu jeden záznam metadat, zdrojová adresa, délka nákladu, délka offload segmentu a bit ECN se vrací najednou.

Přijímací sloty přicházejí přímo z 2 KB řádu jádrového poolu. MTU 1500 bajtů plus protokolové hlavičky přesně padnou do jednoho bloku; poolový blok se mezi výboji opakovaně recyclinguje, ve stabilním stavu přijímání nedochází k alokaci z kopy. Slot se při naplnění vynuluje, celá kapacita je proto inicializované bajty – neblokující dávkové přijímání může předat syrový řez jádru bez neinitializovaného čtení.

Neblokující a asynchronní sdílí tentýž dávkový handle, rozdíl je pouze v sémantice. Série `try_` striktně dodržuje „pouze `WouldBlock`/`EAGAIN` je `None`" – reaktor při skutečné chybě nebude zmaten a nezkouší to znovu; asynchronní rozhraní dál nese zavěšení a probuzení. Volající strana může nejdříve vyprázdnit a poté čekat, počet probuzení se stlačí na stejný řád jako počet výbojů.

Rukojeť je lineární. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` předávají výhradní vlastnictví; `close` a `into_connected` hodnotu spotřebují. Destrukce přes `sock_drop` uvolní synchronicky s nulovou alokací v volajícím vlákně; explicitní `close().await` teprve počká na asynchronní uzavření ovladačem a vrátí chybu – ani jedna cesta nezanechá únik deskriptorů.
