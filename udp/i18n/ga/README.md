[![license](https://img.shields.io/badge/license-MulanPSL--2.0-blue.svg)](https://license.coscl.org.cn/MulanPSL2)

# hio_udp

Sraith UDP i ghio. Ar bhunús sócaisí [hio_net](https://docs.rs/hio_net) agus ar ghearrán draíodóra dáitreama [hio_trait](https://docs.rs/hio_trait), soláthraíonn sí ceangal pobail phort, sócaisí ceangailte, seoladh agus glacadh bratach 64 dáitreama, cothú aslaodáil scoileáilte agus chiu, agus bealach tapa neamhbhlocáilteach nach n-athraíonn comhéadan faoi scorch te.

Tá dhá luas ag an scéim dháitreama. Crochann an clár asínchrónach an tasc go dtí go n-airítear é nuair a bhíonn an cruaim ag dul chun cinn; ní dhéanann an tsraith `try_` ach glaoch chórais amháin, agus má tá an sócais folamh, filíonn `None` láithreach. Soláthraíonn an lámhaise chéanna an dá gha ag an am céanna; is féidir leis an aistíneoir cíche `try_` a chur amach chun an earráid a dréanú, agus ní shiúlfaidh sé siar ar fhanacht asínchrónach ach nuair atá sí fíor-fholamh.

## Príomhdhéantóisin

- Pool pórtaí leanúnacha: Ceanglaíonn `UdpSock::bind_pool` pórtaí leanúnacha de réir `cnt`. Nuair a shonraítear an port `P`, ceanglaítear `P, P+1, …` in ord; nuair atá an port cothrom le 0, ceanglaítear port sealadach ar dtús, ansin ceanglaítear na suíomhanna seachdanta leis an port a roghnaíonn an núicléas, agus mar sin tá na pórtaí sa phool leanúnach i gcónaí. Nuair a bhíonn na pórtaí éascaithe nó nuair a theipeann ar aon suíomh, scaoiltear gach sáca ceangailte go comhaimseartha, gan aon dhíritheoir a fhágáil.
- Seasmhacht lámhaise agus briseadh bolga: Glacann `UdpSock::from_std` sócais chomhgha ceangailte gan an comhchód a oscailt arís, agus fanann an port a roghnaíodh sa chéim bhriseadh bolga agus stáit an chaird mar atá; glacann `from_unbound` lámhaise nach bhfuil cláraithe fós. Cinntíonn `connect` an ghránnaí réamhshocraithe, agus bhríonn `into_connected` `ConnectedUdp` a choinníonn an lámhaise chéanna; stóráiltear seoladh an ghránnaí ann, agus ní sheoltar seoltaí arna gcéann ina dhiaidh.
- Próiseáil bhriachta amháin glaoch chórais: Stóráíonn `UdpSendBatch` an t-íoslasta agus seoladh an sprioc in oiriúnacht de réir `BATCH_CAP` (64) mar uasteorainn, agus `UdpRecvBatch` ullmhaíonn bosca toirt scríofa agus meiteashonra amháin do gach suíomh. Comhlíonann siad faoin dá gha `UdpBatch` agus `UdpBatchMut` de chuid an cheanais úinéireachta; nuair a bhíonn an cruaim ag cumhacht a bhaint as an íoslasta, is féidir leis an gcoimeádán bratach filleadh go sábháilte. Is é an líon a fhilltear ná líon na bpacéad a ghlac an cruaim, agus d'fhéadfadh sé a bheith níos lú ná fad an earráid; nuair a chuirtear `drain_front` chun an tús cheann a chur in aice leis an bhfillte, is féidir an chuid eile a chur ar siúl, agus díobhann glacadh bratach earráid fholaí den chineál `EmptyBatch` gan í a sheoladh go dtí an draíodóir.
- Suíomhanna glacaidh fhuarthaithe: Oibríonn `UdpRecvBatch::from_net_pool` ó `NetBufPool` laistigh den chruaim, ag babhtáil `SizeClass::K2` (2KB, fráma aitreataimh amháin in aghaidh chinn protocol) mar aonad, agus sa chás scorch cobhsaí, ní bhaintear ach bloic an phobail ar ais, gan dáileadh. Glanann gach suíomh ar dtús nuair a chuirtear isteach, agus mar sin is féidir le `try_recv_batch` an toirt iomlán a chur ar fáil don chruaim go sábháilte.
- Cothú aslaodáil: Lasaíonn `set_gro` chiú glacaidh, tuairiscíonn `gso_max_seg` uas-íoslíonadh in aghaidh an chodáin (ciallaíonn 1 nach bhfuil taca ann), agus suíonn `set_tos_ecn` beart clas tráifice a iompraíonn bití ECN. Glacann platfóir gan taca an t-iaracht agus coinníonn siad an ghean arna gcéann, gan gá leis an glaochóir an platfóir a thástáil.
- Dréan neamhbhlocáilteach: Filíonn `try_recv_from`, `try_send_to`, `try_recv_batch`, `try_send_batch`, `try_send_gso` `None` go díreach nuair atá `WouldBlock` nó `EAGAIN` ann, agus cuirtear gach toradh eile (lena n-áirítear earráidí críochacha) isteach i `Some`, mar sin ní mhaoiníonn an t-aistíneoir earráid chríochach mar "gan sonraí ar feadh tráth" agus ní dhéanann sé iarracht arís. Díobhann `send_gso` agus `try_send_gso` le `InvalidSegSize` agus filleadh na toirte nuair atá fad an chodáin 0; ní sháraíonn `try_send_gso` amháin níos mó ná `BATCH_CAP` codán, agus cuirtear buaféar níos faide ar siúl de réir na mbeart a fhilltear.

## Structúr an mheadúin

- `src/lib.rs`: Deichiméid mheadúin agus ath-scaoileadh cothrom ag bun an crate.
- `src/error.rs`: Earráidí `UdpError` – `Net`, `Io`, `Closed`, `ZeroPoolCnt`, `InvalidSegSize`, `EmptyBatch`, `BatchFull`, `PortOverflow` – agus tionscúr chuig `std::io::Error`.
- `src/batch.rs`: `BATCH_CAP`, `UdpSendBatch`, `UdpRecvBatch` agus dhá chur i bhfeidhm úinéireachta bratacha.
- `src/sock.rs`: `UdpSock`, `ConnectedUdp`, cosantóir dúnacháin agus gach bealach seolacháin/glacaidh.
- `examples/udp_batch.rs`: Taispeántas iomlán ar sheoladh bratach 64 chuid, dréan bratacha agus seoladh scoileáilte.

## Samplaí úsáide

An sampla iomlán oibrithe seo a leanas a oireann do `examples/udp_batch.rs`:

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

## Comhthéacs dearach

Braitheann treoluasc an agóir iolairbhíne ar dhá phríomh-theorainn: cé mhéad dáitreama is féidir le h-airith amháin a iompraíocht, agus cé mhéad is féidir le glaoch chórais amháin a sholáthraíocht. I seoladh/glacadh asínchrónach páirc ar pháirc, íoctar costas airithe stáitmheirine in aghaidh gach páirc faoi scorch te; cuireann an eagrán bratach 64 dáitreama isteach i nglaoch chórais amháin, agus le scoileáil caighdeánach (GSO ar Linux, USO ar Windows, `sendmsg_x` ar macOS) agus chiu glacaidh (GRO/URO/`recvmsg_x`), éiríonn líon na mbeart in aghaidh gach airithe iolrach.

Mar sin, dearadh na coimeádáin bhriacha de réir uasteorainn sheasta. Is tairiseach amluainne `BATCH_CAP`, agus ní sáraíonn fad na dtaibhleán sa dá choimeádán é; comhghabhann aon phointe amháin méid an scorch. I mbriach sholacháin, cuirear an t-íoslasta agus seoladh an sprioc in dhá thábla cothrománach, tugtar an seoladh de réir innéacs, gan teagmhas idir struchtúir; tugann briach ghlacaidh meiteashonra amháin do gach suíomh, agus fileann sé seoladh an bhun, fad an íoslasta, fad scoileáilte aslaodáil agus bití ECN ar aonair.

Tagann suíomhanna glacaidh go díreach ón gclás 2KB den phobal laistigh den chruaim. Tarraingíonn MTU 1500 beart in aghaidh chinn protocol go díreach isteach i mbloc amháin, agus déantar bloic an phobail a bhaint ar ais idir scorchanna, agus sa chás cobhsaí, ní dhéanann glacadh aon dáileadh ar an bpríosún. Glanann suíomh ar dtús, agus mar sin is é an toirt iomlán a bhfuil bíteanna tosaigh ann, agus is féidir le glacadh bratach neamhbhlocáilteach an t-sleach neamhníoca a chur ar an gcruaim gan léamh neamhníoca.

Comhroinneann neamhbhlocáilteacht agus asínchrónacht an lámhaise bratach chéanna, agus is é an difríocht ná an teagmhas. Comhlíonann an tsraith `try_` go docht "níl `None` ach nuair atá `WouldBlock`/`EAGAIN`", agus ní mhaoinítear an t-aistíneoir nuair a mbuaileann sé earráid fíor; leanann an clár asínchrónach le ginearálú agus airith. Is féidir leis an glaochóir dréan ar dtús ansin fanacht, agus íocairí an áireadha go dtí an líne céanna le líon na dscorch.

Is líneach na láimhse. Tugann `bind`, `bind_with_cfg`, `bind_pool`, `from_std`, `from_unbound` an t-úinéir aonair amach; glactar le `close` agus `into_connected` de réir luacha; déantar an díghalú trí `sock_drop` sa snáithe glaoigh, gan aon dáileachán, go comhaimseartha; is é `close().await` soiléir amháin a fhéann leis an t-iampróir a dhúnadh go hinbhuanach agus earráid a fhilleadh. Ní leagann aon bhealach díritheoir.
