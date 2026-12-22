# hio_net

Nền tảng chung của mạng hio. Nó đặt các phần dùng chung giữa các backend truyền tải vào cùng một lớp: giải tích literal địa chỉ tại chỗ, pool vùng đệm tạo theo từng nhân một cách lười, bộ xây dựng tùy chọn socket, cùng các handle socket tuyến tính chưa được nhân nào tiếp quản.

Giao diện được thiết kế quanh vòng lặp sự kiện lõi đơn. `NetCore<D>` giữ một driver và một pool bộ đệm, `Unbound<D>` đại diện cho socket đã cấu hình nhưng chưa đăng ký, `ToSockAddr` chỉ giải tích địa chỉ số, không tra cứu tên miền.

## Đánh giá hiệu năng

${ ./bench.md }

## Đặc điểm cốt lõi

- Giải tích địa chỉ không phân bổ: `to_sock_addr` và `first_sock_addr` của `ToSockAddr` giải tích văn bản tại chỗ thành `SocketAddr`, không thực hiện phân giải tên miền. `SingleAddrIter` lưu kết quả trong `Option<SocketAddr>` trên stack, `size_hint`, `count` và `ExactSizeIterator::len` đều suy ra từ duy nhất một trường này. Đã triển khai `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` và `&T`; văn bản không hợp lệ trả về `NetError::InvalidAddr`, nguồn rỗng trả về `NetError::EmptyAddr`.
- Pool bộ đệm lười: `NetBufPool<D>` dùng hai `OnceCell` lần lượt lưu pool do driver quản lý và pool arena cục bộ. `NetBufPool::new` và `NetCore::new` chỉ tạo các ô trống, không phân bổ bộ đệm; `driver_pool` chỉ yêu cầu `NetDriver::buf_pool_new` khi được gọi lần đầu, thất bại không cache, lần gọi tiếp theo thử lại; `local_pool` chỉ dùng `BufPool::with_cfg` để tạo pool khi được gọi lần đầu. `alloc(size)` chọn `SizeClass` nhỏ nhất chứa vừa `size`, `alloc_class(class)` lấy trực tiếp lớp kích cỡ đã chỉ định.
- Hook thu hồi 1 Hz: khi pool cục bộ được tạo mà đã nằm trong `hio_exec::CoreContext`, nó sẽ được đăng ký qua `hio_exec::try_register_reclaim` thành `ReclaimHook`, tick thu hồi mỗi giây của executor sau đó gọi `on_reclaim` để giải phóng arena nhàn rỗi. `is_reclaim_registered` báo cáo kết quả đăng ký; khi chưa vào ngữ cảnh, pool giữ trạng thái chưa đăng ký, có thể tạo pool trước vòng lặp khởi động. `trim_idle_rss(now_ns)` thủ công kích hoạt cùng quy trình thu hồi khi pool đã tồn tại, pool chưa được tạo sẽ không vì thế mà được tạo; khi `NetBufPool` bị hủy, hook được gỡ đăng ký.
- Handle socket tuyến tính: `Unbound<D>` bọc `NetDriver::UnboundSock`, di chuyển theo giá trị qua các luồng; `adopt` tiêu thụ handle và gọi `NetDriver::sock_adopt` trên nhân đích, do đó cùng một descriptor không thể được đăng ký hai lần. `OwnedSock<D>` là chủ sở hữu của handle đã đăng ký, giữ handle trong `ManuallyDrop`, đồng bộ giải phóng khi hủy, `close` và `into_parts` thì chuyển handle theo giá trị cho callback hoàn tất của driver hoặc một lớp bọc khác. `SockOpt` là builder sao chép được của `SockCfg`, cung cấp `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` và `with_v6_only`; trong đó hai phương thức đặt hàng loạt trực tiếp tái sử dụng thực hiện của `SockCfg`. `NetCore<D>` dùng hai `Rc` để chia sẻ driver và pool, `clone` chỉ tăng bộ đếm tham chiếu.
- Độ liên kết thấp và không đồng bộ hóa luồng: crate ngoài `thiserror` chỉ phụ thuộc `hio_trait`, `hio_buf` và `hio_exec`, không phụ thuộc `hio_sync`, `hio_dns` hay crate giao thức. `NetBufPool` dùng `PhantomData<*mut ()>` để giữ `!Send + !Sync`, `NetCore<D>` kế thừa ràng buộc cùng đó qua `Rc<NetBufPool<D>>` bên trong; qua luồng chỉ di chuyển quyền sở hữu `Unbound<D>`. Trạng thái nội bộ pool được tổ chức bằng `Rc`, `Cell` và `RefCell`, không có lệnh nguyên tử hay khóa.

## Bố cục tệp

