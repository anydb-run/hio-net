# hio_net

ฐานร่วมของส택เครือข่าย hio จัดส่วนที่ backend transport แต่ละชนิดใช้ร่วมกันให้อยู่ในระดับเดียวกัน: การ parse address literal แบบ in-place, pool buffer ที่สร้างแบบ lazy ต่อ core, builder ของ socket option และ handle ของ linear socket ที่ยังไม่มี core ใด adopt

อินเทอร์เฟซออกแบบรอบ event loop แบบ single-core `NetCore<D>` ถือ driver หนึ่งตัวและพูลบัฟเฟอร์หนึ่งตัว `Unbound<D>` หมายถึงซ็อกเก็ตที่ตั้งค่าแล้วแต่ยังไม่ได้ลงทะเบียน `ToSockAddr` parse เฉพาะที่อยู่ตัวเลข ไม่ทำ DNS lookup

## การประเมินประสิทธิภาพ

${ ./bench.md }

## จุดเด่นหลัก

- การ parse ที่อยู่แบบ zero-allocation: `to_sock_addr` และ `first_sock_addr` ของ `ToSockAddr` parse ข้อความเป็น `SocketAddr` แบบ in-place ไม่ทำ DNS resolution `SingleAddrIter` เก็บผลลัพธ์ใน `Option<SocketAddr>` บนสแต็ก `size_hint`, `count` และ `ExactSizeIterator::len` ล้วนคำนวณจาก field เดียวนี้ Implement แล้วสำหรับ `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` และ `&T`; ข้อความไม่ถูกต้องคืน `NetError::InvalidAddr`, แหล่งข้อมูลว่างคืน `NetError::EmptyAddr`
- พูลบัฟเฟอร์แบบ lazy: `NetBufPool<D>` ใช้ `OnceCell` สองตัวเก็บพูลที่ driver ดูแลและพูล arena โลคอลแยกกัน `NetBufPool::new` และ `NetCore::new` สร้างเฉพาะสล็อตว่าง ไม่ allocate บัฟเฟอร์; `driver_pool` เรียกครั้งแรกจึงขอจาก `NetDriver::buf_pool_new`, ถ้า fail ไม่ cache, เรียกครั้งถัดไปลองใหม่; `local_pool` เรียกครั้งแรกจึงสร้างพูลด้วย `BufPool::with_cfg` `alloc(size)` เลือก `SizeClass` เล็กสุดที่วาง `size` ได้, `alloc_class(class)` หยิบขนาดที่กำหนดตรงๆ
- Reclaim hook 1 Hz: เมื่อ local pool ถูกสร้าง หากอยู่ใน `hio_exec::CoreContext` แล้ว จะลงทะเบียนเป็น `ReclaimHook` ผ่าน `hio_exec::try_register_reclaim` จากนั้น reclaim tick รายวินาทีของ executor จะเรียก `on_reclaim` เพื่อปล่อย arena ที่ว่าง `is_reclaim_registered` รายงานผลของการลงทะเบียน; หากยังไม่อยู่ใน context pool จะยังไม่ได้ลงทะเบียน สามารถสร้าง pool ก่อน startup loop ได้ `trim_idle_rss(now_ns)` กระตุ้นกระบวนการ reclaim เดียวกันแบบ manual เมื่อ pool มีอยู่แล้ว; pool ที่ยังไม่สร้างจะไม่ถูกสร้างจากการเรียกนี้; เมื่อ `NetBufPool` ถูก drop จะยกเลิก hook
- Handle ของ linear socket: `Unbound<D>` wrap `NetDriver::UnboundSock` move ข้าม thread แบบ by value; `adopt` จะ consume handle แล้วเรียก `NetDriver::sock_adopt` ที่ target core จึงทำให้ descriptor เดียวกันไม่สามารถลงทะเบียนได้สองครั้ง `OwnedSock<D>` เป็น owner ของ handle ที่ลงทะเบียนแล้ว เก็บ handle ไว้ใน `ManuallyDrop` ปล่อยแบบ synchronous เมื่อ drop; `close` กับ `into_parts` ส่ง handle ไปยัง completion callback ของ driver หรือ wrapper อื่นแบบ by value `SockOpt` เป็น builder แบบ Copy ของ `SockCfg` มี `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` และ `with_v6_only`; เมธอด batch ตั้งค่าสองตัวใช้ implementation ของ `SockCfg` โดยตรง `NetCore<D>` ใช้ `Rc` สองตัว share driver กับ pool `clone` เพิ่ม ref count เท่านั้น
- Low coupling และไม่มี thread synchronization: crate นี้ dependency นอกเหนือจาก `thiserror` มีเพียง `hio_trait`, `hio_buf` และ `hio_exec` ไม่ dependency `hio_sync`, `hio_dns` หรือ protocol crate `NetBufPool` ใช้ `PhantomData<*mut ()>` เพื่อคง `!Send + !Sync` `NetCore<D>` ได้รับความ constraint เดียวกันผ่าน `Rc<NetBufPool<D>>` ภายใน; ข้าม thread แค่ move ownership ของ `Unbound<D>` state ใน pool จัดด้วย `Rc`, `Cell` และ `RefCell` ไม่มี atomic instruction หรือ lock

