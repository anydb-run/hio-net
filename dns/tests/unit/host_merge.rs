use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use super::{DnsCfg, merge_host_file};

const CUSTOM: &str = "custom.example";
const OTHER: &str = "other.example";

fn v4(a: u8, b: u8, c: u8, d: u8) -> IpAddr {
  IpAddr::V4(Ipv4Addr::new(a, b, c, d))
}

fn addrs<'a>(cfg: &'a DnsCfg, host: &str) -> &'a [IpAddr] {
  cfg.host_map[host].addr_li().as_slice()
}

/// A hosts file is merged into the caller table: an unchanged host is
/// deduplicated, a new host is added, and a conflict keeps caller addresses
/// first. Merging the same text twice must not duplicate anything.
#[test]
fn merge_host_file_keeps_caller_entries_and_unions_conflicts() {
  let mut cfg = DnsCfg::new().with_host_map([(CUSTOM, vec![v4(10, 0, 0, 1)])]);
  merge_host_file(
    &mut cfg,
    "10.0.0.1 custom.example\n127.0.0.2 other.example\n",
  );
  assert_eq!(
    addrs(&cfg, CUSTOM),
    &[v4(10, 0, 0, 1)],
    "an identical address is not appended twice"
  );
  assert_eq!(
    addrs(&cfg, OTHER),
    &[v4(127, 0, 0, 2)],
    "a host absent from the caller table is added"
  );
  assert_eq!(
    cfg.host_map[CUSTOM].one_v4,
    Some(Ipv4Addr::new(10, 0, 0, 1)),
    "a single-address host keeps its fast-path probe"
  );

  merge_host_file(&mut cfg, "10.0.0.3 custom.example\n");
  assert_eq!(
    addrs(&cfg, CUSTOM),
    &[v4(10, 0, 0, 1), v4(10, 0, 0, 3)],
    "a conflicting host keeps caller addresses first"
  );
  assert!(
    cfg.host_map[CUSTOM].one_v4.is_none(),
    "a second IPv4 address clears the single-address probe"
  );

  merge_host_file(&mut cfg, "10.0.0.3 custom.example\n");
  assert_eq!(
    addrs(&cfg, CUSTOM),
    &[v4(10, 0, 0, 1), v4(10, 0, 0, 3)],
    "re-merging the same text is idempotent"
  );
}

/// The merge is host-table only: it never rewrites the name server list,
/// whether the caller left it configured or empty.
#[test]
fn merge_host_file_leaves_nameserver_li_untouched() {
  let custom = SocketAddr::from((Ipv4Addr::new(192, 0, 2, 53), 53));
  let mut cfg = DnsCfg::new().with_nameserver_li(vec![custom]);
  merge_host_file(&mut cfg, "127.0.0.2 other.example\n");
  assert_eq!(cfg.nameserver_li, [custom]);

  cfg.nameserver_li.clear();
  merge_host_file(&mut cfg, "127.0.0.2 other.example\n");
  assert!(cfg.nameserver_li.is_empty());
}
