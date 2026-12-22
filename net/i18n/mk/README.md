# hio_net

Заедничка основа на hio мрежниот стек. Таа ги поставува деловите заеднички за сите транспортни backend на истото ниво: парсирање на адресни литерали на место, леново креирани пулови за буфри по јадро, builder за опции на socket, и линеарни socket handles сè уште не преземани од ниту едно јадро.

Интерфејсот е дизајниран околу единечен јадарен циклус на настани. `NetCore<D>` држи еден погон и еден пул на буфер, `Unbound<D>` претставува конфигуриран но не регистриран сокет, а `ToSockAddr` ги парсира само нумерички адреси, без домен-претрага.

## Евалуација на перформанси

${ ./bench.md }

## Клучни карактеристики

- Нула-алокација парсење на адреси: `to_sock_addr` и `first_sock_addr` на `ToSockAddr` го парсираат текстот in-place во `SocketAddr`, без домен-решавање. `SingleAddrIter` го чува резултатот во `Option<SocketAddr>` на stack, а `size_hint`, `count` и `ExactSizeIterator::len` се изведуваат од овој еден пол. Реализирани за `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` и `&T`; невалиден текст враќа `NetError::InvalidAddr`, празен извор враќа `NetError::EmptyAddr`.
- Лебен пул на буфер: `NetBufPool<D>` користи два `OnceCell` за погонски пул и локален arena пул. `NetBufPool::new` и `NetCore::new` само создаваат празни слотови, без алокација на буфери; `driver_pool` при прв повик бара од `NetDriver::buf_pool_new`, неуспехот не се кешира, следниот повик повторно пробува; `local_pool` при прв повик креира пул со `BufPool::with_cfg`. `alloc(size)` го бира минималниот `SizeClass` што ќе го смести `size`, `alloc_class(class)` директно зема наведен клас на големина.
- 1 Hz reclaim хук: Ако локалниот пул при креирање веќе е во `hio_exec::CoreContext`, се регистрира преку `hio_exec::try_register_reclaim` како `ReclaimHook`; секој-секунди reclaim tick на executor-от потоа ја вика `on_reclaim` за да ослободи слободни arena. `is_reclaim_registered` известува за резултатот од регистрацијата; кога нема влез во контекст, пулот останува нерегистриран и може пул да се креира пред стартен циклус. `trim_idle_rss(now_ns)` рачно го тригерира истот reclaim процес кога пулот веќе постои; некреирани пул нема да се креираат поради тоа. При деконструкција на `NetBufPool`, хукот се дехрегистра.
- Линеарни socket handles: `Unbound<D>` го обвитлува `NetDriver::UnboundSock` и се поместува по вредност меѓу нишки; `adopt` го троши handle-от и на целевото јадро ја вика `NetDriver::sock_adopt`, па истиот дескриптор не може да се регистрира два пати. `OwnedSock<D>` е сопственик на регистриран handle; handle-от се чува во `ManuallyDrop`, при деконструкција се ослободува синхрон; `close` и `into_parts` по вредност му го предаваат handle-от на completion callback на driver-от или на друг wrapper. `SockOpt` е копиевен builder за `SockCfg`, нуди `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` и `with_v6_only`; од тие, два bulk-set методи директно ја користат реализацијата на `SockCfg`. `NetCore<D>` користи два `Rc` за споделување на driver и пул; `clone` само го зголемува reference count.
- Ниска спрелеаност и без нишка-синхронизација: crate-от освен `thiserror` зависи само од `hio_trait`, `hio_buf` и `hio_exec`; не зависи од `hio_sync`, `hio_dns` ниту од protocol crate-ови. `NetBufPool` користи `PhantomData<*mut ()>` за да остане `!Send + !Sync`; `NetCore<D>` преку внатрешниот `Rc<NetBufPool<D>>` го наследува истиот constraint; меѓу нишки се поместува само сопственоста на `Unbound<D>`. Состојбата во пулот е организирана преку `Rc`, `Cell` и `RefCell`; нема атомски инструкции ниту локови.

## Распоред на фајлови

