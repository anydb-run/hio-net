[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio-ის Unix დომენის სოკეტების სტრატეგია. [hio_trait](https://docs.rs/hio_trait)-ის `UdsDriver` მისამართის ინტერფეისზე დაფუძნებული, ის დაკავშირებული ნაკადები, მომსმენელები და წაკითხვა/წერის ნახევრებს გთავაზობს, ადგილობრივ IPC-ს, SSH Agent-ს და მსგავსი ერთი და იმავე მანქანის შიგნით მომხდარ კომუნიკაციას ერთ ბირთვზე დაფუძნებულ ევენტ-ციკლში აერთიანებს.

ინტერფეისი მხოლოდ `Path`-ს ცნობს — არ ასრულად ავლენს დესკრიპტორის ტიპს, მისამართის სტრუქტურას ან პლატფორმულ მუდმივებს; ფუნდამენტური შესაძლებლობები მთლიანად დრაივერსაა გადაცემული, კრეიტში არ არის არცერთი სტრიქონი პლატფორმის კონდიციური კომპილაცია და არ ეყრდნობა TCP-ს, UDP-ს, DNS-ს, ფაილებს ან სინქრონულ პაკეტებს.

რუკები მართულია ჯიუტის მიხედვით: `connect`, `accept` და `accept_unbound` გადასცემს რეგისტრირებულ ან ჯერ არარეგისტრირებულ რუკებს, `close().await` ელოდება დრაივერის დახურვის დასრულებას და დებალს აბრუნებს, დესტრუქტორი კი `sock_drop`-ს მეშვეობით მოსმის ხელში ნულოვანი ალოკაციით სინქრონულად განაბავსხება. განყოფილი ორი ნახევარი იმავე გარდს ჯილდება, კავშირი კი ბოლო ნახევრის დესტრუქცისას იხურება, ამიტომ არ არის საჭირო ატომური მრიცხველი ან ლოკი.

## ფუნდამენტური მახასიათებლები

- მისამართის დაკავშირება და მოძველებული მისამართები: `UnixListener::bind` და `bind_with_backlog` მისამართს მხოლოდ `UdsDriver::uds_bind`-ს ადგამს. მოძველებული ჩანაწერის ხელმოსაქცივება დრაივერი წყვეტს, ეს პაკეტი არასოდეს სიცრულივით წაიშლის ფაილს, ამიტომ არ აქვს შედეგი მომუშავე სოკეტს ან უგერიო ფაილს.
- ორი მიღების ციკლი: `accept_unbound` დაუბრუნებს ჯერ დარეგისტრირებულ ხელმძღვანელებს, მომხმარებელი მიმდინარე ბირთვზე შეიძლება ირინგნოს, ან ჯერ გარდაუთმოს განთავსების სტრატეგიას; `accept` მიმდინარე ბირთვზე ირინგნოს; `serve` ადგილზე სერიული მუშაობით დაამუშავებს კავშირებს; `serve_concurrent` თითოეული კავშირისთვის ახალ ბირთვულ ამონაწერას ქმნის, ნელი დამუშავებლები არ ჩაიშლება მიღების ციკლს.
- გამოთხოვა და მფლობელობის გაყოფა: `split` გარეგნობს `ReadHalf` და `WriteHalf`, არ აწვდის, არ აუმრავლებს რეფერენციის მრიცხველს; `into_split` ორს მფლობით ნახევარს აწვდის, რომლებიც ერთსა და იმავე დაცვას იზიარებს, კითხვა და ჩვენება ორ ამონაწერში ერთდროულად შეიძლება მოხდეს, ხელმძღვანელი ბოლო ნახევრის განადგურებისას იხურება. `OwnedReadHalf::reunite` ერთი და იმავე ნაკადის ორ ნახევარს `UnixStream`-ში აკავშირებს, სხვა ნაკადისაგან პარწყობა `ReuniteError`-ს აბრუნებს ორივე ნახევარს.
- ფარული ხელმძღვანელების გადაცემა: როცა დრაივერი `UdsHandlePassDriver`-ს ავლენს, `send_with_handle` და `recv_with_handle` ერთ სიგნალში ატომურად გაგზავნის და მიიღებს ადგილობრივ დესკრიპტორებს, ეს მზა ფაილებს ან სოკეტებს ერთი და იმავე მანქანის პროცესს გადასცემს.

## მოდულების სტრუქტურა

- `src/lib.rs`: მოდულების დეკლარაცია და კრეიტის ფესვის ხელმოსაქცივება.
- `src/error.rs`: `UdsError`-ის მარცხის მწვანეები `Net`, `Io`, `Closed`, და `std::io::Error`-ში გარდაქმნა.
- `src/stream.rs`: `UnixStream`, შეერთება და აღება, დახურვა, რუკების გადაცემა და დესტრუქცისას რუკის სინქრონული განბავსხება.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` და ორი მიღების ციკლი.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, შიდა გაზიარებული დაცვა და `ReuniteError`.
- `examples/uds_agent.rs`: სიგრძის წინადასრული ჩარჩოების შექმნილი SSH Agent მოთხოვნა-პასუხის დემონსტრაცია.

## გამოყენების მაგალითები

შემდეგი სრული შესრულებადი მაგალითი `examples/uds_agent.rs`-ის შესაბამისია, დეტერმინისტული მნეველის ბეიდანზეა მუშაობა, ყველა პლატფორმაზე ერთნაირი შედეგია:

```rust
//! Simulated SSH agent request and response over a Unix domain socket.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform. Every message is a `u32` big-endian length followed by
//! that many payload bytes, the framing a real agent uses.

use std::{error::Error, io, path::Path, rc::Rc};

use hio_buf::{ReadRentExt, WriteRentExt};
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{AsyncReadRent, AsyncWriteRent, DriverCfg};
use hio_uds::{UnixListener, UnixStream};

/// Length of the big-endian frame prefix.
const HEAD_LEN: usize = 4;

/// Payload of one simulated `SSH_AGENTC_SIGN_REQUEST`.
const REQUEST: &[u8] = b"sign this payload";

/// Local path of the simulated agent socket.
const AGENT_PATH: &str = "/tmp/hio_uds_agent_demo.sock";

/// Writes one length-prefixed frame.
async fn write_frame<S: AsyncWriteRent>(sink: &mut S, payload: &[u8]) -> io::Result<()> {
  let len = u32::try_from(payload.len()).expect("frame length fits u32");
  let mut framed = Vec::with_capacity(HEAD_LEN + payload.len());
  framed.extend_from_slice(&len.to_be_bytes());
  framed.extend_from_slice(payload);
  let (res, _buf) = sink.write_all(framed).await;
  res
}

/// Reads one length-prefixed frame.
async fn read_frame<S: AsyncReadRent>(src: &mut S) -> io::Result<Vec<u8>> {
  let (res, head) = src.read_exact(vec![0u8; HEAD_LEN]).await;
  res?;
  let len = usize::try_from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]))
    .expect("frame length fits usize");
  let (res, body) = src.read_exact(vec![0u8; len]).await;
  res?;
  Ok(body)
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // The path is bound once; the driver decides whether a stale entry may be
  // reclaimed, so a live agent is never replaced.
  let listener = UnixListener::bind(core.clone(), Path::new(AGENT_PATH))?;

  exec.block_on(async move {
    // The agent accepts one connection, answers the request and closes.
    let agent_task = spawn_local(async move {
      let mut agent = listener.accept().await?;
      let request = read_frame(&mut agent).await?;
      let mut response = vec![0x0e];
      response.extend_from_slice(&[0x42; 256]);
      write_frame(&mut agent, &response).await?;
      Ok::<_, io::Error>(request)
    });

    // The client connects and splits, so one direction writes while the other
    // reads the reply through the shared half.
    let client = UnixStream::connect(core, Path::new(AGENT_PATH)).await?;
    let (rd, wr) = client.into_split();
    let mut out = &wr;
    write_frame(&mut out, REQUEST).await?;
    let mut src = &rd;
    let response = read_frame(&mut src).await?;

    let request = agent_task.await??;
    assert_eq!(request, REQUEST);
    assert_eq!(response.len(), 257);
    println!("agent answered {} bytes", response.len());
    Ok::<(), io::Error>(())
  })?;
  Ok(())
}
```

## დიზაინის ფონი

ადგილობრივ ნაკადს საბაზრო მისამართი არ აქვს, მხოლოდ ერთი მისამართი. მისამართის `Path`-ში გაერთიანების შემდეგ, მომხმარებელს არ სჭირდება დესკრიპტორის ტიპის, `sockaddr_un` კოდირების ან პლატფორმული მუდმივების ცოდნა; დაკავშირება, მომსმენეობა, მიღება და კავშირი მთლიანად `UdsDriver`-ზეა გადაცემული, კრეიტში ამიტომ არ არის პლატფორმის კონდიციური კომპილაცია.

მოძველებული მისამართის სემანტიკა დრაივერს არის გადაცემული, რადგან მხოლოდ დრაივერი იცის ამ პლატფორმაზე დაკავშირების მარცხის მიზეზები. macOS და Linux ჯერ ერთი სინჯის კავშირით შეიძლება გამოარჩიონ „არავინ უსმენს" და „ფაილი კვლავ იყენება", Windows-ის `AF_UNIX` წესები სხვადასხვაა; `hio_uds` თუ თავად `remove_file` გააკეთებს, შესაძლოა წაშლას მომუშავე მისამართი ან უგერიო ფაილი.

დახურვა წრფივია. იშვალისეული `close().await` ელოდება დრაივერის დასრულებას და დებალს აბრუნებს; დესტრუქტორი `sock_drop`-ს მეშვეობით მოსმის ხელში ნულოვანი ალოკაციით სინქრონულად განაბავსხება რუკას, ექსეკუტორზე დამოკიდებული არ არის, ორივე გზა დესკრიპტორს არ ზომა. განყოფილება მხოლოდ ერთ ბირთვში ხდება: უქმის ნახევრები მხოლოდ ორი გაზიარებული მითითებია; ჯიუტის ნახევრები `Rc`-ით ერთ გარდს ჯილდება, ბოლო ნახევრის დესტრუქცისას სინქრონული განბავსხება ხდება. წაკითხვისა და ჩაწერის მიმართულებები ცალ-ცალკეა, მზადყოფნის დონე კი თითოეული მიმართულებისთვის მხოლოდ ერთ მომლოდნეს ინახავს — ორი ამოცანა ერთი და იმავე მიმართულებაზე ერთდროულად ვერ ელოდება.