## โครงสร้างไฟล์

- `src/lib.rs`: การประกาศโมดูล, เอกสารระดับ crate, constraint lint ระดับ global และ re-export ที่ราก crate
- `src/error.rs`: แขน fail ของ `NetError`, alias `Result<T>` และการแปลงเป็น `std::io::Error`
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` และการ implement แหล่งที่อยู่ทั้งหมด
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` และ `DEFAULT_DRIVER_BUF_LEN`
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` และ `NetCore<D>`
- `src/split.rs`: `SockDropGuard<D>`, `ReuniteError<R, W>` แบบ generic, และ macro สองตัว `forward_half!` กับ `split_io!`; half ของ borrow/ownership สำหรับ TCP กับ UDS รวมถึง trait implementation ของ read/write ใช้ร่วมกันผ่าน macro เหล่านี้
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` และ `DEFAULT_BACKLOG` ใช้ร่วมกันระหว่าง TCP กับ UDS listener; loop แบบ serial จะจบเฉพาะเมื่อ accept ล้มเหลว การ fail ของ handler ส่งผลเฉพาะ connection นั้น `serve_with` ส่ง handler failure ทุกครั้งไปให้ callback
- `examples/net_base.rs`: demo สมบูรณ์ของการ parse ที่อยู่, พูลบัฟเฟอร์แบบ lazy และซ็อกเก็ตไม่ bind

## การใช้งานและอินเทอร์เฟซ

ตัวอย่างที่ runnable สมบูรณ์ด้านล่างตรงกับ `examples/net_base.rs`:

```rust
//! parse ราคาส็อกเก็ตแบบ in-place, borrow pool buffer ที่สร้างแบบ lazy, และ adopt linear unbound socket บน core เดียว

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// parse ทั้ง text และ value source โดยไม่แตะ heap
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Parse text literal แบบ in-place: ไม่ทำ DNS query และไม่สร้าง string กลางทาง IPv4 กับ IPv6
  // literal ใช้ entry point เดียวกัน
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // ค่า address กับ port ที่มีอยู่แล้วใน memory tuple source แค่ wrap เป็น `SocketAddr`
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// สร้าง pool สองตัวเมื่อใช้ครั้งแรก และ adopt unbound socket ตัวหนึ่ง
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` wrap pool ที่ยังไม่ได้ initialize: fallback pool สองตัวยังไม่มีอยู่ ดังนั้นการ construct core
  // จึงไม่ allocate buffer storage ใด ๆ
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // borrow ครั้งแรกแบบ local ค่อยสร้าง arena pool เนื่องจากขณะนี้อยู่ใน core context ที่เข้าแล้ว pool จะลงทะเบียน
  // reclaim hook 1 Hz ของมันด้วย
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` เลือก size class ที่เล็กที่สุดที่รองรับขนาดที่ต้องการ
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // receive pool ที่ driver จัดการ backend สร้างเมื่อ borrow ครั้งแรก แล้ว cache; ผลการ fail ไม่ถูก cache
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // option เป็น builder แบบ Copy wrap `SockCfg` ของ contract
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` เป็น linear handle: adopt จะ consume แล้วลงทะเบียนที่ core ปัจจุบัน ดังนั้น descriptor เดียวกันจึง
  // ไม่ถูก adopt สองครั้ง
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

