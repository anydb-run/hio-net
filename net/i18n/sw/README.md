# hio_net

Msingi wa pamoja wa mpanduzi wa mtandao wa hio. Huweka sehemu zilizoshirikiwa na makia ya usafirishaji vyote kwenye ngazi moja: uchambuzi wa alama za anwani mahallini, tanki za buffa zilizoundwa pole pole kwa kila kiini, mjenzi wa chaguo za socket, pamoja na madaa za socket za mstari zisizobadilishwa na kiini chochote bado.

Viingila vimeundwa kuzunguka mzunguko wa matukio wa kiini kimoja. `NetCore<D>` ina driver moja na jukwaa la buffa moja, `Unbound<D>` inaashiria soketi iliyopangwa bado haijarejistrwa, `ToSockAddr` inahesabu anwani za nambari tu, haifanyi utafutaji wa majina ya domain.

## Ukaguzi wa Utefule

${ ./bench.md }

## Sifa kuu

- Uchanganuzi wa anwani bila kutengeneza: `to_sock_addr` na `first_sock_addr` za `ToSockAddr` zinahesabu maandishi kwenda `SocketAddr` kwa mahali, hazikifanyi uchanganuzi wa majina ya domain. `SingleAddrIter` inahifadhi matokeo ndani ya `Option<SocketAddr>` kwenye stack, `size_hint`, `count` na `ExactSizeIterator::len` zote zinatoka kwa sehemu hii moja. Zimetumika `str`, `String`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6`, `(IpAddr, u16)`, `(Ipv4Addr, u16)`, `(Ipv6Addr, u16)`, `([u8; 4], u16)`, `([u8; 16], u16)`, `(&str, u16)`, `(String, u16)`, `[SocketAddr; N]` na `&T`; maandishi yasiyo halali yanarudisha `NetError::InvalidAddr`, chanzo tupu yarudisha `NetError::EmptyAddr`.
- Jukwaa la buffa la ukamilisho baadaye: `NetBufPool<D>` inatumia `OnceCell` mbili kuweka tofauti kati ya jukwaa linalolindwa na driver na jukwaa la arena ya ndani. `NetBufPool::new` na `NetCore::new` zinajenga nafasi tupu tu, hazikatii buffa; `driver_pool` inapagwa mara ya kwanza tu inakumbatia `NetDriver::buf_pool_new`, kushindikana hakuhifadhiwa, jaribio la pili linarutwaa; `local_pool` inapagwa mara ya kwanza tu inajenga jukwaa kwa `BufPool::with_cfg`. `alloc(size)` inachagua `SizeClass` ndogo zaidi inayoshimama `size`, `alloc_class(class)` inachukua moja kwa moja kiasi kilichowekwa.
- Kuki ya utolaji ya 1 Hz: Tanki ya ndani inapoandaliwa, ikiwa tayari imeingia kwenye `hio_exec::CoreContext`, itajikiti kama `ReclaimHook` kupitia `hio_exec::try_register_reclaim`, kisha tick ya utolaji kwa sekunde ya mtegemea itaita `on_reclaim` ili kuachana na arena zisizotumika. `is_reclaim_registered` humesha matokeo ya kiti; ikiwa haijasingia kwenye muktika, tanki hubaki isijikitiwe, na inaweza kujengwa kabla ya mzunguko wa uzinduzi. `trim_idle_rss(now_ns)` inatarajia mchakato huo wa utolaji kwa mkono ikiwa tanki tayari ipo; tanki isiyojengwa haitajengwa kwa sababu hiyo; `NetBufPool` inapoelekea kufutwa, kuki hufutwa.
- Madaa za socket za mstari: `Unbound<D>` huwasha `NetDriver::UnboundSock`, huhamishwa kwa thamani kati ya nyuzi; `adopt` hutumia madaa na kuita `NetDriver::sock_adopt` kwenye kiini la dhumuri, hivyo maelezo moja haitajikitiwa mara mbili. `OwnedSock<D>` ni mwenyeji wa madaa iliyojitikitiwa, huweka madaa kwenye `ManuallyDrop`, inapoendelea kufutwa inaachana kwa usawa, `close` na `into_parts` zinahamisha madaa kwa thamani kwa kumbukumbu ya mkamilisho ya mshagilishi au kwa kisha kisha nyingine. `SockOpt` ni mjenzi unaorudika wa `SockCfg`, unaotoa `with_reuse_addr`, `with_reuse_port`, `with_reuse_addr_port`, `with_nodelay`, `with_snd_buf`, `with_rcv_buf`, `with_buf_size` na `with_v6_only`; katika mbinu mbili za kupanga kwa kundi zinarejea kutumia utendaji wa `SockCfg` moja kwa moja. `NetCore<D>` hushiriki mshagilishi na tanki kwa `Rc` mbili, `clone` inaboresha idadi ya marejeo tu.
- Uhusiano dhaifu na usio na usawa wa nyuzi: crate inategemea `hio_trait`, `hio_buf` na `hio_exec` pekee isipokuwa `thiserror`, haiategemei `hio_sync`, `hio_dns` au crate za protokoli. `NetBufPool` hutumia `PhantomData<*mut ()>` kudumisha `!Send + !Sync`, `NetCore<D>` hufanya marejeo kati ya kizingi hicho kupitia `Rc<NetBufPool<D>>` iliyo ndani; kati ya nyuzi unahamisha ushikamano wa `Unbound<D>` tu. Hali kwenye tanki huathiriwa na `Rc`, `Cell` na `RefCell`, hakuna amri za atomiki na vidungi.

## Umpangilio wa Faili

- `src/lib.rs`: maelezo ya moduli, nyaraka za kiwango cha crate, masharti ya kisheria za global na urejeeshaji wa crate kutoka kizizi.
- `src/error.rs`: tawi za kushindwa za `NetError`, jina lingine la `Result<T>` na ubadilishaji kwenda `std::io::Error`.
- `src/addr.rs`: `ToSockAddr`, `SingleAddrIter` na utekelezaji wote wa vyanzo vya anwani.
- `src/pool.rs`: `NetBufPool`, `NetBufPoolCfg`, `DEFAULT_DRIVER_BUF_CAP` na `DEFAULT_DRIVER_BUF_LEN`.
- `src/sock.rs`: `SockOpt`, `Unbound<D>`, `OwnedSock<D>` na `NetCore<D>`.
- `src/split.rs`: `SockDropGuard<D>`, `ReuniteError<R, W>` ya jumla, pamoja na makro mbili ya `forward_half!` na `split_io!`; sehemu za kutumwa/ushikamano za TCP na UDS na utendaji wa traits za kusoma na kuandika husabikishwa nazo.
- `src/serve.rs`: `Acceptor`, `serve`, `serve_with`, `serve_concurrent` na `DEFAULT_BACKLOG`, wanashirikiwa na msaikio wa TCP na UDS. Mzunguko wa mstari huisha tu wakati kukubali kwahitajika, kushindwa kwa msindikuzi kinaathiri tu muunganiko wake; `serve_with` inampa kumbukumbu kila kushindwa kwa msindikuzi.
- `examples/net_base.rs`: maonyesho kamili ya uchanganuzi wa anwani, jukwaa la buffa la ukamilisho baadaye na soketi isiyokatiliwa.

## Matumizi na Muzunguko

Mfano kamili wa kutumika unaofuatana na `examples/net_base.rs`:

```rust
//! Chambua anwani za socket mahallini, tumia buffa za tanki zilizoundwa pole pole, na chukua socket isiyojumuishwa ya mstari kwenye kiini kimoja.

