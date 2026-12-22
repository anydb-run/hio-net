# hio_dns

Sraith anailíse DNS i hio. Tosaíonn sé ceisteanna ainmneanna críche ar an gcóras rith asinkrónach aonbhoinnseach, gan gá an glao gcomhréireach ghabhtach `getaddrinfo` a chur i bpáirc thréad. Tagann na socaití ó [hio_net](https://docs.rs/hio_net), agus tagann an conaradh tiomána seol/ghabh ó [hio_trait](https://docs.rs/hio_trait).

Scríobhtar pacáid an cheiste isteach i mbufair sheasta ar an mbuilleog, agus parsáiltear an freagra ar an bpacáid bhunaidh; glactar toradh an pharsála de réir TTL laistigh den chró, agus ní sheoltar ach aon phacáid aonair ar an líonra do cheistí comhthreomhara ar an ainm céanna. Réitítear ainmneacha dhá-staca go comhthreomhar de réir RFC 8305 do `A` agus `AAAA`, agus ansin déantar faráil nasc trí liosta seoltaí eataraghlactha.

De ghnáth, úsáidtear UDP amháin. Nuair a chuirtear an gné `tcp` ar feidhm, cúitear `resolve_auto`, `connect_happy` agus `connect_happy_with`, agus athraítear fréitrí ghearrtha go huathoibríoch go haidirneacha TCP.

## Meastóireacht Feidhmíochta

${ ./bench.md }

## Príomhghnéithe

- Cóidín gan stóraisceall: scríobhann `encode_query` an fhadh i bhfoinne stóraisceall 1232 byte, le taifead OPT EDNS0 a dhreag 1232 byte UDP leis; léann `decode_reply` an fhreagra go áitigh agus léimheann sé thar an OPT. Ní cheadaítear do chomharthaí comhdhábhaithe ach eisiúintí ar ais go ceartaimhritheach, agus tá teorainneacha ar líon na n-eisiúintí, ar theorainneacha sprioc, agus ar fhad na n-ainmneanna; gheobhaidh comharthaí buairte as an gcíclíocht `PointerLoop` nó `MalformedPkt`.
- Cacht TTL compaict: LRU dhá-chlasach le teorainn sheasta, déantar slocanna a athúsáid ón gcluach saor, agus ní fhásann an cacht a thuilleadh nuair a shroichtear an teorainn. Taifeadaíonn gach iontráil an t-am iomlán díbhaithe, agus glanann croide athnua ag 1 Hz na hiontrálacha caillte.
- Comhcheangal ceistí in aer: roinneann ceistí comhthreomhara ar an `(ainm, cineál)` céanna aon `Notify` amháin; ní thagann ach an chéad ghlaoptóir ar an líonra, agus léann na glaoptóirí eile an toradh céanna tar éir an tógtha. Nuair a chuirtear an ceannaire ar ceal, scaoileann sé toradh tímeime chomh maith, agus ní mhaileoidh na nglaoigh ina dhiaidh go buan.
- Dúibh-staice comhráthá: ceistíonn `AAAA` agus `A` ag an am céanna. Nuair a sháraíonn `A` an chéad cheann, faigheann `AAAA` 50 ms ar dháiríreacht; nuair a sháraíonn `AAAA` an chéad cheann, leanann `A` ag ceistiú, toisc nuair a theipeann gach iarracht IPv6, níl ach liosta IPv4 le haghaidh aisbhaint. Nuair a theipeann ar cheann den dá gineach nó a bhíonn sé folamh, leanann an ceann eile ag fanacht go dtí nach seinnfidh a chéist féin, gan aon theip ar gineach ar cheann a chur i gcáill. Nuair a dhéantar nasc, eagraítear IPv6, IPv4 go hiomlán, le 250 ms eataráin iarrachtaí; nuair a theipeann ar an iarracht aonair a bhfuil ar an mbealach, tosaítear láithreach ar an seoladh eile, agus cuirfidh an chéad nasc a sháraíonn gach tasc a theip isteach agus gheobhaidh a socaití aisghabháil.
- UDP agus TCP dhá shiúil: freagraí coitianta ar UDP, agus athúsáideann na socaití seirbhíseoirí ainmneora agus na buafair ghlactha don tseirbhís. Nuair a bhíonn an ghné `tcp` ar oscailt agus go ndéanann an tiomán `TcpDriver`, athraíonn freagraí le flága ghéaraithe go huathoibríoch i dtaifigh le réamhphictilín fheidhmeacha dhá bheart ar TCP.
- Suíomh córais: ar Unix, léann `load_system_cfg` `/etc/resolv.conf` agus `/etc/hosts`; ar Windows, léann `%SystemRoot%\System32\drivers\etc\hosts`, agus cuirimid seoladh in-athú `localhost` go deimhinneach. Nuair a bhíonn comhad ar iarraidh, aisbhaintear le `127.0.0.1:53` agus liosta uimhriú folamh, agus bíonn an iompar comhsuimíoch i gcomhchiorra sáibhs agus Miri.

## Cúlra comhaid

- `src/codec.rs`: `QType`, `encode_query`, `decode_reply`, `DnsReply` agus cosaint comhphriocóirí comhbhrúite.
- `src/conf.rs`: `DnsCfg`, `parse_resolv_conf`, `parse_host_file` agus `load_system_cfg`.
- `src/cache.rs`: `DnsCache`, `QueryKey`, tábla sloc LRU agus comhcheangal ceistí in aer.
- `src/resolver/`: `Resolver`, freagrach as an liosta uimhriú, an cosán, ceistí UDP agus aisbhaint TCP; `mod.rs` an staid choitianta agus an t-ionscoil chéist amháin, `future.rs` an t-ábhar a thugtar nuair a bhfuil sé réidh nó fuachtach, `udp.rs` agus `tcp.rs` mar dhá shiúil seolta.
- `src/eyeball.rs`: eataraghlacth seoltaí, faráil réitigh dhá-staca agus faráil nasc.
- `examples/dns_resolve.rs`: taispeántas iomlán ar réiteach, eataraghlacth seoltaí agus faráil.

## Úsáid agus aindéant

Is é an t-eisimpléir iomlán oibriúil seo a leanas a bhaineann le `examples/dns_resolve.rs`:

```rust
//! Anailíseoigh ceann dhúibh-staice agus tosaigh comhráthá ar na seolta a fhágtar.
//!
//! Tá an clár ag rith ar chúlra cuimhne cinntitheach: ceann amháin de na tascanna ag gníomhú mar sheirbhís ainmneora, agus anailíseoir, trí shamhlaíocht
//! néid chomhsimhithe, ag seoladh agus ag glacadh paicead ceist féideartha, agus an t-eacsetúir ag fadú an uaireáin chomhsimhithe. Mar sin, tá an t-ordú a chlónnaítear ar aon
//! foirmhíonad uilechomhionann.
//!
//! Nuair a bhíonn `--features tcp` ar oscailt, déanann an sampla freisin anailíseoir trí [`hio_dns::connect_happy`]
//! agus a nasc: ar dtús athchuireann sé le TCP freagraí UDP a ghéaraíodh, ansin cuireann sé an chomhráthá chéanna chun nasc a dhéanamh.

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

/// An port a nascann an sampla.
const PORT: u16 = 8080;
/// An TTL a thugann an t-ábhar freagra do gach freagra sa shampla.
const TTL: u32 = 60;

/// Osclaigh agus glan socait sruthach nach bhfuil ceangailte fós.
fn open_stream(core: &NetCore<MockDriver>) -> IoResult<MockSock> {
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &SockOpt::new())?;
  unbound.adopt(core.driver())
}

/// Ceangail socait paicead ar phort in-athú sealach.
fn bind_udp(core: &NetCore<MockDriver>) -> IoResult<(MockSock, SocketAddr)> {
  let unbound = core.open_unbound(Domain::V4, SockType::Dgram, &SockOpt::new())?;
  let sock = unbound.adopt(core.driver())?;
  core
    .driver()
    .udp_bind(&sock, SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
  let local = core.driver().udp_local_addr(&sock)?;
  Ok((sock, local))
}

/// Tóg ponc mhearcail freagartha, le rogha ar chur flága ghéaraithe.
fn reply_flag(truncated: bool, rcode: u8) -> u16 {
  let base = 0x8000 | 0x0100 | 0x0080 | u16::from(rcode & 0x0F);
  if truncated { base | 0x0200 } else { base }
}

/// Éclónnaigh fhadh na `query` agus ceangail seoladh in-athú mar fhreagra.
fn reply_pkt(query: &[u8], ip: IpAddr) -> Vec<u8> {
  // Ní eclónnaíonn an taifead OPT EDNS0 ag deireadh na ceiste isteach san fhreagra.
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

/// Freagair le `127.0.0.1` do `A`, le `::1` do `AAAA`, go dtí a chuirtear an cíclíocht ar ceal.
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

## Comhéadain réitigh

`Resolver::resolve` iarrann de réir na liosta uimhriú, an chosán TTL, comhdhúileadh i mbearna, agus ceistí UDP, agus tugann liosta seolta `AddrList` don ghineach iarraidh (`SmallVec<[IpAddr; 4]>`, gan stóraisceall mór do sheolta aonair a sháraíonn an cheann a sháraíonn). Normalú ainmne go litreacha líní agus baint an phointe deiridh; litreachí IP ar aghaidh ar aghaidh.

`Resolver::resolve_one` is probe singil-in-athú gcomhréireach don chéanna liosta uimhriú: nuair atá an t-ainm normalaithe cheana agus go léiríonn an t-ábhar amháin seoladh amháin don ghineach iarraidh, tugtar `IpAddr` go díreach gan future a chur síos, le cuartaitheoir a bhfuil a fhios agat nach gcaithfear seoladh amháin; sna cásanna eile, tugtar `None` agus leanann `resolve` ag an cosán agus ar an eanglach.

Tugann sé `ResolveFuture`: nuair a bhíonn liosta uimhriú singil-seoladh, téip ar an normalú ainmne, agus stóráil amháin seoladh a chuirtear síos ar an gcéad phléascadh; agus an t-ábhar amháin a chuirtear ar an gcéad phléascadh, agus an stóráil agus an chéad phléascadh seo ar aghaidh ar aghaidh sa chuaraitheoir; nuair a dhéantar ceist ar an eanglach, gheobhaidh an bogáil agus an siúil chumhachta, agus bíonn an státach eanglach bogáilte mar réad trait, gan aon pharaiméad cineáil a thabhairt ar aghaidh.

`Resolver::resolve_auto` iarrach nuair a bhíonn an ghné `tcp` ar oscailt. Ar dtús, siúil ar an siúil chéanna UDP, agus nuair a fhreagair flága ghéaraithe, athraíonn sé go díreach i dtaifigh TCP, agus scríobhann an toradh iomlán isteach sa chosán chéanna; freagraí nach féidir a léamh toisc go ndearna an críoch an paicead ceist rófhada a ghearradh go dtí a bhufair féin agus gan flága ghéaraithe, athraíonn sé go TCP freisin.

Déanann `connect_happy` seoltaí dhá-staca a réiteach trí `Resolver::resolve_auto` freisin, mar sin déanann freagraí UDP giorraithe an t-aisghabháil TCP ar dtús sular téann siad isteach sa fharáil nasc.

Is é `connect_happy_with` an fhoirm ghinearálta den phróiseas céanna: seachas an réititheoir, an domhain agus an porta, gabhann sé le `dial: FnMut(SocketAddr) -> Future<Output = IoResult<Conn>>` freisin, a shocraíonn an glaoigh conas an nasc a bhunú, agus fillear an buaiche leis a sheoladh. Is é `connect_happy` an `dial` ionstáite a úsáideann `NetCore` chun sruthanna TCP a oscailt agus a ghlacadh.

Is féidir an chloc i `Resolver<D, C = SystemClock>` a chur in ionad. Úsáideann `Resolver::new` an chloc chórais agus an cnuasach réamhshocaithe; glacann `Resolver::with_cache` le `Rc<DnsCache<C>>` le cloch chustaim, ábhartha chun tástáil a dhéanamh nó torthaí atá ann cheana a roinnt; emigann `core`, `cfg` agus `cache` an croí néteil, an chumraíocht agus an cnuasach de réir a chéile.

## Comhéadain enchóideála/lechóideála

Léiríonn `QType` `A`, `AAAA` nó `TXT`. Scríobhann `encode_query` ceist dhúchais le taifead OPT EDNS0 i bhfoinne 1232 byte an cuartaitheora agus tugann an fhad; deimhníonn `decode_reply` uimh shainmíochta, ponc freagartha agus comharthaí comhdhábhaithe, agus tógann flága ghéaraithe, is lú TTL agus taifid seolta. Déanann `decode_txt_li` na taifid TXT sa phaca céanna.

## Comhéadain chumraíochta

Stóráiltear liosta seirbhéithe náiseán, tábla óstún, ama-limistéar aonair agus líon cas eais i `DnsCfg`. Is é 2 shoicind an t-ama-limistéar réamhshocraithe, agus déantar dhá chas eais. Glacann `with_host_map` le gach luach is féidir a thioncharthú go `AddrList`, agus is féidir toradh `HashMap<String, Vec<IpAddr>>` agus toradh `parse_host_file` a chur isteach go díreach.

Is feidhmeanna parsála téacs ghlan iad `parse_resolv_conf` agus `parse_host_file`, gan teagmháil leis an gclist chomhaid. Léann `load_system_cfg` comhaid na platfóir agus líonn sé an chumraíocht; nuair a bhíonn comhaid in easnamh, coinnítear an seirbhéas lúibchúrsa agus an clár taca folamh.

## Comhéadain chachta

Stóráillean `DnsCache<C = SystemClock>` liosta seoltaí le `QueryKey` mar eochair. Úsáideann `new` an chloc chórais, glacann `with_clock` le cloch chustaim; glaoíchidh an dá cheann ar `enable_reclaim` chun croite reicimh 1 Hz a chláradh nuair atá i gcomhthéacs croíche cheana. Níl ach tagairt lag ag an gcrotar trí `hio_exec::WeakReclaim`, ní mhéadaíonn sé saol an chnuasáin, agus díchláraíonn sé ar `Drop`. Scríobhann `insert` le TTL leibhéal na soicind, léann `get` agus nuashonraíonn ord LRU, glanann `evict_expired` pointí tairbhtha go díreach; úsáidtear `now_ns`, `len` agus `is_empty` chun breathnú.

## Comhéadain fharáil

Gineann `interleave_addr_li` liosta seoltaí sprioc ar bhonn eataraghlactha IPv6, IPv4.

Réitítear dhá shaol seoltaí go comhthreomhar le `race_resolve`. Nuair a shroicheann `A` ar dtús, faigheann `AAAA` 50 millisoicind d'ama ganóla; nuair a shroicheann `AAAA` ar dtús, leanann `A` ar a shiúl, agus coimeádtear an liosta cúlaithe IPv4. Nuair a bhíonn an gné `tcp` ar oscailt, soláthraítear `race_resolve_auto` freisin, a dhéanann tarrtháil uathoibríoch ar iarratas TCP nuair a ghearrtar UDP.

Tosaíonn `race_connect` iarrachtaí nasc amháin in am ag an eatramh a thugtar; tar éis don toradh rathúil ar dtús teacht ar ais, cuirtear na tascanna eile ar ceal.

Tá `connect_happy_with` ar fáil nuair atá an gné `tcp` ar feidhm, ag déanamh comhshuim de réiteach, idirmhú seoltaí agus lastar nasc in aon ghla amháin, a sholáthraíonn an glaoigh `dial`, agus a fhilleann an nasc buaiteach agus seoladh an aghaidhe. Is é `connect_happy` an leagan TCP ionstáite é, a fhilleann `D::Sock` go díreach.

## Mionsonraí Meastóireachta Feidhmíochta

${ ./bench/detail.md }
