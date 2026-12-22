[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_tcp

hio-യുടെ TCP ലെയർ. ഇത് [hio_net](https://docs.rs/hio_net)-ന്റെ socket അടിത്തറയ്ക്ക് മേൽ linear socket builder, listener, connected stream, split halves എന്നിവ നൽകുന്നു; bind, connect, receive, send എന്നിവയെല്ലാം single-core event loop-ലേക്ക് തള്ളിച്ചേർക്കുന്നു.

ഇന്റർഫേസുകൾ ownership-അധിഷ്ഠിത രീതിയിൽ രൂപപ്പെടുത്തിയിരിക്കുന്നു: configuration മെത്തഡുകൾ builder-യെ consume ചെയ്ത് തിരികെ നൽകുന്നു, `bind`, `listen`, `connect` handles-യെ by-value ആയി കൈമാറുന്നു, split ചെയ്ത രണ്ട് halves-കൾ ഒരേ descriptor പങ്കിടുന്നു, അവസാന half destruct- ചെയ്യുമ്പോൾ connection അടയ്ക്കപ്പെടുന്നു. അതുകൊണ്ട് ഒരേ socket രണ്ട് തവണ register ചെയ്യപ്പെടുന്നില്ല, halves-കൾക്കിടയിൽ atomic counter അല്ലെങ്കിൽ lock ആവശ്യമില്ല.

അടയ്ക്കലിന് രണ്ട് പാതകളുണ്ട്: വ്യക്തമായ `close().await` ഡ്രൈവർ പൂർത്തിയാക്കുന്നതുവരെ റേറ്റ് ചെയ്യുകയും അടയ്ക്കൽ പിശക് തിരിച്ചുകൊടുക്കുകയും ചെയ്യുന്നു; ഡിസ്റ്റ്രക്ഷൻ `sock_drop` വഴി മെയിൻ ഥ്രീഡിൽ സെറോ-അലോക്കേഷൻ സിംഗ്ലി കിട് ഹാൻഡിലിങ് മോഴ്സേപ്പുകൾ നിശ്ചിതമായി വിട്ടുനൽകുന്നു, ഇവന്റ് ലൂപ് ബ്ലോക്ക് ചെയ്യുന്നില്ല.

## പ്രധാന സവിശേഷതകൾ

- ഹോൾ-പഞ്ചിംഗ് റീയൂസ് ബൈൻഡിംഗ്: `TcpSock` `set_reuse_addr`, `set_reuse_port` ഉപയോഗിച്ച് റീയൂസ് ഓപ്ഷനുകൾ സെറ്റ് ചെയ്യുന്നു; `bind` ലോകൽ അഡ്രസ് ഉപേക്ഷിച്ച് ബൈൻഡ് ചെയ്യുന്നു; `connect` ബൈൻഡ് ചെയ്ത ഹാൻഡിലിൽ നേരിട്ട് കണക്ട് ചെയ്യുന്നു, ലോകൽ പോർട്ട് കണക്ഷൻ മുൻപും പിന്നും മാറ്റമില്ലാതെ നിലകൊള്ളുന്നു. ബൈൻഡ് ചെയ്യാത്തപ്പോൾ, `connect` കാൻഡിഡേറ്റ് അഡ്രസുകൾ ഓരോന്നായി പുതിയ ഹാൻഡിലുകൾ ഉപേക്ഷിക്കുന്നു, പരാജയപ്പെട്ടത് ആദ്യം സിംഗ്ലി കിട് മോഴ്സേപ്പുകൾ നിശ്ചിതമായി വിട്ടുനൽകി താഴെത്താൽ പ്രയത്നിക്കുന്നു; `connect_with` ആദ്യ പേലോഡ് ഹാൻഡ്ഷേക്കിനൊപ്പം പുറത്തെടുക്കുന്നു, എല്ലാ പരാജയ പാതകളിലും ബഫർ മടക്കിത്തരുന്നു.
- Dual-mode listening: `TcpListener::bind_reused` address ഉം port ഉം reuse ഒരേസമയം active ചെയ്യുന്നു, multiple cores ഒരേ address-ൽ ബൈൻഡ് ചെയ്യാൻ കഴിയും, kernel പുതിയ connections-കളെ ഓരോ queues-കൾക്കും split ചെയ്യുന്നു; `TcpListener::bind` address reuse മാത്രം active ചെയ്യുന്നു, restart ചെയ്യുന്ന server-ക്ക് original port നേരിട്ട് തിരിച്ചെടുക്കാൻ. `accept_unbound` register ചെയ്യാത്ത handle തിരികെ നൽകുന്നു, `accept` current core-ൽ take over ചെയ്യുന്നു, `serve` in-place serial processing, `serve_concurrent` ഓരോ connection-ക്കും ഒരു current-core task spawn ചെയ്യുന്നു. `mesh` feature active ആക്കുമ്പോൾ, `serve_dispatch` unbound handle-നെ `SockCorePort`-ലേക്ക് കൈമാറുന്നു, placement policy-യ്ക്ക് load-lightest worker core-ലേക്ക് send ചെയ്യുന്നു.
- Compact stream and managed receive: `TcpStream` idle ആയിരിക്കുമ്പോൾ kernel buffer-കൾ hold ചെയ്യുന്നില്ല, handle, shared driver and pool owner, optional receive window എന്നിവ 128 bytes-ൽ കുറവ് state-ലേക്ക് ചുമ്മുന്നു. `recv_managed` driver pool-ൽ നിന്ന് block borrow ചെയ്യുന്നു, `AsyncReadManaged::fill_buf` and `consume` ആ block-ൽ നേരിട്ട് read ചെയ്യുന്നു, window read empty ആയിപ്പോലിട്ട് തിരികെ നൽകുന്നു.
- ഡിമാൻഡ്-ബേസഡ് സെറോ-കോപ്പി വ്രൈറ്റ്: `AsyncWriteRent::write` എപ്പോഴും നോർമൽ സെൻഡ് പാതയിലൂടെയാണ് പോകുന്നത്; `write_zc` സെറോ-കോപ്പി വ്യക്തമായി തിരഞ്ഞെടുക്കുന്നു, പേലോഡ് `SEND_ZC_THRESHOLD` (4096 ബൈറ്റ്) ആൽ എത്തുമ്പോൾ ഡ്രൈവറിന്റെ സെറോ-കോപ്പി സെൻഡിലേക്ക് കൈമാറുന്നു; ചെറിയ പേലോഡുകൾ ഇനിയും കേർണലിലേക്ക് കോപ്പി ചെയ്യപ്പെടുന്നു, ചെറിയ ഫ്രെയിമുകൾക്ക് റിജിസ്ട്രേഷനും കമ്പ്ലീഷൻ കാൾബാക്കുകളും ബാധിപ്പിക്കുന്ന വിൽക്കൽ ഒഴിവാക്കുന്നതിനായി.
- Zero-atomic dual-half full-duplex: `split` `ReadHalf` and `WriteHalf` borrow ചെയ്യുന്നു, allocation ഇല്ല reference count വർദ്ധിപ്പിക്കാനും ഇല്ല; `into_split` രണ്ട് halves-കളെ shared guard-ന്റെ ownership സഹിതം hand over ചെയ്യുന്നു, read and write ഒരേസമയം നടക്കുന്നു, handle അവസാന half destruct- ചെയ്യുമ്പോൾ close ചെയ്യുന്നു. `OwnedReadHalf::reunite` ഒരേ stream-ന്റെ രണ്ട് halves-കളെ `TcpStream`-ലേക്ക് തിരിച്ചു ചേർക്കുന്നു, unconsumed receive window-നെയും എടുത്ത് വരുന്നു; cross-stream pairing-ന് രണ്ട് halves-കൾ സഹിതം `ReuniteError` തിരികെ നൽകുന്നു.

## Feature gates

| Feature | Status | Function                                                                                                   |
| -------- | ------ | ------------------------------------------------------------------------------------------------------ |
| Default build | No feature | Local bind, connect, listen, split and send/receive, [hio_mesh](https://docs.rs/hio_mesh)-ൽ dependency ഇല്ല                          |
| `mesh`   | Non-default | `TcpListener::serve_dispatch` and `TcpError::Mesh` ചേർക്കുന്നു, [hio_mesh](https://docs.rs/hio_mesh) dependency പെടുത്തുന്നു |

## Module structure

- `src/lib.rs`: Module declarations and crate root re-exports.
- `src/error.rs`: `TcpError` failure branches `Net`, `Io`, `Closed`, `ManagedPending`, and `Mesh`, plus conversion to `std::io::Error`.
- `src/sock.rs`: `TcpSock` builder and bind, connect flow.
- `src/listener.rs`: `TcpListener`, `DEFAULT_BACKLOG`, and three accept loops.
- `src/stream.rs`: `TcpStream`, `SEND_ZC_THRESHOLD`, managed receive window and adaptive send.
- `src/split.rs`: `ReadHalf`, `WriteHalf`, `OwnedReadHalf`, `OwnedWriteHalf`, internal shared guard, and `ReuniteError`.
- `examples/tcp_echo.rs`: Reuse listening, punch-through binding, split half echo, and managed read-ന്റെ complete demonstration.

## Usage examples

താഴെ നൽകിയിരിക്കുന്ന complete runnable example `examples/tcp_echo.rs`-ന്റേതാണ്:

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

## Design background

Descriptor-ൽ ഒരിക്കൽ മാത്രം register ചെയ്യാം, ഈ constraint-ই ഇന്റർഫേസിന്റെ shape നിർണ്ണയിക്കുന്നു. `TcpSock`-ന്റെ `bind` consume ചെയ്ത് തിരികെ നൽകുന്നു, ഇതിനകം ബൈൻഡ് ചെയ്ത value-നെ തിരികെ ബൈൻഡ് ചെയ്താൽ `InvalidInput`; `listen` and `connect` handle-നെ by-value എന്ന് എടുക്കുന്നു, caller handover ശേഷം reuse ചെയ്യാൻ കഴിയില്ല. Punch-through-ന് ആവശ്യമായ മൂന്ന് ഘട്ടങ്ങൾ reuse options, local address ബൈൻഡ്, peer-ൽ connect എന്നിങ്ങനെ fixed ചെയ്യുന്നു.

Listener ഒരേ address-ൽ ബൈൻഡ് ചെയ്യുമ്പോൾ, kernel പുതിയ connections-കളെ different queues-കളിലേക്ക് dispatch ചെയ്യുന്നു, cross-core distribution-ൽ data copy ഒന്ന് പോലും ഉണ്ടാകുന്നില്ല. `accept_unbound` register ചെയ്യാത്ത handle തിരികെ നൽകുന്നു, placement policy-ക്ക് core take over-ന് മുമ്പേ target address കാണാനും കഴിയും; `serve_dispatch` handle-നെ direct-മായി worker core-ലേക്ക് കൈമാറുന്നു, receive core-ൽ register ചെയ്ത് പിന്നീട് migrate ചെയ്യുന്ന round-trip ഒഴിവാക്കുന്നു.

സ്ട്രീം കേർണൽ ബഫറുകളെ യഥാർത്ഥ ആവശ്യം എത്തുന്നതുവരെ താലോലിക്കുന്നു. മാനേജ്ഡ് റിസീവ് പൂൾ ബ്ലോക്കുകൾ ഉപയോഗിച്ച് ഒരു റീഡ് കൈകാര്യം ചെയ്യുന്നു, വൈൻഡോ കോൺസ്യൂം ചെയ്താൽ ഉടൻ മടക്കിത്തരുന്നു, ഐഡിലി കണക്ഷൻ ബ്ലോക്ക് ഉപയോഗിക്കുന്നില്ല; നോർമൽ റീഡുകൾ ഇനിയും കോളർ ബഫർ ലോൺ ചെയ്യുന്നു. സെറോ-കോപ്പി സെൻഡിന് മെമോറി രേഖപ്പെടുത്തലും കമ്പ്ലീഷൻ കാത്തിരിക്കലും ആവശ്യമാണ്, സ്ഥിര കോസ്റ്റ് ചെറിയ പേലോഡുകളിൽ അപാകം, അതിനാൽ `write_zc` `SEND_ZC_THRESHOLD` അടിസ്ഥാനത്തിൽ സെറോ-കോപ്പിയിലും കോപ്പിയിലും മാറ്റുന്നു; `AsyncWriteRent::write` ഈ മാറ്റത്തിൽ പങ്കെടുക്കുന്നില്ല, എപ്പോഴും നോർമൽ സെൻഡിലൂടെയാണ് പോകുന്നത്.

സ്പ്ലിറ്റ് ഒരേയൊരു കോറിലാണ് സംഭവിക്കുന്നത്. ബോറോഡ് മതിയായ ഭാഗം റഫറൻസ് കൗണ്ടിംഗ് പിടിക്കുന്നില്ല; ഓണർഷിപ്പ് മതിയായ ഭാഗം `Rc` ഉപയോഗിച്ച് ഒരു ഗാർഡ് പങ്കുവെക്കുന്നു, അവസാന മതിയായ ഭാഗം ഡിസ്റ്റ്രക്റ്റ് ചെയ്യുമ്പോൾ സിംഗ്ലി കിട് മോഴ്സേപ്പുകൾ നിശ്ചിതമായി വിട്ടുനൽകുന്നു. റീഡ്, വ്രൈറ്റ് ദിശകൾ വ്യക്തമായി നിലകൊള്ളുന്നു, പക്ഷേ റഡിനിസ് ലെയറിലെ ഓരോ ദിശയിലും ഒരു വെയ്റ്റർ മാത്രം നിലകൊള്ളുന്നു, രണ്ട് ടാസ്ക്കുകൾ ഒരേ ദിശയിൽ ഒരേസമയം റേറ്റ് ചെയ്യാൻ പറ്റില്ല. ഗാർഡ് `sock_drop` വഴി കോൾ ഥ്രീഡിൽ സിംഗ്ലി കിട് മോഴ്സേപ്പുകൾ നിശ്ചിതമായി വിട്ടുനൽകുന്നു, ടാസ്ക് അലോക്കേഷൻ ചെയ്യുന്നില്ല, എക്സിക്യൂട്ടറിന് ആശ്രിതമല്ല, ലീക്കും ആകുന്നില്ല.
