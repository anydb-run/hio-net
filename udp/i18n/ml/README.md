[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio യുടെ UDP നില. [hio_net](https://docs.rs/hio_net) യുടെ സോക്കറ്റ് ബേസുമായും [hio_trait](https://docs.rs/hio_trait) യുടെ ഡാറ്റാഗ്രാം ഡ്രൈവർ കോൺട്രാക്റ്റുമായും പ്രധാനമായുള്ള ഘടകങ്ങളാണ്; ഇത് പോർട്ട് പൂൾ ബൈൻഡിംഗ്, കണക്റ്റ്ഡ് സോക്കറ്റ്, 64 പാക്ക് ബാച്ച് സെൻ്റ്-റിസീവ്, സെഗ്മെന്റേഷൻ-കോയലീസിംഗ് ഔഫ്‌ലോഡ് ട്യൂണിംഗ്, കൂടാതെ ഹോട്ട് ബർസ്റ്റിൽ കൊറിൽയൂട്ടിൻ് സ്വിച്ച് ചെയ്യാതെയുള്ള നോൺ-ബ്ലോക്കിംഗ് ഫാസ്റ്റ് പാത്ത് എന്നിവ നൽകുന്നു.

ഡാറ്റാഗ്രാം സ്റ്റാക്കിന് രണ്ട് വേഗതയുണ്ട്. ആസിങ്ക്രണസ് ഇന്റർഫേസ് ടാസ്ക്ക് സസ്പെൻഡ് ചെയ്യുകയും, കെർണലിൽ പുരോഗതി ഉണ്ടായപ്പോൾ വേക്കൻ്റെ ചെയ്യുകയും ചെയ്യുന്നു; `try_` സീരീസ് ഒരിക്കൽ മാത്രം സിസ്റ്റം കോൾ വയ്ക്കുകയും, സോക്കറ്റ് വാർതാകുമ്പോൾ ഉടൻ `None` തിരികെ നൽകുകയും ചെയ്യുന്നു. ഒരേ ഹാൻഡൽ ഇവ രണ്ടും നൽകുന്നു; റീആക്ടർ ആദ്യം പത്തോളം `try_` വിളികൾ ചെയ്ത് ക്യൂ ഡ്രെയിൻ ചെയ്യാം, യഥാർത്ഥത്തിൽ വാർതാകുമ്പോൾ മാത്രം ആസിങ്ക്രണസ് കാത്തിരിപ്പിലേക്ക് തിരിച്ചുപോകാം.

## പ്രധാന സവിശേഷതകൾ

- അനുബന്ധ പോർട്ട് പൂൾ: `UdpSock::bind_pool` `cnt` അനുസരിച്ച് അനുബന്ധ പോർട്ടുകൾ ബന്ധിക്കുന്നു. പോർട്ട് `P` നിർദ്ദേശിക്കുമ്പോൾ `P, P+1, …` എന്നിങ്ങനെ ക്രമമായി ബന്ധിക്കുന്നു; പോർട്ട് 0 ആണെങ്കിൽ ആദ്യം ഒരു താൽക്കാലിക പോർട്ട് ബന്ധിച്ച്, തുടർന്ന് കേർണൽ തിരഞ്ഞെടുത്ത പോർട്ട് ഉപയോഗിച്ച് ശേഷമുള്ള സ്ലോറ്റുകൾ ബന്ധിക്കുന്നു; അതുകൊണ്ട് പൂളിലെ പോർട്ടുകൾ എപ്പോഴും അനുബന്ധമായിരിക്കും. പോർട്ടുകൾ തീർന്നാലോ ഏതെങ്കിലും സ്ലോട്ട് തോറ്റാലോ, ബന്ധിച്ച എല്ലാ സോക്കറ്റുകളും സംവന്ധിതമായി വിട്ടുതരും, ഡിസ്ക്രിപ്റ്റർ ഒന്നും അവശേഷിക്കില്ല.
- ഹാൻഡൽ ടേക്കോവർ & പഞ്ചിംഗ്: `UdpSock::from_std` ബൈൻഡ് ചെയ്ത സ്റ്റാൻഡേർഡ് സോക്കറ്റ് നേരിട്ട് ഏറ്റെടുക്കുന്നു, ഡെസ്ക്രിപ്റ്റർ വീണ്ടും ഓപ്പൻ ചെയ്യില്ല; പഞ്ചിംഗ് ഘട്ടത്തിൽ തിരഞ്ഞെടുത്ത പോർട്ടും കെർണൽ സ്റ്റേറ്റും അതിന്റെ രൂപത്തിൽ തന്നെ തുടരുന്നു; `from_unbound` രജിസ്റ്റർ ചെയ്യാത്ത ഹാൻഡൽ ഏറ്റെടുക്കുന്നു. `connect` ഡിഫോൾട്ട് ഡിസ്റ്റിനേഷൻ ഫിക്സ് ചെയ്യുന്നു, `into_connected` അതേ ഹാൻഡൽ ഉൾക്കൊള്ളുന്ന `ConnectedUdp` നൽകുന്നു, ഇത് ഡിസ്റ്റിനേഷൻ വിലാസം സേവ് ചെയ്യുന്നു, പിന്നീടെത്തെ സെൻ്റ്/റിസീവ് വിലാസം പാസ് ചെയ്തില്ല.
- ഒരൊറ്റ സിസ്റ്റം കോളിലെ ബാച്ച് പ്രോസസ്സിംഗ്: `UdpSendBatch` `BATCH_CAP` (64) പരിധിയിൽ പേലോഡും ഡിസ്റ്റിനേഷൻ വിലാസവും ജോഡിച്ച് സേവ് ചെയ്യുന്നു, `UdpRecvBatch` ഓരോ സ്ലോട്ടിനും ഒരു എറൈട്ടബിൾ ബഫറും ഒരു മെറ്റാഡാറ്റയും തയ്യാറാക്കുന്നു. ഇവ രണ്ടും അല്ലെങ്കിൽ `UdpBatch` ഉം `UdpBatchMut` ഉം ഉടമസ്ഥതാ കോൺട്രാക്റ്റുകൾ ഇംപ്ലിമെന്റ് ചെയ്യുന്നു, കെർണൽ പേലോഡ് ഉൾക്കൊള്ളുന്ന സമയത്ത് ബാച്ച് കണ്ടെയ്നർ സുരക്ഷിതമായി തിരികെ നൽകാം. തിരികെ നൽകുന്ന കൗണ്ട് കെർണൽ ഏറ്റെടുത്ത പാക്കുകളുടെ എണ്ണമാണ്, ക്യൂ നീളത്തിലേക്കാൾ കുറവായിരിക്കാം; `drain_front` ഈ അയച്ച മുൻഭാഗം നീക്കം ചെയ്ത ശേഷം ശേഷിപ്പ് അയക്കാൻ മുന്നോട്ട് പോകാം, വാർത്ത ക്യൂയുടെ ബാച്ച് സെൻ്റ് `EmptyBatch` കൊണ്ട് തള്ളിക്കളയും ഡ്രൈവറിലേക്ക് ഇറക്കിവിടയില്ല.
- പൂളിംഗ് റിസീവ് സ്ലോട്ട്: `UdpRecvBatch::from_net_pool` കെർണൽ-ഈഥിലെ `NetBufPool` ൽ നിന്ന് `SizeClass::K2` (2KB, ഒരു ഇത്ർനെറ്റ് ഫ്രെയിം + പ്രോട്ടോക്കോൾ ഹെഡർ) ടിയറിയിലെ ബ്ലോക്കുകൾ എടുക്കുന്നു, സ്ഥിരമായ ബർസ്റ്റിൽ പൂൾ ബ്ലോക്കുകൾ മാത്രം റീസൈക്കിൾ ചെയ്യുകയും, പുതിയ അലോക്കേഷൻ ഇല്ലാതെ പോകുകയും ചെയ്യുന്നു. ഓരോ സ്ലോട്ടും റിലോഡ് ചെയ്യുമ്പോൾ ഒരിക്കൽ പൂജ്യമാക്കുന്നു, അതുകൊണ്ട് `try_recv_batch` മുഴുവൻ ക്യാപ്പാസിറ്റിയും കെർണലിന് സുരക്ഷിതമായി നൽകാം.
- ഔഫ്‌ലോഡ് ട്യൂണിംഗ്: `set_gro` റിസീവ് കോയലീസിംഗ് ടോഗിൾ ചെയ്യുന്നു, `gso_max_seg` ഏക സെഗ്മെന്റ് മിനോറ പേലോഡ് റിപ്പോർട്ട് ചെയ്യുന്നു (1 എന്നത് പിന്തുണ ഇല്ലെന്ന് പ്രതിനിധീകരിക്കുന്നു), `set_tos_ecn` ECN ബിറ്റുകൾ ഉൾക്കൊള്ളുന്ന ട്രാഫിക് ക്ലാസ് ബൈറ്റ് സെറ്റ് ചെയ്യുന്നു. പിന്തുണയില്ലാത്ത പ്ലാറ്റ്ഫോമുകൾ അഭ്യർത്ഥിതം ഏറ്റെടുത്ത് പഴത്തെ പെരുമാറ്റം തുടരുന്നു, വിളിക്കുന്നവർക്ക് പ്ലാറ്റ്ഫോം ഡിറ്റക്ട് ചെയ്തേക്കേണ്ടിയില്ല.
- നോൺ-ബ്ലോക്കിംഗ് ഡ്രെയിൻ: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` കർശനമായി `WouldBlock` അല്ലെങ്കിൽ `EAGAIN` ആകുമ്പോൾ മാത്രം `None` തിരികെ നൽകുന്നു; ബാക്കി ഫലങ്ങൾ (ഹാർഡ് ഏററുകൾ ഉൾപ്പെടെ) എല്ലാം `Some`-ൽ ഇൻകാപ്സുലേറ്റ് ചെയ്തതാണ്, റീആക്ടർ ഹാർഡ് ഏറർ "താൽക്കാലികമായി ഡാറ്റ ഇല്ല" എന്ന് തെറ്റായി കരുതി റീട്രൈ ചെയ്യില്ല. `send_gso` ഉം `try_send_gso` ഉം സെഗ്മെന്റ് നീളം 0 ആകുമ്പോൾ `InvalidSegSize` കൊണ്ട് തള്ളിക്കളയും ബഫർ തിരികെ നൽകും; ഒരു `try_send_gso` ഏറ്റവും `BATCH_CAP` സെഗ്മെന്റുകളെ കവർ ചെയ്യും, കൂടുതൽ നീളമുള്ള ബഫർ തിരികെ നൽകുന്ന ബൈറ്റ് എണ്ണത്തിൽ അടുത്തു സെൻ്റ് ചെയ്യും.

## മൊഡ്യൂൾ ഘടന

- `src/lib.rs`: മൊഡ്യൂൾ പ്രഖ്യാപനങ്ങളും ക്രേറ്റ് റൂട്ട് ഫ്ലാറ്റ് റീ-എക്സ്പോർട്ടുകളും.
- `src/error.rs`: `UdpError` യുടെ പരാജയ ബ്രാഞ്ചുകൾ `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, കൂടാതെ `std::io::Error` ലേക്കുള്ള പരിവർത്തനം.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` കൂടാതെ രണ്ട് ബാച്ച് ഉടമസ്ഥതാ ഇംപ്ലിമെന്റേഷനുകൾ.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, ക്ലോസ് ഗാർഡും എല്ലാ സെൻ്റ്/റിസീവ് പാത്തുകളും.
- `examples/udp_batch.rs`: 64 പാക്ക് ബാച്ച് സെൻ്റ്, ബാച്ച് ഡ്രെയിൻ, സെഗ്മെന്റ് സെൻ്റ് എന്നിവയുടെ പൂർണ്ണ ഡെമോ.

## ഉപയോഗ ഉദാഹരണങ്ങൾ

താഴെ പറയുന്ന പൂർണ്ണ റൺ ചെയ്യാവുന്ന ഉദാഹരണം `examples/udp_batch.rs`-യുമായുള്ളത്:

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

## ഡിസൈൻ പശ്ചാത്തലം

മൾട്ടി-പാത്ത് അഗ്രഗേഷൻ ത്രൂട്ട്പുട്ട് രണ്ട് കാര്യങ്ങളെ ആശ്രയിക്കുന്നു: ഒരു വേക്ക്-അപ്പിൽ എത്ര ഡാറ്റാഗ്രാമുകൾ വാഹനം ചെയ്യാമെന്നും, ഒരു സിസ്റ്റം കോളിൽ എത്ര സബ്മിറ്റ് ചെയ്യാമെന്നും. പാക്ക്-ബൈ-പാക്ക് ആസിങ്ക്രണസ് സെൻ്റ്/റിസീവ് ഹോട്ട് ബർസ്റ്റിൽ ഓരോ പാക്കിനും ഓരോ സ്റ്റേറ്റ്-മഷീൻ വേക്ക് അടച്ചു തരുന്നു; ബാച്ച് ഇന്റർഫേസ് 64 ഡാറ്റാഗ്രാമുകൾ ഒരൊറ്റ സിസ്റ്റം കോളിൽ ചേർക്കുന്നു, ഹാർഡ്‌വെയർ സെഗ്മെന്റേഷൻ (Linux-ന്റെ GSO, Windows-ന്റെ USO, macOS-ന്റെ `sendmsg_x`) ഉം റിസീവ് കോയലീസിംഗ് (GRO/URO/`recvmsg_x`) ഉം ചേർത്ത്, ഒരു വേക്ക്-അപ്പിലെ ബൈറ്റ് വാഹനം ഇരട്ടിയിലേക്ക് വർദ്ധിക്കുന്നു.

അതുകൊണ്ട് ബാച്ച് കണ്ടെയ്നറുകൾ ഫിക്സ്ഡ് ക്യാപ്പിംഗ് പ്രകാരം ഡിസൈൻ ചെയ്തിരിക്കുന്നു. `BATCH_CAP` കമ്പൈൽ-ടൈം കോൺസ്റ്റന്റാണ്, രണ്ട് കണ്ടെയ്നറുകളുടെ ടേബിൾ നീളവും അതിലേക്കാൾ കൂടുതലാവില്ല, ബർസ്റ്റ് സൈസ് ഒരു സ്ഥലത്ത് മാത്രം നിയന്ത്രിക്കപ്പെടുന്നു. സെൻ്റ് ബാച്ച് പേലോഡും ഡിസ്റ്റിനേഷൻ വിലാസവും രണ്ട് പാരലൽ ടേബിളുകളിൽ സേവ് ചെയ്യുന്നു, ഇൻഡെക്സ് പ്രകാരം വിലാസം എടുക്കുന്നു, ഘടനകൾക്കിടയിൽ ജമ്പ് ചെയ്തില്ല; റിസീവ് ബാച്ച് ഓരോ സ്ലോട്ടിനും ഒരു മെറ്റാഡാറ്റ നൽകുന്നു, സോഴ്സ് വിലാസം, പേലോഡ് നീളം, ഔഫ്‌ലോഡ് സെഗ്മെന്റ് നീളം, ECN ബിറ്റ് എന്നിവ ഒരൊറ്റ പ്രക്രിയയിൽ തിരികെ കൊണ്ടുവരുന്നു.

റിസീവ് സ്ലോട്ടുകൾ നേരിട്ട് കെർണൽ-ഈഥിലെ പൂളിൽ നിന്ന് 2KB ടിയിറിയിൽ നിന്നാണ് എടുക്കുന്നത്. 1500 ബൈറ്റ് MTU + പ്രോട്ടോക്കോൾ ഹെഡർ ഒരൊറ്റ ബ്ലോക്കിൽ കൃത്യമായി പതിക്കുന്നു, പൂൾ ബ്ലോക്കുകൾ ബർസ്റ്റുകൾക്കിടയിൽ വീണ്ടെടുക്കുന്നു, സ്റ്റെഡി-സ്റ്റേറ്റിൽ റിസീവ് ഹീപ്പ് അലോക്കേഷൻ സൃഷ്ടിക്കില്ല. സ്ലോട്ട് റിലോഡ് ചെയ്യുമ്പോൾ പൂജ്യമാക്കുന്നു, അതുകൊണ്ട് മുഴുവൻ ക്യാപ്പാസിറ്റിയും ഇനീഷ്യാലൈസ്ഡ് ബൈറ്റുകളാണ്, നോൺ-ബ്ലോക്കിംഗ് ബാച്ച് റിസീവ് റോ സ്ലൈസ് കെർണലിന് നൽകുമ്പോൾ അൺഇനീഷ്യാലൈസ്ഡ് റീഡ് ഉണ്ടാവില്ല.

നോൺ-ബ്ലോക്കിംഗും ആസിങ്ക്രണസും ഒരേ ഹാൻഡലുകൾ പങ്കിടുന്നു, വ്യത്സരം സെമന്റിക്സ് മാത്രം. `try_` സീരീസ് കർശനമായി "മാത്രം `WouldBlock`/`EAGAIN` ആകുമ്പോൾ മാത്രം `None`" എന്ന നിയമം പാലിക്കുന്നു, റീആക്ടർ യഥാർത്ഥ ഏറർ കണ്ടാൽ തെറ്റായി റീട്രൈ ചെയ്യില്ല; ആസിങ്ക്രണസ് ഇന്റർഫേസ് സസ്പെൻഡും വേക്കൻ്റെ ഉത്തരവാദിത്വം തുടരുന്നു. വിളിക്കുന്നവർ ആദ്യം ഡ്രെയിൻ ചെയ്ത് പിന്നെ കാത്തുനിൽക്കാം, വേക്ക്-അപ്പ് എണ്ണം ബർസ്റ്റ് എണ്ണത്തിന്റെ ഒരേ ഓർഡറിൽ താഴ്ത്താം.

ഹാൻഡിലുകൾ ലിനിയർ ആണ്. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` എന്നിവ ഏക ഉടമത്വം കൈമാറുന്നു; `close` ഉം `into_connected` ഉം വാല്യൂ അടിസ്ഥാനത്തിൽ എടുക്കുന്നു; ഡിസ്റ്റക്ടർ `sock_drop` വഴി കാളിംഗ് ത്രെഡിൽ പൂജ്യം അലോകേഷനോടെ സംവന്ധിതമായി വിട്ടുതരുന്നു; വ്യക്തമായ `close().await` ആയിരിക്കും ഡ്രൈവറിന്റെ അസിംക്രണ അടക്കം കാത്തിരിച്ച് പിന്നെ പിശക് തിരികെ നൽകുന്നത്; ഇരുവഴികളിലും ഡിസ്ക്രിപ്റ്റർ ലീക്കുണ്ടാകില്ല.
