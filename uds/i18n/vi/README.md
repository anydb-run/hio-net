[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_uds

Tầng socket miền Unix của hio. Nó cung cấp luồng đã kết nối, listener và nửa đọc/ghi phía trên giao diện đường dẫn `UdsDriver` của [hio_trait](https://docs.rs/hio_trait), đưa các giao tiếp trong cùng một máy như IPC cục bộ, SSH Agent vào vòng lặp sự kiện lõi đơn.

Giao diện chỉ nhận `Path`, không lộ kiểu descriptor, cấu trúc địa chỉ hay hằng số nền tảng; toàn bộ khả năng tầng dưới đều ủy quyền cho driver, không có một dòng biên dịch theo điều kiện nền tảng nào trong crate, cũng không phụ thuộc TCP, UDP, DNS, tệp hay gói đồng bộ.

Handle được quản lý theo quyền sở hữu: `connect`, `accept` và `accept_unbound` giao ra handle đã hoặc chưa đăng ký, `close().await` chờ driver hoàn tất việc đóng và trả về lỗi, còn destructor thì qua `sock_drop` giải phóng đồng bộ không phân bổ trên chính luồng gọi. Hai nửa tách ra chia sẻ cùng một guard, kết nối chỉ bị đóng khi nửa cuối cùng bị hủy, do đó không cần bộ đếm nguyên tử hay khóa.

## Đặc điểm cốt lõi

- Gán đường dẫn và đường dẫn lỗi thời: `UnixListener::bind` và `bind_with_backlog` chỉ chuyển đường dẫn cho `UdsDriver::uds_bind`. Mục lỗi thời có thể thu hồi không do driver phán quyết, gói này không bao giờ xóa tệp một cách mù quáng, nên sẽ không ghi đè lên socket đang lắng nghe hay tệp không liên quan.
- Hai vòng lặp chấp nhận: `accept_unbound` trả về handle chưa đăng ký, bên gọi có thể tiếp quản ở lõi hiện tại hoặc chuyển trước cho chiến lược bố trí; `accept` tiếp quản ở lõi hiện tại; `serve` xử lý kết nối tuần tự tại chỗ; `serve_concurrent` sinh một tác vụ lõi hiện tại cho mỗi kết nối, bộ xử lý chậm sẽ không làm chậm vòng lặp chấp nhận.
- Vay mượn và tách quyền sở hữu: `split` cho mượn `ReadHalf` và `WriteHalf`, không cấp phát, không tăng bộ đếm tham chiếu; `into_split` trả về hai nửa sở hữu, mỗi nửa giữ một bộ bảo vệ chia sẻ, đọc và viết có thể diễn ra đồng thời trên hai tác vụ, handle bị đóng khi nửa cuối cùng bị hủy. `OwnedReadHalf::reunite` ghép lại hai nửa của cùng một luồng thành `UnixStream`, ghép nhầm luồng sẽ trả về `ReuniteError` chứa cả hai nửa.
- Truyền handle tùy chọn: khi driver triển khai `UdsHandlePassDriver`, `send_with_handle` và `recv_with_handle` gửi/nhận descriptor gốc một cách nguyên tử trong một tin nhắn, dùng để chuyển tệp hay socket đã mở sang tiến trình cùng máy.

## Cấu trúc module

- `src/lib.rs`: khai báo module và xuất lại từ gốc crate.
- `src/error.rs`: các nhánh thất bại `Net`, `Io`, `Closed` của `UdsError`, cùng chuyển đổi sang `std::io::Error`.
- `src/stream.rs`: `UnixStream`, kết nối và tiếp quản, đóng, truyền handle, và giải phóng handle đồng bộ khi destructor.
- `src/listener.rs`: `UnixListener`, `DEFAULT_BACKLOG` và hai vòng lặp chấp nhận.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, bộ bảo vệ chia sẻ nội bộ và `ReuniteError`.
- `examples/uds_agent.rs`: demo yêu cầu/đáp ứng mô phỏng SSH Agent với khung có độ dài tiền tố.

## Ví dụ sử dụng

Ví dụ hoàn chỉnh có thể chạy dưới đây tương ứng với `examples/uds_agent.rs`, chạy trên backend bộ nhớ tất định, hoạt động nhất quán trên mọi nền tảng:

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

## Bối cảnh thiết kế

Luồng cục bộ không có địa chỉ mạng, chỉ có một đường dẫn. Sau khi thống nhất địa chỉ thành `Path`, bên gọi không cần biết kiểu descriptor, cách mã hóa `sockaddr_un` hay hằng số nền tảng; gán, lắng nghe, chấp nhận và kết nối đều đặt lên `UdsDriver`, nên trong crate không có biên dịch theo điều kiện nền tảng.

Nghĩa của đường dẫn lỗi thời được giao cho driver, vì chỉ driver mới biết nguyên nhân thất bại khi gán trên nền tảng hiện tại. macOS và Linux có thể dùng một kết nối thăm dò để phân biệt "không ai nghe" và "tệp vẫn đang dùng", quy tắc `AF_UNIX` của Windows lại khác; nếu `hio_uds` tự gọi `remove_file`, có thể xóa đường dẫn đang lắng nghe hay tệp không liên quan.

Việc đóng là tuyến tính. `close().await` tường minh chờ driver hoàn tất và trả về lỗi; destructor qua `sock_drop` giải phóng handle đồng bộ không phân bổ trên luồng gọi, không phụ thuộc bộ thực thi, cả hai đường dẫn đều không rò descriptor. Việc tách chỉ xảy ra trong một lõi đơn: nửa borrowed chỉ là hai tham chiếu chia sẻ; nửa owned dùng `Rc` chia sẻ một guard, nửa cuối cùng bị hủy thì giải phóng đồng bộ. Hướng đọc và ghi độc lập với nhau, nhưng tầng readiness mỗi hướng chỉ giữ một người chờ, hai task không thể đồng thời chờ cùng một hướng.
