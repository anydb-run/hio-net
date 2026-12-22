[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

hio-nun Unix domen soket təbəqəsi. O, [hio_trait](https://docs.rs/hio_trait)-in `UdsDriver` yol interfeysinin üzərindən qoşulmuş axın, dinləyici və oxuma-yazma yarısını təqdim edir; yerli IPC, SSH Agent kimi eyni maşın daxilindəki məlumat mübadiləsini tək nüvəli hadisə dövrünə cəmləyir.

İnterfeys yalnız `Path`-ı tanıyır; deskriptor tipi, ünvan strukturu və ya platforma sabitlərini kənardan göstərmir. Aşağı səviyyədəki qabiliyyətlərin hamısı sürücüyə həvalə olunur; crate-də heç bir sətir platforma şərti kompilyasiyası yoxdur, əlavə olaraq TCP, UDP, DNS, fayl və sinxron paketlərdən asılı deyil.

Dastlar mülkiyyət əsasında idarə olunur: `connect`, `accept` və `accept_unbound` qeydiyyatdan keçmiş və ya hələ qeydiyyatdan keçməmiş dastları ötürür, `close().await` sürücünün bağlanmanı tamamlamasını gözləyib xəta qaytarır, destruktor isə `sock_drop` vasitəsilə çağırışda olan thread-də sıfır əməliyyatla sinxron buraxılır. Bölgülən iki yarım eyni mühafizəni paylaşır, bağlantı yalnız son yarım destruktorda bağlanır, buna görə atom sayğac və ya kilid tələb olunmur.

## Əsas xüsusiyyətlər

- Yol bağlanması və köhnə yollar: `UnixListener::bind` və `bind_with_backlog` yalnız yolu `UdsDriver::uds_bind`-ə təhvil verir. Köhnə qeydin geri qaytarılıb-qaytarılmayacağını sürücü qərara alır; bu paket heç vaxt faylları kövrək silmədiyi üçün dinlənməkdə olan soketi və ya əlaqəsiz faylları üst-üstə yazmır.
- Qəbul dövrünün iki növü: `accept_unbound` hələ qeydə alınmamış sapı qaytarır; çağırçı onu cari nüvədə ələ ala bilər və ya əvvəlcə yerləşdirmə strategiyasına təhvil verə bilər. `accept` cari nüvədə ələ alır; `serve` yerində ardıcıl şəkildə bağlantıları eməl edir; `serve_concurrent` hər bağlantı üçün cari nüvədə bir iş yaradır — yavaş eməlcilər qəbul dövrünü tənəyə salmır.
- Buraxma və mülkiyyət parçalanması: `split` `ReadHalf` və `WriteHalf`-i buraxma üsulu ilə təhvil verir — əhatə sahəsi ayırmır, istinad sayını artırmır. `into_split` iki ayrı mülkiyyət yarımını təhvil verir; hər biri ortaq qoruyucu saxlayır, oxuma və yazma iki işdə eyni vaxtda apara bilər, sap isə sonuncu yarım drop olunduqda bağlanır. `OwnedReadHalf::reunite` eyni axının iki yarımını yenidən `UnixStream`-ə birləşdirir; axınlar arası cütləşmə iki yarımı daşımış `ReuniteError` qaytarır.
- İxtiyari sap ötürməsi: sürücü `UdsHandlePassDriver`-i həyata keçirdikdə, `send_with_handle` və `recv_with_handle` bir mesaj daxilində nativ deskriptoru atomik şəkildə göndərir-ala; bu, açıq fayl və ya soketi eyni maşında prosesə vermək üçün nəzərdə tutulub.

## Modul strukturu

- `src/lib.rs`: Modul bəyanı və crate kökündən yenidən-ixrac.
- `src/error.rs`: `UdsError`-ün uğursuz şaxələri — `Net`, `Io`, `Closed` — və `std::io::Error`-a çevrilmə.
- `src/stream.rs`: `UnixStream`, bağlantı və ələkeçid, bağlamaq, dast ötürülməsi və destruktorda sinxron dast buraxılması.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` və qəbul dövrünün iki növü.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, daxili ortaq qoruyucu və `ReuniteError`.
- `examples/uds_agent.rs`: Uzunluq əvvəlcəli çərçivə ilə təqlid SSH Agent sorğu-cavab demo nümunəsi.

## İstifadə nümunəsi

Aşağıdakı tam işlək nümunə `examples/uds_agent.rs`-a uyğundur; müəyyənlik xatirəlik arxa hissəsində işləyir və bütün platformalarda eyni davranış nümayiş etdirir:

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

## Layihələşdirmə arxa fonu

Yerli axının şəbəkə ünvanı yoxdur — yalnız bir yol var. Ünvanı birləşmiş şəkildə `Path`-a çevirdikdən sonra çağırçı deskriptor tipi, `sockaddr_un`-in kodlaşdırma üsulu və ya platforma sabitlərini bilmək məcburiyyətində deyil; bağlanma, dinləmə, qəbul və bağlantı hamısı `UdsDriver`-a düşür, crate-də buna görə platforma şərti kompilyasiyası yoxdur.

Köhnə yolun semantikasını sürücüyə həvalə etmək, yalnız sürücünün bu platformada bağlanma uğursuzluğunun səbəbini bilməsiylə bağlıdır. macOS və Linux bir kəşfiyyat bağlantısı ilə «heç kim dinləmir» və «fayl hələ istifadədə» fərqi ayırır; Windows-un `AF_UNIX` qaydaları isə fərqlidir. `hio_uds` öz-özünə `remove_file` etmiş olsaydı, dinlənməkdə olan yolu və ya əlaqəsiz faylı silə bilərdi.

Bağlamaq lineardır. Açıq `close().await` sürücünün tamamlanmasını gözləyib xəta qaytarır; destruktor `sock_drop` vasitəsilə çağırışda olan thread-də sıfır əməliyyatla sinxron dast buraxır, icracıdan asılı deyil, hər iki yol da deskriptoru itirmir. Bölmə yalnız tək nüvədə baş verir: istifadə yarımı sadəcə iki ortaq referensdir; mülkiyyət yarımı `Rc` vasitəsilə bir mühafizəni paylaşır, son yarım destruktorda sinxron buraxılır. Oxumaq və yazmaq istiqamətləri müstəqil hərəkət edir, amma hazırlıq qatı hər istiqamət üçün yalnız bir gözləyici saxlayır, iki tapşırıq eyni istiqamətdə eyni anda gözləyə bilməz.