- `src/lib.rs`: декларации на модули, crate-документација, глобални lint ограничувања и crate-корен преизворни.
- `src/error.rs`: гранки на `NetError`, `Result<T>` алис и конверзија кон `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` и сите имплементации на адресни извори.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` и `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` и `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, генерички `ReuniteError<R, W>`, и двете макро `forward_half!` и `split_io!`; borrow/ownership половинки и read/write trait имплементации за TCP и UDS се ре-користат од нив.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` и `DEFAULT_BACKLOG`, заеднички за TCP и UDS listener-и. Серијалниот циклус завршува само при неуспешен accept; неуспех на handler-от ги засегнува само неговата врска; `serve_with` секој handler неуспех го предава на callback.
- `examples/net_base.rs`: целосна демонстрација на парсење на адреси, лебен пул на буфер и незавршени сокети.

## Користење и интерфејс

Поднесениот целосно изврлив пример одговара на `examples/net_base.rs`:

```rust
//! Парсирање на socket адреси на место, позајмување на леново креирани пул-буфри, и преземање линеарен не-обврзан socket на едно јадро.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Парсирање на текст и вредносни извори, без контакт со heap.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Текстуални литерали се парсираат на место: без DNS queries, без интермедијални strings. IPv4 и IPv6
  // литералите делат иста влезна точка.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Адресна вредност плус порт веќе постои во меморија; tuple изворот само го обвитлува во `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// При прво користење креира два пулови и презема еден не-обврзан socket.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` го обвитлува не-иницијализиран пул: ниту еден од двете fallback пулови сè уште не постои, па конструирањето на core
  // не алоцира никакво буфер-складиште.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Прво локално позајмување креира arena пул. Бидејќи во тој момент сме во веќе влезен core контекст, пулот ќе регистрира
  // неговиот 1 Hz reclaim хук.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` го бира најмалото size-class што може да го смести бараниот размер.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Driver-управуваниот receive пул го креира backend-от при прво позајмување, а потоа се кешува; неуспешно креирање не се кешува.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Опциите се копиеви builder, обвиткувајќи го контрактниот `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` е линеарен handle: преземањето го троши и го регистрира на тековното јадро, па истиот дескриптор не може
  // да се преземе два пати.
  let sock = unbound.adopt(core.driver())?;
  println!("adopted socket: {sock:?}");
  Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
  parse_demo()?;
  core_demo()?;
  Ok(())
}
```

## Дизајнерска позадина

Стандардната библиотека `ToSocketAddrs` го предава текстот на domain-name резолвирање, може да алоцира, може да блокира, и го врзува нумеричкото парсирање со name резолвирање на ист пат. `hio_net` зема анка само за нумерички адреси: текстот се предава на место на `SocketAddr::parse`, а domain-name string-овите се оставаат на горниот `hio_dns`. `ToSockAddr` преку trait унифицира текст, `SocketAddr`, адреси со порт tuples, и array извори; protocol кодот не треба да разликува кој извор дал caller-от; `SingleAddrIter` овозможува еден резултат да се врати во iterator форма, без boxing или алоцирање на `Vec`.

Изборот на пул на буфер зависи од тоа дали поврзката навистина користи управувани приеми. Програма што само испраќа/прима на обични сокети не треба погонски пул, програма што врши малку протокол-парсење не треба големи arena. Два `OnceCell` го одлагаат креирањето до прв позајмички, `NetBufPool::new` сам не произведува heap-алокација, `NetCore::new` само алокира еден `Rc` за споделен рака; неуспехот на `driver_pool` не се пишува во слотот, за привремена грешка да не го направи пулот трајно недостапен. Погонскиот пул се алокира со фиксен број на блокови, локалниот пул ги мапира големински класови кон arena, двата имаат различна намена, затоа едниот не го активира другиот.

Arena се проширува при пикови на сообракај, по пикот слободните блокови сè уште заземаат мапирани страни. Секоја јадро веќе има tick за поврат на извршувачот, пулот само треба да се регистрира како `ReclaimHook`, без сопствена временска мерка или позадинска нитка; секундна грануларност е доволна за поврат на слободна меморија, без самиот поврат да стане товар. Повратот е закачен на извршувачот наместо на пулот: детекцијата на слободност има единствено извор на временска мерка, пулот сам не држи временска мерка и не претпоставува дека е во тековен циклус.

Сокет-дескриптор може да се регистрира само еднаш, `Unbound` со консумптивен `adopt` ја вградува оваа ограничување во системот на типови: раката се предава по вредност, по преземањето оригиналната вредност не постои. Состојбата на пулот припаѓа на едно јадро, `!Send + !Sync` на `NetBufPool` го прави споделувањето меѓу нитки компиљациона грешка; меѓу јадра се движи само `Unbound`, чиј оригинален дескриптор е `Send`. Така нема потреба од атомски броеачи или заклучоци, точност се гарантира со сопственост наместо синхронизација.

## Детална евалуација на перформанси

${ ./bench/detail.md }
