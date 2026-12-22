[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

Tầng TCP của hio. Nó cung cấp trên nền tảng socket của [hio_net](https://docs.rs/hio_net) các trình dựng socket tuyến tính, trình nghe, luồng đã kết nối và nửa phần tách rời, thu gọn việc bind, connect, nhận và gửi vào một vòng lặp sự kiện đơn nhân.

Giao diện được thiết kế theo mô hình sở hữu: phương pháp cấu hình tiêu thụ và trả về trình dựng, `bind`, `listen`, `connect` truyền handle theo giá trị, hai nửa phần tách ra chia sẻ cùng một bộ mô tả và đóng kết nối khi nửa phần cuối cùng bị hủy. Do đó, cùng một socket không được đăng ký hai lần, giữa các nửa phần cũng không cần bộ đếm nguyên tử hay khóa.

Đóng có hai con đường: `close().await` tường minh chờ trình điều khiển hoàn tất và trả về lỗi đóng, còn hủy thì qua `sock_drop` giải phóng đồng bộ handle trên luồng chính với không phân bổ, không chặn vòng lặp sự kiện.

## Tính năng cốt lõi

- Liên kết dùng lại kiểu đánh lỗ: `TcpSock` dùng `set_reuse_addr`, `set_reuse_port` để đặt tùy chọn dùng lại, `bind` mở và gắn địa chỉ cục bộ, `connect` kết nối trực tiếp trên handle đã gắn, cổng cục bộ không đổi trước và sau khi kết nối. Khi chưa gắn, `connect` mở tuần tự handle mới theo từng địa chỉ ứng viên, lần thất bại trước tiên giải phóng đồng bộ rồi thử địa chỉ tiếp theo; `connect_with` cho tải đầu tiên được mang theo qua bắt tay, và hoàn trả vùng đệm trên mọi đường dẫn thất bại.
- Nghe hai chế độ: `TcpListener::bind_reused` đồng thời bật tái sử dụng địa chỉ và cổng, nhiều nhân có thể bind cùng một địa chỉ, do kernel phân phát kết nối mới vào hàng đợi riêng; `TcpListener::bind` chỉ bật tái sử dụng địa chỉ, để máy chủ khởi động lại có thể lấy lại cổng gốc. `accept_unbound` trả về handle chưa đăng ký, `accept` do nhân hiện tại tiếp quản, `serve` xử lý tuần tự tại chỗ, `serve_concurrent` khởi tạo một tác vụ nhân hiện tại cho mỗi kết nối. Khi bật đặc tính `mesh`, `serve_dispatch` giao handle chưa bind cho `SockCorePort`, để chính sách đặt hàng chuyển đến nhân làm việc có tải nhẹ nhất.
- Luồng gọn và nhận quản lý: `TcpStream` khi nhàn rỗi không giữ bộ đệm kernel, handle, trình điều khiển dùng chung cùng chủ sở hữu pool và một cửa sổ nhận tùy chọn được nhét vào trạng thái dưới 128 byte. `recv_managed` mượn block từ pool trình điều khiển, `AsyncReadManaged::fill_buf` và `consume` đọc trực tiếp trên block đó, cửa sổ đọc hết thì trả lại.
- Ghi không sao chép theo nhu cầu: `AsyncWriteRent::write` luôn đi đường dẫn gửi thường; `write_zc` chọn tường minh chế độ không sao chép, khi tải đạt `SEND_ZC_THRESHOLD` (4096 byte) thì chuyển cho gửi không sao chép của trình điều khiển, tải nhỏ hơn vẫn sao chép vào nhân, tránh trả chi phí đăng ký và callback hoàn tất cho các khung nhỏ.
- Đôi nửa full-duplex không cần nguyên tử: `split` mượn ra `ReadHalf` và `WriteHalf`, không phân bổ cũng không tăng bộ đếm tham chiếu; `into_split` giao hai nửa phần sở hữu riêng, mỗi nửa giữ một trình canh dùng chung, đọc và viết có thể đồng thời, handle đóng khi nửa phần cuối cùng bị hủy. `OwnedReadHalf::reunite` ghép lại hai nửa phần cùng một luồng thành `TcpStream`, mang theo cửa sổ nhận chưa tiêu thụ; ghép khác luồng trả về `ReuniteError` kèm hai nửa phần.

## Cổng đặc tính

| Đặc tính | Trạng thái | Vai trò                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Build mặc định | Không đặc tính | Bind, connect, listen, split và收发 cục bộ, không phụ thuộc [hio_mesh](https://docs.rs/hio_mesh)                          |
| `mesh`   | Không mặc định | Thêm `TcpListener::serve_dispatch` và `TcpError::Mesh`, đưa vào phụ thuộc [hio_mesh](https://docs.rs/hio_mesh) |

## Cấu trúc module

- `src/lib.rs`: khai báo module và re-export ở gốc crate.
- `src/error.rs`: các nhánh thất bại của `TcpError` gồm `Net`, `Io`, `Closed`, `ManagedPending` và `Mesh`, cùng chuyển đổi sang `std::io::Error`.
- `src/sock.rs`: trình dựng `TcpSock` và luồng bind, connect.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG` và ba vòng lặp accept.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, cửa sổ nhận quản lý và gửi thích ứng.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, trình canh dùng chung nội bộ và `ReuniteError`.
- `examples/tcp_echo.rs`: demo hoàn chỉnh gồm listen tái sử dụng, bind đục tường, echo nửa phần tách và đọc quản lý.

## Ví dụ sử dụng

Ví dụ hoàn chỉnh chạy được sau tương ứng với `examples/tcp_echo.rs`:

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

## Bối cảnh thiết kế

Bộ mô tả chỉ được đăng ký một lần, ràng buộc này quyết định hình dáng giao diện. `bind` của `TcpSock` tiêu thụ và trả về chính nó, giá trị đã bind gọi bind thêm sẽ nhận `InvalidInput`; `listen` và `connect` lấy handle theo giá trị, người gọi không thể tiếp tục sử dụng sau khi giao. Ba bước cần cho đục tường được cố định thành: đặt tùy chọn tái sử dụng, bind địa chỉ cục bộ, connect đối tác.

Khi các trình nghe bind cùng địa chỉ, kernel chịu trách nhiệm phân phát kết nối mới vào các hàng đợi khác nhau, chia sẻ xuyên nhân không phát sinh một lần chuyển dữ liệu. `accept_unbound` trả về handle chưa đăng ký, chính sách đặt hàng vì thế có thể thấy địa chỉ đích trước khi bất kỳ nhân nào tiếp quản; `serve_dispatch` giao handle thẳng cho nhân làm việc, né được vòng đăng ký trên nhân nhận trước khi di chuyển.

Lưu trì vùng đệm nhân đến khi thực sự cần. Nhận có quản lý dùng khối pool chứa một lần đọc, cửa sổ tiêu thụ xong lập tức hoàn trả, kết nối rỗi không chiếm khối; đọc thường tiếp tục mượn vùng đệm của bên gọi. Gửi không sao chép cần đăng ký bộ nhớ và chờ hoàn tất, chi phí cố định rơi vào tải nhỏ thì không xứng, `write_zc` do đó chuyển đổi giữa không sao chép và sao chép theo `SEND_ZC_THRESHOLD`; `AsyncWriteRent::write` không tham gia chuyển đổi này, luôn đi đường dẫn gửi thường.

Phân tách chỉ xảy ra trong một lõi. Nửa mượn không giữ đếm tham chiếu; nửa sở hữu dùng `Rc` chia sẻ một guard, khi nửa cuối cùng bị hủy thì giải phóng đồng bộ. Hướng đọc, hướng viết độc lập với nhau, nhưng tầng sẵn sàng mỗi hướng chỉ giữ một người chờ, hai tác vụ không thể đồng thời chờ cùng một hướng. Guard qua `sock_drop` giải phóng đồng bộ handle trên luồng gọi, không phân bổ tác vụ, không phụ thuộc trình thực thi, và không rò rỉ.