use std::{
  error::Error,
  net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use hio_buf::SizeClass;
use hio_exec::CoreContext;
use hio_mock::MockDriver;
use hio_net::{DEFAULT_DRIVER_BUF_CAP, DEFAULT_DRIVER_BUF_LEN, NetCore, SockOpt, ToSockAddr};
use hio_trait::{Domain, DriverCfg, SockType};

/// Chambua chanzo cha maandishi na thamani, isiyoingia kwenye heap.
fn parse_demo() -> Result<(), Box<dyn Error>> {
  // Uchambuzi wa alama za maandishi mahallini: haifanyi utafutaji wa DNS, wala haigenezi neno la kati. IPv4 na IPv6
  // alama huwa na mlango wa pamoja.
  let v4 = "127.0.0.1:8080".first_sock_addr()?;
  let v6 = "[::1]:443".first_sock_addr()?;
  assert_eq!(v4.to_string(), "127.0.0.1:8080");
  assert_eq!(v6.to_string(), "[::1]:443");

  // Thamani ya anwani pamoja na mtumizi tayari ipo kwenye kumbukumbu, chanzo cha mtu huchora tu kama `SocketAddr`.
  let pair4 = (IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), 9000).first_sock_addr()?;
  let pair6 = (IpAddr::V6(Ipv6Addr::LOCALHOST), 9001).first_sock_addr()?;
  assert_eq!(pair4.to_string(), "10.0.0.1:9000");
  assert_eq!(pair6.to_string(), "[::1]:9001");

  println!("v4={v4} v6={v6} pair4={pair4} pair6={pair6}");
  Ok(())
}

