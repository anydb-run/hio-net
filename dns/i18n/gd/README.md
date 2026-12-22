# hio_dns

Sreath phàrsaidh DNS aig hio. Tha i a' crìochnachadh iarrtasan ainm-lìn taobh a-staigh runtime asynchronach aon-chrionn, chan eil i tuilleadh a' cur gluais còmhnra bacadhach mar `getaddrinfo` a-muigh gu baile snàthan. Tha seòcais a' tighinn bho [hio_net](https://docs.rs/hio_net), agus còrdraibh draibheir cur-fhaighinn bho [hio_trait](https://docs.rs/hio_trait).

Sgrìobhadh pacaidean iarrtasa gu buffar stacadh seasmhach, agus thèid freagairtean a rèiteachadh air a' phacad tùsail; tha toraidhean rèidhaidh air an cùrach anns a' chearn a rèir TTL, agus chan eil ach aon phacad eangail air a chur airson iarrtasan concurrent den ainm aon. Thèid domhainnean dà-shtacad a rèiteachadh gu parallel airson `A` is `AAAA` a rèir RFC 8305, agus an uair sin ceanglaichean a dhèanamh farpais le liosta seòlaidhean air an eadar-leabhadh.

Gu ùmha, chan eil ach UDP a' dol ann. Nuair a chuirear an feart `tcp` an sàs, thèid `resolve_auto`, `connect_happy` agus `connect_happy_with` a chur ris, agus nì freagairtean gearr sùbailte sgrùdadh TCP gu fèin-ghnàthach.

## Measadh coileanaidh

${ ./bench.md }

## Feartan bunasach

- Eanchodach is dhi-chodach gun aonachadh air an stoc: sgrìobhas `encode_query` a' cheist ann an array cli de 1232 bhit, còmhla ri claon-sgrìobh EDNS0 OPT a' moladh cinn-udan UDP de 1232 bhit; luchdaicheas `decode_reply` an fhreagairt far a bheil i agus a' leum thar OPT. Chan eil leum cùil ri fhaighinn do phuingeadar coimeasgte ach gu ciallach; tha crìochan air àireamh nam leum, crìoch an sparraidh agus faod an ainm; gheibh puingeadar lùib droch-sheòl `PointerLoop` no `MalformedPkt`.
- Cùrach TTL tite: LRU dà-theicn le cuingead seasmhach, slatan air an ath-chleachdadh bho liosta saor, chan eil an cùrach a' fàs nas motha às deidh a bhuinn a ruigh. Tha gach ionntradh a' clàradh àm dol thar ùine absaluite; glanadh geada air a chleachdadh aig 1 Hz a' toirt air falbh iontradaichean dol thar ùine.
- Co-ghnàthachadh iarrtasan anns an t-sruth: iarrtasan concurrent den aon `(domhan, seòrsa)` a' roinneadh aon `Notify`, chan eil ach an neach-gairm an toisich a' faighinn cothrom air an eangail, bidh na neach-gairm eile a' leughadh an aon toradh às deidh an ath-bheothachaidh. Nuair a chuirear an ceàrdadair dheth, foillseachaidh e toradh àm-thuiris cuideachd; cha stad na neach-gairm nas fhaide air adhart gu bràth.
- Farais dhà-stac: cuiridh i iarrtasan `AAAA` is `A` aig an aon àm. Ma bhuannaicheas `A` an toiseach, gheibh `AAAA` 50 mhiliseg de ùine luaid; ma bhuannaicheas `AAAA` an toiseach, leanar `A` a' cur iarrtasan, oir is e liosta IPv4 a-mhàin an tilleadh nuair a thathas a' fàilligeadh air gach iarrtas IPv6. Ma dh'fhailligis no ma tha teàrd air aon theaghlach, leanar an teaghlach eile a' feannainn gu sgrios iarrtas fhèin, gun a bhith a' toirt thairis gu bràth air sgàth fàilligeadh teaghlach singilte. Nuair a thathas a' togail ceangail, thathar a' cur IPv6, IPv4 ann an òrdugh malairt, a' tòiseachadh iarrtasan air eadar-ama 250 mhiliseg; ma thathas a' fàilligeadh air aon iarrtas fo shearmonn, thathar a' tòiseachadh an ath-àireachd sa bhad; bidh a' chiad cheangal soirbheachail a' sgur gach tasg fàilligthe agus a' cur seachad na seòcais aca.
- Dà shlighe, UDP is TCP: bidh freagairt àbhaisteach a' dol tro UDP, agus thathar a' cur seachad seòcais fhàinne-servers is buadhair ghabhail a rèir an fhàinne-servers; nuair a thathar a' cur a' bhuaid `tcp` an sàs agus a' draibhear a' cur an gnìomh `TcpDriver`, bidh freagairt le foirdeal gearraidh ga atharrachadh gu iarratas TCP le ro-rèir fhaide dà-thhaid sa bhad.
- Rianachd siostaim: leughas `load_system_cfg` `/etc/resolv.conf` is `/etc/hosts` air Unix; leughas e `%SystemRoot%\System32\drivers\etc\hosts` air Windows, agus a' cur àireachd looibh `localhost` ris aig a h-uile àm. Ma tha faile còrr, thathar a' tilleadh gu `127.0.0.1:53` is clàr chùis falamh, le an aon eagar ann an sandbox is àrainneachd Miri.

