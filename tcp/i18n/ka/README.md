[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio-ის TCP სარჩევი. ის [hio_net](https://docs.rs/hio_net) სოკეტების ფუძეზე დადგენილია და სთავაზობს ხაზოვან სოკეტის კონსტრუქტორს, ლისენერს, დაკავშირებულ ნაკადსა და გაყოფილ ნახევარებს, რომლებიც ბაინდინგს, კავშირის დამყარებას, მიღებასა და გაგზავნას ერთი ბირთვის მოვლენების ციკლში ათამაშებენ.

ინტერფეისი მფლობელობის აზრით არის განგებულ: დასაკონფიგურირებელი მეთოდები კონსტრუქტორს კონსუმულებს და უბრუნებს, `bind`, `listen`, `connect` ხელშესახელს მნიშვნელობით გადასცემენ, გაყოფილი ორი ნახევარი ერთსა და იმავე დესკრიპტორს გააზიარებენ და კავშირს ბოლო ნახევრის განუარებვისას იხურებენ. შესაბამისად, ერთი და იგივე სოკეტი ორჯერ არ იქნება რეგისტრირებული, ნახევარებს შორის არც ატომური მრიცხველი და არც დაკეტვაა საჭირო.

დახურვა ორ გზაქცევას ადევნებს: ექსპლიცитური `close().await` მოლოდინს ადევნებს დრაივერის დასრულებას და დახურვის შეცდომას აუბის, განსაღებლობა კი `sock_drop`-ის საშუალებით მთავარ ნაკრებზე, გამოყოფის გარეშე, ხელს სინქრონულად ითავისუფლებს — არ აფერხებს მოვლენათა ციკლს.

## მთავარი თვისებები

- ჯიბის გახსნის სტილის ხელახლა გამოყენებადი დაკავშირება: `TcpSock` `set_reuse_addr`-ით და `set_reuse_port`-ით ხელახლა გამოყენების პარამეტრებს აწესებს, `bind` ხელს ხსნის და ადგილობრივ მისამართს კავს, `connect` კი უკვე დაკავშირებულ ხელზე უშუალოდ კავს, ადგილობრივი პორტი დაკავშირებამდე და მას შემდეგაც უცვლელი რჩება. თუ დაკავშირებული არ არის, `connect` მოსალოდნელი მისამართების მიხედვით თითო-თითო ახალ ხელს ხსნის — წარუმატებელი ჩანაცვლება ჯერ სინქრონულად ითავისუფლება, შემდეგ კი შემდეგი ცდილობს; `connect_with` პირველ მონაცემთა ნაკარს ხელკანთხებასთან ერთად გასცემს და ყველა წარუმატებელ გზაზე ბუფერს დაუბრუნებს.
- ორრეჟიმო სმენა: `TcpListener::bind_reused` პარალელურად ახსნის მისამართისა და პორტის რეიმულს, რამდენივე ბირთვი ერთსა და იმავე მისამართს შეუძლია დაუბაინდოს, ბირთვით ახალი კავშირები ცალ-ცალკე მათკენ განაწილდება; `TcpListener::bind` მხოლოდ მისამართის რეიმულს ახსნის, რათა გადაბიჯებული სერვერი პირდაპირ საწყის პორტს დაუბრუნდეს. `accept_unbound` რეგისტრირებულ ხელშესახელს უბრუნებს, `accept` ამ ბირთვზე იღებს, `serve` ადგილზე სერიულად ამუშავებს, `serve_concurrent` თითოეულ კავშირზე ერთ ბირთვის ამოცანას იბადებს. `mesh` ფიჩერის ჩართვის შემდეგ `serve_dispatch` დაუბაინდებელ ხელშესახელს `SockCorePort`-ს მიუძლევს, განთავსების სტრატეგია კი მას ყველაზე ნაკლებად დატვირთულ მუშა ბირთვს დაუგზავნის.
- მჭიდრო ნაკადი და მართული მიღება: `TcpStream` უმოქმედო მდგომარეობაში ბირთვით ბუფერს არ ინახავს; ხელშესახელი, გაზიარებული დრაივერი და პულის მფლობელი, ასევე პარამუნტი მიღების ფანჯარა 128 ბაიტზე ნაკლებ მდგომარეობაში ვერტყმულა. `recv_managed` დრაივერის პულისგან ბლოკს იჯარის იღებს, `AsyncReadManaged::fill_buf` და `consume` პირდაპირ ამ ბლოკზე კითხულობენ, ფანჯარა კი ცარიელის შემდეგ უბრუნდება.
- სარეჟიმო ნულოვანი-კოპიის ჩანერგვა: `AsyncWriteRent::write` ყოველთვის ჩვეულებრივი გაგზავნის გზას იყენებს; `write_zc` ექსპლიცитურად ნულოვანი-კოპიას არჩევს — მონაცემთა ნაკარი როცა `SEND_ZC_THRESHOLD`-ს (4096 ბაიტი) მიაღწევს, დრაივერის ნულოვანი-კოპიის გაგზავნას აბარებს; უფრო მცირე ნაკრები კვლავ ბირთვში კოპირდება, რაც პატარა ფარშებზე რეგისტრაციისა და დასრულების უკანასკნელი გამოწვევის ხარჯისგან იმციებს.
- ნულოვანი-ატომი ორმაგი ნახევრის სრულკვთობითი რეჟიმი: `split` `ReadHalf`-ს და `WriteHalf`-ს ჯამად გამოაძლევს, არც დანაწესს ქმნის და არც გარჩევის რაოდენობას ზრდის; `into_split` ორ მფლობელობის ნახევარს დაუბრუნებს, თითოეული გაზიარებულ მცველს ინახავს, კითხვა და ჩაწერა ერთმანეთის პარალელურად მიმდინარეობს, ხელშესახელი კი ბოლო ნახევრის განუარებვისას იხურება. `OwnedReadHalf::reunite` ერთი და იმავე ნაკადის ორი ნახევარი `TcpStream`-ში აერთიანებს და მოუკითხავ მიღების ფანჯარასაც წაიღებს; ნაკადებს შორის შეწყვიტვისას `ReuniteError`-ს ორივე ნახევრით დაუბრუნებს.

## ფიჩერის კონტროლი

| ფიჩერი | მდგომარეობა | ფუნქცია |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| ნაგულისხმევი აწყობა | ფიჩერის გარეშე | ლოკალური ბაინდინგი, კავშირის დამყარება, სმენა, გაყოფა და მიღება/გაგზავნა, [hio_mesh](https://docs.rs/hio_mesh)-ზე დამოკიდებულობის გარეშე |
| `mesh` | არანაგულისხმევი | ამატებს `TcpListener::serve_dispatch`-ს და `TcpError::Mesh`-ს, [hio_mesh](https://docs.rs/hio_mesh) დამოკიდებულობას აყენებს |

## მოდულების სტრუქტურა

- `src/lib.rs`: მოდულების დეკლარაცია და კრეიტის ფესვიდან გადაატანა.
- `src/error.rs`: `TcpError`-ის განუარებლობის გაშტოფები `Net`, `Io`, `Closed`, `ManagedPending` და `Mesh`, ასევე `std::io::Error`-ზე გადაყვანა.
- `src/sock.rs`: `TcpSock` კონსტრუქტორი და ბაინდინგის, კავშირის დამყარების პროცესი.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` და სამი მიღების ციკლი.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, მართული მიღების ფანჯარა და ადაპტური გაგზავნა.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, შიდა გაზიარებული მცველი და `ReuniteError`.
- `examples/tcp_echo.rs`: რეიმულის სმენის, ხვრელის გაკვრის ბაინდინგის, გაყოფილი ნახევრების ექო-გამოყენებისა და მართული კითხვის სრული დემონსტრაცია.

## გამოყენების მაგალითი

ქვემოთ მოცემული სრული და გამოსვლადი მაგალითი შეესაბამება `examples/tcp_echo.rs`-ს:

```rust
//! Echo one payload through a reused listener and a split, full-duplex stream.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, io, net::Ipv4Addr, rc::Rc};

use hio_buf::IoBufExt;
use hio_exec::{Executor, spawn_local};
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_tcp::{OwnedReadHalf, OwnedWriteHalf, SEND_ZC_THRESHOLD, TcpListener, TcpSock};
use hio_trait::{AsyncReadManaged, AsyncReadRent, DriverCfg, TcpDriver};

/// Sends the whole initialized prefix through the shared write half.
///
/// A send may accept only part of the payload, so the unsent tail is retried as
/// a slice of the returned buffer.
async fn send<D: TcpDriver>(wr: &OwnedWriteHalf<D>, mut buf: Vec<u8>) -> io::Result<Vec<u8>> {
  let mut sent = 0;
  while sent < buf.len() {
    let (res, view) = wr.write_zc(buf.slice(sent..)).await;
    buf = view.into_inner();
    match res? {
      0 => return Err(io::Error::from(io::ErrorKind::WriteZero)),
      cnt => sent += cnt,
    }
  }
  Ok(buf)
}

/// Echoes every received byte back through the shared halves.
async fn echo<D: TcpDriver>(
  mut rd: &OwnedReadHalf<D>,
  wr: &OwnedWriteHalf<D>,
) -> io::Result<usize> {
  let mut total = 0;
  // One buffer is reused across iterations; a receive replaces its prefix.
  let mut buf = vec![0u8; SEND_ZC_THRESHOLD];
  loop {
    let (res, back) = rd.read(buf).await;
    let cnt = res?;
    buf = back;
    if cnt == 0 {
      return Ok(total);
    }
    total += cnt;
    // `write_zc` takes the zero-copy path at or above 4 KiB and copies below.
    buf = send(wr, buf).await?;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Address and port reuse lets several cores bind the same listening address.
  let listener = TcpListener::bind_reused(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let addr = listener.local_addr()?;

  exec.block_on(async move {
    // Reuse flags let the client pick its local port before connecting, so the
    // bound address survives the handshake.
    let bound = TcpSock::new_v4(core.clone())
      .set_reuse_addr(true)
      .set_reuse_port(true)
      .set_nodelay(true)
      .bind((Ipv4Addr::LOCALHOST, 0))?;
    let local = bound.local_addr()?;
    let client = bound.connect(addr).await?;

    let (server, peer) = listener.accept().await?;
    assert_eq!(peer, local);

    // The server halves run on their own task: one direction reads while the
    // other writes.
    let (rd, wr) = server.into_split();
    let echo_task = spawn_local(async move { echo(&rd, &wr).await });

    // The client writes from its own task while this task reads the echoes.
    let (mut crd, cwr) = client.into_split();
    let payload = vec![b'e'; SEND_ZC_THRESHOLD];
    let writer = spawn_local(async move {
      let buf = send(&cwr, payload).await?;
      Ok::<_, io::Error>((cwr, buf))
    });

    // Managed windows read the echo: fill, copy the bytes, then consume them.
    let mut got = Vec::with_capacity(SEND_ZC_THRESHOLD);
    while got.len() < SEND_ZC_THRESHOLD {
      let window = crd.fill_buf().await?;
      if window.is_empty() {
        return Err(io::Error::new(
          io::ErrorKind::UnexpectedEof,
          "echo ended before the payload came back",
        ));
      }
      let cnt = window.len().min(SEND_ZC_THRESHOLD - got.len());
      got.extend_from_slice(&window[..cnt]);
      crd.consume(cnt);
    }

    let (cwr, echoed) = writer.await??;
    assert_eq!(echoed, got);

    // Rejoining the halves restores one stream, which is closed explicitly.
    let stream = crd.reunite(cwr).expect("halves belong to the same stream");
    stream.close().await?;

    let total = echo_task.await??;
    assert_eq!(total, SEND_ZC_THRESHOLD);
    println!("echoed {total} bytes");

    // The same address stays reusable: a second live listener shares `addr`.
    let second = TcpListener::bind_reused(core, addr)?;
    assert_eq!(second.local_addr()?, addr);

    second.close().await?;
    listener.close().await?;
    Ok(())
  })?;
  Ok(())
}
```

## არქიტექტურული ფონი

დესკრიპტორი მხოლოდ ერთხელ შეიძლება დაირეგისტრირდეს, ეს შეზღუდვა განსაზღვრავს ინტერფეისის ფორმას. `TcpSock`-ის `bind` საკუთარ თავს კონსუმულებს და უბრუნებს, უკვე ბაინდებულ მნიშვნელობას თავიდან ბაინდინგი `InvalidInput`-ს იძლევს; `listen` და `connect` ხელშესახელს მნიშვნელობით იღებენ, გამომწვევს გადატანის შემდეგ მისი შემდგომი გამოყენება შეუძლებელია. ხვრელის გაკვრაზე საჭირო სამი ნაბიჯი განკუთვნილია: რეიმულის ოფციები, ლოკალური მისამართის ბაინდინგი, საპირისპრო მხარესთან კავშირის დამყარება.

როცა ლისენერები ერთსა და იმავე მისამართს აბაინდებენ, ბირთვი ახალი კავშირების ცალ-ცალკე რიგებში განაწილების პასუხისმგებლობას ატარებს; ბირთვებს შორის დატვირთვის გადანაწილება ერთი მონაცემების გადატანის გარეშე ხდება. `accept_unbound` რეგისტრირებულ ხელშესახელს უბრუნებს, ამიტომ განთავსების სტრატეგია სამიზნე მისამართს ნებისმიერი ბირთვის ხელში მიღებამდე ჰყურის; `serve_dispatch` ხელშესახელს პირდაპირ მუშა ბირთვს მიუძლევს, რითაც მორჩის ჯერ მიღების ბირთვზე რეგისტრაციისა და შემდგომი მიგრაციის საცდელ-გადამდევს.

ნაკადი ბირთვის ბუფერს ნამდვილად საჭიროდამდე ადისთავება. მართვადი მიღება აკეცის ბლოკით ერთი კითხვის მონაცემებს იკავებს; ფანჯრის გამოყენების დასრულებთან ბლოკს უმეცდომოდ დაუბრუნებს, დაცული მიერთება კი ბლოკს არ იკავებს; ჩვეულებრივი კითხვა მორიგის ბუფერს კვლავ იყენებს. ნულოვანი-კოპიის გაგზავნას მეხსიერების რეგისტრაცია და დასრულების მოლოდინი სჭირდება; ფიქსირებული ხარჯი პატარა ნაკრებზე არაეკონომიურია, ამიტომ `write_zc` `SEND_ZC_THRESHOLD`-ის მიხედვით ნულოვან-კოპიასა და კოპირებას შორის გადართვას აკეთებს; `AsyncWriteRent::write` ამ გადართვაში არ მონაწილეობს, ყოველთვის ჩვეულებრივი გაგზავნის გზას იყენებს.

გაყოფა მხოლოდ ერთი ბირთვის შიგნით ხდება. მომართველი ნახევარი რეფერენცირების რაოდენობას არ ინახავს; საკუთრების ნახევარი `Rc`-ით ერთ მცველს იზიარებს — ბოლო ნახევრის განსაღებლებისას ხელი სინქრონულად ითავისუფლება. კითხვისა და ჩანერგვის მიმართულებები თითოეული დამოუკიდებელია, მაგრამ მზადყოფნის ფენა ყოველ მიმართულებაზე მხოლოდ ერთ მომლოდინეს ინახავს — ორი ამოცანა ერთი და იგივე მიმართულებაზე ერთდროულად ვერ ილოდებენ. მცველი `sock_drop`-ის საშუალებით მომმართველ ნაკრებზე ხელს სინქრონულად ათავისუფლებს, ამოცანებს არ იყენებს, ექსკიუტორზე არ არის დამოკიდებული და გაჟონვასაც არ ქმნის.
