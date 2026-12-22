[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

UDP sloj v hio. Na osnovi vtičnic v [hio_net](https://docs.rs/hio_net) in pogodbi gonila za datagrame v [hio_trait](https://docs.rs/hio_trait) zagotavlja povezovanje bazena vrst, povezane vtičnice, pošiljanje in prejemanje v paketih s 64 datagrami, prilagajanje offload segmentacije in združevanja ter neblokirajočo hitro pot brez preklapljanja koralin pri vročih izbruhih.

Steg datagramov ima dve hitrosti. Asinčni vmesnik suspendira nalogo in čaka na napredek jedra, nato jo zbudi; serija `try_` izvede le en sistemski klic in, ko je vtičnica prazna, takoj vrne `None`. Isti ročaj ponuja oboje hkrati, reaktor lahko najprej zaporedno odda deseterice klicev `try_` za izpraznitev vrste in se šele ob resni praznini zavrne na asinčno čakanje.

## Glavne lastnosti

- Zaporedna portna vrsta: `UdpSock::bind_pool` po `cnt` veže zaporedne porte. Ko je določen port `P`, se vežejo zaporedno `P, P+1, …`; ko je port 0, se najprej veže začasni port, nato se s portom, ki ga izbere jedro, nadaljuje vezanje naslednjih mest, zato so porti v vrsti vedno zaporedni. Ko so porti izčrpani ali ko katerokoli mesto ni uspelo, se vsi vežani soketi sinhrono sprostijo, brez puščanja opisovalnikov.
- Vzemitev ročaja in prebijanje lukenj: `UdpSock::from_std` neposredno prevzame že vezano standardno vtičnico, ne ponovno odpre deskriptorja, vrsta in jedrsko stanje iz faze prebijanja lukenj ostaneta nespremenjena; `from_unbound` prevzame še neregistriran ročaj. `connect` določi privzeto nasprotno stran, `into_connected` odda `ConnectedUdp`, ki drži isti ročaj; ta shrani naslov nasprotne strani, zato kasnejše pošiljanje in prejemanje več naslova ne prenašata.
- Pošiljanje in prejemanje v paketih z enim sistemskim klicem: `UdpSendBatch` shranjuje naložbo in ciljni naslov v parih z zgornjo mejo `BATCH_CAP` (64), `UdpRecvBatch` pa pripravi zapisljiv odsek pomnilnika in zapis metapodatkov za vsako mesto. Oba ustredata lastniški pogodbi za `UdpBatch` oziroma `UdpBatchMut`; medtem ko jedro drži naložbo, lahko paketni kontejner varno vrne. Vračana številka je število paketov, ki jih je jedro sprejelo, in je lahko manjša od dolžine vrste; po `drain_front` odstranitvi poslanih predpon se preostanek lahko nadaljuje, pošiljanje praznega paketa pa se z `EmptyBatch` zavrne, ne da bi se poslal gonilu.
- Bazenski mesta za prejemanje: `UdpRecvBatch::from_net_pool` iz jedrskega `NetBufPool` izposoja bloke razreda `SizeClass::K2` (2 KB, en ethernetov okvir s protokolnimi glavicami); pri stabilnih izbruhih se vrnejo samo bazenski bloki, brez dodatnega dodeljevanja. Vsako mesto se ob namestitvi enkrat ničli, zato `try_recv_batch` varno odda celotno kapaciteto bloka jedru.
- Prilagajanje offload: `set_gro` preklopi združevanje prejemanja, `gso_max_seg` poroči največjo naložbo na odsek (1 pomeni, da ni podprto), `set_tos_ecn` nastavi bajt klasifikacije prometa s prostori za ECN. Nepodprta platforma sprede zahtevo in ohrani obstoječe vedenje; poklicatelj ne potrebuje ugotavljanja platforme.
- Neblokirajoča izpraznitev: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` strogo vrnejo `None` samo ob `WouldBlock` ali `EAGAIN`; vse ostale rezultate (tudi trdne napake) zaobdeta v `Some`, zato reaktor trdne napake ne zamenja za »začasno ni podatkov« in ne ponovno poskuša. `send_gso` in `try_send_gso` ob dolžini odseka 0 zavrneta z `InvalidSegSize` in vrnejo odsek pomnilnika; en klic `try_send_gso` pokrije največ `BATCH_CAP` odsekov, daljši odseki pa se nadaljujejo glede na vračeno število bajtov.

## Struktura modula

- `src/lib.rs`: izjave modulov in ravno ponovna izvoza na korenu crate-a.
- `src/error.rs`: razdelki neuspeha `UdpError` – `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` – ter pretvorba v `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` in dve lastniški implementaciji za pakete.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, varovalka zapiranja in vse poti pošiljanja in prejemanja.
- `examples/udp_batch.rs`: celotna demonstracija pošiljanja v paketu s 64 datagrami, izpraznitve paketa in pošiljanja v odsekih.

## Primer uporabe

Spodaj celoten zagonljiv primer ustreza `examples/udp_batch.rs`:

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

## Ozadje oblikovanja

Prebitje agregacije več poti je odvisno od dveh stvari: koliko datagramov se v enem zbudjenju odnese in koliko se v enem sistemskem klicu odda. Poenostavno asinčno pošiljanje in prejemanje pri vročih izbruhih plača zbuditev stanja za vsak paket, paketni vmesnik pa stisne 64 datagramov v en sistemski klic; v kombinaciji s strojno segmentacijo (GSO na Linuxu, USO na Windowsu, `sendmsg_x` na macOS) in združevanjem prejemanja (GRO/URO/`recvmsg_x`) se število prenesenih bajtov na zbuditev večkratno poveča.

Paketni kontejner je zato zasnovan s fiksno zgornjo mejo. `BATCH_CAP` je konstanta ob prevajanju; dolžini obeh tabel ne presežeta zgornje meje, zato je velikost izbruha omejena na enem samem mestu. Pošiljni paket postavi naložbo in ciljni naslov v dve vzporedni tabeli, naslov se dobi po indeksu, brez skakanja med strukturami; prejemni paket vsakemu mestu doda zapis metapodatkov, da se naslov izvora, dolžina naložbe, dolžina offload odseka in ECN biti vrnejo v enem koreku.

Mesta za prejemanje pridejo neposredno iz jedrskega bazena v razredu 2 KB. 1500-bajtna MTU s protokolnimi glavicami natanko ustreza enemu bloku; bazenski bloki se med izbruhi ponovno izkoristijo, v stabilnem stanju prejemanje ne ustvari dodelitev kopčka. Mesta se ob namestitvi ničli, zato je cela kapaciteta bloka sestavljena iz inicializiranih bajtov in neblokirajoče paketno prejemanje lahko jedru odda siro rezin brez neinicializiranega branja.

Neblokirajoče in asinčno delita isti paketni ročaj, razlika je samo v semantiki. Serija `try_` strogo upošteva pravilo »samo `WouldBlock`/`EAGAIN` pomeni `None`«, zato reaktor ob resni napaki ni zaveden v ponovno poskusa; asinčni vmesnik nadaljuje vlogo suspendiranja in zbudjanja. Poklicatelj najprej izprazni, nato čaka, s čimer število zbuditev zniža na eno vrstico s številom izbruhi.

Ročaji so linearni. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` izdajo edinega lastnika, `close` in `into_connected` odneseta po vrednosti; destraktor prek `sock_drop` sinhrono sprosti v kličoči niti brez dodelitev, ekspliciten `close().await` pa čaka na asinhrono zapiranje gonilnika in vrne napako, nobena od dveh poti ne pušča opisovalnikov.
