[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

hio-ს UDP შრტა. ის [hio_net](https://docs.rs/hio_net) სოქეტების საფუძველსა და [hio_trait](https://docs.rs/hio_trait) დაგრამების დრაივერის ხელშეკრულებასა დაფუძნებულია; უზრუნველყოფს პორტების პოლის ბაინდინგს, შეერთებულ სოქეტებს, 64 დაგრამის მასობრივი გაგზავნა-მიღების ოპერაციებს, სეგმენტირებისა და აგრაგაციის ოფლოუდ მორგვას და მოხმრილი სპარქის დროს კოროუტინის გარეშე მუშაობის არაბლოქირებად სწრაფ ფერსადს.

დაგრამების სტეკს ორი სიჩქარე აქვს. ასინქრონული ინტერფეისი ამოცანას აფეხმძიმებს და ზავდებს, სანამ ბირთვმა პროგრესი არ შეასრულა; `try_` სერია მხოლოდ ერთ სისტემურ გამოძახებას აკეთებს და სოქეტი ცარიელია, მყისიერად `None`-ს იძლევა. ერთი და იგივე ხელისანი ორსვე სთავაზობს; რეაქტორმა შეიძლება ერთდროულად ათეულობით `try_` გამოძახება გაუშვა რიგის გასაქცევად და მხოლოდ ნამდვილად ცარიელ შემთხვევაში გადავიდეს ასინქრონულ მლოდზე.

## მთავარი მახასიათებლები

- გაუწყვეტი პორტების პული: `UdpSock::bind_pool` აბინდებს გაუწყვეტ პორტებს `cnt`-ის მიხედვით. მითითებულ `P`-ზე თანმიმდევრობით იბინდება `P, P+1, …`; პორტის 0-ის შემთხვევაში ჯერ იბინდება დროებითი პორტი, შემდეგ კერნელის მიერ აქტირებული პორტით იბმება მომდევნო ჩაზავები, ამიტომ პულში პორტები ყოველთვის გაუწყვეტია. როცა პორტები დაეწურება ან რომელიმე ჩაზავა ვერ წარმატებით დასრულდება, ყველა დაბმული სოკეტი სინქრონურად ერთდროულად გათავისუფლდება, დესკრიპტორები არ დარჩება.
- ხელისანის აღება და ხვრელის გატარება: `UdpSock::from_std` პირდაპირ იღებს უკვე აბაინდებულ სტანდარტულ სოქეტს, დესკრიპტორს არ ხსნის თავიდან; ხვრელის გატარების ეტაპზე შერჩეული პორტები და ბირთვის სტატუსი იმავე სახით ინახება; `from_unbound` იღებს ხელისანს, რომელიც კიდევ არაა რეგისტრირებული. `connect` ფიქსირებს ნაგულისხმევ მოპირდაპირე მხარეს, `into_connected` გამოაცვლებს იმავე ხელისანს მფლობელ `ConnectedUdp`-ს, 后者 ინახავს მოპირდაპირე მხარის მისამართს, რითაც შემდგომი გაგზავნა-მიღებისას მისამართი აღარ გადაეცემა.
- ერთი სისტემური გამოძახების ბატჩ-დამუშავება: `UdpSendBatch` `BATCH_CAP` (64) ზედა ზღვრის მიხედვით წყვილებით ინახავს მტვირთველსა და მიზნის მისამართს, `UdpRecvBatch` კი თითოეულ სახურავს უზოგავს წერად ბუფერსა და მეტადონის ერთ ჩანაწერს. ორივე შესაბამისად აკმაყოფილებს `UdpBatch`-ისა და `UdpBatchMut`-ის მფლობელობის ხელშეკრულებას; ბირთვს, მტვირთველი ხელში აჭარებელისას, ბატჩ-კონტეინერი უსაფრთხოდ შეიძლება დაუბრუნდეს. დაუბრუნებული რიცხვია ბირთვის მიღებული პაკეტების რაოდენობა, რომელიც შეიძლება ნაკლები იყოს რიგის სიგრძეზე; `drain_front` ამ გაგზავნილი წინა მონაკვეთის მოცილების შემდეგ შესაძლებლობაა დარჩენილი ნაწილის გაგზავნა, ცარიელი რიგის ბატჩ-გაგზავნა `EmptyBatch`-ით უარდება და დრაივერს არ ჩაუვარდება.
- პოლში მიღების სახურავები: `UdpRecvBatch::from_net_pool` ბირთვის შიგნით არსებულ `NetBufPool`-ში `SizeClass::K2` (2KB, ერთი ეთერნეტის ქარტუცა და პროტოკოლის სავაჭრო მხარე) კლასის ბლოკებს იჯარით იღებს; სტაბილურ სპარქზე მხოლოდ პოლის ბლოკებს იღებს დასაბრუნებლად, ახალი ალოკაცია აღარ ხდება. თითოეული სახურავი ჩატვირთვისას ერთხელ ნულისდება, ამიტომ `try_recv_batch` უსაფრთხოდ შეიძლება მთელი ბლოკის ტევადობა ბირთვის გადასცემს.
- ოფლოუდ მორგვა: `set_gro` ჩართულობს მიღების აგრაგაციას, `gso_max_seg` აჩვენებს ერთი სეგმენტის მაქსიმალურ მტვირთველს (1 ნიშნავს, რომ არ მხარდაჭერილია), `set_tos_ecn` აყენებს ECN ბიტის მქონე ნაკადის კლასის ბაიტს. მხარდაჭერის გარეშე პლატფორმები მოთხოვნას მიიღებს და თავდაპირველ ქცევას შეინარჩუნებს; გამომწვევი პლატფორმის გამოვლენა არ სჭირდება.
- არაბლოქირებადი გაქცევა: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` მკაცრად მხოლოდ `WouldBlock` ან `EAGAIN`-ზე იძლევა `None`-ს, დანარჩენი შედეგები (საინტერესო სხვადგან, მყარ შეცდომასაც) გარშვრილია `Some`-ში, რითაც რეაქტორი მყარ შეცდომას „რომელიმე დროებითი მონაცემების არარსებობად" არ მიიჩნევს და თავიდან არ გამიმყოფებთ. `send_gso` და `try_send_gso` სეგმენტის სიგრძე 0-ზე `InvalidSegSize`-ით უარდება და ბუფერს იბრუნებს; ერთი `try_send_gso` მაქსიმუმ `BATCH_CAP` სეგმენტს აფარებს, უფრო ხანგრძლივი ბუფერის შემთხვევაში გაგზავნა დაუბრუნებული ბაიტების რაოდენობით გაგრძელდება.

## მოდულის სტრუქტურა

- `src/lib.rs`: მოდულების დეკლარაციები და crate-ის ფერადი გასწორებული ხელახლა ექსპორტი.
- `src/error.rs`: `UdpError`-ის წარუმატებელი დარტყმები `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, ასევე `std::io::Error`-ზე გარდაქმნა.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` და ორი მასობრივი მფლობელობის იმპლემენტაცია.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, დახურვის სმენველი და ყველა გაგზავნა-მიღების მარშრუტი.
- `examples/udp_batch.rs`: 64 პაკეტის მასობრივი გაგზავნის, მასობრივი გაქცევისა და სეგმენტური გაგზავნის სრული დემონსტრაცია.

## გამოყენების მაგალითი

ქვემოთ მოცემული სრული გაშვებადი მაგალითი შეესაბამება `examples/udp_batch.rs`-ს:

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

## დიზაინის ზედამხედველი

მრავალმარშრუტიანი აგრაგაციის სრული გადინება დამოკიდებულია ორ რაღაცზე: ერთი ზეკვების დროს რამდენი დაგრამა გადაიღება და ერთი სისტემური გამოძახების დროს რამდენი ჩაიბეჭდება. პაკეტ-პაკეტურ ასინქრონულ გაგზავნა-მიღებაზე მოხმრილი სპარქის დროს თითოეული პაკეტი იხდის ერთ მდგომარეობის ავტომატის ზეკვებას; მასობრივი ინტერფეისი 64 დაგრამას ერთ სისტემურ გამოძახებაში ახშევს, რაც ერთდროულად კომბინირდება ჰარდვარული სეგმენტირებასთან (Linux-ის GSO, Windows-ის USO, macOS-ის `sendmsg_x`) და მიღების აგრაგაციასთან (GRO/URO/`recvmsg_x`), ერთი ზეკვების დროს გადატანილი ბაიტების რაოდენობა რამდენჯერმე იზრდება.

ამიტომ ბატჩ-კონტეინერები ფიქსირებული ზედა ზღვრის მიხედვითაა გაფერადებული. `BATCH_CAP` კომპილაციის პერიოდის მუდმივობაა; ორივე კონტეინერის ცხრილის სიგრძე მასს არ აღემატება, სპარქის მასშტაბი მხოლოდ ერთ ადგილზეა შეზღუდული. გაგზავნის ბატჩი მტვირთველსა და მიზნის მისამართს ორ პარალელურ ცხრილში განთავსებს, მისამართი ინდექსით იღება, სტრუქტურებს შორის გადახტომა არ არის საჭირო; მიღების ბატჩს თითოეულ სახურავს ერთი მეტადონის ჩანაწერი ეწერება, საწყისი მისამართი, მტვირთველის სიგრძე, ოფლოუდ სეგმენტის სიგრძე და ECN ბიტი ერთდროულად დაბრუნებულია.

მიღების სახურავები პირდაპირ ბირთვის შიგნით არსებული პოლის 2KB კლასიდან მოდის. 1500 ბაიტი MTU პროტოკოლის სავაჭრო მხარესთან ერთად ზუსტად ერთ ბლოკში ჩაქონება; პოლის ბლოკები სპარქებს შორის წინასწარ განმეორებით იბრუნება, სტაბილურ მდგომარეობაში მიღება ჰიპ-ალოკაციას არ ქმნის. სახურავი ჩატვირთვისას ნულისდება, ამიტომ მთელი ბლოკის ტევადობა ინიციალიზებული ბაიტებია, არაბლოქირებადი მასობრივი მიღება უსაფრთხოდ გადასცემს ბირთვის ცილ სლაისს უნიციალიზებული წაკითხვის გარეშე.

არაბლოქირებადი და ასინქრონული რეჟიმები ერთსა და იმავე ხელისანს იზიარებენ; განსხვავება მხოლოდ სემანტიკაშია. `try_` სერია მკაცრად იცავს პრინციპს, რომ `None` მხოლოდ `WouldBlock`/`EAGAIN`-ის შემთხვევაშია; რეაქტორი ნამდვილ შეცდომაზე არ გადის თავიდან; ასინქრონული ინტერფეისი ზევით აგრძელებს ფეხმძიმისა და ზეკვების ფუნქციონირებას. გამომწვევი ჯერ შეიძლება გაასწროს, შემდეგ კი დალოდოს, რითაც ზეკვების რაოდენობა სპარქების რაოდენობასთან ერთი წესისაში დაიკარგება.

სათაურები წრფივია. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` ბრუნავს ერთადერთ მფლობელს, `close` და `into_connected` მნიშვნელობით იღებს; დესტრუქტორი `sock_drop`-ის მეშვეობით, გამომწვევ ტირში, ნულოვანი ალოკაციით სინქრონულად ათავისუფლებს, ექსპლიციტური `close().await` კი ელოდება დრაივის ასინქრონულ დახურვას და უბრუნებს შეცდომას; ორივე გზა არ ათოვს დესკრიპტორებს.