- `src/lib.rs`: khai báo module, tài liệu cấp crate, ràng buộc lint toàn cục và tái xuất tại gốc crate.
- `src/error.rs`: các nhánh lỗi của `NetError`, alias `Result<T>` và chuyển đổi sang `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` và toàn bộ triển khai nguồn địa chỉ.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` và `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` và `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, `ReuniteError<R, W>` chung, cùng hai macro `forward_half!`, `split_io!`; nửa mượn/quyền sở hữu và thực hiện trait đọc/ghi của TCP và UDS được tái sử dụng từ chúng.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` và `DEFAULT_BACKLOG`, dùng chung cho trình lắng nghe TCP và UDS. Vòng lặp tuần tự chỉ kết thúc khi chấp nhận thất bại, sự cố của handler chỉ ảnh hưởng đến kết nối riêng của nó; `serve_with` chuyển mỗi lần handler thất bại cho callback.
- `examples/net_base.rs`: demo hoàn chỉnh về giải tích địa chỉ, pool bộ đệm lười và socket chưa ràng buộc.

## Sử dụng và giao diện

Ví dụ hoàn chỉnh có thể chạy dưới đây tương ứng với `examples/net_base.rs`:

```rust
//! Giải tích địa chỉ socket tại chỗ, mượn vùng đệm pool tạo lười, và tiếp quản socket tuyến tính chưa ràng buộc trên một nhân duy nhất.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Giải tích nguồn dạng văn bản và giá trị, không chạm vào đống.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Literal văn bản được giải tích tại chỗ: không tra cứu DNS, cũng không tạo chuỗi trung gian. IPv4 và IPv6
  // literal dùng chung cùng một cổng vào.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Giá trị địa chỉ cộng với cổng đã tồn tại trong bộ nhớ, nguồn dạng bộ chỉ bọc nó thành `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Tạo hai pool khi lần đầu sử dụng, và tiếp quản một socket chưa ràng buộc.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` bọc một pool chưa khởi tạo: cả hai pool dự phòng đều chưa tồn tại, do đó cấu trúc kernel
  // không phân bổ bất kỳ lưu trữ vùng đệm nào.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Lần mượn cục bộ đầu tiên mới tạo pool arena. Vì khi đó đang trong ngữ cảnh kernel đã vào, pool sẽ đăng ký
  // hook thu hồi 1 Hz của nó.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` chọn lớp kích thước nhỏ nhất có thể chứa kích thước yêu cầu.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Pool tiếp nhận do driver quản lý được backend tạo khi lần đầu mượn, sau đó được lưu đệm; kết quả tạo thất bại sẽ không được lưu đệm.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Tùy chọn là builder sao chép được, bọc `SockCfg` của giao diện.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` là handle tuyến tính: tiếp quản sẽ tiêu thụ nó và đăng ký lên nhân hiện tại, do đó cùng một descriptor không thể
  // được tiếp quản hai lần.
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

## Bối cảnh thiết kế

`ToSocketAddrs` của thư viện chuẩn chuyển văn bản cho phân giải tên miền, có thể phân bổ, có thể chặn, và gán phân giải số với phân giải tên vào cùng một đường. `hio_net` chỉ chịu trách nhiệm địa chỉ số: văn bản được giao tại chỗ cho `SocketAddr::parse`, chuỗi tên miền để lại cho `hio_dns` ở tầng trên. `ToSockAddr` dùng trait để thống nhất các nguồn gồm văn bản, `SocketAddr`, bộ địa chỉ và cổng, cũng như mảng; mã giao thức không cần phân biệt nguồn gọi truyền dạng nào; `SingleAddrIter` cho phép kết quả đơn lẻ cũng được trả về dưới dạng bộ lặp, mà không cần đóng gói hay phân bổ `Vec`.

Việc chọn pool bộ đệm phụ thuộc vào việc kết nối có thực sự sử dụng nhận được quản lý hay không. Chương trình chỉ gửi nhận qua socket thường không cần driver pool, chương trình chỉ thực hiện phân tích giao thức hạn chế cũng không cần arena lớn. Hai `OnceCell` trì hoãn thời điểm tạo đến lần borrow đầu tiên, `NetBufPool::new` bản thân không tạo phân bổ heap, `NetCore::new` chỉ phân bổ một `Rc` cho handle chia sẻ; kết quả thất bại của `driver_pool` không được ghi vào ô, tránh để một lỗi nhất thời khiến pool vĩnh viễn không dùng được. Driver pool do backend phân bổ theo số khối cố định, pool cục bộ ánh xạ arena theo lớp kích cỡ, hai loại này khác nhau về công dụng, do đó không kích hoạt lẫn nhau.

arena mở rộng khi lưu lượng bùng phát, sau khi bùng phát kết thúc các khối nhàn rỗi vẫn chiếm các trang ánh xạ. Mỗi lõi đã có tick thu hồi của executor, pool chỉ cần đăng ký dạng `ReclaimHook`, không cần tự mang timer hay thread nền; độ phân giải một giây đủ để thu hồi bộ nhớ nhàn rỗi mà không khiến chính việc thu hồi thành gánh nặng. Thu hồi gắn vào executor chứ không phải pool: xác định nhàn rỗi có nguồn đồng hồ thống nhất, bản thân pool không cần giữ timer, cũng không cần giả định mình đang ở trong một vòng lặp đang chạy.

Descriptor socket chỉ có thể đăng ký một lần, `Unbound` dùng `adopt` dạng tiêu thụ để đưa ràng buộc này vào hệ thống kiểu: handle được truyền theo giá trị, sau khi tiếp quản giá trị gốc không còn tồn tại. Trạng thái pool thuộc về lõi đơn, `!Send + !Sync` của `NetBufPool` biến việc chia sẻ qua thread thành lỗi biên dịch; giữa các lõi chỉ di chuyển `Unbound`, handle gốc mà nó giữ là `Send`. Như vậy không cần bộ đếm nguyên tử hay lock, tính đúng đắn được đảm bảo bởi quyền sở hữu chứ không phải primitive đồng bộ.

## Chi tiết đánh giá hiệu năng

${ ./bench/detail.md }
