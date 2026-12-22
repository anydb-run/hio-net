# hio_dns

hio ର DNS ବିଶ୍ଳେଷଣ ସ୍ତର। ଏହା ଏକ-କର୍ନ ଆସିଙ୍କ ଅଟି ରଣ୍ଟାଇମ୍‌ରେ ଡୋମେନ୍-ନାମ ପ୍ରଶ୍ନକୁ ସମ୍ପୂର୍ଣ୍ଣ କରେ, `getaddrinfo` ଭଳି ସିଙ୍କ୍ରୋନସ୍ ଅବରୋଧକାରୀ କଲ୍‌କୁ ଆଉ ଥ୍ରେଡ୍ ପୁଲ୍‌ରେ ନ ପଠାଏ। ସୋକେଟ୍ [hio_net](https://docs.rs/hio_net) ରୁ ଆସେ, ପ୍ରସ୍ତାବ-ପ୍ରାପ୍ତ ଡ୍ରାଇଭର ଚୁକ୍ତି [hio_trait](https://docs.rs/hio_trait) ରୁ ଆସେ।

ପ୍ରଶ୍ନାବଳୀ ପ୍ୟାକେଟ୍ ନିର୍ଦ୍ଧିଷ୍ଟ ଷ୍ଟାକ୍ ବଫରରେ ଲେଖାଯାଏ, ପ୍ରତିକ୍ରିୟା ମୂଳ ପ୍ୟାକେଟ୍ ଉପରେ ବିଶ୍ଳେଷଣ କରାଯାଏ; ବିଶ୍ଳେଷଣ ଫଳାଫଳ TTL ଅନୁଯାୟୀ କୋୟ ଭିତରେ କ୍ୟାଶ୍ ହୁଏ, ସମାନ ନାମର ସମଦୃଷ୍ଟ ପ୍ରଶ୍ନାବଳୀ କେବଳ ଗୋଟିଏ ନେଟ୍ୱର୍କ ପ୍ୟାକେଟ୍ ପଠାଏ। ଦ୍ୱି-ଷ୍ଟାକ୍ ଡୋମେନ୍ RFC 8305 ଅନୁଯାୟୀ `A` ଓ `AAAA` କୁ ସମାନ୍ତରାଳ ନିର୍ଦ୍ଧାରଣ କରେ, ତା'ପରେ ମିଶ୍ରଣ ଅଞ୍ଚଳ ତାଲିକା ଦ୍ୱାରା ରେସ୍ ଦ୍ୱାରା ସଂଯୋଗ ଗଠନ କରେ।

ଡିଫଲ୍ଟରେ କେବଳ UDP ଦେଇ ଯାଏ। `tcp` ଫିଚର ଆନ୍ କଲେ `resolve_auto`, `connect_happy` ଓ `connect_happy_with` ଯୋଡ଼ାଯାଏ, କ୍ଷୁପ୍ତ ଉତ୍ତର ସ୍ୱୟଂକ୍ରିୟ ଭାବେ TCP କ୍ୱେରୀରେ ବଦଳିଯାଏ।

## କାର୍ଯ୍ୟଦକ୍ଷତା ମୂଲ୍ୟାଙ୍କନ

${ ./bench.md }

## ମୂଳ ବୈଶିଷ୍ଟ୍ୟ

- ଘୋଡ଼ଣା-ନିଷ୍କ୍ରୟ କୋଡ୍-ଡିକୋଡ୍: `encode_query` ପ୍ରଶ୍ନକୁ 1232 ବାଇଟ୍ ସ୍ଟାକ୍ ଆୟରରେ ଲେଖେ, ଏବଂ EDNS0 OPT ରେକର୍ଡ ସହିତ 1232 ବାଇଟ୍ UDP ପ୍ଲେହଲଡ୍ ଘୋଷଣା କରେ; `decode_reply` ସ୍ଥାନାନ୍ତରମାନେ ପ୍ରତ୍ୟୁତ୍ତରକୁ ପଢ଼େ ଏବଂ OPTକୁ ବିହୀନ କରେ। ଚଘନ-ସୂଚକ କେବଳ କଠୋର ପଛ-ମୁହାଁ ଝପ୍ପିକୁ ଅନୁମତି ଦିଏ, ଝପ୍ପି ସଂଖ୍ୟା, ଲକ୍ଷ୍ୟ ସୀମା ଏବଂ ନାମ ଦୈର୍ଘ୍ୟ ସମସ୍ତର ସର୍ବାଧିକ ଉପରିମ୍ ଥାଏ, ବିପଜନକ ଚକ୍ର-ସୂଚକ `PointerLoop` କିମ୍ବା `MalformedPkt` ପାଏ।
- ସଂକ୍ଷିପ୍ତ TTL କ୍ୟାଶ୍: ନିର୍ଦ୍ଧିଷ୍ଟ ଉଚ୍ଚସୀମା ସହ ଦ୍ୱି-ଜୈଡା LRU, ସ୍ଲଟ୍ ମୁକ୍ତ ଲିଙ୍କ୍ଡ ତାଲିକାରୁ ପୁନଃବ୍ୟବହୃତ ହୁଏ, କ୍ୟାଶ୍ ସୀମା ପ୍ରାପ୍ତ ପରେ ଆଉ ବୃଦ୍ଧି ନହୁଏ। ପ୍ରତ୍ୟେକ ପ୍ରବେଶ ଅପସାରଣ ସମୟ ଲେଖାଯାଏ, 1 Hz ପୁନରୁଦ୍ଧାର ହୁକ୍ ସିଦ୍ଧ ପ୍ରବେଶ ମୋଚ କରେ।
- ସଂଚାଳିତ ପ୍ରଶ୍ନାବଳୀ ସଂଯୋଗ: ସମାନ `(ଡୋମେନ୍, ପ୍ରକାର)` ର ସମଦୃଷ୍ଟ ପ୍ରଶ୍ନାବଳୀ ଗୋଟିଏ `Notify` ଅଂଶୀଦାର କରେ, କେବଳ ପ୍ରଥମ କଲର ନେଟ୍ୱର୍କ ପ୍ରବେଶ କରେ, ଅନ୍ୟ କଲର ଡେକ୍-ଅପ୍ ପରେ ସମାନ ଫଳାଫଳ ପଢ଼ନ୍ତି। ନେତା ବତିଲ୍ ହେଲେ ମଧ୍ୟ ସମୟସୀମା ଫଳାଫଳ ପ୍ରକାଶ ପାଏ, ପଚାଳା କଲର ସମ୍ପୂର୍ଣ୍ଣ ଆବଦ୍ଧ ହୁଏ ନାହିଁ।
- ଦ୍ୱି-ସ୍ଟାକ ରେସିଂ: `AAAA` ଓ `A` ଓଡ଼ିକେ ପ୍ରଶ୍ନ କରେ। `A` ପ୍ରଥମେ ସଫଳ ହେଲେ `AAAA` 50 ମିଲିସେକେଣ୍ଡ ପଛ-ଆସି ସମୟ ପାଏ; `AAAA` ପ୍ରଥମେ ସଫଳ ହେଲେ `A` ନିର୍ଗମ କରେ, କାରଣ ସମସ୍ତ IPv6 ପ୍ରଚେଷ୍ଃ ବିଫଳ ହେବା ପରେ କେବଳ IPv4 ଲେଖାପାଞ୍ଚିକୁ ପଛକୁ ଫେରିବାର ଅଛି। ଗୋଟିଏ ପରିବାର ବିଫଳ କିମ୍ବା ଖାଲି ହେଲେ ଅନ୍ୟ ପରିବାର ନିଜ ପ୍ରଶ୍ନ-ସମୟସୀମା ପର୍ଯ୍ୟନ୍ତ ଅପେକ୍ଷା କରେ, ଗୋଟିଏ ପରିବାର ବିଫଳରେ ଅଗ୍ରୀମେ ଅବଲମ୍ପତ୍ତ ନାହିଁ। ସଂଯୋଗ-ନିର୍ମାଣ ସମୟରେ IPv6, IPv4 ପରିବର୍ତ୍ତନ କ୍ରମରେ ସଜାଇବା, 250 ମିଲିସେକେଣ୍ଡ ଆନ୍ତର ସହିତ ପ୍ରଚେଷ୍ଃ ଆରମ୍ଭ; ଇକୋଟିଏ ଚାଲିଥିବା ପ୍ରଚେଷ୍ଃ ବିଫଳ ହେଲେ ତୁରନ୍ତ ପରବର୍ତ୍ତୀ ପାଠକୁ ଆରମ୍ଭ, ପ୍ରଥମ ସଫଳ ସଂଯୋଗ ସମସ୍ତ ହାରାହାରି କାମକୁ ରଦ୍ଦ କରି ସେମାନଙ୍କ ସୋକେଟ୍ ପୁନରୁଦ୍ଧାର କରେ।
- UDP ଓ TCP ଦୁଇଟି ପାଥ୍: ସାଧାରଣ ପ୍ରତ୍ୟୁତ୍ତର UDP ଦେଇଯାଏ, ନାମ-ସର୍ଭର ସୋକେଟ୍ ଓ ପ୍ରସ୍ତାବ-ବୁଫର ସର୍ଭର ଅନୁସାରେ ପୁନର୍ବ୍ୟବହୃତ ହୁଏ; `tcp` ଫିଚର ଅନ୍ ଏବଂ ଡ୍ରାଇଭର `TcpDriver` ଅବଧାରଣା କଲେ, ତ୍ରୁଟି-ଚିହ୍ନ ସହିତ ପ୍ରତ୍ୟୁତ୍ତର ଆପେକ୍ଷିକ ଭାବେ ଦୁଇ-ବାଇଟ୍ ଦୈର୍ଘ୍ୟ-ପୂର୍ବବର୍ତ୍ତୀ TCP ପ୍ରଶ୍ନରେ ବଦଳାଏ।
- ସିଷ୍ଟମ୍ ସଜାଗ: `load_system_cfg` Unix-ରେ `/etc/resolv.conf` ଓ `/etc/hosts` ପଢ଼େ; Windows-ରେ `%SystemRoot%\System32\drivers\etc\hosts` ପଢ଼େ, ଏବଂ ସର୍ବଦା `localhost` ର ଲୁପ୍‌ବ୍ୟାକ୍ ପାଠ ଯୋଡ଼େ। ଫାଇଲ୍ ନାହିଁ ହେଲେ `127.0.0.1:53` ଓ ଖାଲି ଯାଣ୍ତ୍ରିକ-ଚାହାଣୀକୁ ପଛକୁ ଫେରେ, ସାଣ୍ଡବକ୍ସ ଓ Miri ପରିବେଶରେ ଗତି ସମାନ ରହେ।

## ଫାଇଲ୍ ବିନ୍ୟାସ

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` ଓ ସଂକ୍ଷିପ୍ତ ପଏଣ୍ଟର ରକ୍ଷା।
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` ଓ `load_system_cfg`।
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU ସ୍ଲଟ୍ ତାଲିକା ଓ ସଂଚାଳିତ ପ୍ରଶ୍ନାବଳୀ ସଂଯୋଗ।
- `src/resolver/`: `Resolver`, ଯାଣ୍ତ୍ରିକ ଲେଖାପାଞ୍ଚି, କେଶ, UDP ପ୍ରଶ୍ନ ଓ TCP ପଛକୁ ଫେରିବା ପାଇଁ ଦାୟୀ; `mod.rs` ସାଧାରଣ ଅବସ୍ଥା ଓ ଇକୋଟିଏ ପ୍ରଶ୍ନ ପ୍ରବେଶ-ଦ୍ୱାର, `future.rs` ତୟାର କିମ୍ବା ଅନିର୍ଣ୍ଣିତ ପ୍ରତ୍ୟାବର୍ତ୍ତନ ପ୍ରକାର, `udp.rs` ଓ `tcp.rs` ପ୍ରତ୍ୟେକ ସ୍ଥାନରେ ଦୁଇଟି ସ୍ଥାନାନ୍ତରଣ ପାଥ୍।
- `src/eyeball.rs`: ଅଞ୍ଚଳ ମିଶ୍ରଣ, ଦ୍ୱି-ଷ୍ଟାକ୍ ନିର୍ଦ୍ଧାରଣ ରେସ୍ ଓ ସଂଯୋଗ ରେସ୍।
- `examples/dns_resolve.rs`: ନିର୍ଦ୍ଧାରଣ, ଅଞ୍ଚଳ ମିଶ୍ରଣ ଓ ରେସ୍ ର ସମ୍ପୂର୍ଣ୍ଣ ପ୍ରଦର୍ଶନ।

## ବ୍ୟବହାର ଓ ଇଣ୍ଟରଫେସ୍

ନିମ୍ନରେ ସମ୍ପୂର୍ଣ୍ଣ ଚାଲିପାରନ୍ତୁ ଉଦାହରଣ `examples/dns_resolve.rs` ସହ ମେଳ ଖାଏ:

```rust
//! ଏକ ଦ୍ୱି-ସ୍ଟାକ ଡୋମେନ୍ ବିଶ୍ଳେଷଣ କରନ୍ତୁ ଓ ପ୍ରାପ୍ତ ପାଠଗୁଡ଼ିକ ପାଇଁ ରେସିଂ ଆରମ୍ଭ କରନ୍ତୁ।
//!
//! କାର୍ଯ୍ୟକ୍ରମ ନିର୍ଦ୍ଦିଷ୍ଟତା-ସ୍ମୃତି ପୃଷ୍ଠଭୂମିରେ ଚାଲେ: ଏକ ଟାସ୍କ ନାମ-ସର୍ଭର ଭୂମିକା ନେଉଛି, ବିଶ୍ଳେଷକ ସିମୁଲେଟେଡ୍
//! ନେଟୱର୍କ ମାଧ୍ୟମରେ ପ୍ରକୃତ ଡାଟାଗ୍ରାମ ପ୍ରସ୍ତାବ-ପ୍ରଦାନ କରେ, ଏକ୍ସେକ୍ୟୁଟର ସିମୁଲେଟେଡ୍ ଘଣ୍ଟୀ ପ୍ରଗତି କରେ। ତେଣୁ ପ୍ରଦର୍ଶିତ ପାଠ କ୍ରମ ଯେକୌଣସି
//! ପ୍ଲାଟଫର୍ମରେ ସମାନ।
//!
//! `--features tcp` ଅନ୍ କଲେ, ଉଦାହରଣଟି ଅତିରିକ୍ତ ଭାବେ [`hio_dns::connect_happy`] ଦ୍ୱାରା ବିଶ୍ଳେଷଣ
//! ଓ ସଂଯୋଗ ନିର୍ମାଣ କରେ: ଏହା ପ୍ରଥମେ TCP ଦ୍ୱାରା ତ୍ରୁଟି-ଚିହ୍ନ ଧରା UDP ପ୍ରତ୍ୟୁତ୍ତର ପୁନଃପ୍ରାୟାସ କରେ, ତାପସ୍ଥରେ ସମାନ ସଂଯୋଗ-ରେସିଂ ପ୍ରୟୋଗ କରେ।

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

/// ଉଦାହରଣ ସଂଯୋଗର ପୋର୍ଟ।
const PORT: u16 = 8080;
/// ଉଦାହରଣ ସର୍ଭର ପ୍ରତ୍ୟେକ ପ୍ରତ୍ୟୁତ୍ତରର TTL ଯାହା ଫେରାଏ।
const TTL: u32 = 60;

/// ଏକ ଅବଣ୍ଡଡ୍ ସ୍ଟ୍ରିମିଂ ସୋକେଟ୍ ଖୋଲି ନିୟନ୍ତ୍ରଣ ନେନ୍ତୁ।
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// ଲୁପ୍‌ବ୍ୟାକ୍ ଅସ୍ଥାୟୀ ପୋର୍ଟରେ ଏକ ଡାଟାଗ୍ରାମ ସୋକେଟ୍ ବାଣ୍ଡ କରନ୍ତୁ।
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// ପ୍ରତ୍ୟୁତ୍ତର ଚିହ୍ନ-ପଦାକ୍ତି ନିର୍ମାଣ କରନ୍ତୁ, ଇଚ୍ଛାକରମ ଭାବେ ତ୍ରୁଟି-ଚିହ୍ନ ସେଟ୍ କରନ୍ତୁ।
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` ର ପ୍ରଶ୍ନକୁ ପ୍ରତିଧ୍ୱନି କରନ୍ତୁ, ଏବଂ ଏକ ଲୁପ୍‌ବ୍ୟାକ୍ ପାଠ ଉତ୍ତର ସହିତ।
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // ପ୍ରଶ୍ନ-ଅନ୍ତରରେ EDNS0 OPT ପ୍ରତ୍ୟୁତ୍ତରରେ ପ୍ରତିଧ୍ୱନି ହୁଏ ନାହିଁ।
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

/// `A` ପାଇଁ `127.0.0.1` ଓ `AAAA` ପାଇଁ `::1` ଉତ୍ତର ଦେଉଛି, ଯାସ୍ଥେ ଚକ୍ର ବିହୀନ ହେବାରୁ।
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

## ନିର୍ଦ୍ଧାରଣ ମୋହର

`Resolver::resolve` ଯାଣ୍ତ୍ରିକ ଲେଖାପାଞ୍ଚି, TTL କେଶ, ଚାଲିଥିବା ମିଶ୍ରଣ, UDP ପ୍ରଶ୍ନ କ୍ରମରେ ମାନ ପ୍ରାପ୍ତ କରେ, ପ୍ରଶ୍ନ-ପ୍ରକାରର ପାଠ ଲେଖାପାଞ୍ଚି `AddrList` (`SmallVec<[IpAddr; 4]>`, ସାଧାରଣ ଏକ ରୁ ଚାରଟି ପାଢ଼ି ଘୋଡ଼ଣା ନ ନେଇ) ଫେରାଏ। ଡୋମେନ୍ ସମସ୍ତ ଛୋଟ-ଅକ୍ଷରେ ପରିଣତ ହୁଏ ଏବଂ ଅନ୍ତରର ଅନ୍ତିମ ଡଟ୍ ହଟାଏ; IP ଅବ୍ୟବହୂତ ନିଜକୁ ସିଧାକଡ଼ି ଫେରାଏ।

`Resolver::resolve_one` ସମାନ ଯାଣ୍ତ୍ରିକ ଲେଖାପାଞ୍ଚିର ସିଙ୍କ୍ରୋନସ୍ ଇକୋଟିଏ-ପାଢ଼ି ପ୍ରବେଷ-ସ୍ଥାନ: ନାମ ପୂର୍ବରୁ ସମାନ-ଆକୃତି, ଓ ଲେଖାପାଞ୍ଚି-ଆଇଟମ୍ କେବଳ ଇକୋଟିଏ ପ୍ରଶ୍ନ-ପରିବାର ପାଢ଼ି ମ୍ୟାପ୍ କଲେ ସିଧାକଡ଼ି `IpAddr` ଫେରାଏ, ଫ୍ୟୁଚର ନିର୍ମାଣ ନକରେ, ପ୍ରଜ୍ଞାପ୍ତ ଭାବେ କେବଳ ଇକୋଟିଏ ପାଢ଼ି ଆବଶ୍ୟକ ଥିବା କଲର ପାଇଁ ଉତ୍ତମ; ଅନ୍ୟ ସମସ୍ତ ପରିସ୍ଥାରେ `None` ଫେରାଏ, `resolve` କେଶ ଓ ନେଟୱର୍କ ଅନ୍ବେଷଣକୁ ଚାଲିବା ଦିଏ।

ଏହା `ResolveFuture` ଫେରାଏ: ଇକୋଟିଏ-ପାଢ଼ି ଯାଣ୍ତ୍ରିକ ଲେଖାପାଞ୍ଚି ମିଲ୍ଟ ନାମ ସମାନ-ଆକୃତିକୁ ଛାଡ଼େ, କେବଳ ଇକୋଟିଏ ପାଢ଼ି ସଂରକ୍ଷଣ କରେ ଏବଂ ପ୍ରଥମ ପୋଲିଂ ସମୟରେ ସଂକଳ୍ନ ଫେରାଏ, ଲେଖାପାଞ୍ଚି-ଆବେଦନ ଓ ଏହି ସଂକଳନ ଉଭୟ କଲର ମଧ୍ୟରେ ଇନଲାଇନ୍; କେଶ କିମ୍ବା ଅନ୍ୟ ଯାଣ୍ତ୍ରିକ ଲେଖାପାଞ୍ଚି ମିଲ୍ଟ ମଧ୍ୟ ପ୍ରଥମ ପୋଲିଂ ସମୟରେ ସିଧାକଡ଼ି ଫଳ ଦିଏ; କେବଳ ପ୍ରକୃତ ପ୍ରଶ୍ନ ଆରମ୍ଭରେ ବକ୍ସିଂ ଓ ସ୍ଥାନାନ୍ତରଣ ଖର୍ଚ୍ଚ ଓ ନେଟୱର୍କ ଅବସ୍ଥା-ଯନ୍ତ୍ରକୁ trait object ଭାବେ ବକ୍ସ କରାଯାଏ, ଭୂକ୍ତ୍ୟୁକ୍ତ ପ୍ରକାର ଅଭିବ୍ୟବହାରିକ ଭାବେ ଏହାର ବିଶେଷ ପ୍ରକାର-ପାରାମିଟର ବହନ କରେ ନାହିଁ।

`Resolver::resolve_auto` `tcp` ଫିଚର ଅନ୍ ଥିଲେ ଉପଲବ୍ଧ। ଏହା ପ୍ରଥମେ ସମାନ UDP ପାଥ୍ ଚାଲେ, ତ୍ରୁଟି-ଚିହ୍ନ ପ୍ରାପ୍ତ ହେଲେ ଆପେକ୍ଷିକ ଭାବେ TCP ପ୍ରଶ୍ନରେ ବଦଳାଏ, ଓ ପୂର୍ଣ୍ଣ ଫଳକୁ ସମାନ କେଶରେ ଲେଖେ; କର୍ଣେଲ୍ ଅତ୍ୟଧିକ ଡାଟାଗ୍ରାମକୁ ନିଜ ବୁଫରକୁ କାଟି, ତ୍ରୁଟି-ଚିହ୍ନ ନ ଥିଲେ ମଧ୍ୟ ବିଶ୍ଳେଷଣ-ହୋଇପାରାଉଥିବା ପ୍ରତ୍ୟୁତ୍ତର, ସମାନ ଭାବେ TCP ଦେଇଯାଏ।

`connect_happy` ମଧ୍ୟ `Resolver::resolve_auto` ଦ୍ୱାରା ଦ୍ୱି-ଷ୍ଟାକ୍ ଅଞ୍ଚଳ ନିର୍ଦ୍ଧାରଣ କରେ, ତେଣୁ ଛିଣ୍ଡିଆ UDP ପ୍ରତିକ୍ରିୟା ପ୍ରଥମେ TCP ରେ ପୂରଣ ହୁଏ, ପରେ ସଂଯୋଗ ରେସ୍‌ରେ ପ୍ରବେଶ କରେ।

`connect_happy_with` ହେଉଛି ସେହି ଫ୍ଲୋର ସାଧାରଣ ରୂପ: ରିଜୋଲଭର, ଡୋମେନ ଓ ପୋର୍ଟ ସହିତ, ଏହା `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` ମଧ୍ୟ ଗ୍ରହଣ କରେ, କଲର ନିଜେ ଯୋଗଯୋଗ କିପରି ସ୍ଥାପନ କରବେ ତା ନିର୍ଦ୍ଧାରଣ କରେ, ବିଜୟୀ ସହ ତାର ଅଡ୍ରେସ୍ ମିଳିତ ଭାବେ ପ୍ରତ୍ୟାବୃତ୍ତ ହୁଏ। `connect_happy` କେବଳ `NetCore` ଦ୍ୱାରା TCP ସ୍ଟ୍ରିମ୍ ଖୋଲି ନେଇବା ନିର୍ମିତ `dial`।

`Resolver<D, C = SystemClock>` ର କ୍ଲକ୍ ବଦଳାଇଯାଇପାରେ। `Resolver::new` ସିଷ୍ଟମ୍ କ୍ଲକ୍ ଓ ଡିଫଲ୍ଟ କେଶ୍ ବ୍ୟବହାର କରେ; `Resolver::with_cache` କଷ୍ଟମ୍ କ୍ଲକ୍ ସହିତ `Rc<DnsCache<C>>` ଗ୍ରହଣ କରେ, ଟେଷ୍ଟିଂ କିମ୍ବା ପୂର୍ବରୁ ଥିବା ଫଳାଫଳ ସେୟାର କରିବାରେ ସହଜ; `core`, `cfg` ଓ `cache` ଯଥାକ୍ରମେ ନେଟୱର୍କ୍ କୋର୍, କଣ୍ଫିଗ୍ ଓ କେଶ୍କୁ ବୋରୋ କରେ।

## ଇନକୋଡିଂ-ଡିକୋଡିଂ ମୋହର

`QType` `A`, `AAAA` କିମ୍ବା `TXT` ଦର୍ଶାଏ। `encode_query` କଲରର 1232 ବାଇଟ୍ ଆୟରରେ EDNS0 OPT ସହିତ ଏକ ପୁନରାବୃତ୍ତି ପ୍ରଶ୍ନ ଲେଖେ ଏବଂ ଦୈର୍ଘ୍ୟ ଫେରାଏ; `decode_reply` ଟ୍ରାକ୍ସନ-ସଂଖ୍ୟା, ପ୍ରତ୍ୟୁତ୍ତର-ଚିହ୍ନ ଓ ଚଘନ-ସୂଚକ ମୂଲ୍ୟାଙ୍କନ କରେ, ତ୍ରୁଟି-ଚିହ୍ନ, ସର୍ବାଧିକ TTL ଓ ପାଢ଼ି ରେକର୍ଡ ପ୍ରତ୍ୟାହାର କରେ। `decode_txt_li` ସମାନ ପ୍ରତିବେଦନର TXT ରେକର୍ଡ ବିଶ୍ଳେଷଣ କରେ।

## ସମ୍ବେଦନ ମୋହର

`DnsCfg` ନାମ ସର୍ଭର ତାଲିକା, ହୋଷ୍ଟ ମ୍ୟାପ୍, ଏକକ ଟାଇମ୍ଆଉଟ୍ ଏବଂ ପୁନଃଚେଷ୍ଟା ଚକ୍ର ସଂଖ୍ୟା ସଂରକ୍ଷଣ କରେ। ଡିଫଲ୍ଟ ଟାଇମ୍ଆଉଟ୍ 2 ସେକେଣ୍ଡ, ପୁନଃଚେଷ୍ଟା ଦୁଇ ଚକ୍ର। `with_host_map` ଯେକୌଣସି ମାନ ଗ୍ରହଣ କରେ ଯାହାକୁ `AddrList` ଭାବେ ପରିଣତ କରାଯାଇପାରେ; `HashMap<String, Vec<IpAddr>>` ଏବଂ `parse_host_file` ର ଫଳାଫଳ ଦୁଇଟି ସିଧାସଳଖ ପାସ୍ କରାଯାଇପାରେ।

`parse_resolv_conf` ଓ `parse_host_file` ଶୁଦ୍ଧ ପାଠ୍ୟ ବିଶ୍ଳେଷଣ କ୍ରିୟା, ଫାଇଲ୍ ପ୍ରଣାଳୀ ପ୍ରବେଶ କରେ ନାହିଁ। `load_system_cfg` ପ୍ଲଟଫର୍ମ ଫାଇଲ୍ ପଢ଼ି ସମ୍ବେଦନ ଭରଣ କରେ; ଫାଇଲ୍ ଅଭାବରେ ଲୁପବ୍ୟାକ୍ ସର୍ଭର ଓ ଖାଲି ହୋଷ୍ଟ୍ ତାଲିକା ରହେ।

## କ୍ୟାଶ୍ ମୋହର

`DnsCache<C = SystemClock>` `QueryKey` କୁ କି ଭାବେ ଅଡ୍ରେସ୍ ତାଲିକା ସଂରକ୍ଷିତ କରେ। `new` ସିଷ୍ଟମ୍ କ୍ଲକ୍ ବ୍ୟବହାର କରେ, `with_clock` କଷ୍ଟମ୍ କ୍ଲକ୍ ଗ୍ରହଣ କରେ; ଦୁଇଟି ହି ପୂର୍ବରୁ କୋର୍ କଣ୍ଟେକ୍ଷ୍ଟରେ ଥିଲେ `enable_reclaim` କୁଟାଏ 1 Hz ରିକୋମ୍ ହୁକ୍ ରେଜିଷ୍ଟର କରେ। ହୁକ୍ `hio_exec::WeakReclaim` ମାଧ୍ୟମରେ ଟିକ୍ସ୍ଟ ରେଫରେନ୍ସ ଧରି ରଖେ, କେଶ୍‌ର ଜୀବନକାଳ ବର୍ଦ୍ଧିତ ନକରେ, `Drop` ସମୟରେ ଅପରେଜିଷ୍ଟର ହୁଏ। `insert` ସେକେଣ୍ଡ-ସ୍ତରୀୟ TTLରେ ଲେଖେ, `get` ପଢ଼ି LRU କ୍ରମ ଅଦାଉର କରେ, `evict_expired` ତୁରନ୍ତ ସମୟକ୍ରାନ୍ତ ଇଣ୍ଟ୍ରିମୁ ଡାଲ୍ କରେ; `now_ns`, `len` ଓ `is_empty` ପର୍ଯ୍ୟବେକ୍ଷଣ ପାଇଁ ବ୍ୟବହୃତ।

## ରେସ୍ ମୋହର

`interleave_addr_li` IPv6, IPv4 ବିକଳପରେ ଲକ୍ଷ୍ୟ ଅଞ୍ଚଳ ତାଲିକା ଉତ୍ପାଦନ କରେ।

`race_resolve` ଦୁଇଟି ଆଡ୍ରେସ୍ ପରିବାରକୁ ସମାନ୍ତରାଳ ଭାବେ ରିଜୋଲଭ୍ କରେ। `A` ପ୍ରଥମେ ଆସିଲେ `AAAA` କୁ 50 ମିଲିସେକେଣ୍ଡ ପଛୁଆ ସମୟ ମିଳେ; `AAAA` ପ୍ରଥମେ ଆସିଲେ `A` ଜାରିତ ରହେ, IPv4 ଫଲବ୍ୟାକ୍ ତାଲିକା ରଖାଯାଏ। `tcp` ଫିଚର ଉନ୍ମୁକ୍ତ କଲେ `race_resolve_auto` ମଧ୍ୟ ପ୍ରଦାନ କରାଯାଏ, ଯାହା UDP ଟ୍ରଙ୍କେସନ୍ ହେଲେ ସ୍ୱୟଂଚାଳିତ ଭାବେ TCP କ୍ୱେରିକୁ ଫଲବ୍ୟାକ୍ କରେ।

`race_connect` ନିର୍ଦ୍ଦିଷ୍ଟ ଅନ୍ତରରେ ଗୋଟିଏ ପରେ ଗୋଟିଏ ସଂଯୋଗ ପ୍ରୟାସ ଆରମ୍ଭ କରେ, ପ୍ରଥମ ସଫଳ ଫଳାଫଳ ଫେରିବା ପରେ ଅବଶିଷ୍ଟ ଟାସ୍କ୍ ବତିଲ୍ ହୁଏ।

`connect_happy_with` `tcp` ଫିଚର ଆନ୍ କଲେ ଉପଲବ୍ଧ, ରିଜୋଲଭସନ୍, ଅଡ୍ରେସ୍ ଇଣ୍ଟରଲିଭିଂ ଓ ଯୋଗଯୋଗ ରେସ୍‌କୁ ଏକତ୍ରୀକରଣ କରି ଏକ କଲରେ ପରିଣତ କରେ, କଲର `dial` ପ୍ରଦାନ କରେ, ବିଜୟୀ ଯୋଗଯୋଗ ଓ ପିୟର ଅଡ୍ରେସ୍ ପ୍ରତ୍ୟାବୃତ୍ତ ହୁଏ। `connect_happy` ଏହାର ନିର୍ମିତ TCP ଭର୍ସନ୍, ସିଧାସଳଖ `D::Sock` ପ୍ରତ୍ୟାବୃତ୍ତ କରେ।

## କାର୍ଯ୍ୟଦକ୍ଷତା ମୂଲ୍ୟାଙ୍କନ ବିବରଣୀ

${ ./bench/detail.md }
