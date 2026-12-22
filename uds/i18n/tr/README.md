[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio'nun Unix domain soket katmanı. [hio_trait](https://docs.rs/hio_trait) üzerindeki `UdsDriver` yol arayüzü üzerinde bağlı akışları, dinleyicileri ve okuma/yazma yarım kısımlarını sağlar; yerel IPC, SSH Agent gibi aynı makinedeki iletişimi tek çekirdekli olay döngüsüne taşır.

Arayüz yalnızca `Path` tanır; tanımlayıcı türlerini, adres yapılarını veya platform sabitlerini ifşa etmez. Alt seviye yeteneklerin tamamı sürücüye devredilir; crate içinde satır satır platform koşullu derleme yoktur ve TCP, UDP, DNS, dosya veya senkron paketlere bağımlılık yoktur.

Tutmacalar sahiplik üzerinden yönetilir: `connect`, `accept` ve `accept_unbound`, kayıtlı ya da henüz kayıtlı olmayan tutmacaları dışarı verir; `close().await`, sürücünün kapatmayı tamamlamasını bekleyip hatayı döndürür; yıkıcı ise `sock_drop` üzerinden çağıran iş parçacığında sıfır ayrım senkron serbest bırakma yapar. Bölünen iki yarı, aynı bekçiyi paylaşır ve bağlantı yalnızca son yarı yıkıldığında kapatılır; dolayısıyla atomik sayaç ya da kilit gerekmez.

## Temel Özellikler

- Yol bağlama ve bayat yollar: `UnixListener::bind` ve `bind_with_backlog` yalnızca yolu `UdsDriver::uds_bind`'e teslim eder. Bayat girdinin geri kazanılıp kazanılamayacağına sürücü karar verir; bu paket dosyayı körü körüne silmez, dolayısıyla dinleyen soketleri veya ilgisiz dosyaları üzerine yazmaz.
- İki tür kabul döngüsü: `accept_unbound` henüz kayıt edilmemiş bir sapak döndürür; çağıran taraf bunu bu çekirdekte devralabilir ya da önce yerleştirme politikasına verebilir. `accept` bu çekirdekte devralır; `serve` bağlantıları yerinde seri işler; `serve_concurrent` her bağlantı için bu çekirdekte bir görev türetir, yavaş işlemciler kabul döngüsünü tıkamaz.
- Borç alma ve sahiplik ayrımı: `split` `ReadHalf` ve `WriteHalf`'ı borç olarak verir; bellek ayırma yapmaz, referans sayısını artırmaz. `into_split` her biri paylaşımlı bekçiyi sahiplenen iki sahiplik yarım kısımlarını teslim eder; okuma ve yazma aynı anda iki görevde yürütülebilir, sapak son yarım kısım drop edildiğinde kapatılır. `OwnedReadHalf::reunite` aynı akışın iki yarım kısmını `UnixStream`'e geri birleştirir; akışlar arası eşleştirme başarısız olduğunda iki yarım kısım içeren `ReuniteError` döndürür.
- İsteğe bağlı sapak aktarımı: Sürücü `UdsHandlePassDriver` uyguladığında, `send_with_handle` ve `recv_with_handle` yerel tanımlayıcıları tek mesajda atomik olarak gönderir/alır; açılmış bir dosya veya soketi aynı makinedeki bir prosese aktarmak için kullanılır.

## Modül Yapısı

- `src/lib.rs`: Modül bildirimleri ve crate kök yeniden dışa aktarımları.
- `src/error.rs`: `UdsError` başarısız dalları `Net`, `Io`, `Closed` ve `std::io::Error`'a dönüşümleri.
- `src/stream.rs`: `UnixStream`, bağlantı ve devralma, kapatma, tutmaca aktarımı ve yıkım sırasında tutmacaların senkron serbest bırakılması.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` ve iki tür kabul döngüsü.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, dahili paylaşımlı bekçi ve `ReuniteError`.
- `examples/uds_agent.rs`: Uzunluk önekli çerçeveli simüle SSH Agent istek/cevap gösterimi.

## Kullanım Örneği

Aşağıdaki tam çalıştırılabilir örnek `examples/uds_agent.rs` ile eşleşir; deterministik bellek arka ucunda çalışır ve tüm platformlarda aynı davranışı gösterir:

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

## Tasarım Arka Planı

Yerel akışlarda ağ adresi yoktur, yalnızca bir yol vardır. Adres `Path` olarak birleştirildikten sonra, çağıran taraf tanımlayıcı türlerini, `sockaddr_un` kodlamasını veya platform sabitlerini bilmek zorunda değildir; bağlama, dinleme, kabul ve bağlantı tümü `UdsDriver`'a düşer, bu yüzden crate içinde platform koşullu derleme yoktur.

Bayat yolun söz dizimi sürücüye bırakılır; çünkü yalnızca sürücü platformun bağlama başarısızlık nedenini bilir. macOS ve Linux, "dinleyen yok" ile "dosya hâlâ kullanımda"yı ayırt etmek için bir keşif bağlantısı deneyebilir; Windows'un `AF_UNIX` kuralları farklıdır. `hio_uds` kendi başına `remove_file` çağırırsa, dinlenen yolu veya ilgisiz bir dosyayı silebilir.

Kapatma doğrusaldır. Açık `close().await`, sürücünün tamamlamasını bekleyip hatayı döndürür; yıkıcı, `sock_drop` üzerinden çağıran iş parçacığında sıfır ayrım senkron serbest bırakır, uygulayıcıya bağlı değildir ve iki yol da tanımlayıcı sızıntısı yapmaz. Bölünme yalnızca tek çekirdek içinde gerçekleşir: ödünç alınan yarılar yalnızca iki paylaşılan referanstır; sahiplik yarısı `Rc` ile bir bekçi paylaşır ve son yarı yıkıldığında senkron serbest bırakma yapılır. Okuma ve yazma yönleri birbirinden bağımsızdır, ancak hazırlık katmanı her yönde yalnızca bir bekleyici tutar; iki görev aynı yönde eş zamanlı bekleyemez.
