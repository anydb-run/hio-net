# hio_dns

DNS-greiningarslag hio. Hún framkvæmir vettunarupprótun í einkjarna ósamstundalegri keyrslu og hleypur ekki lengur samstundalegum stöðvandi köllum eins og `getaddrinfo` í þráðapola. Stígar koma frá [hio_net](https://docs.rs/hio_net), og drifsamningur fyrir sendingu og móttöku frá [hio_trait](https://docs.rs/hio_trait).

Kvótakort eru ritað í fastan stakbúnað og svar er túlkuð á sama korti; leiðritunarútkoma er geymd í kjarna TLL-búnaði og samstíðir kvótar með sömu nöfnum senda einungis einn netkvóta. Tvísmíð dómennir eru leiðir samstíðir `A` og `AAAA` samkvæmt RFC 8305 og keppni um tengingu fer fram með skiptilegum vistburðalista.

Sjálfgefið er aðeins notað UDP. Þegar `tcp` eiginleiki er virkjaður bætast við `resolve_auto`, `connect_happy` og `connect_happy_with`; skertar svöru skipta sjálfvirki yfir í TCP-fyrirspurnir.

## Afkörmæling

${ ./bench.md }

## Kjarna eiginleikar

- Skráningar- og afskeyjun án staknings: `encode_query` skrifar spurninguna í 1232-býta rásarray og fylgir EDNS0 OPT skrá sem lýsir 1232-býta UDP hlaðni; `decode_reply` les svörið á staðnum og sleppir yfir OPT. Stýringarvísar leyfa aðeins strikt afturá, fjöldi skýringa, markmörkun viðmiðunar og nafnplöntu eru takmörkuð; vísar sem vísa á framhjá eða mynda hringi gefa `PointerLoop` eða `MalformedPkt`.
- Þéttur TLL-búnaður: fastur takmarkaður tvíkjaðri LRU, slóðir endurnýjaðar úr laus slóðalista, búnaður vex ekki þegar mark er náð. Hver færsla skráar alveg útrúnartíma og 1 Hz endurnýtingarhákur hreinsar útrúnna færslur.
- Samþjöppun gangandi kvótara: samstíðir kvótar með sömu `(dómi, tegund)` deila einum `Notify`, einungis fyrsti boðandinn notar netið, hinir boðendarnir lesa sömu útkomu eftir vaki. Ef efst maður er síðan sigrar, boðast útrún útkoma og síðar komnir boðendur hanga ekki að eilífu.
- Tvígild keppni: samhliða spurningar á `AAAA` og `A`. Þegar `A` ákvarðast fyrst fær `AAAA` 50 millisekúndna leiðréttingartíma; þegar `AAAA` ákvarðast fyrst heldur `A` áfram að fræga, þar sem einungis er IPv4 netfangalisti til endurskráningar ef allir IPv6 tilraunir mistekst. Þegar einn eiginleikastofn mistekst eða er tómur heldur hinn áfram til frægingartímamörkunar sinnar, og skilar ekki niðri vegna mistaknings einnar. Við tengingarskipulega raðast IPv6 og IPv4 skiptskift, tilraunum er hafnað með 250 millisekúnda bil; þegar einu tilraunin á ferli mistekst er næsta netfang ábyrgð beint, og fyrsta góða tengingin hættir öllum niðurlögðum verkefnum og endurnýtir stígla þeirra.
- Tveir leiðir, UDP og TCP: venjuleg svörgangur ganga yfir UDP, vettunarþjónustustígar og móttökuhlutir eru endurnyttir að vettunarþjónu; þegar `tcp` eiginleiki er virkjaður og dráttari útfærir `TcpDriver`, svörgangur með stuttmarksmerki er sjálfvirk breytt í TCP spurningu með tveggja-býta lengdarfrumhlið.
- Kerfisstilling: `load_system_cfg` les `/etc/resolv.conf` og `/etc/hosts` á Unix; les `%SystemRoot%\System32\drivers\etc\hosts` á Windows og bætir alltaf við loopback netföng fyrir `localhost`. Þegar skrá mskilar er aftur í `127.0.0.1:53` og tóm netfangatöflu, hegðun er sú sama í sandkassa og Miri umhverfi.

## Skráareikhverf

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` og stílaðir bendla verndun.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` og `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, LRU slóðarborð og samþjöppun gangandi kvótara.
- `src/resolver/`: `Resolver`, ábyrgur netfangatöflu, birtingar, UDP spurningar og TCP endurskráning; `mod.rs` sameiginlegur stilltur og einn spurningarinnangur, `future.rs` tilbúin eða ólokin skilatype, `udp.rs` og `tcp.rs` eru tveir útsendingarleiðir.
- `src/eyeball.rs`: vistburðaskipti, tvísmíð leiðritun keppni og tengingu keppni.
- `examples/dns_resolve.rs`: fullkomin sýning á leiðritun, vistburðaskipti og keppni.

## Notkun og viðmót

Eftirfarandi fullkomin keyranlegt dæmi samsvarar `examples/dns_resolve.rs`:

```rust
//! Greinir tvígilda vettunarheiti og keppir á netföngum sem fengist.
//!
//! Forritið keyrir á áreiðanlegum minnisbakenda: eitt verkefni leikur vettunarþjóna, greinirinn sendir og
//! tekur móttöku raunverulegra datagramma yfir skynjan netið, og framkvæmi áfram skynjan klukku. Því er röð prentuðra netfanga sú sama á öllum
//! kerfum.
//!
//! Þegar `--features tcp` er virkjast sýnir dæmið líka hvernig [`hio_dns::connect_happy`] greinir
//! og tengir: það endurtekur stuttmarkað UDP svar yfir TCP, og notar sömu tengingarkeppni.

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

/// Port sýningartengingar.
const PORT: u16 = 8080;
/// TTL fyrir hvert svar sem sýningartjóni skilar.
const TTL: u32 = 60;

/// Opna og tekja yfir óbundið straumsstíga.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Bundar datagramastíga á tímabundinni loopback port.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Gerð svarmerkjastaffels, valfrjálst setur stuttmarkmerki.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Endurvarpa spurningu `query` með einni loopback netfanga sem svari.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // EDNS0 OPT í enda spurningar er ekki endurvarið í svari.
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

/// Svara `A` með `127.0.0.1` og `AAAA` með `::1`, þar til hringurinn er úreiddur.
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

## Leiðritunarhnútur

`Resolver::resolve` tekur gildi í röð netfangatöflu, TTL birtingar, samstilltar spurningar á ferli og UDP spurningar, og skilar lista yfir netföng af beiðuslagi `AddrList` (`SmallVec<[IpAddr; 4]>`, venjulega ein til fjögur netföng nota enga stakningu). Vettunarheiti er samstillt í lágstórum staf og lokapunktur fjarlægður; IP netföng skila sér sjálf beint.

`Resolver::resolve_one` er samstundaleg ein-netfang skynjari á sömu netfangatöflu: ef heiti er þegar samstillt og liður tengir aðeins einum beiðuslagi er `IpAddr` skilað beint án þess að skipuleggja future, hentugur fyrir þann sem veit að eitt netfang er næg; annars skilar `None` og `resolve` heldur áfram að leita í birtingu og neti.

Það skilar `ResolveFuture`: ein-netfang netfangatöflu skiptur yfir heitisamstillingu, viðvarar einu netföngi og skipuleggir það við fyrstu hjárskráningu; birting eða aðrar netfangatölur hittir hjárskráningu skila niðurstöðu beint við fyrstu hjárskráningu; aðeins þegar raunveruleg spurning er send er pakkningar og sendikostnaður borinn, og netstillustilling er pakt súluleg og framtíðin type berst ekki lengur við vinnslutöluna.

`Resolver::resolve_auto` er tiltækt þegar `tcp` eiginleiki er virkjastur. Fyrst gangi þetta sömu UDP leið, þegar stuttmarksmerki er móttakið er beint á TCP spurning, og fullt niðurstöðum skrift á sömu birtingu; ef kærni kappar óvenju langt datagram í eigin hlaðnu og svar án stuttmarksmerkis er ekki hægt að skilgreina, er það líka sýnt á TCP.

`connect_happy` fer einnig í gegnum `Resolver::resolve_auto` til að leiða tvísmíð vistburði, svo skurður UDP svar fer fyrst í gegnum TCP og síðan í tengingu keppni.

`connect_happy_with` er almeinu formið af sama ferlinu: að auki á leifarana, dómenheiti og gátt tekur við `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>`, þar sem boðsendandi ákvarðar hvernig tengingu er stofnuð, og vinnandinn kemur á bak ásamt vistunarstað sínum. `connect_happy` er einfaldlega innbyggð `dial` sem opnar og tekur yfir TCP-straum með `NetCore`.

Tímamælið í `Resolver<D, C = SystemClock>` má skipta út. `Resolver::new` notar kerfis-tímamælið og sjálfgefna geymsluna; `Resolver::with_cache` tekur við `Rc<DnsCache<C>>` með sérsniðnu tímamæli, sem er hentugt til prófana eða til að deila niðurstöðum sem þegar eru til; `core`, `cfg` og `cache` vísa í netgrunn, stillingar og geymslu hvor sinnum.

## Róðunarhnútur

`QType` táknar `A`, `AAAA` eða `TXT`. `encode_query` skrifar endurskráningsspurningu með EDNS0 OPT í 1232-býta array köllandans og skilar lengd; `decode_reply` athugar umsjónarþátt, svarsbita og stýringarvísar, og tekur út stuttmarksmerki, minnsta TTL og netfangaskýringar. `decode_txt_li` skilgreinir TXT skýringar í sömu boðum.

## Stillingshnútur

`DnsCfg` geymir lista yfir nafnaþjóna, gastaupplýsingaflipa, tímaútrunningu fyrir einstakt skilaboð og fjölda endurprófunarræða. Stilltar tímaútrunningu er 2 sekúndur og tvær endurprófunarræðir. `with_host_map` tekur við hvaða gildi sem er sem er hægt að breyta í `AddrList`; `HashMap<String, Vec<IpAddr>>` og niðurstaða `parse_host_file` má gefa beint sem inntak.

`parse_resolv_conf` og `parse_host_file` eru hrein textagreiningarfall án aðganga að skráakerfi. `load_system_cfg` les gognum skrár og fyllir stillingu; ef skrá er ekki til, er skilið aftur að lupserver og tómu verðatöflu.

## Búnaðarhnútur

`DnsCache<C = SystemClock>` geymir netfangalista með `QueryKey` sem lykil. `new` notar kerfis-tímamælið, `with_clock` tekur við sérsniðnu tímamæli; bæði kalla `enable_reclaim` til að skrá 1 Hz auðkavísl þegar inni er í grunnsamhengi. Víslin heldur veiku vísun með `hio_exec::WeakReclaim`, línar ekki út líftíma geymslunnar og er afskráð við `Drop`. `insert` skrifar með TTL á sekúndustigum, `get` les og endurnýjar LRU-röðina, `evict_expired` hreinsar strax útrakinir hluta; `now_ns`, `len` og `is_empty` eru notuð til athugunar.

## Keppni hnútur

`interleave_addr_li` myndar skiptilegan vistburðalista samkvæmt IPv6, IPv4.

`race_resolve` greinir bæði heimilisfjölskyldurnar samstundis. Ef `A` kemur fyrst, fæst `AAAA` 50 millisekúndur af aðeildartíma; ef `AAAA` kemur fyrst, heldur `A` áfram að ganga og virkjar tilbúningslistann fyrir IPv4. Ef `tcp` eiginleikinn er virkjaður er einnig boðin upp á `race_resolve_auto` sem snýr sjálfvirkjum yfir í TCP-skýrslur þegar UDP-skýrslur eru styttar.

`race_connect` rækir tengingu tilraunir ein eftir annað með gefnu bili, fyrsta sigrandi niðurstaða sigrar öll hin verkin.

`connect_happy_with` er til boða þegar `tcp` eiginleiki er virkjaður, sameinar leifarann, míslun netfanga og tengingskeppni í eitt boð, boðsendandi veitir `dial`, og vinnandi tengingin ásamt netfanga mótparts kemur á bak. `connect_happy` er innbyggð TCP-útgáfa hennar, kemur beint á bak `D::Sock`.

## Smáatriði um afkörmælingu

${ ./bench/detail.md }