## Dèidheadh fhaidhle

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` is dìon air aghaidh comharran comharrachaidh.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` is `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, clàr slatan LRU is co-ghnàthachadh iarrtasan anns an t-sruth.
- `src/resolver/`: `Resolver`, a' dealbhadh clàr chùis, cùl-stòr, iarrtasan UDP is tilleadh TCP; `mod.rs` staid cho-roinnte is aon sheòladh-tuairneachaidh iarrtasan, `future.rs` seòrsa tillaidh deiseil no fosgla, `udp.rs` is `tcp.rs` mar dhà shlighe tarraing.
- `src/eyeball.rs`: eadar-mhalairt seòlaidhean, farpais rèidhidh dà-shtacad is farpais ceangail.
- `examples/dns_resolve.rs`: taisbeanadh slàn air rèidhe, eadar-mhalairt seòlaidhean is farpais.

## Cleachdadh is eadar-aghaidh

Tha an eiseimpleabh slàn ruithleach gu h-ìosal a' freagairt ri `examples/dns_resolve.rs`:

```rust
//! Pàrs ainm-lìn dhà-stac agus tòisich air farais nan àireachdan a gheibhear.
//!
//! Tha an prògram a' ruith air cùl-aidle cuimhne deimhinneach: tha aon dhùblach a' cluich pàirt fhàinne-servers, agus tha an pàrsaiche tro lìonra imitat
//! a' cur is a' ghabhail dàtaip fìor, agus tha an t-eacaire a' gluasad uaireadan imitat. Mar sin tha an t-òrdugh àireachdan a' nochdadh
//! co-ionann air gach platform.
//!
//! Nuair a chuirear `--features tcp` an gnìomh, nì an eisimpleir sgrùdadh cuideachd tro [`hio_dns::connect_happy`]
//! is a' togail ceangail tro [`hio_dns::connect_happy`]: bidh e a' feuchadh a-rithist air freagairt UDP gearraichte le TCP an toiseach, an uair sin a' cur an aon fhara ceangail ris.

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

/// Poirt a' cheangail san eisimplear.
const PORT: u16 = 8080;
/// TTL gach freagairt a bheir a' seirbheis san eisimplear air ais.
const TTL: u32 = 60;

/// Fosgl agus gabh seachad seòcais sruthadaich neo-bhaondichte.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Bhaond seòcais dàtaip air poirt looibh ùine-ghearr.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Dèan facal foirdealan freagairt, le foirdeal gearraidh roghainneil.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Seall ceist `query` air ais, còmhla ri aon fhreagairt aig àireachd looibh.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Chan eil EDNS0 OPT aig deireadh a' cheist a' nochdadh san fhreagairt.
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

/// Freagair `127.0.0.1` air `A`, `::1` air `AAAA`, gus am bith a' lùb air a chur air falbh.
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

