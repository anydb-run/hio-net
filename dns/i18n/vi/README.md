# hio_dns

Lớp phân giải DNS của hio. Nó thực hiện truy vấn tên miền trong môi trường runtime bất đồng bộ đơn lõi, không còn đẩy các lời gọi đồng bộ chặn như `getaddrinfo` vào pool luồng. Socket lấy từ [hio_net](https://docs.rs/hio_net), giao ước driver gửi/nhận lấy từ [hio_trait](https://docs.rs/hio_trait).

Gói truy vấn được ghi vào bộ đệm ngăn xếp cố định, gói phản hồi được phân tích ngay trên gói tin gốc; kết quả phân tích được lưu đệm trong core theo TTL, các truy vấn đồng thời cùng tên chỉ gửi một gói mạng. Tên miền dual-stack được phân giải song song `A` và `AAAA` theo RFC 8305, rồi dùng danh sách địa chỉ xen kẽ để chạy đua thiết lập kết nối.

Mặc định chỉ dùng UDP. Khi bật tính năng `tcp`, thêm `resolve_auto`, `connect_happy` và `connect_happy_with`; phản hồi bị cắt sẽ tự động chuyển sang truy vấn TCP.

## Đánh giá hiệu năng

${ ./bench.md }

## Đặc điểm cốt lõi

- Mã hóa/giải mã không ghép heap: `encode_query` ghi câu hỏi vào mảng stack 1232 byte, kèm bản ghi EDNS0 OPT tuyên bố tải UDP 1232 byte; `decode_reply` đọc phản hồi tại chỗ và bỏ qua OPT. Con trỏ nén chỉ cho phép nhảy ngược nghiêm ngặt, số lần nhảy, ranh giới đích và độ dài tên đều có giới hạn, con trỏ vòng lặp ác ý sẽ trả về `PointerLoop` hoặc `MalformedPkt`.
- Bộ đệm TTL gọn nhẹ: LRU dùng danh sách liên kết đôi và có giới hạn cố định, các slot được tái sử dụng từ danh sách rảnh, bộ đệm không tăng thêm sau khi đạt giới hạn. Mỗi mục ghi lại thời điểm hết hạn tuyệt đối, hook thu dọn 1 Hz sẽ xóa các mục đã hết hạn.
- Hợp nhất truy vấn đang thực hiện: các truy vấn đồng thời có cùng `(tên miền, loại)` chia sẻ một `Notify`, chỉ người gọi đầu tiên truy cập mạng, những người gọi còn lại đọc cùng kết quả sau khi được đánh thức. Khi bên dẫn đầu bị hủy, kết quả hết thởi gian chờ cũng được công bố, nên những ngườI gọi đến sau sẽ không bị treo vĩnh viễn.
- Đua song stack: truy vấn đồng thời `AAAA` và `A`. Khi `A` thành công trước, `AAAA` được 50 mili giây đuổi theo; khi `AAAA` thành công trước, `A` tiếp tục truy vấn, vì sau khi mọi thử IPv6 thất bại chỉ còn danh sách IPv4 để dự phòng. Khi một họ thất bại hoặc trống, họ kia tiếp tục chờ đến khi hết thời gian truy vấn của mình, không bỏ cuộc sớm do một họ thất bại. Khi thiết lập kết nối, sắp xếp xen kẽ IPv6, IPv4, khởi động thử cách 250 mili giây; khi thử duy nhất đang chạy thất bại thì lập tức khởi động địa chỉ tiếp theo, kết nối thành công đầu tiên sẽ hủy tất cả tác vụ thua và thu hồi socket của chúng.
- Hai đường đi UDP và TCP: phản hồi thông thường đi qua UDP, socket máy phân giải tên và bộ đệm nhận được tái sử dụng theo từng máy; khi bật tính năng `tcp` và driver triển khai `TcpDriver`, phản hồi mang cờ cắt sẽ tự động chuyển thành truy vấn TCP có tiền tố độ dài hai byte.
- Cấu hình hệ thống: `load_system_cfg` đọc `/etc/resolv.conf` và `/etc/hosts` trên Unix; trên Windows đọc `%SystemRoot%\System32\drivers\etc\hosts`, và luôn bổ sung địa chỉ vòng lặp của `localhost`. Khi tệp thiếu, rơi về `127.0.0.1:53` và bảng máy chủ trống, hành vi nhất quán trong môi trường sandbox và Miri.

## Bố cục tệp

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` và các biện pháp bảo vệ đối với con trỏ nén.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` và `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, bảng slot LRU và cơ chế hợp nhất truy vấn đang thực hiện.
- `src/resolver/`: `Resolver`, chịu trách nhiệm bảng máy chủ, bộ đệm, truy vấn UDP và dự phòng TCP; `mod.rs` trạng thái chia sẻ và điểm vào duy nhất cho truy vấn, `future.rs` loại trả về đã sẵn sàng hoặc chưa quyết, `udp.rs` và `tcp.rs` tương ứng là hai đường truyền.
- `src/eyeball.rs`: xen kẽ địa chỉ, chạy đua phân giải dual-stack và chạy đua thiết lập kết nối.
- `examples/dns_resolve.rs`: minh họa đầy đủ việc phân giải, xen kẽ địa chỉ và chạy đua.

## Sử dụng và giao diện

Ví dụ hoàn chỉnh và có thể chạy được dưới đây tương ứng với `examples/dns_resolve.rs`:

```rust
//! Phân giải một tên miền song stack và đua các địa chỉ nhận được.
//!
//! Chương trình chạy trên phía sau bộ nhớ xác định: một tác vụ đóng vai máy phân giải tên, bộ phân giải qua mạng
//! mô phỏng gửi/nhận datagram thực, bộ thực thi tiến bộ đồng hồ mô phỏng. Do đó thứ tự địa chỉ in ra trên bất kỳ
//! nền tảng nào cũng nhất quán.
//!
//! Khi bật `--features tcp`, ví dụ còn thông qua [`hio_dns::connect_happy`] phân giải
//! và kết nối: trước tiên dùng TCP thử lại phản hồi UDP bị cắt, sau đó áp dụng đua kết nối tương tự.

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

/// Cổng của kết nối trong ví dụ.
const PORT: u16 = 8080;
/// TTL của mỗi phản hồi do máy chủ trong ví dụ trả về.
const TTL: u32 = 60;

/// Mở và tiếp quản một socket dòng chưa gắn.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Gắn một socket datagram trên cổng tạm vòng lặp.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Xây dựng từ cờ phản hồi, tùy chọn đặt cờ cắt.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Lặp lại câu hỏi của `query`, kèm một đáp án địa chỉ vòng lặp.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT ở cuối truy vấn không được lặp lại trong phản hồi.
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

/// Trả lời `127.0.0.1` cho `A`, trả lời `::1` cho `AAAA`, cho đến khi vòng lặp bị hủy.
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

## API phân giải

`Resolver::resolve` lấy giá trị theo thứ tự bảng máy chủ, bộ đệm TTL, hợp nhất đang chạy, truy vấn UDP, trả về danh sách địa chỉ theo kiểu yêu cầu `AddrList` (`SmallVec<[IpAddr; 4]>`, một đến bốn địa chỉ thông thường không chiếm heap). Tên miền sẽ được thống nhất chuyển chữ thường và bỏ dấu chấm cuối; hằng IP trả về chính nó.

`Resolver::resolve_one` là bộ dò địa chỉ đơn đồng bộ trên cùng bảng máy chủ: khi tên đã chuẩn hóa và mục bảng chỉ ánh xạ một địa chỉ của họ yêu cầu thì trả về `IpAddr` trực tiếp, không xây dựng future, phù hợp với người gọi đã biết chỉ cần một địa chỉ; các trường hợp khác trả về `None`, để `resolve` tiếp tục tra bộ đệm và mạng.

Nó trả về `ResolveFuture`: khi bảng máy chủ địa chỉ đơn hit, bỏ qua chuẩn hóa tên, chỉ lưu một địa chỉ và lắp ráp trả về khi poll lần đầu, tra bảng và lắp ráp này đều inline vào người gọi; hit bộ đệm hoặc bảng máy chủ khác cũng trả kết quả trực tiếp khi poll lần đầu; chỉ khi thực sự khởi động truy vấn mới chịu chi phí đóng gói và truyền tải, và trạng thái mạng đóng gói dạng trait object, loại future không còn mang tham số kiểu cụ thể của nó.

`Resolver::resolve_auto` khả dụng khi bật tính năng `tcp`. Nó trước đi qua đường UDP như nhau, nhận cờ cắt thì tự chuyển sang truy vấn TCP, và ghi kết quả đầy đủ vào cùng bộ đệm; phản hồi mà kernel cắt datagram quá dài xuống buffer của nó, do đó không mang cờ cắt nhưng không giải được, cũng chuyển sang TCP.

`connect_happy` cũng phân giải địa chỉ dual-stack thông qua `Resolver::resolve_auto`, vì vậy phản hồi UDP bị cắt cụt sẽ được truy vấn bổ sung qua TCP trước, sau đó mới bước vào chạy đua thiết lập kết nối.

`connect_happy_with` là dạng tổng quát của cùng quy trình: ngoài bộ phân giải, tên miền và cổng, nó còn nhận `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, để bên gọi quyết định cách thiết lập kết nối; người thắng cuộc được trả về cùng địa chỉ của nó. `connect_happy` chỉ là `dial` tích hợp sẵn dùng `NetCore` để mở và tiếp quản luồng TCP.

Đồng hồ của `Resolver<D, C = SystemClock>` có thể thay thế. `Resolver::new` sử dụng đồng hồ hệ thống và bộ đệm mặc định; `Resolver::with_cache` nhận `Rc<DnsCache<C>>` với đồng hồ tùy chỉnh, thuận tiện cho việc kiểm thử hoặc chia sẻ kết quả có sẵn; `core`, `cfg` và `cache` lần lượt tham chiếu lõi mạng, cấu hình và bộ đệm.

## API mã hóa/giải mã

`QType` biểu diễn `A`, `AAAA` hoặc `TXT`. `encode_query` ghi một truy vấn đệ quy kèm EDNS0 OPT vào mảng 1232 byte của người gọi và trả về độ dài; `decode_reply` kiểm tra số giao dịch, bit phản hồi và con trỏ nén, trích cờ cắt, TTL tối thiểu và bản ghi địa chỉ. `decode_txt_li` phân tích bản ghi TXT của cùng gói tin.

## API cấu hình

`DnsCfg` lưu danh sách máy chủ tên, bảng host, thời gian chờ đơn lẻ và số vòng thử lại. Thời gian chờ mặc định 2 giây, thử lại hai vòng. `with_host_map` chấp nhận mọi giá trị có thể chuyển thành `AddrList`, `HashMap<String, Vec<IpAddr>>` và kết quả của `parse_host_file` đều truyền trực tiếp được.

`parse_resolv_conf` và `parse_host_file` là các hàm phân tích văn bản thuần túy, không truy cập hệ thống tệp. `load_system_cfg` đọc các tệp của nền tảng và điền vào cấu hình; khi tệp không tồn tại, máy chủ loopback và bảng host rỗng vẫn được giữ lại.

## API bộ đệm

`DnsCache<C = SystemClock>` lưu danh sách địa chỉ với `QueryKey` làm khóa. `new` sử dụng đồng hồ hệ thống, `with_clock` nhận đồng hồ tùy chỉnh; cả hai khi đã vào ngữ cảnh lõi đều gọi `enable_reclaim` để đăng ký hook thu hồi 1 Hz. Hook được giữ bằng tham chiếu yếu qua `hio_exec::WeakReclaim`, không kéo dài thời gian sống của bộ đệm, hủy đăng ký khi `Drop`. `insert` ghi theo TTL tính bằng giây, `get` đọc và cập nhật thứ tự LRU, `evict_expired` dọn ngay các mục hết hạn; `now_ns`, `len` và `is_empty` dùng để quan sát.

## API chạy đua

`interleave_addr_li` tạo danh sách địa chỉ đích theo thứ tự xen kẽ IPv6, IPv4.

`race_resolve` phân giải song song hai họ địa chỉ. Khi `A` về trước, `AAAA` được cho thêm 50 mili-giây đuổi kịp; khi `AAAA` về trước, `A` vẫn chạy tiếp, giữ lại danh sách dự phòng IPv4. Khi bật đặc tính `tcp`, đồng thời cung cấp `race_resolve_auto`, tự động chuyển sang truy vấn TCP khi UDP bị cắt.

`race_connect` khởi động lần lượt các lần thử kết nối theo khoảng thởi gian đã cho, và hủy các tác vụ còn lại sau khi kết quả thành công đầu tiên được trả về.

`connect_happy_with` khả dụng khi bật tính năng `tcp`, gộp phân giải, xen kẽ địa chỉ và đua kết nối vào một lần gọi, do bên gọi cung cấp `dial`, trả về kết nối thắng và địa chỉ đầu kia. `connect_happy` là phiên bản TCP tích hợp sẵn của nó, trực tiếp trả về `D::Sock`.

## Chi tiết đánh giá hiệu năng

${ ./bench/detail.md }
