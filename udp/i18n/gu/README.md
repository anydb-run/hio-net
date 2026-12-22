[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio નું UDP સ્તર. તે [hio_net](https://docs.rs/hio_net) ના સોકેટ પાયો અને [hio_trait](https://docs.rs/hio_trait) ના ડેટાગ્રામ ડ્રાઈવર કરાર ઉપર, પોર્ટ પૂલ બાઈન્ડિંગ, કનેક્ટેડ સોકેટ, 64-પેકેજ બેચ પ્રસારણ-પ્રાપ્તિ, સેગમેન્ટેશન અને મર્જ ઓફલોડ ટ્યૂનિંગ, તેમજ હોટ બર્સ્ટમાં કોરૂટાઇન સ્વિચ કર્યા વગરનો નોન-બ્લોકિંગ ફાસ્ટ પાથ પૂરો પાડે છે.

ડેટાગ્રામ સ્ટેકમાં બે ઝડપ છે. એસિંક્રનસ ઇન્ટરફેસ ટાસ્કને સસ્પેન્ડ કરે છે, કિરણેલમાં પ્રગતિ થાય ત્યારે જ તેને વૉક કરે છે; `try_` શ્રેણી ફક્ત એક સિસ્ટમ કૉલ છુડે છે, સોકેટ ખાલી હોય ત્યારે તરત `None` પરત કરે છે. એક જ હેન્ડલ સેટ બંને પૂરો પાડે છે — રિએક્શનર પહેલાં ડઝનવાર `try_` ચલાવીને ક્યૂ ઠાર કરી શકે છે, ફક્ત ખરેખર ખાલી હોય ત્યારે જ એસિંક્રનસ રાહ પર પાછું ફાંદે છે.

## મુખ્ય લાક્ષ્ઠિક

- સતત પોર્ટ પૂલ: `UdpSock::bind_pool` `cnt` પ્રમાણે સતત પોર્ટ્સ બાંધે છે. પોર્ટ `P` નિર્દેશિત હોય ત્યારે `P, P+1, …` ક્રમે બાંધાય છે; પોર્ટ 0 હોય ત્યારે પહેલાં એક આયાચ્છિક પોર્ટ બાંધાય છે, ત્યારબાદ કેરનલ દ્વારા પસંદ કરાયેલો પોર્ટ વાપરી પછીના સ્લોટ્સ બાંધાય, તેથી પૂલમાંના પોર્ટ હંમેશા સતત રહે છે. પોર્ટ ટૂંકા પડે કે કોઈપણ સ્લોટ નિષ્ફળ થાય ત્યારે, બાંધેલાં બધા સોકેટ સમકાલીન રીતે મુક્ત થાય છે, કોઈ ડેસ્ક્રિપ્ટર અવશેષિત નથી રહેતો.
- હેન્ડલ સ્વિગ્રહ અને હોલ-પંચિંગ: `UdpSock::from_std` પહેલેથી બાઈન્ડ થયેલા સ્ટાન્ડર્ડ સોકેટને સીધું સ્વીકારે છે, ડિસ્ક્રિપ્ટર ફરીથી ખોલતું નથી, હોલ-પંચિંગ તબક્કામાં પસંદ કરેલા પોર્ટ અને કિરણેલ સ્ટેટ મૂળ પ્રમાણે જ રહે છે; `from_unbound` પહેલેથી નોંધાયેલું ન હોય તેવા હેન્ડલ સ્વીકારે છે. `connect` ડિફૉલ્ટ પીયર નિષ્ણિત કરે છે, `into_connected` એ જ હેન્ડલ ધરાવતા `ConnectedUdp` આપે છે, જે પીયર ઍડ્રેસ સાચવે છે, પછીના પ્રસારણ-પ્રાપ્તિમાં ઍડ્રેસ પાઠવવાની જરૂર નથી.
- એક સિસ્ટમ કૉલનો બેચ પ્રોસેસિંગ: `UdpSendBatch` `BATCH_CAP` (64) મર્યાદા હેઠળ પેલોડ અને લક્ષ ઍડ્રેસની જોડીઓ સાચવે છે, `UdpRecvBatch` દરેક સ્લોટ માટે એક લખાઈ શકે તેવું બફર અને એક ઇન્ટરફેસ ડેટા તૈયાર કરે છે. બંને અલગ-અલગ `UdpBatch` અને `UdpBatchMut` ના માલિકી કરારો અમલ કરે છે, કિરણેલ પેલોડ રાખતો હોય ત્યારે બેચ કન્ટેનર સુરક્ષિત રીતે પરત કરી શકાય છે. પરત થતી ગણતરી કિરણેલે સ્વીકારેલા પેકેજોની સંખ્યા છે, જે ક્યૂ લંબાઈ કરતાં ઓછી હોઈ શકે છે; `drain_front` આ મોકલેલા પ્રેફિક્સ દૂર કર્યા પછી બાકીનો ભાગ મોકલતા રહી શકાય છે, ખાલી ક્યૂનું બેચ પ્રસારણ `EmptyBatch` દ્વારા નકારવામાં આવે છે અને ડ્રાઈવર પર નથી પાડવામાં.
- પૂલ કરેલ પ્રાપ્તિ સ્લોટ: `UdpRecvBatch::from_net_pool` કોર-ઇન `NetBufPool` માંથી `SizeClass::K2` (2KB, એક ઇથરનેટ ફ્રેમ ધ્યાન પરિયોગાંક) ગ્રેડનો બ્લોક ઉધાર લે છે, સ્થિર બર્સ્ટમાં ફક્ત પૂલ બ્લોક પરત થાય છે, ફરીથી નીલખી શકાય છે. દરેક સ્લોટ માણાતાં એક વાર શૂન્ય કરવામાં આવે છે, `try_recv_batch` તેથી સુરક્ષિત રીતે પૂરો બ્લોક ક્ષમતા કિરણેલને આપી શકે છે.
- ઓફલોડ ટ્યૂનિંગ: `set_gro` પ્રાપ્તિ મર્જ ચલવે છે, `gso_max_seg` એક સેગમેન્ટની મહત્તમ પેલોડ (1 એ ટકાવી શકાય તેવું નથી એટલે) રિપોર્ટ કરે છે, `set_tos_ecn` ECN બિટ ધરાવતું ટ્રાફિક ક્લાસ બાઇટ સેટ કરે છે. ટકાવી શકાય તેવું ન હોય તેવા પ્લેટફોર્મ અરજી સ્વીકારે છે અને મૂળ વર્તન જાળવે છે, કૉલર પ્લેટફોર્મની તપાસ કરવાની જરૂર નથી.
- નોન-બ્લોકિંગ ઠાર: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` કડક રીતે ફક્ત `WouldBlock` અથવા `EAGAIN` પર `None` પરત કરે છે, બાકીના પરિણામો (કડક ત્રુટિઓ સહિત) બધા `Some` માં વઢવામાં આવે છે, રિએક્શનર કડક ત્રુટિને "પહેલાં ડેટા નથી" માનીને ફરી પ્રયાસ કરતું નથી. `send_gso` અને `try_send_gso` સેગમેન્ટ લંબાઈ 0 હોય ત્યારે `InvalidSegSize` દ્વારા નકારે છે અને બફર પરત કરે છે; એક `try_send_gso` મહત્તમ `BATCH_CAP` સેગમેન્ટ્સ કવર કરે છે, લાંબો બફર પરત થયેલા બાઇટ્સ પ્રમાણે ચાલુ મોકલે છે.

## મોડ્યુલ સ્ટ્રક્ચર

- `src/lib.rs`: મોડ્યુલ દેખાવ અને crate રૂટ ફ્લેટ રીએક્સપોર્ટ.
- `src/error.rs`: `UdpError` ના નિષ્ફળતા શાખા `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, તેમજ `std::io::Error` તરફનો રૂપાંતર.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` અને બે બેચ માલિકી અમલ.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, બંધ ગાર્ડ અને તમામ પ્રસારણ-પ્રાપ્તિ પાથ.
- `examples/udp_batch.rs`: 64-પેકેજ બેચ પ્રસારણ, બેચ ઠાર અને સેગમેન્ટેડ પ્રસારણનું પૂર્ણ પ્રદર્શન.

## વાપરવાના ઉદાહરણો

નીચેનું પૂર્ણ ચલાવી શકાય તેવું ઉદાહરણ `examples/udp_batch.rs` સાથે સાંકળાય છે:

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

## ડિઝાઇન પૃષ્ઠભૂમિ

મલ્ટિ-પાથ એગ્રિગેશનનો થ્રૂપુટ બે વસ્તુઓ પર આધારિત છે: એક જાગરણમાં કેટલા ડેટાગ્રામ લઈ જવામાં આવે છે, અને એક સિસ્ટમ કૉલમાં કેટલા મોકલવામાં આવે છે. પેકેજ-દર-એક એસિંક્રનસ પ્રસારણ-પ્રાપ્તિ હોટ બર્સ્ટમાં દરેક પેકેજ માટે એક સ્ટેટ મશીન જાગરણનો ખર્ચ લે છે, બેચ ઇન્ટરફેસ 64 ડેટાગ્રામ એક સિસ્ટમ કૉલમાં દબાવે છે, હાર્ડવેર સેગમેન્ટેશન (લિનક્સનું GSO, વિન્ડોઝનું USO, મેકઓએસનું `sendmsg_x`) અને પ્રાપ્તિ મર્જ (GRO/URO/`recvmsg_x`) સાથે, પ્રતિ જાગરણ વહન થતા બાઇટ્સની સંખ્યા ગણગણ વધે છે.

બેચ કન્ટેનર તેથી નિશ્ચિત મર્યાદા પ્રમાણે ડિઝાઇન કરાય છે. `BATCH_CAP` કંપાઇલ-ટાઇમ કન્સ્ટન્ટ છે, બંને કન્ટેનરની ટેબલ લંબાઈ તે કરતાં વધુ નથી, બર્સ્ટ માપ ફક્ત એક જ જગાએ મર્યાદિત છે. પ્રસારણ બેચ પેલોડ અને લક્ષ ઍડ્રેસ બે સમાંતર ટેબલમાં રાખે છે, ઇન્ડેક્સથી ઍડ્રેસ લેવામાં આવે છે, સ્ટ્રક્ચરો વચ્ચે જૂડાં જરૂરી નથી; પ્રાપ્તિ બેચ દરેક સ્લોટ માટે એક ઇન્ટરફેસ ડેટા આપે છે, સ્રોત ઍડ્રેસ, પેલોડ લંબાઈ, ઓફલોડ સેગમેન્ટ લંબાઈ અને ECN બિટ એક વારે પરત થાય છે.

પ્રાપ્તિ સ્લોટ કોર-ઇન પૂલના 2KB ગ્રેડમાંથી સીધા આવે છે. 1500 બાઇટનું MTU ધ્યાન પરિયોગાંક સાથે બરાબર એક બ્લોકમાં પડે છે, પૂલ બ્લોક બર્સ્ટો વચ્ચે ફરી-ફરી પરત થાય છે, સ્થિર સ્થિતિમાં પ્રાપ્તિ હિયપ યોજનાઓ ઉત્પન્ન કરતી નથી. સ્લોટ માણાતાં શૂન્ય કરવામાં આવે છે, પૂરો બ્લોક ક્ષમતા તેથી ઇનિશિયાલાઇઝ થયેલા બાઇટ છે, નોન-બ્લોકિંગ બેચ પ્રાપ્તિ બાંકર સ્લૅસ કિરણેલને આપી શકે છે અને અનિશ્ચિત વાંચન નથી.

નોન-બ્લોકિંગ અને એસિંક્રનસ એક જ બેચ હેન્ડલ શેર કરે છે, તફાવત ફક્ત સેમેન્ટિક્સમાં છે. `try_` શ્રેણી કડક રીતે "ફક્ત `WouldBlock`/`EAGAIN` જ `None` છે" ની પાલન કરે છે, રિએક્શનર કડક ત્રુટિ મળ્યે ત્યારે ફરી પ્રયાસ કરવાની દિશામાં નકારતું નથી; એસિંક્રનસ ઇન્ટરફેસ સસ્પેન્ડ અને વૉકનું ભારદ્વ્ય ચાલુ રાખે છે. કૉલર પહેલાં ઠાર કરીને પછી રાહ જોઈ શકે છે, જાગરણની સંખ્યા બર્સ્ટ સંખ્યાના સમાન ક્રમ સુધી ઘટાવી શકે છે.

હાન્ડલ રેખીય છે. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` એકમાત્ર માલિકી બહાર ધરો કરે છે, `close` અને `into_connected` મૂલ્ય પ્રમાણે તેને લે લે છે; વિનાશ `sock_drop` દ્વારા કૉલ કરનાર થ્રેડમાં શૂન્ય વાર્તવિકી સમકાલીન મુક્તિ કરે છે, સ્પષ્ટ `close().await` જ ડ્રાઇવર દ્વારા અસમકાલીન નિર્દેશામુક્તિ માટે રાહ જુએ છે અને ભૂલ પાછી આપે છે; બંને માર્ગમાં ડેસ્ક્રિપ્ટરનું કોઈ લીક થતું નથી.