## Eadar-aghaidh rèidhidh

Gabhaidh `Resolver::resolve` luachan ann an òrdugh clàr chùis, cùl-stòr TTL, aonachadh fo shearmonn, iarrtas UDP, a' tilleadh liosta àireachdan den t-seòrsa a cheistear `AddrList` (`SmallVec<[IpAddr; 4]>`, chan eil aon gu ceithir àireachd àbhaisteach a' gabhail stoc). Thèid ainm-lìn a thionndadh gu ìosal-mhan ann an cothrom a-mhàin agus puing aig an deireadh air a thoirt air falbh; thèid IP litirile a thilleadh gu dìreach.

Is e `Resolver::resolve_one` sprùin aon-àireachd chòmhnra air an aon chlàr chùis: ma tha an t-ainm air a ghlanadh is ma tha an nì a' mìneachadh aon àireachd de theaghlach a cheistear a-mhàin, thèid `IpAddr` a thilleadh sa bhad, gun a bhith a' dèanamh future, freagarrach air gairmearan a tha eòlach nach eil feum aca ach aon àireachd; ann an suidheachaidhean eile thèid `None` a thilleadh, agus bidh `resolve` a' leantainn a' ruadhail chùl-stòr is lìonra.

Thilleas e `ResolveFuture`: ma bheir buail air aon àireachd sa chlàr chùis, leumaidh e thar glanachd ainm, chan eil ach aon àireachd air a shàbhaladh agus air a chruinneachadh is a thilleadh aig a' chiad phuillean, agus tha an t-ruadhail is an cruinneachadh seo a' dol a-steach don gairmear; buail cùl-stòr no eile sa chlàr chùis a' toirt a' bhuaidh sa bhad aig a' chiad phuillean; chan eil ach nuair a thathar a' tòiseachadh iarrtas fìor a' pàigheadh cosgais pacaidh is tarraing, agus tha staid-lìn na lìonra air a phacadh mar object trait, gun eil seòrsa ri-theachd a' toirt a pharamadair seòrsa sònraichte ris.

Tha `Resolver::resolve_auto` ri fhaighinn nuair a tha am buaid `tcp` air a chur an sàs. Thèid e air an aon shlighe UDP an toiseach, agus an dèidh foirdeal gearraidh a ghabhail, thèid e a mheudachadh gu iarratas TCP sa bhad, agus an toradh slàn air a sgrìobhadh don aon chùl-stòr; freagairt nach eil a' gabhail foirdeal gearraidh ach nach urrainn pàrs oir dh'fhuasgladh an niùclas dàtaip ro-mhòr chun a bhuaidhir fhèin, thèid i cuideachd tro TCP.

Tha `connect_happy` cuideachd a' rèiteachadh seòlaidhean dà-shtacad tro `Resolver::resolve_auto`, mar sin bidh freagairtean UDP gearraichte a' leantainn TCP an toiseach, mus tèid a-steach do fharpais ceangail.

Is e an cruth choitcheann den aon phròiseas a th' ann an `connect_happy_with`: a bharrachd air an sgrùdaiche, ainm dàimh agus port, ghabh e cuideachd `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, le an neach-guairteach a' co-dhùineadh mar a thèid an ceangal a stèidheachadh; thèid an buannaiche a thilgeil còmhla ri a sheòladh. Is e dìreach an `dial` stèidhichte a th' ann an `connect_happy` a dh'fhaodas sruth TCP a dhosgail agus a thogail le `NetCore`.

Gabhaidh an uair-ghlacadaire aig `Resolver<D, C = SystemClock>` a chur an cèill. Bidh `Resolver::new` a' cleachdadh uair-ghlacadaire an t-siostaim is càch àbhaisteach; ghabh `Resolver::with_cache` `Rc<DnsCache<C>>` le uair-ghlacadaire sònraichte, feumail airson deuchainn no roinneadh toraidhean a tha ann mu thràth; bidh `core`, `cfg` agus `cache` a' fàs an cridhe-lìn, an suidheachadh is a' chàch fa leth.

