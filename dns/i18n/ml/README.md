# hio_dns

hio യുടെ DNS റിസോല്യൂഷൻ തലം. സിംഗിൾ-കോർ അസിംക്രൗണസ് റൗണ്ട്ടൈമിൽ ഡൊമെയ്ൻ നാമ കവയറിംഗ് പൂർത്തീകരിക്കുന്നു; `getaddrinfo` പോലുള്ള സിംക്രൗണസ് ബ്ലോക്കിംഗ് കോളുകൾ ത്രെഡ് പൂളിലേക്ക് കൈമാറുന്നില്ല. സോക്കറ്റുകൾ [hio_net](https://docs.rs/hio_net)ൽ നിന്ന്; അയക്കൽ-പിരിച്ച് ഡ്രൈവർ ചുമതല [hio_trait](https://docs.rs/hio_trait)ൽ നിന്ന്.

ക്വറി പാക്കറ്റുകൾ നിശ്ചിത സ്റ്റാക്ക് ബഫറിൽ എഴുതി; മറുപടി ആ പാക്കറ്റിൽ തന്നെ പാർസുചെയ്യുന്നു. ഫലങ്ങൾ TTL അടിസ്ഥാനത്തിൽ കോർ-കെഷിൽ സേവിക്കുന്നു; ഒരേ ഡൊമെയ്ൻ പേരിന്റെ സമാന്തര റിക്കവാസ്റ്റുകൾക്ക് ഒരു നെറ്റ്വർക്ക് പാക്കറ്റ് മാത്രം അയക്കുന്നു. ഡുവൽ-സ്റ്റാക്ക് ഡൊമെയ്നുകൾ RFC 8305 പ്രകാരം `A` യും `AAAA` യും സമാന്തരമായി പരിഹരിച്ച്, ഇന്റർലീവ് ചെയ്ത അഡ്രസ്സ് ലിസ്റ്റ് ഉപയോഗിച്ച് കോൺഷൻ റേസിംഗ് നടത്തുന്നു.

ഡീഫോൾട്ടായി UDP മാത്രം ഉപയോഗിക്കുന്നു. `tcp` ഫീച്ചർ പ്രവർത്തനപെടുത്തുമ്പോൾ `resolve_auto`, `connect_happy`, `connect_happy_with` എന്നിവ ചേർക്കപ്പെടുന്നു; ഛേദിത ഉത്തരങ്ങൾ സ്വയം TCP ചോദ്യങ്ങളായി മാറ്റപ്പെടുന്നു.

## പ്രകട്വത മൂല്യനിർണയം

${ ./bench.md }

## പ്രധാന സ്വഭാവങ്ങൾ

- ഹീപ്പ്-മുക്ത എൻകോഡിംഗ്/ഡികോഡിംഗ്: `encode_query` ചോദ്യങ്ങൾ 1232 ബൈറ്റ് സ്റ്റാക്ക് അറേയിൽ എഴുതി, EDNS0 OPT റെക്കോർഡ് 1232 ബൈറ്റ് UDP പേലോഡ് പ്രഖ്യാപിക്കുന്നു; `decode_reply` പ്രതികരണം സ്ഥാനത്ത് വായിച്ച് OPT ഒഴിവാക്കുന്നു. അമർച്ചാ പോയ്യന്ററുകൾക്ക് കർശനമായ പിൻപോട്ട് ജംപ്പുകൾ മാത്രം അനുവദിച്ചിരിക്കുന്നു; ജംപ്പ് എണ്ണം, ലക്ഷ്യം അതിർത്തി, പേര് നീളം എന്നിവയെല്ലാം പരിമിതമാണ്; ദുഷ്ട ലൂപ്പ് പോയ്യന്ററുകൾക്ക് `PointerLoop` അല്ലെങ്കിൽ `MalformedPkt` ലഭിക്കും.
- കംപാക്ട് TTL കെഷ്: നിശ്ചിത മേലക്കൊള്ളമുള്ള ഡുവൽ-ലിങ്ക് LRU; സ്ലോട്ടുകൾ ഫ്രീ ലിസ്റ്റ് നിന്ന് പുനരുപയോഗിക്കുന്നു; കെഷ് പരിധി കടന്നാൽ വളരുന്നില്ല. ഓരോ എൻട്രിയും നിർദ്ദിഷ്ട എക്സ്പയർ മേഖല രേഖപ്പെടുത്തുന്നു; 1 Hz റികലിംഗ് ഹൂക്ക് എക്സ്പയർഡ് എൻട്രികൾ ഉൾക്കൊള്ളും.
- ഇൻ-ഫ്ലൈറ്റ് ക്വറി മർജിംഗ്: ഒരേ `(ഡൊമെയ്ൻ, ടൈപ്പ്)` യുടെ സമാന്തര റിക്കവാസ്റ്റുകൾ ഒരു `Notify` പങ്കിടുന്നു; ആദ്യത്തെ വിളിക്കുന്നവർ മാത്രമേ നെറ്റ്വർക്കിലേക്ക് പോകൂ, ബാക്കികൾ വെക്കണുപിന്നെ സമാന ഫലം വായിക്കുന്നു. ലീഡർ റദ്ദാക്കിയാൽ ടൈംഔട്ട് ഫലം പ്രസിദ്ധീകരിക്കും; വൈകി എത്തുന്നവർ എന്നും തടഞ്ഞുനിൽക്കില്ല.
- ഡുവൽ-സ്റ്റാക്ക് റേസിംഗ്: `AAAA` ഉം `A` ഉം ഒരേസമയം ചോദിക്കുന്നു. `A` ആദ്യം വിജയമാകുമ്പോൾ `AAAA`-ന് 50 മില്ലിസെക്കൻഡ് പിടിച്ചെത്താൻ സമയം നൽകുന്നു; `AAAA` ആദ്യം വിജയമാകുമ്പോൾ `A` തുടർന്ന് ചോദിക്കുന്നു, എല്ലാ IPv6 ശ്രമങ്ങളും പരാജയപ്പെട്ടാൽ IPv4 ലിസ്റ്റ് മാത്രം ബാക്ക്ഫാൾ ആയി ഉപയോഗിക്കാൻ കഴിയുന്നതുകൊണ്ട്. ഒരു ഫാമിലി പരാജയപ്പെടുതോ ശൂന്യമാണോ എങ്കിൽ മറ്റേ ഫാമിലി സ്വന്തം ചോദ്യം ടൈംഔട്ട് വരെ തുടരുന്നു, ഒറ്റ ഫാമിലി പരാജയത്തിൽ ആദ്യമെ വിപരീതീകരിക്കില്ല. കണക്ഷൻ സ്ഥാപനത്തിൽ IPv6, IPv4 വരയ്ച്ച് ക്രമീകരിച്ച് 250 മില്ലിസെക്കൻഡ് ഇടവേവലിൽ ശ്രമങ്ങൾ തുടങ്ങുന്നു; ഒരേയൊരു in-flight ശ്രമം പരാജയപ്പെടുമ്പോൾ തൽക്ഷണം അടുത്ത വിലാസം തുടങ്ങുന്നു; ആദ്യ വിജയകരമായ കണക്ഷൻ എല്ലാ പരാജയം ടാസ്കുകളും റദ്ദാക്കി അവയുടെ സോക്കറ്റുകൾ തിരിച്ചുപിടിക്കുന്നു.
- UDP, TCP എന്ന രണ്ട് പാതകൾ: സാധാരണ പ്രതികരണങ്ങൾ UDP-ലൂടെ പോകുന്നു; നെയ്ം സെർവർ സോക്കറ്റും സ്വീകരണ ബഫറും സെർവർ പ്രതികാര്യമായി പുനർഉപയോഗിക്കുന്നു; `tcp` ഫീച്ചർ ഓൺ ചെയ്ത് ഡ്രൈവർ `TcpDriver` പ്രാക്തികമാക്കുമ്പോൾ, ട്രഞ്ക്കേഷൻ ഫ്ലാഗ് ഉള്ള പ്രതികരണങ്ങൾ സവിധമായി രണ്ട്-ബൈറ്റ് നീളം-പ്രീഫക്സ് TCP ചോദ്യമായി മാറ്റുന്നു.
- സിസ്റ്റം കോൺഫിഗറേഷൻ: `load_system_cfg` Unix-ൽ `/etc/resolv.conf` ഉം `/etc/hosts` ഉം വായിക്കുന്നു; Windows-ൽ `%SystemRoot%\System32\drivers\etc\hosts` വായിക്കുന്നു, എപ്പോഴും `localhost` ലൂപ്പ്‌ബാക്ക് വിലാസം ചേർക്കുന്നു. ഫയൽ ഇല്ലെങ്കിൽ `127.0.0.1:53`-ലേക്കും ശൂന്യ ഹോസ്റ്റ് ടേബിളിലേക്കും തിരിച്ചുപോകുന്നു; സാൻഡ്ബോക്സ്, Miri പരിസരങ്ങളിൽ പെരുമാറ്റം ഒരേപോലെ.

## ഫയൽ ഘടന

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` എന്നിവയും കോംപ്രസ്ഡ് പോയ്ന്റർ പ്രതിരോധവും.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` എന്നിവയും `load_system_cfg` ഉം.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU സ്ലോട്ട് ടെബിളും ഇൻ-ഫ്ലൈറ്റ് ക്വറി മർജിംഗും.
- `src/resolver/`: `Resolver` — ഹോസ്റ്റ് ടേബിൾ, കാഷ്, UDP ചോദ്യം, TCP ബാക്ക്ഫാൾ എന്നിവയുടെ ചുമതല; `mod.rs` — പൊതു അവസ്ഥയും ഒറ്റ ചോദ്യം പ്രവേശനവും; `future.rs` — റെഡി അല്ലെങ്കിൽ പിൻഡിംഗ് തിരിച്ചുകൊടുപ്പ് രീതി; `udp.rs`, `tcp.rs` — രണ്ട് കടത്തിനുള്ളിൽ പാതകൾ.
- `src/eyeball.rs`: അഡ്രസ്സ് ഇന്റർലീവിംഗ്, ഡുവൽ-സ്റ്റാക്ക് റിസോളുഷൻ റേസിംഗ്, കോൺഷൻ റേസിംഗ്.
- `examples/dns_resolve.rs`: റിസോളുഷൻ, അഡ്രസ്സ് ഇന്റർലീവിംഗ്, റേസിംഗ് എന്നിവയുടെ പൂർണ്ണ പ്രാക്ടിക്കൽ.

## ഉപയോഗവും ഇന്റർഫേസും

താഴെ പറയുന്ന പൂർണ്ണമായി പ്രവർത്തിക്കുന്ന ഉദാഹരണം `examples/dns_resolve.rs` ന്റെ സമാനമാണ്:

```rust
//! ഡുവൽ-സ്റ്റാക്ക് ഡൊമെയ്ൻ നാമം റിസോൾവ് ചെയ്ത് ലഭിക്കുന്ന വിലാസങ്ങളിൽ റേസ് നടത്തുന്നു.
//!
//! പ്രോഗ്രാം ഡിറ്റെർമിനിസ്റ്റിക് മെമറി ബാക്ക്എൻഡിൽ പ്രവർത്തിക്കുന്നു: ഒരു ടാസ്ക്ക് നെയ്ം സെർവർ ആയി പ്രവർത്തിച്ച്, റിസോൾവർ സിമുലേറ്റഡ്
//! നെറ്റ്‌വർക്ക് വഴി യഥാർത്ഥ ഡാറ്റാഗ്രാമുകൾ അയക്കുന്നു/സ്വീകരിക്കുന്നു, എക്സിക്യൂട്ടർ സിമുലേറ്റഡ് ക്ലോക്ക് ഹ്രസ്വമാക്കുന്നു. അതുകൊണ്ട് ഓരോ
//! പ്ലാറ്റ്ഫോമിലും അച്ചിടുന്ന വിലാസ ക്രമം ഒരേപോലെ.
//!
//! `--features tcp` ഓൺ ചെയ്താൽ, ഉദാഹരണം [`hio_dns::connect_happy`] വഴി റിസോൾവ്
//! ചെയ്ത് കണക്ട് ചെയ്യുന്നു: ആദ്യം TCP-ൽ ട്രഞ്ക്കഡ് UDP പ്രതികരണം പുനഃപരിശോധിക്കുന്നു, പിന്നെ സമാനമായ കണക്ഷൻ റേസ് പ്രയോഗിക്കുന്നു.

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

/// ഉദാഹരണ കണക്ഷൻ പോർട്ട്.
const PORT: u16 = 8080;
/// ഉദാഹരണ സെർവർ ഓരോ പ്രതികരണത്തിനും നൽകുന്ന TTL.
const TTL: u32 = 60;

/// ബൈൻഡ് ചെയ്യാത്ത ഒരു ഫ്ലോ സോക്കറ്റ് തുറന്ന് കൈക്കലാക്കുന്നു.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// ലൂപ്പ്‌ബാക്ക് ടെംപ് വിലാസത്തിൽ ഒരു ഡാറ്റാഗ്രാം സോക്കറ്റ് ബൈൻഡ് ചെയ്യുന്നു.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// പ്രതികരണ ഫ്ലാഗ് വാക്ക് നിർമ്മിക്കുന്നു; ഓപ്ഷനൽ ട്രഞ്ക്കേഷൻ ഫ്ലാഗ് സെറ്റ് ചെയ്യാം.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// `query`-ന്റെ ചോദ്യം ഉപമിച്ച്, ഒരു ലൂപ്പ്‌ബാക്ക് വിലാസ ഉത്തരം ചേർത്ത് തിരിക്കുന്നു.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // ചോദ്യത്തിന്റെ അറ്റത്തുള്ള EDNS0 OPT പ്രതികരണത്തിൽ ഉപമിക്കില്ല.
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

/// `A`-ക്ക് `127.0.0.1` ഉത്തരം, `AAAA`-ക്ക് `::1` ഉത്തരം; ലൂപ്പ് ഡിസ്കാർഡ് ആകുന്നവരെ.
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

## റിസോളുഷൻ ഇന്റർഫേസ്

`Resolver::resolve` ഹോസ്റ്റ് ടേബിൾ, TTL കാഷ്, in-flight ഫലിക്കൽ, UDP ചോദ്യം എന്ന ക്രമത്തിൽ മൂല്യം നൽകുന്നു; അഭിപ്രേരിത തരത്തിന്റെ വിലാസ ലിസ്റ്റ് `AddrList` (`SmallVec<[IpAddr; 4]>`, സാധാരണ ഒന്നു മുതൽ നാലു വിലാസങ്ങൾ ഹീപ്പ് അലാത്തത്) തിരിക്കുന്നു. ഡൊമെയ്ൻ നാമങ്ങൾ എല്ലാം ചെറുകിരീടമാക്കി, അവസാന ദിമേതിക്കം നീക്കുന്നു; IP ലിറ്ററാളുകൾ സ്വയം തിരിക്കുന്നു.

`Resolver::resolve_one` അതേ ഹോസ്റ്റ് ടേബിളിന്റെ സിംക്രൗണസ് സിംഗിൾ-വിലാസം പരിശോധന: നാമം നോർമലൈസ് ചെയ്തതും ടേബിൾ ഇൻട്രി അഭിപ്രേരിത ഫാമിലി വിലാസം ഒന്നേ മാപ്പിംഗ് ചെയ്യുന്നുണോ എങ്കിൽ തൽക്ഷണം `IpAddr` തിരിക്കുന്നു, ഫ്യൂച്ചർ നിർമ്മിക്കുന്നില്ല, ഒരു വിലാസം മാത്രം വേണ്ട ചോദിക്കുന്നവർക്ക് അനുയോജ്യം; മറ്റ് സന്ദർഭങ്ങളിൽ `None` തിരിക്കുന്നു, `resolve` കാഷും നെറ്റ്‌വർക്കും തുടർന്ന് പരിശോധിക്കുന്നു.

ഇത് `ResolveFuture` തിരിക്കുന്നു: സിംഗിൾ-വിലാസം ഹോസ്റ്റ് ടേബിൾ ഹിറ്റ് നാമം നോർമലൈസേഷൻ ഒഴിവാക്കുന്നു, ഒരേയൊരു വിലാസം മാത്രം സേവ് ചെയ്ത് ആദ്യ പോളിൽ അസംബിൾ ചെയ്ത് തിരിക്കുന്നു; ടേബിൾ പരിശോധനയും ഈ അസംബിളിയും ചോദിക്കുന്നവരുടെ ഉള്ളിലേക്ക് ഇൻലൈൻ ചെയ്യുന്നു; കാഷ് അല്ലെങ്കിൽ മറ്റ് ഹോസ്റ്റ് ടേബിൾ ഹിറ്റും ആദ്യ പോളിൽ തൽക്ഷണം ഫലം നൽകുന്നു; യഥാർത്ഥ ചോദ്യം ആരംഭിച്ചാൽ മാത്രം ബോക്സിംഗും കടത്തിനും ചെലവ് വരുന്നു, നെറ്റ്‌വർക്ക് സ്റ്റേറ്റ് മഷീൻ ട്രെറ്റ് ഒബ്ജക്ടായി ബോക്സ് ചെയ്യുന്നു, ഫ്യൂച്ചർ ടൈപ്പ് അതിന്റെ കോൺക്രീറ്റ് ടൈപ്പ് പരാമീറ്റർ തലേറാറില്ല.

`Resolver::resolve_auto` `tcp` ഫീച്ചർ ഓൺ ചെയ്തപ്പോൾ ലഭ്യമാണ്. ആദ്യം അതേ UDP പാത വഴി പോകുന്നു, ട്രഞ്ക്കേഷൻ ഫ്ലാഗ് ലഭിച്ചാൽ സവിധമായി TCP ചോദ്യത്തിലേക്ക് മാറുന്നു, പൂർണ്ണ ഫലം അതേ കാഷിലേക്ക് എഴുതുന്നു; കേണൽ ഓവർസൈസ് ഡാറ്റാഗ്രാമം സ്വന്തം ബഫറിൽ ട്രിം ചെയ്ത്, അതുകൊണ്ട് ട്രഞ്ക്കേഷൻ ഫ്ലാഗ് ഇല്ലെങ്കിലും പാഴ്സ് ചെയ്യാൻ കഴിയാത്ത പ്രതികരണങ്ങൾക്കും TCP-ലേക്ക് മാറുന്നു.

`connect_happy` കൂടി `Resolver::resolve_auto` വഴി ഡുവൽ-സ്റ്റാക്ക് അഡ്രസസ് പരിഹരിക്കുന്നു; അതിനാൽ ട്രഞ്ചേറ്റ് UDP മറുപടി ആദ്യം TCP വഴി പൂർത്തിയായി ശേഷം കോൺഷൻ റേസിംഗിലേക്ക് പ്രവേശിക്കുന്നു.

`connect_happy_with` ഒരേ പ്രക്രിയയുടെ സാധാരണ രൂപമാണ്: റിസോളവർ, ഡൊമെയ്ൻ, പോർട്ട് എന്നിവയ്ക്ക് പുറമേ `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` ഉം സ്വീകരിക്കുന്നു; കണക്ഷൻ സ്ഥാപിക്കാനുള്ള വിധം വിളിക്കുന്നവർ തീരുമാനിക്കുന്നു, ജേതാവിനെ അവരുടെ വിലാസത്തോടൊപ്പം മടക്കി നൽകുന്നു. `connect_happy` `NetCore` ഉപയോഗിച്ച് TCP ഫ്ലോ തുറന്ന് ഏറ്റെടുക്കുന്ന ബിൽറ്റ്-ഇൻ `dial` മാത്രമാണ്.

`Resolver<D, C = SystemClock>`-ന്റെ ക്ലോക്ക് മാറ്റിസ്ഥാപിക്കാൻ സാധ്യമാണ്. `Resolver::new` സിസ്റ്റം ക്ലോക്കും ഡീഫോൾട്ട് കാഷും ഉപയോഗിക്കുന്നു; `Resolver::with_cache` കസ്റ്റം ക്ലോക്കിന്റെ `Rc<DnsCache<C>>` സ്വീകരിക്കുന്നു, പരിശോധനയ്ക്കോ നിലവിലുള്ള ഫലങ്ങൾ പങ്കിടാൻോ സൗകര്യപ്രദമാണ്; `core`, `cfg`, `cache` എന്നിവ യഥാക്രമം നെറ്റ്വർക്ക് കോർ, കോൺഫിഗറേഷൻ, കാഷ് എന്നിവ ബോർ റഫറൻസ് ചെയ്യുന്നു.

## കോഡിംഗ്/ഡികോഡിംഗ് ഇന്റർഫേസ്

`QType` `A`, `AAAA` അല്ലെങ്കിൽ `TXT` പ്രതിനിധീകരിക്കുന്നു. `encode_query` ചോദിക്കുന്നവരുടെ 1232 ബൈറ്റ് അറേയിൽ EDNS0 OPT ഉള്ള റിക്യൂസീവ് ചോദ്യം എഴുതി നീളം തിരിക്കുന്നു; `decode_reply` ട്രാൻസാക്ഷൻ ഐഡി, റെസ്പോൺസ് ബിറ്റ്, അമർച്ചാ പോയ്യന്ററുകൾ എന്നിവ ഏകാഗ്രികരിക്കുന്നു, ട്രഞ്ക്കേഷൻ ഫ്ലാഗ്, ഏറ്റവും കുറഞ്ഞ TTL, വിലാസ റെക്കോർഡുകൾ എന്നിവ എടുക്കുന്നു. `decode_txt_li` അതേ പാക്കറ്റിലെ TXT റെക്കോർഡുകൾ പാഴ്സ് ചെയ്യുന്നു.

## കോൺഫിഗ് ഇന്റർഫേസ്

`DnsCfg` നാമ സെർവർ പട്ടിക, ഹോസ്റ്റ് ടേബിൾ, ഓരോ തവണയുടെ ടൈംഔട്ട്, പുനഃപരീക്ഷണ ചക്രങ്ങൾ എന്നിവ സംരക്ഷിക്കുന്നു. ഡിഫോൾട്ട് ടൈംഔട്ട് 2 സെക്കൻഡ്, രണ്ട് പുനഃപരീക്ഷണ ചക്രങ്ങൾ. `with_host_map` എന്നത് `AddrList`-ലേക്ക് റ്റെയിൻസ്‌ഫോം ചെയ്യാൻ കഴിയുന്ന ഏതൊരു വാല്യുവും സ്വീകരിക്കുന്നു; `HashMap<String, Vec<IpAddr>>` ഉം `parse_host_file`-ന്റെ ഫലവും നേരിട്ട് നൽകാം.

`parse_resolv_conf` ഉം `parse_host_file` ഉം പ്യൂർ ടെക്സ്റ്റ് പാർസിംഗ് ഫംഗ്ഷനുകളാണ് — ഫയൽ സിസ്റ്റം ആക്സസ് ചെയ്്യുന്നില്ല. `load_system_cfg` പ്ലാറ്റ്ഫോം ഫയലുകൾ വായിച്ച് കോൺഫിഗ് നിറയ്ക്കുന്നു; ഫയൽ ഇല്ലെങ്കിൽ ലൂപ്പ്ബാക്ക് സെർവറും ഖാലി ഹോസ്റ്റ് ടെബിളും നിലനിർത്തുന്നു.

## കെഷ് ഇന്റർഫേസ്

`DnsCache<C = SystemClock>` `QueryKey`-നെ കീയായി ഉപയോഗിച്ച് വിലാസ ലിസ്റ്റുകൾ സംരക്ഷിക്കുന്നു. `new` സിസ്റ്റം ക്ലോക്ക് ഉപയോഗിക്കുന്നു, `with_clock` കസ്റ്റം ക്ലോക്ക് സ്വീകരിക്കുന്നു; രണ്ടും കോർ കോൺടക്സ്റ്റിൽ പ്രവേശിച്ചിട്ടുണ്ടെങ്കിൽ `enable_reclaim` വിളിച്ച് 1 Hz റീക്ലെയിം ഹൂക്ക് രജിസ്റ്റർ ചെയ്യുന്നു. ഹൂക്ക് `hio_exec::WeakReclaim` വഴി ഹ്രസ്വ റഫറൻസ് ഉപയോഗിച്ച് ഉൾക്കൊള്ളുന്നു, കാഷിന്റെ ആയുസ്സ് നീട്ടില്ല, `Drop`-ൽ അപരജിസ്റ്റർ ചെയ്യുന്നു. `insert` സെക്കൻഡ്-ലെവൽ TTL-ൽ എഴുതുന്നു, `get` വായിച്ച് LRU ക്രമം പുതുക്കുന്നു, `evict_expired` തൽക്ഷണം പാരിതേന്ത എൻട്രികൾ വൃത്തിയാക്കുന്നു; `now_ns`, `len`, `is_empty` എന്നിവ നിരീക്ഷണത്തിന് ഉപയോഗിക്കുന്നു.

## റേസിംഗ് ഇന്റർഫേസ്

`interleave_addr_li` IPv6, IPv4 മാറ്റിമറിച്ചിച്ച് ലക്ഷ്യ അഡ്രസ്സ് ലിസ്റ്റ് ഉണ്ടാക്കുന്നു.

`race_resolve` രണ്ട് അഡ്രസ്സ് ഫാമിലികൾ പാരലലായി റിസോൾവ് ചെയ്യുന്നു. `A` ആദ്യം ലഭിക്കുമ്പോൾ `AAAA`-ന് 50 മില്ലിസെക്കൻഡ് കാച്ച്-അപ്പ സമയം ലഭിക്കുന്നു; `AAAA` ആദ്യം ലഭിക്കുമ്പോൾ `A` തുടർന്ന് പ്രവർത്തിക്കുന്നു, IPv4 ഫാൾബാക്ക് പട്ടിക സംരക്ഷിക്കുന്നു. `tcp` ഫീച്ചർ ഓൺ ചെയ്യുമ്പോൾ `race_resolve_auto` കൂടി ലഭ്യമാണ്; UDP ട്രങ്കേഷൻ സംഭവിക്കുമ്പോൾ TCP റിക്വസ്റ്റ്‌ിലേക്ക് ഓട്ടോമാറ്റിക് ഫാൾബാക്ക് നടത്തുന്നു.

`race_connect` നിശ്ചിത ഇടവിടത്തിൽ കോൺഷൻ ശ്രമങ്ങൾ ഒട്ടും തുടങ്ങുന്നു; ആദ്യത്തെ വിജയകരമായ ഫലം തിരികെ വന്ന ശേഷം മറ്റ് ടാസ്കുകൾ റദ്ദാക്കുന്നു.

`connect_happy_with` `tcp` ഫീച്ചർ പ്രവർത്തനപെടുത്തുമ്പോൾ ലഭ്യമാണ്; റിസോൾവ്, വിലാസ ഇന്റർലീവിംഗ്, കണക്ഷൻ റേസിംഗ് എന്നിവയെ ഒരൊറ്റ വിളിയിൽ സംയോജിപ്പിക്കുന്നു, വിളിക്കുന്നവർ `dial` നൽകുന്നു, ജേതാവിന്റെ കണക്ഷനും പീർ വിലാസവും മടക്കി നൽകുന്നു. `connect_happy` അതിന്റെ ബിൽറ്റ്-ഇൻ TCP വേറിയന്റാണ്, നേരിട്ട് `D::Sock` മടക്കി നൽകുന്നു.

## പ്രകട്വത മൂല്യനിർണയ വിവരങ്ങൾ

${ ./bench/detail.md }