## บริบทการออกแบบ

`ToSocketAddrs` ของ standard library ส่ง text ไปให้ domain name resolution ซึ่งอาจ allocate อาจ block และผูก numerical parse กับ name resolution ไว้ใน path เดียวกัน `hio_net` รับภาระเฉพาะ numerical address เท่านั้น: text ส่งไป `SocketAddr::parse` แบบ in-place ส่วน domain string ให้ `hio_dns` ชั้นบนจัดการ `ToSockAddr` ใช้ trait รวมแหล่งข้อมูลทั้ง text, `SocketAddr`, tuple ของ address กับ port และ array ไว้ด้วยกัน protocol code ไม่ต้องแยกว่า caller ส่งอะไรมา; `SingleAddrIter` ทำให้ result ตัวเดียวคืนแบบ iterator ได้ โดยไม่ต้อง boxing หรือ allocate `Vec`

การเลือกพูลบัฟเฟอร์ขึ้นอยู่กับว่า connection ใช้ managed receive จริงหรือไม่ โปรแกรมที่ส่ง-รับเฉพาะซ็อกเก็ตธรรมดาไม่ต้องใช้พูล driver, โปรแกรมที่ parse protocol น้อยๆ ก็ไม่ต้องใช้ arena ใหญ่ `OnceCell` สองตัวชะลอการสร้างไปจนถึง borrow ครั้งแรก, `NetBufPool::new` เองไม่สร้าง heap allocation, `NetCore::new` allocate `Rc` แค่ตัวเดียวสำหรับ shared handle; ผล fail ของ `driver_pool` ไม่เขียนลงสล็อต หลีกเลี่ยง transient error หนึ่งครั้งทำให้พูลใช้ไม่ได้ตลอด พูล driver allocate โดย backend ตามจำนวนบล็อกคงที่, พูลโลคอล map arena ตามขนาด, ทั้งสองมีหน้าที่ต่างกัน จึงไม่ trigger กัน

arena ขยายเมื่อ traffic พุ่ง, หลังพุ่งจบ บล็อกว่างยังครอบครอง mapped pages แต่ละคอร์มี reclaim tick ของ executor แล้ว, พูลแค่ลงทะเบียนเป็น `ReclaimHook` ไม่ต้องมี timer หรือ background เธรดเอง; granularity หนึ่งวินาทีเพียงพอสำหรับ reclaim หน่วยความจำว่าง โดยที่ reclaim เองไม่เป็นภาระ Reclaim พ่วงกับ executor ไม่พ่วงกับพูล: การตัดสินว่าว่างมีแหล่งนาฬิกาเดียว, พูลไม่ต้องถือ timer เอง และไม่ต้องสมมติว่าตัวเองอยู่ใน loop ที่รันอยู่

ซ็อกเก็ต descriptor ลงทะเบียนได้ครั้งเดียว, `Unbound` ใช้ `adopt` แบบ consume เขียน constraint นี้เข้า type system: มือจับส่งแบบ move, หลัง adopt ค่าเดิมไม่มีอีกแล้ว พูลสถานะเป็นของ single-core, `!Send + !Sync` ของ `NetBufPool` ทำให้การ share ข้ามเธรดเป็น compile error; ข้ามคอร์ move เฉพาะ `Unbound`, มือจับดิบที่ถือไว้เป็น `Send` ดังนั้นไม่ต้องการ atomic counter หรือ lock, ความถูกต้องถูก guarantee ด้วย ownership ไม่ใช่ synchronization primitive

## รายละเอียดการประเมินประสิทธิภาพ

${ ./bench/detail.md }