## Eadar-aghaidh codec

Ciallachaidh `QType` `A`, `AAAA` no `TXT`. Sgrìobhas `encode_query` iarrtas ath-bhuallach le EDNS0 OPT ann an array 1232 bhit a' ghairmeadair agus a' tilleadh fhaod; dearbhaich `decode_reply` àireamh ghoibhreannachd, bit freagairt is puingeadar coimeasgte, a' toirt a-mach foirdeal gearraidh, TTL as lugha is clàran àireachd. Pàrsaidh `decode_txt_li` clàran TXT san aon phacaid.

## Eadar-aghaidh stèidh

Ghleidheadh `DnsCfg` liosta nam far-àireachan DNS, clàr nam maothainn, cùis aon ghoirteachaidh, is àireamh nan slighean atharrachaidh. Is e 2 diogan an cuibhreann ghoirteachaidh, is dhà sheudan atharrachaidh. Gabhaidh `with_host_map` luach sam bith as urrainn a thionndadh gu `AddrList`, is faodar toradh `HashMap<String, Vec<IpAddr>>` is `parse_host_file` a chur a-steach gu dìreach.

Tha `parse_resolv_conf` is `parse_host_file` nan gnìomhan rèidh teacsa glan, gan coisrigeadh gun urras faidhle-siostam. Leughaidh `load_system_cfg` faidhlichean a' phlataig is lìonaidh an stèidh; nuair nach eil faidhle ann, cùm an seirbheiseach lùib is clàr-eisling falamh.

## Eadar-aghaidh cùrach

Bheir `DnsCache<C = SystemClock>` liostaichean seòlaidhean stòradh le `QueryKey` mar eanchair. Bidh `new` a' cleachdadh uair-ghlacadaire an t-siostaim, bidh `with_clock` a' gabhail uair-ghlacadaire sònraichte; nì an dà chuid `enable_reclaim` a ghairm gus hook thuilleachaidh 1 Hz a chlàradh nuair a tha an co-theacsa cridhe ann mu thràth. Bidh an hook a' cumail iomradh lag tro `hio_exec::WeakReclaim`, cha nì e beatha a' chàich nas fhaide, agus thèid a chur dheth air `Drop`. Sgrìobhaidh `insert` le TTL ìre-soirbheach, leughaidh `get` is ùraicheas e òrdugh LRU, glan `evict_expired` sgrìobhaidhean sealaichte gu tur; bidh `now_ns`, `len` agus `is_empty` airson sgrùdadh.

## Eadar-aghaidh farpais

Gineadh `interleave_addr_li` liosta seòlaidhean naidhidh ann an ìre IPv6, IPv4.

Nì `race_resolve` sgrùdadh air dà sheannadh cheàrnan gu coimeasach. Nuair a ruigeas `A` an toiseach, gheibh `AAAA` 50 mille-diogan gus an t-seata a dhèanamh; nuair a ruigeas `AAAA` an toiseach, leanaidh `A` air adhart, a' cumail liosta tuilgeoil IPv4. Nuair a chuirear `tcp` an gnìomh, thèid `race_resolve_auto` a thoirt seachad cuideachd, a' tuilgeadh gu ceist TCP gu fèin-obrach nuair a thèid UDP a ghearradh.

Tòisichidh `race_connect` feum mus ceangail aon air aon aig an eadar-ama sònaichte; às deidh a' chiad toradh soirbheachail tilleadh, cuiridh e dheth na gnìomhan eile.

Tha `connect_happy_with` ri fhaighinn nuair a tha an feart `tcp` air a chur an sàs, a' toirt gu crìch sgrùdadh, eadar-mheasgadh seòlaidhean agus farpais ceangal ann an aon ghairm, le an neach-guairteach a' toirt seachad `dial`, a' tilltainn an ceangal a bhuannaich is seòladh a' chèile eile. Is e `connect_happy` an t-seòrsa TCP stèidhichte aige, a' tilltainn `D::Sock` gu dìreach.

## Mion-fhiosrachadh air measadh coileanaidh

${ ./bench/detail.md }
