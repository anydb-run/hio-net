[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

កម្រិត UDP របស់ hio។ វាស្ថិតនៅលើមូលដ្ឋានសុកសែត [hio_net](https://docs.rs/hio_net) និងកិច្ចសន្យាដ្រាយក្បាច់ទិន្នន័យ [hio_trait](https://docs.rs/hio_trait) ដើម្បីផ្តល់ការភ្ជាប់ផ្ទាំងព្រំដែន សុកសែតដែលភ្ជាប់ ការផ្ញើ-ទទួលសំណុំ 64 ក្បាច់ ការកែលម្អបំបែក និងសន្សំ offload ព្រមទាំងផ្លូវរហ័សមិនបណ្តើរការដែលមិនប្តូរកូរូត្រីណ៍ក្នុងពេលពពកកក្តាត។

ក្បួនក្បាច់ទិន្នន័យមានល្បឿនពីរមុខ។ អ៊ីនទ្រាសអាសាំងទុកហ្គេសជាប់ រង់ចាំគ្លុយនមានសកម្មភាពមុននឹងភ្លឺររក្សា; ផ្ទាំង `try_` ផ្ញើព្យុះប្រព័ន្ធម្តងប៉ុណ្ណោះ បើសុកសែតទទេវាចេញ `None` ភ្លាម។ ដំណាក់ដូចគ្នាផ្តល់មួយរូបរឿងទាំងពីរ រ៉េក្ទូរអាចជាប់ផ្ញើ `try_` ចម្បង់ៗចម្រុះ ទំនួតជួរទទេ បើពិតទទេមិនទើបត្រឡប់ទៅរង់ចាំអាសាំង។

## ពិសេសសម្បុម

- អាងទ្វារបន្តបន្ទាប់៖ `UdpSock::bind_pool` ភ្ជាប់ទ្វារជាបន្តបន្ទាប់តាម `cnt`។ ពេលកំណត់ទ្វារ `P` វាភ្ជាប់ជាបន្តបន្ទាប់ជា `P, P+1, …`ៗ ពេលទ្វារជា 0 វាភ្ជាប់ទ្វារបណ្តេញមួយជាមុនសិន រួចប្រើទ្វារដែលក្រឡាជ្រើសរើសដើម្បីបន្តភ្ជាប់ទីតាំងបន្ទាប់ ដូច្នេះទ្វារក្នុងអាងជានិច្ចមានលក្ខណៈបន្តបន្ទាប់។ ពេលទ្វារអស់ ឬទីតាំងណាមួយមិនជោគជ័យ សុក្ខេតដែលបានភ្ជាប់ទាំងអស់ត្រូវបានដោះលែងដោយសមកាលកម្ម មិនទុកអ្នកពិពណ៌នា។
- ចូលរួមដំណាក់ និងសរសៃថ្នាំង៖ `UdpSock::from_std` ចូលរួមសុកសែតស្តង់ដាដែលភ្ជាប់ហើយផ្ទាល់ មិនបើកអឌរស្ក្រីបទួរឡើងវិញ ព្រំដែនដែលជ្រើសក្នុងដំណាក់សរសៃថ្នាំង និងស្ថានភាពគ្លុយនរក្សាដូចមុន; `from_unbound` ចូលរួមដំណាក់ដែលមិនបានចាត់តម្លាភាពមួយ។ `connect` កំណត់ភាគីស្ថិតជាក់លាក់ `into_connected` បញ្ចុះ `ConnectedUdp` ដែលរក្សាដំណាក់ដូចគ្នា ក្រោយមកវារក្សាស្ថានភាពភាគីស្ថិត ការផ្ញើ-ទទួលមិនចាំបាច់បញ្ជាក់ស្ថានភាពវិញ។
- ព្យុះប្រព័ន្ធម្តងសម្រាប់សំណុំ៖ `UdpSendBatch` រក្សាទុកទំនិញ និងស្ថានភាពគោលជាគូតាម `BATCH_CAP` (64) ជាជំពាក់ `UdpRecvBatch` រៀបចំប្លុកសរសេរ និងមេតាទាត់មួយក្នុងកន្លែតគ្រប់។ ទាំងពីរអនុវត្តកិច្ចសន្យាកម្មសិទ្ធទេរទូរ `UdpBatch` និង `UdpBatchMut` គ្លុយនរក្សាទំនិញអំឡុងពេល ប្រអប់សំណុំអាចចេញបានយ៉ាងសុវត្ថិ។ ចំនួនដែលចេញគឺចំនួនក្បាច់ដែលគ្លុយនអនុវត្ត អាចតូចជាងប្រវែងជួរ; `drain_front` ដកចេញមុខដែលផ្ញើហើយ បន្ទាប់អាចបន្តផ្ញើផ្នែកដែលនៅសល់ សំណុំផ្ញើជួរទទេ បដិសេធដោយ `EmptyBatch` មិនចុះក្រោមដ្រាយ។
- កន្លែតទទួលផ្ទាំង៖ `UdpRecvBatch::from_net_pool` ខ្ចីក្រុម `SizeClass::K2` (2KB ហ្វ្រីអេតឺណែតមួយ plus ក្បាលពិធីសារ) ពី `NetBufPool` ក្នុងគ្លុយន ពពកកក្តាតប្រកបដោយស្ថេរភាព ទទួលវិញក្រុមផ្ទាំងប៉ុណ្ណោះ មិនចាត់ទុកវិញ។ កន្លែតនីមួយៗសូន្យពេលដាក់ចូលម្តង `try_recv_batch` អាចជួយយ៉ាងសុវត្ថិចាត់ទុកប្រព័ន្ធតើមទាំង។
- ការកែលម្អ offload៖ `set_gro` បើក-បិទសន្សំទទួល `gso_max_seg` រាយការណ៍ទំនិញដាក់ជំពាក់ (1 មានន័យថាមិនទទួលស្គាល់) `set_tos_ecn` កំណត់បៃ DSCP ដែលមាន bit ECN។ ប្រព័ន្ធដែលមិនគាំទ្រ ទទួលការស្នើបញ្ជា និងរក្សាការស្វែងរងមុន អ្នកហៅមិនចាំបាច់ស្វែងរងប្រព័ន្ធ។
- ទំនួតទទេមិនបណ្តើរការ៖ `try_recv_from` `try_send_to` `try_recv_batch` `try_send_batch` `try_send_gso` ត្រឹមត្រូវចេញ `None` តែពេល `WouldBlock` ឬ `EAGAIN` លទ្ធផលផ្សេងទៀត (រួមមានកំហុសធ្ងន់) ទាំងអស់វាយលុកក្នុង `Some` រ៉េក្ទូរមិនចាត់ទុកកំហុសធ្ងន់ជា"គ្មានទិន្នន័យប៉ះម្តង"ហើយសាកលួស។ `send_gso` និង `try_send_gso` ពេលប្រវែកបំបែកស្ថិតនៅ 0 បដិសេធដោយ `InvalidSegSize` ហើយបញ្ចល់ទំនិញ; ម្តង `try_send_gso` គ្របដណ្តប់ត្រឹម `BATCH_CAP` ផ្នែក ទំនិញប្រវែកជាងនេះ បន្តផ្ញើតាមចំនួនបៃដែលចេញ។

## រចនាសម្ព័ន្ធ module

- `src/lib.rs`៖ ការប្តូររូប module និង flat re-export ឬករណី crate។
- `src/error.rs`៖ ផ្នែកបរាជ័យ `UdpError` គឺ `Net` `Io` `Closed` `ZeroPoolCnt` `InvalidSegSize` `EmptyBatch` `BatchFull` `PortOverflow` ព្រមទាំងការបម្រែបម្រួលទៅ `std::io::Error`។
- `src/batch.rs`៖ `BATCH_CAP` `UdpSendBatch` `UdpRecvBatch` និងការអនុវត្តកម្មសិទ្ធទេរទូរសំណុំទាំងពីរ។
- `src/sock.rs`៖ `UdpSock` `ConnectedUdp` ការការពារបិទ និងផ្លូវផ្ញើ-ទទួលទាំងអស់។
- `examples/udp_batch.rs`៖ ការបង្ហាញពេញលេញនៃការផ្ញើសំណុំ 64 ក្បាច់ ទំនួតទទេសំណុំ និងការផ្ញើបំបែក។

## ឧទាហរណ៍ប្រើ

ឧទាហរណ៍ពេញលេញអាចដំណើរការខាងក្រោមត្រូវគ្នាទៅ `examples/udp_batch.rs`៖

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

## បរិបទរចនា

ប្រេកទានសំណុំពហុផ្លូវពឹងផ្អែកលើរឿងពីរ៖ មួយភ្លឺរអាចយកក្បាច់ទិន្នន័យបានប៉ុន្មាន និងមួយព្យុះប្រព័ន្ធកម្មវិធីអាចដាក់បញ្ចប់បានប៉ុន្មាន។ ការផ្ញើ-ទទួលអាសាំងតាមក្បាច់ម្តងមួយ ក្នុងពពកកក្តាតរង់ចាំម្តងក្នុងស្ថានភាពម៉ាស៊ីនប្តូរស្ថានភាព អ៊ីនទ្រាសសំណុំចង់ចង្អុតក្បាច់ទិន្នន័យ 64 ចូលក្នុងព្យុះប្រព័ន្ធម្តង បន្សំ hardware បំបែក (GSO លើ Linux USO លើ Windows `sendmsg_x` លើ macOS) និងសន្សំទទួល (GRO/URO/`recvmsg_x`) ប្រមាណបៃក្នុងមួយភ្លឺររក្សារកើតឡើងជាមួយគ្នា។

ដូច្នេះប្រអប់សំណុំរចនាតាមជំពាក់ថេរ។ `BATCH_CAP` ជាថេរ compile-time ចារតារាមួយប្រអប់មិនលើសពីវាទេ ទំហំពពកកក្តាតកំណត់តែកន្លែតមួយ។ សំណុំផ្ញើរក្សាទំនិញ និងស្ថានភាពគោលក្នុងតារាមួយ ចាប់តាម index ស្ថានភាព មិនចាំបាច់ skip រវាងរចនាសម្ព័ន្ធ; សំណុំទទួលផ្តល់មេតាទាត់មួយក្នុងកន្លែតគ្រប់ ស្ថានភាពប្រភព ប្រវែកទំនិញ ប្រវែកផ្នែក offload និង bit ECN ចេញម្តង។

កន្លែតទទួលមកពីផ្ទាំងក្នុងគ្លុយនក្រុម 2KB។ MTU 1500 បៃ plus ក្បាលពិធីសារ ត្រូវតែចូលក្នុងក្រុមមួយ ក្រុមផ្ទាំងទទួលវិញរវាងពពកកក្តាត ស្ថានភាពស្ថិត្យតាមក្រុមទទួលមិនបង្កើតចាត់ទុក heap។ កន្លែតសូន្យពេលដាក់ចូល ដូច្នេះទាំងអស់ដែលមាន capacity ស្ថិតជា byte ដែល initialize ហើយ ការទទួលសំណុំមិនបណ្តើរការអាចជួយ slice សុទ្ធ ទៅគ្លុយន មិនមានឥចង់អានដែលមិនបាន initialize។

មិនបណ្តើរការ និងអាសាំងចែកដំណាក់សំណុំដូចគ្នា ខ្លះតែសេម៉ាន្តិច។ ផ្ទាំង `try_` ត្រឹមត្រូវរក្សាថា "តែ `WouldBlock`/`EAGAIN` ទើបជា `None`" រ៉េក្ទូរជួបកំហុសពិតមិនត្រូវបាននាំឱ្យចង់សាកលួស; អ៊ីនទ្រាសអាសាំងបន្តរក្សាទុកជាប់ និងភ្លឺររក្សា។ អ្នកហៅអាចទំនួតទទេមុនរង់ចាំ ទាញចុះចំនួនភ្លឺររក្សាស្ថិតជាមួយពពកកក្តាត។

ក្បាលកណ្តាលមានលក្ខណៈសនិទ្ធិ។ `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` ប្តូរជូនម្ចាស់តែមួយគត់ `close` និង `into_connected` យកតាមតម្លៃៗ ការរំលាយតាមរយៈ `sock_drop` ដោះលែងដោយសមកាលកម្មសូន្យការបង្កើតនៅខ្សែសរីហៅ រង្វាល `close().await` ទើបចាំកម្មវិធីបញ្ជាបិទដោយមិនសមកាលកម្ម និងត្រឡប់កំហុស គន្លងទាំងពីរមិនធ្វើឱ្យអ្នកពិពណ៌នារវល់។
