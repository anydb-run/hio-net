# hio_dns

ชั้นการวิเคราะห์ชื่อ DNS ของ hio ดำเนินการส่งคำขอชื่อโดเมนภายในรันไทม์อสังครอนคอร์เดียว โดยไม่ส่งการเรียกแบบซิงโครนัสบล็อกเช่น `getaddrinfo` เข้าไปยังโพลเธรดอีกต่อไป ซ็อกเก็ตมาจาก [hio_net](https://docs.rs/hio_net) และสัญญาการขับเคลื่อนรับ-ส่งมาจาก [hio_trait](https://docs.rs/hio_trait)

แพ็กเก็ตการสอบถามเขียนลงบัฟเฟอร์สแต็กแบบคงที่ คำตอบถูกวิเคราะห์บนแพ็กเก็ตเดิม ผลวิเคราะห์ถูกแคชภายในคอร์ตาม TTL การสอบถามแบบคอนเคอร์เรนต์ชื่อเดียวกันจะส่งแพ็กเก็ตเครือข่ายเพียงครั้งเดียว โดเมนแบบสองสแต็กถูกวิเคราะห์ `A` และ `AAAA` พร้อมกันตาม RFC 8305 จากนั้นใช้รายการที่อยู่แบบสลับเพื่อแข่งขันสร้างการเชื่อมต่อ

โดยค่าเริ่มต้นใช้เฉพาะ UDP เมื่อเปิดคุณลักษณะ `tcp` จะเพิ่ม `resolve_auto`, `connect_happy` และ `connect_happy_with` คำตอบที่ถูกตัดทอนจะเปลี่ยนเป็นการสอบถามผ่าน TCP อัตโนมัติ

## การวัดผลประสิทธิภาพ

${ ./bench.md }

## จุดเด่นหลัก

- การเข้ารหัส/ถอดรหัสแบบไม่ใช้ฮีป: `encode_query` เขียนคำถามลงอาร์เรย์สแต็กขนาด 1232 ไบต์ พร้อมแนบบันทึก EDNS0 OPT ที่ประกาศโหลด UDP 1232 ไไบต์; `decode_reply` อ่านคำตอบในตำแหน่งนั้นและข้าม OPT ตัวชี้ตำแหน่งบีบอัดอนุญาตให้กระโดดไปข้างหน้าเท่านั้น ทั้งจำนวนการกระโดด ขอบเขตเป้าหมาย และความยาวชื่อมีเพดาน ตัวชี้ตำแหน่งเป็นวงจรเชิงมัลลิชัสจะได้รับ `PointerLoop` หรือ `MalformedPkt`
- แคช TTL แบบกะทัดรัด: LRU ดับเบิลลิงก์ที่มีเพดานคงที่ สล็อตถูกรีไซเคิลจากลิสต์ว่าง เมื่อแคชถึงเพดานจะไม่ขยายตัวอีก แต่ละเอนทรีบันทึกเวลาหมดอายุแบบสัมบูรณ์ ฮุ้ครีไซเคิล 1 Hz จะล้างเอนทรีที่หมดอายุแล้ว
- การรวมคำสอบถามที่ค้างอยู่: คำสอบถามแบบคอนเคอร์เรนต์ที่มี `(ชื่อโดเมน, ประเภท)` เดียวกันใช้ `Notify` ตัวเดียวกัน ตัวเรียกใช้คนแรกเท่านั้นที่เข้าถึงเครือข่าย ตัวเรียกใช้อื่นจะอ่านผลลัพธ์เดียวกันหลังจากถูกปลุกให้ตื่น หากผู้นำถูกยกเลิก จะเผยแพร่ผลลัพธ์แบบหมดเวลาด้วย คนมาทีหลังจะไม่ค้างอยู่ตลอดไป
- การแข่งขันแบบสองสแต็ก: ส่งคำขอ `AAAA` และ `A` พร้อมกัน เมื่อ `A` สำเร็จก่อน `AAAA` จะได้รับเวลาไล่ทัน 50 มิลลิวินาที; เมื่อ `AAAA` สำเร็จก่อน `A` ยังคงดำเนินการต่อ เพราะหลังการลอง IPv6 ทั้งหมดล้มเหลวจะมีเฉพาะรายชื่อ IPv4 ให้เป็นทางเลือกสำรองได้ เมื่อครอบครัวใดล้มเหลวหรือว่าง ครอบครัวอีกฝั่งจะรอจนคำขอของตนเองหมดเวลา โดยจะไม่ล้มเลิกก่อนเพราะครอบครัวเดียวล้มเหลว ในการสร้างการเชื่อมต่อ จัดลำดับสลับ IPv6, IPv4 และเริ่มการลองทุก 250 มิลลิวินาที; หากการลองที่อยู่ในการดำเนินการล้มเหลว จะเริ่มที่อยู่ถัดไปทันที การเชื่อมต่อที่สำเร็จครั้งแรกจะยกเลิกงานที่ล้มเหลวทั้งหมดและคืนซ็อกเก็ต
- เส้นทางสองแบบ UDP และ TCP: คำตอบปกติใช้ UDP ซ็อกเก็ตของเซิร์ฟเวอร์ชื่อและบัฟเฟอร์รับจะถูกใช้ซ้ำตามเซิร์ฟเวอร์; เมื่อเปิดคุณลักษณะ `tcp` และไดรเวอร์รองรับ `TcpDriver` คำตอบที่มีธงตัดจะเปลี่ยนเป็นคำขอ TCP แบบมีพรีฟิกซ์ความยาวสองไบต์โดยอัตโนมัติ
- การตั้งค่าระบบ: `load_system_cfg` อ่าน `/etc/resolv.conf` และ `/etc/hosts` บน Unix; บน Windows อ่าน `%SystemRoot%\System32\drivers\etc\hosts` และเติมที่อยู่ลูปแบ็กของ `localhost` เสมอ เมื่อไฟล์ไม่พบ จะถอยหลังเป็น `127.0.0.1:53` และตารางโฮสต์ว่าง ความประพฤติในสภาพแวดล้อมแซนด์บ็อกซ์และ Miri ยังคงสอดคล้องกัน

## การจัดวางไฟล์

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` และมาตรการป้องกัน compression pointer
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` และ `load_system_cfg`
- `src/cache.rs`: `DnsCache`, `QueryKey`, ตารางสล็อต LRU และการรวมคำสอบถามที่ค้างอยู่
- `src/resolver/`: `Resolver` รับผิดชอบตารางโฮสต์ แคช คำขอ UDP และการถอยหลัง TCP; `mod.rs` เป็นสถานะร่วมกันและจุดเข้าสู่คำขอเดียว `future.rs` เป็นประเภทค่าคืนที่พร้อมหรือยังไม่เสร็จ `udp.rs` และ `tcp.rs` เป็นเส้นทางส่งสองแบบตามลำดับ
- `src/eyeball.rs`: การสลับที่อยู่ การแข่งขันวิเคราะห์แบบสองสแต็ก และการแข่งขันสร้างการเชื่อมต่อ
- `examples/dns_resolve.rs`: แสดงตัวอย่างครบวงจรเกี่ยวกับการวิเคราะห์ การสลับที่อยู่ และการแข่งขัน

## การใช้งานและอินเทอร์เฟส

ตัวอย่างรันได้ครบถ้วนด้านล่างสอดคล้องกับ `examples/dns_resolve.rs`:

```rust
//! วิเคราะห์ชื่อโดเมนแบบสองสแต็กและเริ่มการแข่งขันกับที่อยู่ที่ได้
//!
//! โปรแกรมทำงานบนแบ็กเอนด์หน่วยความจำที่กำหนดผลได้: งานหนึ่งสวมบทบาทเป็นเซิร์ฟเวอร์ชื่อ
//! เครือข่ายรับ-ส่งข้อมูลแพ็กเก็ตจริง ตัวขับเคลื่อนขยับนาฬิกาจำลอง ดังนั้นลำดับที่อยู่
//! ที่พิมพ์ออกจะสอดคล้องกันบนทุกแพลตฟอร์ม
//!
//! เมื่อเปิด `--features tcp` ตัวอย่างยังจะวิเคราะห์ผ่าน [`hio_dns::connect_happy`]
//! และสร้างการเชื่อมต่อ: เริ่มด้วย TCP ลองใหม่สำหรับคำตอบ UDP ที่ถูกตัด แล้วใช้การแข่งแบบเดียวกัน

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
  rc::Rc,
  time::Duration,
};

use hio_buf::{LocalBuf, LocalBufMut};
#[cfg(feature = "tcp")]
use hio_dns::connect_happy;
use hio_dns::{
  DnsCfg, EDNS_OPT_LEN, MAX_PKT_LEN, QType, Resolver, interleave_addr_li, race_connect,
};
use hio_exec::Executor;
use hio_mock::{MockDriver, MockSock};
use hio_net::{NetCore, SockOpt};
use hio_trait::{Domain, DriverCfg, IoResult, SockType, TcpDriver, UdpDriver};

/// พอร์ตของการเชื่อมต่อตัวอย่าง
const PORT: u16 = 8080;
/// TTL ของคำตอบแต่ละรายการที่เซิร์ฟเวอร์ตัวอย่างส่งกลับ
const TTL: u32 = 60;

/// เปิดและเข้าจัดการซ็อกเก็ตสตรีมที่ยังไม่ได้ bind
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// bind ซ็อกเก็ตดาเกรอมที่พอร์ตลูปแบ็กชั่วคราว
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// สร้างคำตอบ flag word, สามารถเซ็ตธงตัดได้
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// ตอบกลับคำถามของ `query` พร้อมคำตอบที่อยู่ลูปแบ็กหนึ่งรายการ
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT ที่ท้ายคำขอจะไม่ถูกตอบกลับในคำตอบ
  let question = &query[..query.len() - EDNS_OPT_LEN];
  let mut out = question.to_vec();
  out[2..4].copy_from_slice(&reply_flag(false, 0).to_be_bytes());
  out[6..8].copy_from_slice(&1u16.to_be_bytes());
  out[8..12].fill(0);
  let qtype_off = question.len() - 4;
  let qtype = u16::from_be_bytes([question[qtype_off], question[qtype_off + 1]]);
  out.extend_from_slice(&[0xC0, 0x0C]);
  out.extend_from_slice(&qtype.to_be_bytes());
  out.extend_from_slice(&1u16.to_be_bytes());
  out.extend_from_slice(&TTL.to_be_bytes());
  match ip {
    IpAddr::V4(v4) => {
      out.extend_from_slice(&4u16.to_be_bytes());
      out.extend_from_slice(&v4.octets());
    }
    IpAddr::V6(v6) => {
      out.extend_from_slice(&16u16.to_be_bytes());
      out.extend_from_slice(&v6.octets());
    }
  }
  out
}

/// ตอบ `127.0.0.1` สำหรับ `A` และตอบ `::1` สำหรับ `AAAA` จนกว่าลูปจะถูกทิ้ง
async fn serve(driver: Rc<MockDriver>, sock: MockSock) {
  loop {
    let (res, buf) = driver
      .udp_recv_from(&sock, LocalBufMut::with_cap(MAX_PKT_LEN))
      .await;
    let Ok((n, src)) = res else {
      continue;
    };
    let query = &buf.as_slice()[..n];
    let qtype_off = query.len() - 4 - EDNS_OPT_LEN;
    let qtype = u16::from_be_bytes([query[qtype_off], query[qtype_off + 1]]);
    let ip = if qtype == QType::Aaaa.code() {
      IpAddr::V6(Ipv6Addr::LOCALHOST)
    } else {
      IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let pkt = reply_pkt(query, ip);
    let _ = driver
      .udp_send_to(&sock, LocalBuf::copy_from_slice(&pkt), src)
      .await;
  }
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let (server, nameserver) = bind_udp(&core)?;
  let _server_task = exec.spawn(serve(Rc::clone(&driver), server));

  let cfg = DnsCfg::new()
    .with_nameserver_li(vec![nameserver])
    .with_timeout(Duration::from_secs(5))
    .with_attempt_cnt(1);
  let resolver = Resolver::new(core.clone(), cfg);

  let listener = open_stream(&core)?;
  core
    .driver()
    .tcp_bind(&listener, SocketAddr::from((Ipv4Addr::LOCALHOST, PORT)))?;
  core.driver().tcp_listen(&listener, 16)?;

  exec.block_on(async {
    let v4_li = resolver.resolve("example.com", QType::A).await?;
    let v6_li = resolver.resolve("example.com", QType::Aaaa).await?;
    println!("A    {v4_li:?}");
    println!("AAAA {v6_li:?}");

    let addr_li = interleave_addr_li(&v6_li, &v4_li, PORT);
    println!("race {addr_li:?}");
    let dial_core = core.clone();
    let sock = race_connect(addr_li, Duration::from_millis(250), move |addr| {
      let core = dial_core.clone();
      async move {
        let unbound =
          core.open_unbound(Domain::from_addr(addr), SockType::Stream, &SockOpt::new())?;
        let sock = unbound.adopt(core.driver())?;
        core.driver().tcp_connect(&sock, addr).await?;
        Ok(sock)
      }
    })
    .await?;
    println!("connected {:?}", core.driver().tcp_peer_addr(&sock)?);
    drop(sock);

    #[cfg(feature = "tcp")]
    {
      let (sock, peer) = connect_happy(&resolver, "example.com", PORT).await?;
      println!("happy {peer:?}");
      drop(sock);
    }
    Ok::<(), Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## อินเทอร์เฟซการวิเคราะห์

`Resolver::resolve` ดึงค่าตามลำดับ: ตารางโฮสต์, แคช TTL, รวมคำขอที่กำลังดำเนินอยู่, คำขอ UDP คืนค่าเป็นรายชื่อที่อยู่ตามประเภทที่ขอ `AddrList` (`SmallVec<[IpAddr; 4]>` ที่อยู่หนึ่งถึงสี่รายการตามปกติไม่ใช้ฮีป) ชื่อโดเมนจะถูกแปลงเป็นอักษรเล็กทั้งหมดและตัดจุดท้าย; ค่า IP ไลเทอรัลคืนค่าตัวเองโดยตรง

`Resolver::resolve_one` เป็นโพรบที่อยู่เดียวแบบซิงโครนัสบนตารางโฮสต์เดียวกัน: เมื่อชื่อถูกทำให้เป็นมาตรฐานแล้วและรายการแมพเพียงที่อยู่เดียวของครอบครัวที่ขอ จะคืนค่า `IpAddr` โดยตรง โดยไม่สร้าง future เหมาะสำหรับผู้เรียกที่รู้ดีว่าต้องการแค่ที่อยู่เดียว; กรณีอื่นคืน `None` ให้ `resolve` ดำเนินการต่อโดยเช็คแคชและเครือข่าย

มันคืน `ResolveFuture`: เมื่อตารางโฮสต์พบรายการที่อยู่เดียวจะข้ามการมาตรฐานชื่อ เก็บเฉพาะที่อยู่เดียวแล้วประกอบผลลัพธ์คืนเมื่อโพลครั้งแรก การค้นตารางและการประกอบนี้ถูกอินไลน์เข้าสู่ฝ่ายเรียกใช้; การแคชหรือการพบในตารางโฮสต์อื่น ๆ ก็คืนผลลัพธ์โดยตรงในโพลครั้งแรกเช่นกัน; เฉพาะเมื่อส่งคำค้นจริงจึงเกิดค่าใช้จ่าย boxing และการส่งข้อมูล และ network state machine ถูก boxing เป็น trait object ทำให้ future type ไม่จำเป็นต้องถือพารามิเตอร์แบบของ state machine ที่คอนกรีตอีกต่อไป

`Resolver::resolve_auto` ใช้ได้เมื่อเปิดคุณลักษณะ `tcp` เริ่มจากเส้นทาง UDP เดิม เมื่อได้รับธงตัดจะสลับเป็นคำขอ TCP อัตโนมัติ และเขียนผลลัพธ์เต็มลงแคชเดียวกัน; คำตอบที่เคอร์เนลตัดดาเกรอมขนาดเกินลงบัฟเฟอร์ตัวเอง จึงไม่มีธงตัดแต่ไม่สามารถวิเคราะห์ได้ จะสลับเป็น TCP เช่นกัน

`connect_happy` วิเคราะห์ที่อยู่แบบสองสแต็กผ่าน `Resolver::resolve_auto` เช่นกัน ดังนั้นคำตอบ UDP ที่ถูกตัดตอนจะเติมด้วย TCP ก่อนเข้าสู่การแข่งขันสร้างการเชื่อมต่อ

`connect_happy_with` เป็นรูปแบบทั่วไปของกระบวนการเดียวกัน: นอกเหนือจาก resolver, ชื่อโดเมน และ port แล้ว ยังรับ `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` ให้ฝ่ายเรียกใช้กำหนดวิธีการเชื่อมต่อ ผู้ชนะจะคืนกลับมาพร้อมที่อยู่ `connect_happy` เป็นเพียง `dial` แบบฝังตัวที่ใช้ `NetCore` เปิดและรับช่วง TCP stream

นาฬิกาของ `Resolver<D, C = SystemClock>` สามารถเปลี่ยนแทนที่ได้ `Resolver::new` ใช้นาฬิการะบบและ cache ค่าเริ่มต้น `Resolver::with_cache` รับ `Rc<DnsCache<C>>` ที่ใช้นาฬิกาแบบกำหนดเอง เหมาะสำหรับการทดสอบหรือแชร์ผลลัพธ์ที่มีอยู่ `core`, `cfg` และ `cache` ยืม network core, configuration และ cache ตามลำดับ

## อินเทอร์เฟซการเข้ารหัส-ถอดรหัส

`QType` หมายถึง `A`, `AAAA` หรือ `TXT` `encode_query` เขียนคำขอแบบ recursive พร้อม EDNS0 OPT ลงอาร์เรย์ 1232 ไบต์ของผู้เรียกและคืนความยาว; `decode_reply` ตรวจ transaction ID, response bit และตัวชี้ตำแหน่งบีบอัด ดึงธงตัด, TTL น้อยที่สุด และบันทึกที่อยู่ `decode_txt_li` วิเคราะห์บันทึก TXT จากแพ็กเก็ตเดียวกัน

## อินเทอร์เฟซการตั้งค่า

`DnsCfg` เก็บรายการ name server ตารางโฮสต์ timeout ต่อครั้ง และจำนวนรอบ retry ค่า timeout เริ่มต้น 2 วินาที retry 2 รอบ `with_host_map` รับค่าใด ๆ ที่แปลงเป็น `AddrList` ได้ ทั้ง `HashMap<String, Vec<IpAddr>>` และผลของ `parse_host_file` ส่งเข้าไปได้โดยตรง

`parse_resolv_conf` และ `parse_host_file` เป็นฟังก์ชันวิเคราะห์ข้อความล้วน ไม่เข้าถึงระบบไฟล์ `load_system_cfg` อ่านไฟล์ของแพลตฟอร์มและกรอกค่า; เมื่อไฟล์ไม่มี จะเก็บเซิร์ฟเวอร์ลูปแบ็กและตารางโฮสต์ว่าง

## อินเทอร์เฟซแคช

`DnsCache<C = SystemClock>` ใช้ `QueryKey` เป็นคีย์สำหรับเก็บรายการที่อยู่ `new` ใช้นาฬิการะบบ `with_clock` รับนาฬิกาแบบกำหนดเอง ทั้งสองจะเรียก `enable_reclaim` เพื่อลงทะเบียน hook ถอนสภาพขนาด 1 Hz เมื่ออยู่ใน core context แล้ว hook ถือ weak reference ผ่าน `hio_exec::WeakReclaim` ไม่ทำให้ cache อยู่ได้นานขึ้น ถอนทะเบียนเมื่อ `Drop` `insert` เขียนตาม TTL ระดับวินาที `get` อ่านและรีเฟรชลำดับ LRU `evict_expired` ทำความสะอาดรายการหมดอายุทันที `now_ns`, `len` และ `is_empty` ใช้สำหรับสังเกตค่า

## อินเทอร์เฟซการแข่งขัน

`interleave_addr_li` สร้างรายการที่อยู่เป้าหมายแบบสลับ IPv6, IPv4

`race_resolve` วิเคราะห์ชื่อโดเมนสอง family พร้อมกัน เมื่อ `A` มาถึงก่อน `AAAA` จะได้รับเวลาไล่ตาม 50 มิลลิวินาที; เมื่อ `AAAA` มาถึงก่อน `A` จะยังทำงานต่อโดยเก็บรายการ fallback IPv4 ไว้ เมื่อเปิดใช้ feature `tcp` จะมี `race_resolve_auto` เพิ่มเติม ซึ่งทำ fallback เป็นคำค้น TCP อัตโนมัติเมื่อ UDP ถูกตัดทอน

`race_connect` เริ่มการทดลองเชื่อมต่อทีละตัวตามระยะที่กำหนด เมื่อผลลัพธ์สำเร็จตัวแรกกลับมา จะยกเลิกงานที่เหลือ

`connect_happy_with` ใช้ได้เมื่อเปิดคุณลักษณะ `tcp` รวมการ resolve การเรียงสลับที่อยู่ และการแข่งขันเชื่อมต่อเป็นการเรียกใช้ครั้งเดียว โดยฝ่ายเรียกใช้จัดเตรียม `dial` แล้วคืนการเชื่อมต่อของผู้ชนะพร้อมที่อยู่ปลายทาง `connect_happy` เป็นรุ่น TCP แบบฝังตัว โดยคืน `D::Sock` โดยตรง

## รายละเอียดการวัดผลประสิทธิภาพ

${ ./bench/detail.md }
