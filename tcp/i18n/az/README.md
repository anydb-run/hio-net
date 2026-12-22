[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio TCP qatı. O, [hio_net](https://docs.rs/hio_net) soket əsasının üzərində xətti soket qurucusunu, dinləyicini, qoşulmuş axını və ayrılmış yarları təqdim edir; bağlama, qoşulma, qəbət və göndərişni tək nüvəli hadisə dövrünə sığdırır.

İnterfeys mülkiyyət əsasında qurulur: konfiqurasiya üsulları qurucusunu istehlak edib geri qaytarır, `bind`, `listen`, `connect` əlmanı dəyərlə ötürür, ayrılan iki yarı eyni deskrriptoru paylaşır və son yarı destruktorlaşanda bağlantı bağlanır. Beləliklə, eyni soket iki dəfə qeydə alınmır, yarlar arasında atomik sayğac və ya qəflət tələb olunmur.

Bağlanma iki yoldan reallaşır: açıq `close().await` sürücünün tamamlanmasını gözləyir və bağlanma xətasını qaytarır; dəstruksor isə `sock_drop` vasitəsilə əsas iş parçacığında sıfır xatirə təyinatı ilə sinkron şəkildə işarəni azad edir və hadisələr dövrünü bloklamır.

## Əsas xüsusiyyətlər

- Delede-şəklində yenidən istifadə bağlaması: `TcpSock` `set_reuse_addr` və `set_reuse_port` vasitəsilə yenidən istifadə parametrlərini təyin edir, `bind` yerli ünvanı açıb bağlayır, `connect` isə artıq bağlanmış işarə üzərində birbaşa qoşulur; yerli port qoşulmadan əvvəl də, sonra da dəyişməz qalır. Bağlanmamış vəziyyətdə `connect` namizəd ünvanlara ardıcıllıqla yeni işarələr açır; uğursuz olanı əvvəl sinkron azad edərək növbətiyə keçir; `connect_with` ilk yükü əl sımsında daşıyır və bütün uğursuzluq yollarında buferləri qaytarır.
- İki rejimli dinləmə: `TcpListener::bind_reused` həm ünvan, həm də port yenidən istifadəsini eyni anda aktivləşdirir, bir neçə nüvə eyni ünvana bağlana bilər, yeni bağlantılar nüvənin öz növbəsinə paylanmaq üçün nüvə tərəfindən yönləndirilir; `TcpListener::bind` yalnız ünvan yenidən istifadəsini aktivləşdirir, yenidən başlanan serverin ilkin portu birbaşa qaytarmaq üçün istifadə olunur. `accept_unbound` qeydə alınmamış əlmanı qaytarır, `accept` cari nüvədə nəzarəti üstünə alır, `serve` yerindəcə ardıcıl emal edir, `serve_concurrent` hər bağlantı üçün cari nüvədə tapşırıq yaradır. `mesh` xüsusiyyəti aktiv olunduqda, `serve_dispatch` bağlanmamış əlmanı `SockCorePort`-a təhvil verir, yerləşdirmə siyasəti onu ən az yüklənmiş işçi nüvəyə yönləndirir.
- Kompakt axın və idarə olunan qəbət: `TcpStream` boş vəziyyətdə nüvə buferlərini saxlamır; əl, ümumi sürücü və hovuz sahibi və seçimli qəbət pəncərəsi 128 baydan az halla qablaşdırılır. `recv_managed` sürücü hovuzundan bloku icarəyə götürür, `AsyncReadManaged::fill_buf` və `consume` birbaşa həmin blok üzərində oxuyur, pəncərə boşaldıqda dərhal qaytarılır.
- Tələbə görə sıfır kopya yazma: `AsyncWriteRent::write` həmişə adi göndəriş yolundan keçir; `write_zc` sıfır kopyanı açıq seçir və yük `SEND_ZC_THRESHOLD` (4096 bayt)-a çatdıqda sürücünün sıfır kopya göndərişinə ötürür, kiçik yüklər isə hələ kernel daxilində kopyalanır ki, kiçik çərçivələr üçün qeydiyyat və tamamlanma geri çağırması xərcləri otlanmasın.
- Sıfır atomik, iki yarı tam iki istiqamətli: `split` `ReadHalf` və `WriteHalf`-ı ödünç verir, heç bir ayrılma və ya istinad sayğacının artımı baş vermir; `into_split` hər biri ümumi qoruyucuya malik olan iki mülkiyyət yarısını təhvil verir, oxuma və yazma eyni anda gedə bilər, əl son yarı destruktorlaşanda bağlanır. `OwnedReadHalf::reunite` eyni axının iki yarısını `TcpStream`-a birləşdirir və hələ istifadə olunmamış qəbət pəncərəsini özünə götürür; fərqli axınlar üzrə cütləşmə iki yarısını `ReuniteError`-la qaytarır.

## Xüsusiyyət blokları

| Xüsusiyyət     | Vəziyyət   | Təsir                                                                                                    |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Dəfault build | Xüsusiyyət yoxdur | Lokal bağlama, qoşulma, dinləmə, ayrılmalar və oxuma/yazma, [hio_mesh](https://docs.rs/hio_mesh) asılılığı yoxdur                          |
| `mesh`   | Dəfault deyil | `TcpListener::serve_dispatch` və `TcpError::Mesh` əlavə olunur, [hio_mesh](https://docs.rs/hio_mesh) asılılığı tələb olunur |

## Modul quruluşu

- `src/lib.rs`: Modul elanları və crate kökündən yenidən ixrac.
- `src/error.rs`: `TcpError` uğursuzluq budaqları `Net`, `Io`, `Closed`, `ManagedPending` və `Mesh`, eləcə də `std::io::Error`-ə çevirmələr.
- `src/sock.rs`: `TcpSock` qurucusu və bağlama/qoşulma axınları.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` və üç qəbul dövrü.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, idarə olunan qəbət pəncərəsi və uyğunlaşan göndəriş.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, daxili ümumi qoruyucu və `ReuniteError`.
- `examples/tcp_echo.rs`: Yenidən istifadə olunan dinləmə, deşik açma bağlaması, ayrılmış yarların echo-su və idarə olunan oxumanın tam nümayişi.

## İstifadə nümunələri

Aşağıdakı tam icra oluna bilən nümunə `examples/tcp_echo.rs`-ə uyğundur:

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

## Dizayn fonu

Deskrriptor yalnız bir dəfə qeydə ala bilər, bu məhdudiyyət interfeysin formasını müəyyən edir. `TcpSock`-in `bind` üsulu özünü istehlak edib geri qaytarır, bağlanmış dəyər yenidən bağlandıqda `InvalidInput` qaytarılır; `listen` və `connect` əlmanı dəyərlə götürür, çağıran tərəf təhlildən sonra istifadəyə davam edə bilmir. Deşik açma üçün üç addım yenidən istifadə imtizaqları, lokal ünvan bağlaması və qarşı tərəfə qoşulma kimi qeyd olunur.

Dinləyici eyni ünvana bağlananda, nüvə yeni bağlantıları fərqli növbələrə paylamağa cavabdır, nüvələrarası paylaşma bir dəfə məlumat daşıməsini tələb etmir. `accept_unbound` qeydə alınmamış əlmanı qaytarır, bu səbəbdən yerləşdirmə siyasəti hədəf ünvanı hər hansı nüvənin nəzarətini üstünə almasından əvvəl görə bilir; `serve_dispatch` əlmanı birbaşa işçi nüvəyə təhvil verir, əvvəl qəbət nüvəsində qeydiyyatdan keçib köçürmənin gediş-gelişini aradan qaldırır.

Axın kernel buferlərini yalnız həqiqətən lazım olduqda gecikdirir. Baxımlı qəbuzmə havuz bloklarından istifadə edərək bir oxuma üçün yer tutur, pəncərə tükəndiyi təqdirdə dərhal qaytarır; boşda olan bağlantı blok tutmur. Adi oxuma isə çağıran tərəfin buferlərindən üstünən istifadə etməyə davam edir. Sıfır kopya göndəriş xatirənin qeydiyyatını və tamamlanmanı gözləməni tələb edir; sabit xərclər kiçik yüklərdə məqsədəmüvafiq deyil, ona görə də `write_zc` `SEND_ZC_THRESHOLD` əsasında sıfır kopya ilə kopyalama arasında keçid edir; `AsyncWriteRent::write` bu keçidə qatılmır, həmişə adi göndəriş yolundan keçir.

Parçalanma yalnız tək nüvə daxilində baş verir. İstifadə yarımı istinad sayacını tutmur; mülkiyyət yarımı `Rc` vasitəsilə bir qoruyucunu paylaşır, son yarım dəstruktur olunanda sinkron azad olunur. Oxuma və yazma istiqəmləri bir-birindən müstəqildir, lakin hazırlıq qatı hər istiqət üçün yalnız bir gözləni saxlayır, iki vəzifə eyni istiqətdə eyni vaxtda gözləyə bilməz. Qoruyucu `sock_drop` vasitəsilə çağırış iş parçacığında sinkron şəkildə işarəni azad edir, vəzifə təyin etmir, icraçıdan asılı deyil və daşına getmir.