/// Katika matumizi ya kwanza huunda tanki mbili, na kuchukua socket isiyojumuishwa.
fn core_demo() -> Result<(), Box<dyn Error>> {
  let cfg = DriverCfg::new();
  let (driver, _wake) = MockDriver::new(&cfg)?;
  let ctx = CoreContext::new();
  let _enter = ctx.enter();
  let core = NetCore::new(driver);

  // `NetCore::new` huwasha tanki isiyoanzishwa: tanki mbili za kutosha hazijawepo bado, hivyo ujenzi wa kiini
  // haweke hata nafasi moja ya buffa.
  assert!(!core.pool().is_driver_init());
  assert!(!core.pool().is_local_init());
  assert!(!core.pool().is_reclaim_registered());

  // Kutumwa la ndani la kwanza ndilo linaunda tanki ya arena. Kwa sababu wakati huo ipo kwenye muktika wa kiini uliosingia, tanki pia itakiti
  // kuki yake ya utolaji ya 1 Hz.
  let block = core.pool().alloc_class(SizeClass::K1);
  assert_eq!(block.class(), SizeClass::K1);
  assert_eq!(block.cap(), SizeClass::K1.block_size());
  assert_eq!(block.len(), 0);
  assert!(core.pool().is_local_init());
  assert!(core.pool().is_reclaim_registered());

  // `alloc` inachagua kundi dogo zaidi la ukubwa linaloweza kugusa kiasi kilichojiandikishwa.
  let sized = core.pool().alloc(3000).expect("3000 fits a size class");
  assert_eq!(sized.class(), SizeClass::K4);
  assert_eq!(sized.cap(), SizeClass::K4.block_size());

  // Tanki ya kupokea iliyo chini ya mshagilishi huundwa na kemia katika kutumwa la kwanza, kisha huhifadhiwa; matokeo ya kushindwa kwa uunda hahifadhiwi.
  let pool = core.pool().driver_pool(core.driver())?;
  assert_eq!(pool.total_cap(), usize::from(DEFAULT_DRIVER_BUF_CAP));
  assert_eq!(pool.buf_len(), DEFAULT_DRIVER_BUF_LEN as usize);
  assert!(core.pool().is_driver_init());

  // Chaguo ni mjenzi unaorudika, huchora mkataba wa `SockCfg`.
  let opt = SockOpt::new()
    .with_reuse_addr_port()
    .with_nodelay(true)
    .with_buf_size(64 * 1024, 32 * 1024);
  let unbound = core.open_unbound(Domain::V4, SockType::Stream, &opt)?;
  assert_eq!(unbound.domain(), Domain::V4);
  assert_eq!(unbound.sock_type(), SockType::Stream);

  // `Unbound` ni madaa ya mstari: kuchukua kitaitumia na kuitikita kwenye kiini hapa sasa, hivyo maelezo moja haywezi ku
  // chukuliwa mara mbili.
  let sock = unbound.adopt(core.driver())?;
  println!("adopted socket: {sock:?}");
  Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
  parse_demo()?;
  core_demo()?;
  Ok(())
}
```

## Mazingira ya muundo

`ToSocketAddrs` ya kitaa cha msingi huweka maandishi kwa uchambuzi wa majina ya domain, inaweza kugawanya, inaweza kushikilia, na huunganisha uchambuzi wa nambari na uchambuzi wa majina kwenye njia moja. `hio_net` huhusisha tu anwani za nambari: maandishi yanachambuliwa mahallini kwa `SocketAddr::parse`, neno la domain linawekeka kwa `hio_dns` ya kiwango cha juu. `ToSockAddr` hutumia trait kuingiza maandishi, `SocketAddr`, mtu wa anwani na mtumizi pamoja na safu na chanzo nyingine, kodi ya protokoli haitaki kutoa tofauti kati ya aina ambayo mtafuta ametoa; `SingleAddrIter` inaruhusu matokeo moja kutolewa kwa umbo la iterator, bila kuhitaji kushikilia au kugawanya `Vec`.

Chaguo la jukwaa la buffa linategemea uhusiano ikiwa unatumika upokeaji uliolindwa. Programu inayotuma na kupokea soketi za kawaida tu hahitaji jukwaa la driver, programu inayofanya uchanganuzi mdogo wa protokoli hahitaji arena kubwa. `OnceCell` mbili zinarudisha muda wa uundaji hadi ukolezi wa kwanza, `NetBufPool::new` yenyewe halitengenezi usambazaji wa heap, `NetCore::new` inatumia `Rc` moja tu kwa kitenzi cha pamoja; matokeo ya kushindwa ya `driver_pool` hayandikwi kwenye nafasi, kuepuka hitilafu ya muda mfupi kufanya jukwaa lisitumike kwa daima. Jukwaa la driver linatumwa na backend kwa kiasi maalum, jukwaa la ndani linalifanisha arena kwa vipimo vya ukubwa, vitu mbili vina matumizi tofauti, hivyo havichangii mmoja mwingine.

Arena inakua wakati wa mshtuko wa mtiririko, baada ya mshtuko kumalizika sehemu tupu bado zinachukua kurasa zilizotolewa. Kila kiini tayari lina tick ya ukusanyaji wa executor, jukwaa linahitaji tu kurejistrwa kama `ReclaimHook`, halisahauli na mzunguko au mstari wa nyuma; kiwango cha sekunde moja kinatosha kukusanya kumbukumbu tupu, bila kufanya ukusanyaji mwenyewe kuwa mzigo. Ukusanyaji unafungwa kwenye executor badala ya jukwaa: utambuzi wa utupu una chanzo cha saa moja, jukwaa yenyewe halitaki mzunguko, na halihitaji kufikiri iko ndani ya mzunguko ulioko kazi.

Maelezo ya soketi yanarejistrwa mara moja tu, `Unbound` inatumia `adopt` ya matumizi kufunga kizuizi hiki kwenye mfumo wa aina: kitenzi husafirishwa kwa thamani, baada ya kuchukuliwa thamani ya asili haiwepo. Hali ya jukwaa inategemea kiini kimoja, `!Send + !Sync` ya `NetBufPool` inafanya ushirikiano kufuatilia kufuatilia kuwa kosa la kufunga; kufuatilia kufuatilia husogea `Unbound` tu, kitenzi asili kinachochukua ni `Send`. Hivyo haitaki hesabu ya atomiki wala madaui, usahihi unahifadhiwa na umiliki badala ya vinyume vya usawazishaji.

## Maelezo ya Ukaguzi wa Utefule

${ ./bench/detail.md }
