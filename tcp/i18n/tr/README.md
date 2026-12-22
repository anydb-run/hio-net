[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio TCP katmanı. [hio_net](https://docs.rs/hio_net) yuva temelinde doğrusal yuva oluşturucu, dinleyici, bağlı akış ve bölünmüş yarım parçalar sunar; bağlama, bağlantı, alma ve gönderme işlemlerini tek çekirdekli olay döngüsünde toplar.

Arayüz sahiplik prensibine göre tasarlanmıştır: yapılandırma yöntemleri oluşturucuyu tüketir ve geri döndürür, `bind`, `listen`, `connect` tutamacı değer olarak geçirir, bölünen iki yarım parça aynı tanımlayıcıyı paylaşır ve son yarım parça imha edildiğinde bağlantı kapatılır. Bu sayede aynı yuva iki kez kaydedilmez, yarım parçalar arasında atomik sayaç ya da kilit gerektirmez.

Kapatma için iki yol vardır: Açık `close().await`, sürücünün tamamlanmasını bekleyip kapatma hatasını döndürür; destrüktör ise `sock_drop` üzerinden ana iş parçacığında sıfır atama ile tutamaçı senkron olarak serbest bırakır, olay döngüsünü bloklamaz.

## Temel Özellikler

- Delik açma tarzı yeniden kullanım bağlaması: `TcpSock`, `set_reuse_addr` ve `set_reuse_port` ile yeniden kullanım seçeneklerini ayarlar; `bind` yerel adresi açıp bağlar; `connect`, zaten bağlı tutamaç üzerinde doğrudan bağlantı kurar, yerel port bağlantı öncesi ve sonrasında değişmez. Bağlanmamışsa, `connect` aday adresleri sırayla deneyerek yeni tutamaçlar açar; başarısız olan önce senkron olarak serbest bırakılır, ardından sıradaki denenir; `connect_with` ilk yüklemeyi el sıkışma ile birlikte dışarı gönderir ve tüm hata yollarında tamponları iade eder.
- Çift mod dinleme: `TcpListener::bind_reused` hem adres hem bağlantı noktası yeniden kullanımını etkinleştirir, birden fazla çekirdek aynı adrese bağlanabilir, çekirdek yeni bağlantıları kendi kuyruklarına dağıtır; `TcpListener::bind` yalnızca adres yeniden kullanımını etkinleştirir, yeniden başlatılan sunucuların orijinal bağlantı noktasını geri almasına olanak tanır. `accept_unbound` henüz kaydedilmemiş tutamacı döndürür, `accept` yerel çekirdekte devralır, `serve` yerinde sıralı işlem yapar, `serve_concurrent` her bağlantı için bir yerel çekirdek görevi türetir. `mesh` özelliği etkinleştirildiğinde, `serve_dispatch` bağlı olmayan tutamacı `SockCorePort`'e verir, yerleştirme politikası onu en düşük yükteki iş çekirdeğine yönlendirir.
- Kompakt akış ve yönetilen alım: `TcpStream` boşta iken çekirdek tamponu tutmaz; tutamaç, paylaşılan sürücü ve havuz sahibi ile isteğe bağlı alım penceresi 128 baytın altındaki bir duruma sığar. `recv_managed` sürücü havuzundan blok kiralar, `AsyncReadManaged::fill_buf` ve `consume` doğrudan o blok üzerinde okur, pencere tamamen tüketilince iade edilir.
- İhtiyaç duyulduğunda sıfır kopya yazma: `AsyncWriteRent::write` her zaman normal gönderim yolunu kullanır; `write_zc` sıfır kopyayı açıkça seçer, yükleme `SEND_ZC_THRESHOLD` (4096 bayt) eşiğine ulaştığında sürücünün sıfır kopya gönderimine devredilir; daha küçük yüklemeler hâlâ çekirdeğe kopyalanır, böylece küçük çerçeveler için kayıt ve tamamlama geri çağırma maliyetinden kaçınılır.
- Sıfır atomik çift yarım tam-çift yönlü: `split`, `ReadHalf` ve `WriteHalf`'ı referans sayacı artırmadan ödünç verir; `into_split` iki sahiplik yarım parçasını paylaşılan bir koruyucu ile birlikte devreder, okuma ve yazma eş zamanlı yürüyebilir, tutamaç son yarım parça imha edildiğinde kapatılır. `OwnedReadHalf::reunite`, aynı akışın iki yarım parçasını `TcpStream`'e geri birleştirir ve tüketilmemiş alım penceresini de taşır; akışlar arası eşleştirme her iki yarım parçayı içeren `ReuniteError` döndürür.

## Özellik Kapıları

| Özellik     | Durum   | İşlev                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Varsayılan derleme | Özellik yok | Yerel bağlama, bağlantı, dinleme, bölme ve alım-verim; [hio_mesh](https://docs.rs/hio_mesh) bağımlılığı yok                          |
| `mesh`   | Varsayılan dışı | `TcpListener::serve_dispatch` ve `TcpError::Mesh` ekler, [hio_mesh](https://docs.rs/hio_mesh) bağımlılığını getirir |

## Modül Yapısı

- `src/lib.rs`: Modül beyanları ve crate kök yeniden dışa aktarımları.
- `src/error.rs`: `TcpError` hata dalları `Net`, `Io`, `Closed`, `ManagedPending` ve `Mesh`, ayrıca `std::io::Error`'a dönüşüm.
- `src/sock.rs`: `TcpSock` oluşturucu ve bağlama, bağlantı akışı.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` ve üç kabul döngüsü.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, yönetilen alım penceresi ve uyarlama gönderim.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, dahili paylaşılan koruyucu ve `ReuniteError`.
- `examples/tcp_echo.rs`: Yeniden kullanım dinleme, delik-pencere usulü bağlama, bölünmüş yarım parça yankılama ve yönetilen okumanın tam gösterimi.

## Kullanım Örnekleri

Aşağıdaki tam çalıştırılabilir örnek `examples/tcp_echo.rs` dosyasına karşılık gelir:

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

## Tasarım Arka Planı

Tanımlayıcı yalnızca bir kez kaydedilebilir; bu kısıt arayüzün şeklini belirler. `TcpSock`'un `bind` yöntemi kendisini tüketir ve geri döndürür, bağlı bir değeri tekrar bağlamaya çalışmak `InvalidInput` döndürür; `listen` ve `connect` tutamacı değer olarak alır, çağıran taraf devretme sonrası kullanamaz. Delik-pencere için gereken üç adım, yeniden kullanım seçenekleri, yerel adresi bağlama, karşı tarafa bağlantı kurma olarak sabitlenir.

Dinleyiciler aynı adrese bağlandığında, çekirdek yeni bağlantıları farklı kuyruklara dağıtmaktan sorumludur; çekirdekler arası dağıtım tek veri taşıma gerektirmez. `accept_unbound` henüz kaydedilmemiş tutamacı döndürür, bu sayede yerleştirme politikası herhangi bir çekirdek devralmadan önce hedef adresi görebilir; `serve_dispatch` tutamacı doğrudan iş çekirdeğine verir, alım çekirdeğinde kayıt yapıp taşımaya giden orta adımı atlar.

Akış, çekirdek tamponlarını gerçekten ihtiyaç duyulana kadar erteler. Yönetilen alma, havuz bloklarıyla bir okumayı taşır; pencere tüketilince bloklar derhal iade edilir, boşta bağlantılar blok işgal etmez; normal okuma, çağıran tarafın tamponunu ödünç almaya devam eder. Sıfır kopya gönderim, bellek kaydını ve tamamlanmayı beklemeyi gerektirir; sabit maliyet küçük yüklemelerde mantıklı değildir, bu yüzden `write_zc` `SEND_ZC_THRESHOLD` esasına göre sıfır kopya ile kopya arasında geçiş yapar; `AsyncWriteRent::write` bu geçişe katılmaz, her zaman normal gönderim yolunu kullanır.

Bölme yalnızca tek çekirdek içinde gerçekleşir. Ödünç alınan yarı, referans sayacına sahip değildir; sahiplik yarısı, `Rc` üzerinden tek bir bekçiyi paylaşır, son yarı destrükte edildiğinde senkron olarak serbest bırakılır. Okuma ve yazma yönleri birbirinden bağımsızdır, ancak hazırlık katmanı her yön için yalnızca bir bekleyici tutar; iki görev aynı yönde eşzamanlı bekleyemez. Bekçi, `sock_drop` üzerinden çağıran iş parçacığında tutamaçı senkron olarak serbest bırakır; görev üretilmez, yürütücüye bağımlılık yoktur ve sızıntı olmaz.
