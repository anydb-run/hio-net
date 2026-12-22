[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Lớp UDP của hio. Dựa trên nền tảng socket của [hio_net](https://docs.rs/hio_net) và hợp đồng driver datagram của [hio_trait](https://docs.rs/hio_trait), cung cấp ràng buộc pool cổng, socket đã kết nối, gửi/nhận hàng loạt 64 gói, điều chỉnh offload phân đoạn và gộp, cùng đường nhanh không chặn không chuyển coroutine trong các đợt burst nóng.

Stack datagram có hai tốc độ. Giao diện async treo task, chờ kernel có tiến triển rồi mới đánh thức; dãy `try_` chỉ phát một lệnh hệ thống, socket trống thì trả về `None` ngay lập tức. Cùng một bộ handle cung cấp cả hai, event loop có thể liên phát vài chục lệnh `try_` để xả hết hàng đợi, chỉ khi thực sự trống mới quay về chờ async.

## Tính năng cốt lõi

- Pool cổng liên tục: `UdpSock::bind_pool` ràng buộc các cổng liên tiếp theo `cnt`. Khi chỉ định cổng `P`, lần lượt ràng buộc `P, P+1, …`; khi cổng là 0, trước tiên ràng buộc một cổng tạm thời, sau đó dùng cổng do kernel chọn để tiếp tục ràng buộc các ô còn lại, nhờ đó các cổng trong pool luôn liên tục. Khi cạn cổng hoặc một ô bất kỳ bị lỗi, tất cả socket đã ràng buộc đều được giải phóng đồng bộ, không để lại descriptor.
- Tiếp quản handle và NAT hole-punching: `UdpSock::from_std` tiếp quản trực tiếp socket chuẩn đã ràng buộc, không mở lại descriptor; cổng được chọn ở giai đoạn đánh lỗ và trạng thái kernel giữ nguyên. `from_unbound` tiếp quản handle chưa đăng ký. `connect` cố định endpoint mặc định, `into_connected` trả về `ConnectedUdp` giữ cùng handle, đối tượng này lưu địa chỉ endpoint, các thao tác gửi/nhận tiếp theo không cần truyền địa chỉ.
- Xử lý hàng loạt với một lệnh hệ thống: `UdpSendBatch` lưu payload và địa chỉ đích theo cặp với giới hạn trên `BATCH_CAP` (64), `UdpRecvBatch` chuẩn bị một vùng đệm ghi được và một bản ghi metadata cho mỗi slot. Hai đối tượng lần lượt thực hiện hợp đồng ownership của `UdpBatch` và `UdpBatchMut`, trong khi kernel đang giữ payload thì container hàng loạt có thể trả về an toàn. Số đếm trả về là số gói kernel chấp nhận, có thể nhỏ hơn chiều dài hàng đợi; `drain_front` loại phần tiền tố đã gửi này, sau đó có thể tiếp tục gửi phần còn lại; gửi hàng loạt trên hàng đợi trống bị từ chối bằng `EmptyBatch` và không truyền xuống driver.
- Slot nhận kiểu pool: `UdpRecvBatch::from_net_pool` mượn khối từ `NetBufPool` trong nhân theo bậc `SizeClass::K2` (2KB, một frame Ethernet kèm header giao thức); trong burst ổn định chỉ thu hồi khối pool, không phân bổ thêm. Mỗi slot được zero-fill một lần khi nạp, nhờ đó `try_recv_batch` có thể an toàn giao toàn bộ dung lượng khối cho kernel.
- Điều chỉnh offload: `set_gro` bật/tắt gộp nhận, `gso_max_seg` báo cáo payload tối đa của một segment (1 nghĩa là không hỗ trợ), `set_tos_ecn` thiết lập byte lớp lưu mang bit ECN. Nền tảng không hỗ trợ vẫn chấp nhận yêu cầu và giữ nguyên hành vi cũ, bên gọi không cần dò nền tảng.
- Xả không chặn: `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` chỉ trả về `None` khi gặp `WouldBlock` hoặc `EAGAIN`; mọi kết quả khác (kể cả lỗi cứng) đều được đóng gói trong `Some`, event loop sẽ không nhầm lỗi cứng thành "chưa có dữ liệu" rồi thử lại. `send_gso` và `try_send_gso` từ chối bằng `InvalidSegSize` và trả về vùng đệm khi độ dài segment bằng 0; một lần `try_send_gso` tối đa bao phủ `BATCH_CAP` segment, vùng đệm dài hơn sẽ được tiếp tục gửi theo số byte trả về.

## Cấu trúc module

- `src/lib.rs`: khai báo module và re-export phẳng tại gốc crate.
- `src/error.rs`: các nhánh thất bại của `UdpError` gồm `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow`, cùng phép chuyển đổi sang `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` và hai triển khai ownership hàng loạt.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, guard đóng và toàn bộ đường gửi/nhận.
- `examples/udp_batch.rs`: demo đầy đủ về gửi hàng loạt 64 gói, xả hàng loạt và gửi phân segment.

## Ví dụ sử dụng

Dưới đây là ví dụ hoàn chỉnh có thể chạy được, tương ứng với `examples/udp_batch.rs`:

```rust
//! Moves a burst of datagrams through one batched system call and drains the
//! replies through the non-blocking path.
//!
//! The flow runs on the deterministic in-memory backend, so it behaves the same
//! on every platform.

use std::{error::Error, net::Ipv4Addr, rc::Rc};

use hio_buf::{PooledBuf, SizeClass};
use hio_exec::Executor;
use hio_mock::MockDriver;
use hio_net::NetCore;
use hio_trait::{DriverCfg, IoBufMut};
use hio_udp::{BATCH_CAP, UdpRecvBatch, UdpSendBatch, UdpSock};

/// Datagrams one burst moves.
const PKT_CNT: usize = BATCH_CAP;

/// Payload length of one datagram.
const PKT_LEN: usize = 64;

/// Segment payload size of the coalesced send.
const SEG_LEN: u16 = 256;

/// Bytes the coalesced send carries, spread over several segments.
const GSO_LEN: usize = SEG_LEN as usize * 4;

/// Rents one 2 KB pool block holding `len` bytes of `seq`.
fn payload_block(core: &NetCore<MockDriver>, seq: u8, len: usize) -> PooledBuf {
  let mut buf = core.pool().alloc_class(SizeClass::K2);
  for slot in &mut buf.as_uninit()[..len] {
    slot.write(seq);
  }
  // SAFETY: the loop above initialized exactly the first `len` bytes, which never
  // exceeds the block capacity.
  unsafe { buf.set_len(len) };
  buf
}

fn main() -> Result<(), Box<dyn Error>> {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new())?;
  let core = NetCore::new(Rc::clone(&driver));
  let exec = Executor::with_driver_clock(Rc::clone(&driver));

  // Both sockets bind an ephemeral loopback port.
  let sender = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let receiver = UdpSock::bind(core.clone(), (Ipv4Addr::LOCALHOST, 0))?;
  let peer = receiver.local_addr()?;

  exec.block_on(async move {
    // One batch queues one datagram per block rented from the core pool, and the
    // whole queue goes out in a single system call.
    let mut batch = UdpSendBatch::new();
    for seq in 0..PKT_CNT {
      batch.push(payload_block(&core, seq as u8, PKT_LEN), peer)?;
    }
    let (res, _batch) = sender.send_batch(batch).await;
    assert_eq!(res?, PKT_CNT);

    // The receiver drains the burst with one batched receive, then reads the
    // metadata of every datagram it published.
    let mut burst = UdpRecvBatch::from_net_pool(core.pool(), BATCH_CAP);
    let cnt = receiver
      .try_recv_batch(&mut burst)
      .expect("a queued burst never waits")
      .expect("batched receive");
    assert_eq!(cnt, PKT_CNT);
    for idx in 0..cnt {
      let (payload, meta) = burst.pkt(idx).expect("published datagram");
      assert_eq!(payload.len(), meta.len);
      assert_eq!(meta.addr, sender.local_addr()?);
    }

    // A coalesced send splits one buffer into fixed segments, and the receiver
    // reports one metadata entry per datagram the kernel delivered.
    let payload = payload_block(&core, 0xA5, GSO_LEN);
    let (res, _buf) = sender.send_gso(payload, peer, SEG_LEN).await;
    assert_eq!(res?, GSO_LEN);
    let mut got = 0;
    while got < GSO_LEN {
      match receiver.try_recv_batch(&mut burst) {
        Some(Ok(seg_cnt)) => {
          for idx in 0..seg_cnt {
            let (part, _meta) = burst.pkt(idx).expect("published datagram");
            got += part.len();
          }
        }
        Some(Err(err)) => return Err(err.into()),
        None => break,
      }
    }
    assert_eq!(got, GSO_LEN);

    sender.close().await?;
    receiver.close().await?;
    println!("moved {PKT_CNT} datagrams in one batch and drained {got} segmented bytes");
    Ok::<_, Box<dyn Error>>(())
  })?;
  Ok(())
}
```

## Bối cảnh thiết kế

Thông lượng của aggregation đa đường phụ thuộc vào hai yếu tố: mỗi lần đánh thức mang đi được bao nhiêu datagram, và mỗi lệnh hệ thống submit được bao nhiêu. Gửi/nhận async từng gói trong burst nóng phải trả phí đánh thức state machine mỗi gói; giao diện hàng loạt nhồi 64 datagram vào một lệnh hệ thống, kết hợp phân đoạn phần cứng (GSO trên Linux, USO trên Windows, `sendmsg_x` trên macOS) và gộp nhận (GRO/URO/`recvmsg_x`), số byte vận chuyển trên mỗi lần đánh thức tăng gấp bội.

Container hàng loạt vì thế được thiết kế theo giới hạn cố định. `BATCH_CAP` là hằng số thời biên dịch, chiều dài bảng của cả hai container đều không vượt quá nó, quy mô burst chỉ bị ràng buộc ở một nơi. Batch gửi đặt payload và địa chỉ đích vào hai bảng song song, lấy địa chỉ theo index, không cần nhảy giữa các cấu trúc; batch nhận cấp mỗi slot một bản ghi metadata, trả về cùng lúc địa chỉ nguồn, độ dài payload, độ dài segment offload và bit ECN.

Slot nhận lấy trực tiếp từ bậc 2KB của pool trong nhân. MTU 1500 byte cộng header giao thức vừa khít một khối, khối pool được thu hồi lặp đi lặp lại giữa các burst, chế độ ổn định không phát sinh phân bổ heap. Slot được zero-fill khi nạp, toàn bộ dung lượng khối do đó đều là byte đã khởi tạo, nhận hàng loạt không chặn có thể giao slice thô cho kernel mà không có đọc chưa khởi tạo.

Không chặn và async dùng chung một bộ handle, khác nhau chỉ ở ngữ nghĩa. Dãy `try_` tuân thủ nghiêm "chỉ `WouldBlock`/`EAGAIN` mới là `None`", event loop gặp lỗi thực sẽ không bị lừa cho thử lại; giao diện async vẫn đảm nhận treo và đánh thức. Bên gọi có thể xả hết trước rồi mới chờ, giảm số lần đánh thức xuống cùng bậc với số lần burst.

Cú tay cầm có tính tuyến tính. `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` giao cho chủ sở hữu duy nhất, `close` và `into_connected` lấy theo giá trị; khi hủy thông qua `sock_drop` sẽ giải phóng đồng bộ không phân bổ trên luồng gọi, chỉ khi gọi `close().await` rõ ràng mới chờ driver đóng bất đồng bộ và trả về lỗi, cả hai đường dẫn đều không rò rỉ descriptor.
