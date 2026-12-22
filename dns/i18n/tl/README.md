# hio_dns

Ang DNS resolution layer ng hio. Tinatapos nito ang domain name queries sa loob ng single-core async runtime; hindi na idinudala ang `getaddrinfo` na synchronous blocking call sa thread pool. Ang mga socket ay galing sa [hio_net](https://docs.rs/hio_net), ang driver contract para sa send at receive ay galing sa [hio_trait](https://docs.rs/hio_trait)。

Isinulat ang query packet sa fixed na stack buffer; ang response ay naipapares sa orihinal na packet. Ang resulta ng pag-parse ay naka-cache ayon sa TTL sa loob ng core, at ang mga concurrent query na magkaparehong pangalan ay isang beses lamang ang ipinadala na network packet. Ang dual-stack domain ay parallel na ipinapares ang `A` at `AAAA` ayon sa RFC 8305, at ginagaya ang connection gamit ang interleaved na listahan ng address.

UDP lamang ang default. Kapag na-enable ang `tcp` feature, idaragdad ang `resolve_auto`, `connect_happy`, at `connect_happy_with`; ang truncated response ay awtomatikong lilipat sa TCP query.

## Pagsusuri sa Pagganap

${ ./bench.md }

## Mga Pangunahing Katangian

- Heap-free na encode/decode: ang `encode_query` ay bumubuhos ng question sa 1232-byte stack array, kasama ang EDNS0 OPT record na nangungumusta ng 1232-byte UDP payload; ang `decode_reply` ay bumabasa sa lugar ang response at lumalaktaw sa OPT. Ang compressed pointers ay nagpapahintulot lamang ng strict backward jumps; may upper limit ang bilang ng jumps, ang target boundaries, at ang name length. Ang malisyong circular pointers ay magdudulot ng `PointerLoop` o `MalformedPkt`。
- Compact na TTL cache: fixed-capacity na doubly-linked LRU, ang mga slot ay muling ginagamit mula sa free list; pagkatapos umabot ng limitasyon, hindi na lumalaki ang cache. Ang bawat entry ay narekor ang absolute expiry time; ang 1 Hz reclamation hook ang naglilinis ng mga expired entry.
- Coalescing ng in-flight query: ang mga concurrent query ng parehong `(domain, type)` ay nagbabahagi ng isang `Notify`; ang unang caller lamang ang nagnenegosasyon sa network, ang mga sumunod na caller ay nababasa ang iresult pagkatapos gisingin. Kapag na-cancel ang leader, pinapalabas din ang timeout result; hindi mag-permanently hang ang mga nagsunod.
- Dual-stack racing: sabay-sabay ang paghahanap ng `AAAA` at `A`. Kapag mas mabilis ang `A`, may 50-millisecond grace period ang `AAAA`; kapag mas mabilis ang `AAAA`, patuloy ang `A` dahil pagkabigo ng lahat ng IPv6 na subok, ang natitira lamang ay ang IPv4 list bilang fallback. Kapag ang isang family ay nabigo o walang laman, ang kabilang family ay maghihintay hanggang sa sariling query timeout; hindi maabandona nang maaga dahil sa pagkabigo ng iisang family. Sa pagkakonekta, naka-sort sa IPv6 at IPv4 na naka-interleave, may 250-millisecond interval bawat subok; pagkabigo ng tanging in-flight attempt, agad na isisimula ang susunod na address, at ang unang matagumpay na connection ay magcancel ng lahat ng nasayang task at magre-claim ng kanilang socket。
- Dalawang path ang UDP at TCP: ang ordinaryong response ay nasa UDP; ang name server socket at receive buffer ay in-reuse per server. Kapag na-enable ang `tcp` feature at ang driver ay nag-implement ng `TcpDriver`, ang mga response na may truncation flag ay awtomatikong lilingan sa two-byte length-prefixed na TCP query。
- System configuration: ang `load_system_cfg` ay bumabasa ng `/etc/resolv.conf` at `/etc/hosts` sa Unix; sa Windows ay bumabasa ng `%SystemRoot%\System32\drivers\etc\hosts`, at palaging idadagdag ang loopback address ng `localhost`. Kapag nawawala ang mga file, nagre-fallback sa `127.0.0.1:53` at walang laman na host table; katulad ang behavior sa sandbox at Miri environment。

## Layout ng mga file

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` at compressed pointer protection.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` at `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU slot table at in-flight query coalescing.
- `src/resolver/`: `Resolver`, responsableng host table, cache, UDP query at TCP fallback; `mod.rs` ang shared state at single query entry point, `future.rs` ang ready o pending na return type, `udp.rs` at `tcp.rs` ang dalawang transport path。
- `src/eyeball.rs`: address interleaving, dual-stack resolution racing, at connection racing.
- `examples/dns_resolve.rs`: buong demo ng resolution, address interleaving, at racing.

## Paggamit at interface

Ang sumusunod na buo at maia-run na halimbawa ay korespond sa `examples/dns_resolve.rs`:

```rust
//! Hinahayag ang isang dual-stack domain at nagpapatupad ng racing sa nakuhang mga address。
//!
//! Ang program ay gumaganap sa deterministic memory backend: isang task ang sumisimba ng name server, ang resolver ay gumagamit ng simulated
//! network sa pagpapadala at pagtanggap ng tunay na datagram, ang executor ay nagpapatuloy ng simulated clock. Kaya ang order ng mga printed address sa anumang
//! platform ay pare-pareho。
//!
//! Kapag na-enable ang `--features tcp`, ang example ay nagpaparesol rin gamit ang [`hio_dns::connect_happy`]
//! at nag-e-establish ng connection: agad na pinapa-retry nito sa TCP ang truncated na UDP response, tapos pinapatupad ang parehong connection racing。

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

/// Ang port ng example connection。
const PORT: u16 = 8080;
/// Ang TTL ng bawat response na isinubang ng example server。
const TTL: u32 = 60;

/// Binubuksan at tinatanggap ang isang unbound na streaming socket。
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Nagbubind ng isang datagram socket sa loopback temporary port。
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Nabubuo ang response flag word; opsyonal na i-set ang truncation flag。
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Ibinabalik ang question ng `query`, kasama ang isang loopback address answer。
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Ang EDNS0 OPT sa dulo ng query ay hindi iibabalik sa response。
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

/// Sa `A` ay iisagot `127.0.0.1`, sa `AAAA` ay `::1`, hangga't hindi pa drop ang loop。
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

## Resolution Interface

Ang `Resolver::resolve` ay kumuha ayon sa host table, TTL cache, in-flight coalescing, at UDP query; ibinabalik nito ang address list ng requested type na `AddrList` (`SmallVec<[IpAddr; 4]>`, ang ordinaryong isa hanggang apat na address ay walang heap). Ang mga domain ay pinalalabas sa lowercase at tinanggal ang trailing dot; ang IP literal ay direktang ibinalik ang sarili。

Ang `Resolver::resolve_one` ay synchronous single-address probe sa parehong host table: kapag normalized na ang name at ang table entry ay nagma-map lamang ng isang address ng requested family, direktang ibinalik ang `IpAddr` nang walang future construction, angkop sa mga caller na alam na iisa lamang ang kailangan; sa ibang mga case, ibinalik ang `None`, at patuloy ang `resolve` sa pag-check ng cache at network。

Ibinabalik nito ang `ResolveFuture`: single-address host table hit ay nakakalaktaw sa name normalization, tinatanggal ang single address lamang at inasemble at ibinalik sa unang poll; ang table lookup at assembleng ito ay in-inline sa caller; cache o ibang host table hits ay direktang nagbibigay ng result sa unang poll; tanging ang aktwal na pag-iss ng query ang nagbabayad ng boxing at transport overhead, at ang network state machine ay in-box bilang trait object, kaya hindi na nagdadala ang future type ng konkretong type parameter nito。

Ang `Resolver::resolve_auto` ay available kapag na-enable ang `tcp` feature. Una niyang isusunod ang parehong UDP path; pag nakatanggap ng truncation flag, awtomatikong lilingan sa TCP query at isusulat ang kumpletong result sa iisang cache. Ang mga response na ni-trim ng kernel sa sariling buffer dahil sa overlong datagram, kaya walang truncation flag ngunit hindi ma-decode, ay iisip din sa TCP。

Ang `connect_happy` ay parehong nagre-resolve ng dual-stack address via `Resolver::resolve_auto`, kaya ang truncated na UDP response ay unang kumumpleto sa TCP bago pumasok sa connection racing.

Ang `connect_happy_with` ay ang generic form ng parehong proseso: buhat ang resolver, domain, at port, tinatanggap rin ang `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, kung saan ang caller ang magdedecide kung paano i-establish ang koneksyon; ang manalo ay ibinubalik kasama ang kanyang address. Ang `connect_happy` ay ang built-in `dial` na gumagamit ng `NetCore` para buksan at kunin ang TCP stream.

Ang clock ng `Resolver<D, C = SystemClock>` ay maaaring palitan. Ang `Resolver::new` ay gumagamit ng system clock at default cache; ang `Resolver::with_cache` ay tinatanggap ang `Rc<DnsCache<C>>` na may custom clock, madaling gamitin para sa testing o pag-share ng mga existing na resulta; ang `core`, `cfg`, at `cache` ay borrow ng network core, config, at cache, respektibong.

## Codec Interface

Ang `QType` ay kumakatawan sa `A`, `AAAA`, o `TXT`. Ang `encode_query` ay sumusulat ng isang recursive query na may EDNS0 OPT sa 1232-byte array ng caller at ibinabalik ang length; ang `decode_reply` ay bumabalanse ang transaction ID, response bit, at compressed pointers, at nag-e-extract ng truncation flag, minimum TTL, at address records. Ang `decode_txt_li` ay nag-a-parse ng TXT records ng iisang message。

## Configuration Interface

Ang `DnsCfg` ay naglalaman ng listahan ng mga name server, host table, single timeout, at bilang ng mga retry round. Ang default na timeout ay 2 segundo; dalawang round ang retry. Ang `with_host_map` ay tumatanggap ng anumang halim na maaaring i-convert sa `AddrList`; ang resulta ng `HashMap<String, Vec<IpAddr>>` at `parse_host_file` ay maaaring direkta pang pasingin.

Ang `parse_resolv_conf` at `parse_host_file` ay pure text parsing functions—hindi naka-access sa filesystem. Ang `load_system_cfg` ay nababasa ang platform files at nagpupuno sa configuration; kapag walang file, pinapanatili ang loopback server at empty host table.

## Cache Interface

Ang `DnsCache<C = SystemClock>` ay nag-iimbak ng list ng address gamit ang `QueryKey` bilang key. Ang `new` ay gumagamit ng system clock, ang `with_clock` ay tinatanggap ang custom clock; parehong ang dalawa ay tumatawag sa `enable_reclaim` upang i-register ang 1 Hz reclaim hook kapag nasa loob na ng core context. Ang hook ay nagbabanta ng weak reference gamit ang `hio_exec::WeakReclaim`, hindi pinapahaba ang lifetime ng cache, at unregistered kapag `Drop`. Ang `insert` ay isinusulat gamit ang second-level TTL, ang `get` ay binabasa at inu-refresh ang LRU order, ang `evict_expired` ay agad na inaalisan ang mga expired entry; ang `now_ns`, `len`, at `is_empty` ay ginagamit para sa observation.

## Racing Interface

Ang `interleave_addr_li` ay nag-gagawa ng target address list na alternating sa IPv6 at IPv4.

Ang `race_resolve` ay parallel na nagre-resolve ng dalawang family ng address. Kapag unang natapos ang `A`, 50 millisecond na catch-up time ang `AAAA`; kapag unang natapos ang `AAAA`, patuloy ang `A` na tumatakbo, pinapanatili ang IPv4 fallback list. Kapag na-enable ang `tcp` feature, may `race_resolve_auto` din na awtomatikong lumilipat sa TCP query kapag may UDP truncation.

Ang `race_connect` ay isang-isang naglalakad ng connection attempts sa given interval; pagkatapos ang unang successful result na ibinalik, na-cancel ang remaining tasks.

Ang `connect_happy_with` ay available kapag na-enable ang `tcp` feature, pagsasama ng resolution, address interleaving, at connection racing sa isang tawag; ang caller ang nagbibigay ng `dial`, ibinubalik ang manalinging koneksyon at address ng peer. Ang `connect_happy` ay ang built-in TCP version nito, direktang ibinubalik ang `D::Sock`.

## Mga Detalye ng Pagsusuri sa Pagganap

${ ./bench/detail.md }
