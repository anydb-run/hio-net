# hio_dns

hio ၏ DNS ချဉ်ချွတ်လွှာ။ တစ်ဦးတည်းသော async runtime ထဲတွင် domain name query ကို ဆုံးဖြတ်ပြီး `getaddrinfo` အလားတရား sync blocking call များကို thread pool ထဲ ပစ်ချမအပ်တော့။ socket များမှာ [hio_net](https://docs.rs/hio_net) က ဖြစ်ပြီး၊ receive/send driver contract မှာ [hio_trait](https://docs.rs/hio_trait) က ဖြစ်သည်။

Query message များကို fixed stack buffer တွင် ရေးသားပြီး response များကို မူလ message ပေါ်တွင် ဖတ်ရှုသည်။ ဖြေရှင်းရလဒ်များကို TTL အရ core အတွင်း cache ပြုလုပ်ပြီး၊ အမည်တူ concurrent query များသည် network message ကို တစ်ကြိမ်သာ ပေးပို့သည်။ Dual-stack domain များကို RFC 8305 အရ `A` နှင့် `AAAA` ကို ပြိုင်ဆိုင်ဖြေရှင်းပြီး၊ interleaved address list ဖြင့် racing connection တွင် ဦးတည်သည်။

UDP ဖြင့်သာ လမ်းကြောင်းဝင်တယ်။ `tcp` feature ဖွင့်တင်ပြီးမှ `resolve_auto`၊ `connect_happy` နဲ့ `connect_happy_with` တို့ ထပ်ထည့်ပြီး၊ truncated response တွေကို TCP query အလိုအလျောက် ပြောင်းတယ်။

## စွမ်းဆောင်ရည် စမ်းသပ်

${ ./bench.md }

## အဓိက လက္ခဏာများ

- Heap မလိုတော့ဘဲ encode/decode - `encode_query` သည် question ကို 1232 byte stack array ထဲ ရေးပြီး EDNS0 OPT record ဖြင့် 1232 byte UDP payload ကို ကြေညာသည်။ `decode_reply` သည် in-place တွင် response ကို ဖတ်ပြီး OPT ကို ချော်ဖြတ်သည်။ Compression pointer က နောက်သို့ jump လုပ်ရန်သာ ခွင့်ပြုပြီး၊ jump အရေအတွက်၊ target boundary နှင့် name length တို့၏ အထိန်းအလှည့်ရှိသည်။ ကျွန်တော့သူ loop pointer များအတွက် `PointerLoop` သို့မဟုတ် `MalformedPkt` ကို ရရှိမည်။
- Compact TTL cache: fixed capacity doubly-linked LRU၊ slot များကို free list မှ reutilization ပြုလုပ်ပြီး၊ cache limit သို့ ရောက်လျှင် မတိုးတက်တော့။ Entry တစ်ခုချင်းစီသည် absolute expiration time ကို မှတ်တမ်းတင်ပြီး၊ 1 Hz reclamation hook သည် expired entry များကို ဖယ်ရှားပေးသည်။
- In-flight query coalescing: `(domain, type)` တူသော concurrent query များသည် `Notify` တစ်ခုကို share ပြီး၊ ပထမ caller သာ network ကို access ပြုလုပ်ကာ ကျန် caller များသည် wakeup ဖြစ်ပြီးနောက် တူညီသော result ကို ဖတ်ရှုသည်။ Leader ကို cancel ပြုလုပ်လျှင် timeout result ကို သတင်းပို့ပြီး၊ ပြီးမှလာသူများ မတစ်စေ့မပျက် suspend ဖြစ်သွားမည်မဟုတ်ပါ။
- Dual-stack race - `AAAA` နှင့် `A` ကို ပထမစစ်ဆေး။ `A` ပထမရလျှင် `AAAA` အတွက် 50 ms catch-up time，`AAAA` ပထမရလျှင် `A` ကို ဆက်စစ်ဆေးသည်၊ အဘယ်ကြောင့်ဆိုလျှင် IPv6 အားလုံး fail ဖြစ်သည့်အခါ IPv4 list သာ fallback ဖြစ်သောကြောင့်။ ဘယ် family fail သို့မဟုတ် empty ဖြစ်လျှင် အခြား family ကို သူ့ query timeout တိုင် မျှော်စောင့်သည်၊ family တစ်ခုတည်း fail ဖြစ်ခြင်းကြောင့် မသိမ်းမဟုတ်။ Connect လုပ်ချိန်တွင် IPv6၊ IPv4 ကို လှည့်လှယ် order တွင် တန်းစီပြီး 250 ms interval ဖြင့် စတင်စစ်ဆေးသည်။ In-flight attempt တစ်ခုတည်း fail ဖြစ်သည့်အခါ အနောက်တစ်ခုက address ကို ချက်ချင်း စတင်သည်၊ ပထမ successful connection က remaining tasks အားလုံးကို cancel လုပ်ပြီး socket များကို reclaim လုပ်သည်။
- UDP နှင့် TCP path နှစ်ခု - Normal response များသည် UDP ဖြင့်သွားပြီး，nameserver socket များနှင့် receive buffer များကို server အလိုက် reuse လုပ်သည်။ `tcp` feature ကို enable လုပ်ပြီး driver သည် `TcpDriver` ကို implement လုပ်ထားပါက truncated flag ပါသော response များသည် 2-byte length prefix ပါသော TCP query သို့ အလိုအလျောက် ပြောင်းလဲမည်။
- System configuration - `load_system_cfg` သည် Unix တွင် `/etc/resolv.conf` နှင့် `/etc/hosts` ကို ဖတ်သည်။ Windows တွင် `%SystemRoot%\System32\drivers\etc\hosts` ကို ဖတ်ပြီး `localhost` loopback address ကို အမြဲ ထည့်သွင်းသည်။ File မရှိပါက `127.0.0.1:53` နှင့် empty host table သို့ fallback လုပ်ပြီး，sandbox နှင့် Miri environment တွင် conduct တူညီသည်။

## File layout

- `src/codec.rs`: `QType`၊ `encode_query`၊ `decode_reply`၊ `DnsReply` နှင့် compressed pointer protection။
- `src/conf.rs`: `DnsCfg`၊ `parse_resolv_conf`၊ `parse_host_file` နှင့် `load_system_cfg`။
- `src/cache.rs`: `DnsCache`၊ `QueryKey`၊ LRU slot table နှင့် in-flight query coalescing။
- `src/resolver/` - `Resolver`၊ host table，cache，UDP query နှင့် TCP fallback ကို တာဝန်ယူသည်။ `mod.rs` မှာ shared state နှင့် single query entry point၊ `future.rs` မှာ ready or pending return type၊ `udp.rs` နှင့် `tcp.rs` များမှာ transport path နှစ်ခု။
- `src/eyeball.rs`: address interleaving၊ dual-stack resolution racing နှင့် connection racing။
- `examples/dns_resolve.rs`: complete demo – resolution၊ address interleaving နှင့် racing။

## အသုံးပြုမှုနှင့် အင်တာဖေ့စ်

အောက်ပါ complete runnable example သည် `examples/dns_resolve.rs` ကို လိုက်လျောညီထွေစွာ ကိုယ်စားပြုသည်:

```rust
//! Dual-stack domain name ကို query လုပ်ပြီး ရရှိသော address များအတွက် race စတင်သည်။
//!
//! Program သည် deterministic memory backend ပေါ်တွင် ကာမည်ရှိသည် - task တစ်ခုက nameserver ကို နှုန်း，resolver သည် simulated
//! network ကို ကိုယ်စားပြုပြီး real datagram များကို ပေးခံ，executor သည် simulated clock ကို တိုးသည်။ ထို့ကြောင့် ပထမမိတ်သုံးသော address order သည်
//! ဘယ် platform တွင်မဆို တူညီသည်။
//!
//! `--features tcp` ကို enable လုပ်လျှင်，example သည် [`hio_dns::connect_happy`] ကို အသုံးပြု
//! ချိတ်ဆက်ပြီး race လုပ်မည် - TCP ဖြင့် truncated UDP response ကို retry လုပ်ပြီး，identical connect race ကို apply လုပ်မည်။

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

/// နမူနာ ဆက်သွယ်မှုအတွက် ပို့။
const PORT: u16 = 8080;
/// Example server response တစ်ခုတိုင်းအတွက် TTL။
const TTL: u32 = 60;

/// Bound မဟုတ်သော stream socket ကို open လုပ်ပြီး take over လုပ်သည်။
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Loopback ephemeral port ပေါ်တွင် datagram socket ကို bind လုပ်သည်။
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Response flag word ကို construct လုပ်ပြီး truncated flag ကို optional set လုပ်နိုင်သည်။
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query` ၏ question ကို echo လုပ်ပြီး loopback address answer တစ်ခု တိုက်ပေးသည်။
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Query ကုန်တွန်း EDNS0 OPT ကို response တွင် echo မလုပ်။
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

/// `A` အတွက် `127.0.0.1`，`AAAA` အတွက် `::1` ကို answer လုပ်သည် - loop discard မတိုင်မီ။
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

## Resolution interface

`Resolver::resolve` သည် host table၊ TTL cache၊ in-flight dedup၊ UDP query အစဉ်ဖြင့် ငွေတောင်းပြီး，request type အလိုက် address list `AddrList`（`SmallVec<[IpAddr; 4]>`，ယေဘုယျ 1-4 address များအတွက် heap မသုံးရ）ကို return လုပ်သည်။ Domain name များကို lowercase သို့ ပြောင်းပြီး trailing dot ကို ဖျက်သည်။ IP literal များကို ပုံမှန်အတိုင်း return လုပ်သည်။

`Resolver::resolve_one` သည် တူညီသော host table ၏ sync single-address probe ဖြစ်သည်：name က normalized ဖြစ်ပြီး entry သည် request family address တစ်ခုတည်းကို map ဖြစ်ပါက `IpAddr` ကို return လုပ်ပြီး，future မconstruct，known single-address-ရန်စိတ်၌ရှိသူ caller များအတွက် ချစ်ခင်သည်။ အခြား situation များတွင် `None` ကို return လုပ်ပြီး `resolve` က cache နှင့် network ကို ဆက်စစ်ဆေးမည်။

၎င်းသည် `ResolveFuture` ကို return လုပ်သည်：single-address host table hit တွင် name normalization ကို ချော်ဖြတ်ပြီး，single address ကို သိမ်းထားကာ first poll တွင် assemble လုပ်၍ return，lookup နှင့် assembly နှစ်ခုလုံးကို caller ထဲ inline လုပ်သည်။ Cache သို့မဟုတ် အခြား host table hit များတွင်လည်း first poll တွင် နီးစပ်စွာ result ပေးသည်။ Query ကို တကယ်ပြုလုပ်သည့်အခါသာ boxing နှင့် transport cost ကို ကျန်သိမ်းရပြီး，network state machine သည် trait object ဖြင့် box လုပ်ပြီး，future type သည် concrete type parameter ကို မပါတော့။

`Resolver::resolve_auto` သည် `tcp` feature ကို enable လုပ်ထားပါက သုံးနိုင်သည်။ ပထမ UDP path ကို ဖြတ်သန်းပြီး truncated flag ရသည့်အခါ TCP query သို့ အလိုအလျောက် ပြောင်းလဲကာ complete result ကို တူညီသော cache ထဲ ဖြည့်သည်။ Kernel က oversized datagram ကို သူ့ buffer သို့ ချိတ်ပြီး truncated flag မပါသော်လည်း parse မရသော response များလည်း TCP သို့ ပြောင်းလဲမည်။

`connect_happy` သည်လည်း `Resolver::resolve_auto` မှသော dual-stack address resolution ကို ကျော်ဖြတ်သဖြင့်၊ truncated UDP response များသည် TCP ကို ချက်ချင်း ဖြည့်ဆည်းသွားပြီး connection racing သို့ ဝင်သည်။

`connect_happy_with` က ဒီ process ရဲ့ generic form ပဲ—resolver၊ domain နဲ့ port အပြင် `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` ကိုလည်း receive လုပ်ပြီး၊ connection ဘယ်လိုတက်မယ် ဆိုတာ caller ကိုယ်တိုင် ချုပ်တယ်၊ winner ကို သူ့ address နဲ့အတူ return လုပ်တယ်။ `connect_happy` က `NetCore` နဲ့ TCP stream ဖွင့်ပြီး take over လုပ်တဲ့ built-in `dial` ပဲ။

`Resolver<D, C = SystemClock>` ရဲ့ clock က replace လုပ်လို့ရတယ်။ `Resolver::new` က system clock နဲ့ default cache သုံးတယ်။ `Resolver::with_cache` က custom clock ရှိတဲ့ `Rc<DnsCache<C>>` ကို receive လုပ်ပြီး၊ test လုပ်ရအခါ ဒါမှမဟုတ် ရှိပြီးသား results ကို share လုပ်ရအခါ အသက်သုံးတယ်။ `core`၊ `cfg` နဲ့ `cache` တွေက network core၊ config နဲ့ cache တွေကို အသီးသီး borrow လုပ်တယ်။

## Encode/Decode အင်တာဖေ့စ်

`QType` သည် `A`，`AAAA` သို့မဟုတ် `TXT` ကို ကိုယ်စားပြုသည်။`encode_query` သည် caller ၏ 1232 byte array ထဲတွင် EDNS0 OPT ပါသော recursive query တစ်ခုကို ရေးပြီး length ကို return လုပ်သည်။`decode_reply` သည် transaction ID，response flag နှင့် compression pointer များကို verify လုပ်ပြီး，truncated flag，minimum TTL နှင့် address record များကို extract လုပ်သည်။`decode_txt_li` သည် တူညီသော message ကို TXT record များအတွက် parse လုပ်သည်။

## Configuration interface

`DnsCfg` သည် နာမည်ဆာဗာ စာရင်း၊ ဟော့စ်တဇယား၊ တစ်ကြိမ်ချိန်မီပြီးနှင့် ပြန်လည်စမ်းသပ် အကြိမ်ရေကို သိမ်းဆည်းထားသည်။ အချိန်မီပြီး default ၂ စက္ကန့်၊ ပြန်လည်စမ်းသပ် ၂ အကြိမ်ဖြစ်သည်။ `with_host_map` သည် `AddrList` သို့ ပြောင်းလဲနိုင်သော ဘယ်တန်ဖိုးကိုမဆို လက်ခံပြီး၊ `HashMap<String, Vec<IpAddr>>` နှင့် `parse_host_file` ရလဒ်များကို တိုက်ရိုက် ထည့်သွင်းနိုင်သည်။

`parse_resolv_conf` နှင့် `parse_host_file` များသည် pure text parsing function များဖြစ်ပြီး၊ file system ကို access မပြုလုပ်ပါ။ `load_system_cfg` သည် platform file များကို ဖတ်ရှုကာ configuration တွင် ဖည့်သွင်းပေးသည်။ File မရှိပါက loopback server နှင့် empty host table ကို ထိန်းသိမ်းသည်။

## Cache interface

`DnsCache<C = SystemClock>` က `QueryKey` ကို key တာနဲ့ address list တွေကို store လုပ်တယ်။ `new` က system clock သုံးတယ်၊ `with_clock` က custom clock ကို receive လုပ်တယ်။ နှစ်လုံးစလုံးက core context ထဲ ပြုပြီးရင် `enable_reclaim` ကို call လို့ reclaim hook (1 Hz) register လုပ်တယ်။ hook က `hio_exec::WeakReclaim` နဲ့ weak reference hold လုပ်ထားတာဖြစ်လို့ cache lifetime ကို မရှည်အောင်ဘူး၊ `Drop` ပဲ unregister လုပ်တယ်။ `insert` က second-level TTL နဲ့ write လုပ်တယ်၊ `get` က read လုပ်ပြီး LRU order ကို refresh လုပ်တယ်၊ `evict_expired` က expired entries တွေကို အခိုက်အတန့် မရှိဘဲ ဖြည်းရှင်းတယ်။ `now_ns`၊ `len` နဲ့ `is_empty` တွေက observe လုပ်ရတာအတွက် သုံးတယ်။

## Racing interface

`interleave_addr_li` သည် IPv6၊ IPv4 ဖြင့် target address list ကို generate ပြုလုပ်သည်။

`race_resolve` သည် IP မျိုးနွယ်နှစ်မျိုး၏ လိပ်စာများကို တစ်ပြိုင်နက် ဖတ်ရှုသည်။ `A` ပထမဆုံး ရောက်လျှင် `AAAA` ကို ၅၀ မီလီစက္ကန့် catch-up ချိန် ပေးသည်။ `AAAA` ပထမဆုံး ရောက်လျှင် `A` ကို ဆက်လက် လုပ်ဆောင်ပြီး IPv4 fallback စာရင်းကို ထိန်းသိမ်းထားသည်။ `tcp` feature ကို ဖွင့်လိုက်ပါက `race_resolve_auto` ကိုလည်း ပံ့ပေးပြီး၊ UDP truncation ဖြစ်သောအခါ TCP query သို့ အလိုအလျောက် ပြောင်းလဲသည်။

`race_connect` သည် ပေးထားသော interval ဖြင့် connection attempt များကို တစ်ခုချင်းစီ စတင်ပြီး၊ ပထမအောင်မြင်သော result ပြန်လာမှ ကျန် tasks များကို cancel ပြုလုပ်သည်။

`connect_happy_with` က `tcp` feature ဖွင့်တင်ပြီးမှ use လုပ်လို့ရတယ်၊ resolve၊ address interleaving နဲ့ connection racing တွေကို call တစ်ခါထဲ ပေါင်းစပ်လိုက်ပြီး caller က `dial` ကို ပေးတဲ့ပုံ၊ return မှာ winner ဖြစ်တဲ့ connection နဲ့ peer address ပါတယ်။ `connect_happy` က သူ့ built-in TCP version ပဲ၊ `D::Sock` ကို တိုက်ရိုက် return လုပ်တယ်။

## စွမ်းဆောင်ရည် စမ်းသပ် အသေးစိတ်

${ ./bench/detail.md }
