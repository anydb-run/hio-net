use super::*;

#[test]
fn race_resolve_v4_only_nxdomain() {
  let (driver, exec, core, sock, nameserver) = setup();
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, |query| {
    if query_qtype(query) == TYPE_AAAA {
      Some((error_pkt(query, RCODE_NXDOMAIN), NO_DELAY))
    } else {
      // Delay the usable family so the failing one really arrives first.
      Some((reply_pkt(query, IpAddr::V4(Ipv4Addr::LOCALHOST)), 10))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let (v6_li, v4_li) = exec
    .block_on(async { race_resolve(&resolver, "v4.example").await })
    .expect("IPv4-only name");
  assert!(v6_li.is_empty());
  assert_eq!(v4_li, addr_list(&[IpAddr::V4(Ipv4Addr::LOCALHOST)]));
}

#[test]
fn race_resolve_v4_only_no_record() {
  let (driver, exec, core, sock, nameserver) = setup();
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, |query| {
    if query_qtype(query) == TYPE_AAAA {
      // A successful reply with no answer record still yields `NoRecord`.
      Some((error_pkt(query, 0), NO_DELAY))
    } else {
      Some((reply_pkt(query, IpAddr::V4(Ipv4Addr::LOCALHOST)), 10))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let (v6_li, v4_li) = exec
    .block_on(async { race_resolve(&resolver, "v4.example").await })
    .expect("IPv4-only name");
  assert!(v6_li.is_empty());
  assert_eq!(v4_li, addr_list(&[IpAddr::V4(Ipv4Addr::LOCALHOST)]));
}

#[test]
fn race_resolve_keeps_slow_aaaa() {
  let (driver, exec, core, sock, nameserver) = setup();
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, |query| {
    if query_qtype(query) == TYPE_AAAA {
      Some((reply_pkt(query, IpAddr::V6(Ipv6Addr::LOCALHOST)), 80))
    } else {
      Some((error_pkt(query, RCODE_NXDOMAIN), NO_DELAY))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let start = driver.now_ns();
  let (v6_li, v4_li) = exec
    .block_on(async { race_resolve(&resolver, "v6.example").await })
    .expect("slow AAAA");
  let elapsed = driver.now_ns().saturating_sub(start);
  assert_eq!(v6_li, addr_list(&[IpAddr::V6(Ipv6Addr::LOCALHOST)]));
  assert!(v4_li.is_empty());
  assert!(
    elapsed >= 80 * NS_PER_MS,
    "a failed A must not cut AAAA at the head start, got {elapsed} ns"
  );
}

#[test]
fn race_resolve_aaaa_first_keeps_slow_a() {
  let (driver, exec, core, sock, nameserver) = setup();
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, |query| {
    if query_qtype(query) == TYPE_AAAA {
      Some((reply_pkt(query, IpAddr::V6(Ipv6Addr::LOCALHOST)), NO_DELAY))
    } else {
      // The IPv4 answer is late, but it is the only fallback once every IPv6
      // attempt fails, so an earlier AAAA answer must not cancel it.
      Some((reply_pkt(query, IpAddr::V4(Ipv4Addr::LOCALHOST)), 80))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let start = driver.now_ns();
  let (v6_li, v4_li) = exec
    .block_on(async { race_resolve(&resolver, "dual.example").await })
    .expect("AAAA-first dual stack");
  let elapsed = driver.now_ns().saturating_sub(start);
  assert_eq!(v6_li, addr_list(&[IpAddr::V6(Ipv6Addr::LOCALHOST)]));
  assert_eq!(v4_li, addr_list(&[IpAddr::V4(Ipv4Addr::LOCALHOST)]));
  assert!(
    elapsed >= 80 * NS_PER_MS,
    "the A query must survive an earlier AAAA answer, got {elapsed} ns"
  );
}

#[test]
fn race_resolve_a_first_ignores_slow_aaaa() {
  let (driver, exec, core, sock, nameserver) = setup();
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, |query| {
    if query_qtype(query) == TYPE_AAAA {
      Some((reply_pkt(query, IpAddr::V6(Ipv6Addr::LOCALHOST)), 200))
    } else {
      Some((reply_pkt(query, IpAddr::V4(Ipv4Addr::LOCALHOST)), NO_DELAY))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let start = driver.now_ns();
  let (v6_li, v4_li) = exec
    .block_on(async { race_resolve(&resolver, "v4.example").await })
    .expect("A-first name");
  let elapsed = driver.now_ns().saturating_sub(start);
  let head_ns = u64::try_from(AAAA_HEAD_START.as_nanos()).expect("head start");
  assert!(v6_li.is_empty());
  assert_eq!(v4_li, addr_list(&[IpAddr::V4(Ipv4Addr::LOCALHOST)]));
  assert!(
    elapsed >= head_ns,
    "the head start must elapse before AAAA is dropped, got {elapsed} ns"
  );
  assert!(
    elapsed < 150 * NS_PER_MS,
    "the caller must not wait for a slow AAAA, got {elapsed} ns"
  );
}

#[cfg(feature = "tcp")]
#[test]
fn connect_happy_retries_truncated_udp() {
  let (driver, exec, core, udp_sock, nameserver) = setup();
  let dns_listener = open_stream(&core);
  driver
    .tcp_bind(&dns_listener, nameserver)
    .expect("bind dns stream");
  driver
    .tcp_listen(&dns_listener, 16)
    .expect("listen dns stream");

  // Every datagram answer is truncated, so both families retry over TCP.
  let _udp_server = spawn_name_server(&exec, Rc::clone(&driver), udp_sock, |query| {
    Some((tc_pkt(query), NO_DELAY))
  });

  let dns_driver = Rc::clone(&driver);
  let _dns_server = exec.spawn(async move {
    loop {
      let Ok((unbound, _peer)) = dns_driver.tcp_accept_unbound(&dns_listener).await else {
        continue;
      };
      let Ok(conn) = dns_driver.sock_adopt(unbound) else {
        continue;
      };
      let mut size = [0u8; 2];
      if tcp_read_exact(&dns_driver, &conn, &mut size).await.is_err() {
        continue;
      }
      let mut query = vec![0u8; usize::from(u16::from_be_bytes(size))];
      if tcp_read_exact(&dns_driver, &conn, &mut query)
        .await
        .is_err()
      {
        continue;
      }
      let ip = if query_qtype(&query) == TYPE_AAAA {
        IpAddr::V6(Ipv6Addr::LOCALHOST)
      } else {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
      };
      let reply = reply_pkt(&query, ip);
      let mut frame = Vec::with_capacity(reply.len() + 2);
      frame.extend_from_slice(
        &u16::try_from(reply.len())
          .expect("frame length")
          .to_be_bytes(),
      );
      frame.extend_from_slice(&reply);
      let _ = tcp_write_all(&dns_driver, &conn, &frame).await;
    }
  });

  let listener = open_stream(&core);
  driver.tcp_bind(&listener, v4_addr(0)).expect("bind target");
  driver.tcp_listen(&listener, 16).expect("listen target");
  let reachable = driver.tcp_local_addr(&listener).expect("target address");

  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let (sock, peer) = exec
    .block_on(async { connect_happy(&resolver, "happy.example", reachable.port()).await })
    .expect("happy eyeballs");
  assert_eq!(peer, reachable);
  assert_eq!(
    driver.tcp_peer_addr(&sock).expect("peer address"),
    reachable
  );
}

#[cfg(feature = "tcp")]
#[test]
fn connect_happy_starts_before_slow_a() {
  let (driver, exec, core, sock, nameserver) = setup();
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, |query| {
    if query_qtype(query) == TYPE_AAAA {
      Some((reply_pkt(query, IpAddr::V6(Ipv6Addr::LOCALHOST)), NO_DELAY))
    } else {
      // The A answer arrives long after the AAAA attempt already won.
      Some((
        reply_pkt(query, IpAddr::V4(Ipv4Addr::LOCALHOST)),
        3 * STAGGER_MS,
      ))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let start = driver.now_ns();
  let out = exec.block_on(async move {
    connect_happy_with(&resolver, "early.example", 443, |addr| async move {
      if addr.is_ipv6() {
        return Ok(());
      }
      // An IPv4 attempt here would mean the race waited for the slow answer.
      sleep(Duration::from_secs(3600)).await;
      Ok(())
    })
    .await
  });
  let (_, peer) = out.expect("IPv6 connection");
  let elapsed = driver.now_ns().saturating_sub(start);
  assert!(peer.is_ipv6(), "the AAAA answer must win, got {peer}");
  assert!(
    elapsed < 3 * STAGGER_MS * NS_PER_MS,
    "the AAAA answer must be dialled before the A answer arrives, got {elapsed} ns"
  );
}

#[cfg(feature = "tcp")]
#[test]
fn connect_happy_falls_back_to_late_a() {
  let (driver, exec, core, sock, nameserver) = setup();
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, |query| {
    if query_qtype(query) == TYPE_AAAA {
      Some((reply_pkt(query, IpAddr::V6(Ipv6Addr::LOCALHOST)), NO_DELAY))
    } else {
      Some((
        reply_pkt(query, IpAddr::V4(Ipv4Addr::LOCALHOST)),
        2 * STAGGER_MS,
      ))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let first_dial = Rc::new(Cell::new(0u64));
  let dial_time = Rc::clone(&first_dial);
  let clock = Rc::clone(&driver);
  let start = driver.now_ns();
  let out = exec.block_on(async move {
    connect_happy_with(&resolver, "late.example", 443, move |addr| {
      let dial_time = Rc::clone(&dial_time);
      let clock = Rc::clone(&clock);
      async move {
        if addr.is_ipv4() {
          return Ok(());
        }
        dial_time.set(clock.now_ns());
        Err(IoError::from(io::Error::from(
          io::ErrorKind::ConnectionRefused,
        )))
      }
    })
    .await
  });
  let (_, peer) = out.expect("IPv4 fallback");
  let first = first_dial.get().saturating_sub(start);
  assert!(
    peer.is_ipv4(),
    "the late A answer must take over, got {peer}"
  );
  assert!(
    first < 2 * STAGGER_MS * NS_PER_MS,
    "the first dial must not wait for the A answer, got {first} ns"
  );
}

#[cfg(feature = "tcp")]
#[test]
fn failed_attempt_does_not_collapse_the_next_stagger() {
  let (driver, exec, core, sock, nameserver) = setup();
  let blackhole = IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1));
  let v4_first = IpAddr::V4(Ipv4Addr::LOCALHOST);
  let v4_late = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 7));
  let _server = spawn_name_server(&exec, Rc::clone(&driver), sock, move |query| {
    if query_qtype(query) == TYPE_AAAA {
      // Answers at once and fails only after the coordinator stopped staggering.
      Some((reply_pkt(query, blackhole), NO_DELAY))
    } else {
      // Two IPv4 addresses arrive after that failure already woke someone.
      Some((reply_pkt_li(query, &[v4_first, v4_late]), 300))
    }
  });
  let resolver = make_resolver(&core, &driver, nameserver, Duration::from_secs(5));
  let late_dial = Rc::new(Cell::new(None::<u64>));
  let late = Rc::clone(&late_dial);
  let clock = Rc::clone(&driver);
  let start = driver.now_ns();
  let out = exec.block_on(async move {
    connect_happy_with(&resolver, "stagger.example", 443, move |addr| {
      let late = Rc::clone(&late);
      let clock = Rc::clone(&clock);
      async move {
        if addr.is_ipv6() {
          // Fails 260 ms in, while the coordinator still waits for the A answer.
          sleep(Duration::from_millis(260)).await;
          return Err(IoError::from(io::Error::from(
            io::ErrorKind::ConnectionRefused,
          )));
        }
        if addr.ip() == v4_late {
          late.set(Some(clock.now_ns()));
          return Ok(());
        }
        sleep(Duration::from_millis(50)).await;
        Ok(())
      }
    })
    .await
  });
  let (_, peer) = out.expect("IPv4 connection");
  assert_eq!(
    peer.ip(),
    v4_first,
    "the first IPv4 address must win, got {peer}"
  );
  assert!(
    late_dial.get().is_none(),
    "a stale failure wake collapsed the stagger and dialled the second address at {}",
    late_dial.get().unwrap_or_default()
  );
  let elapsed = driver.now_ns().saturating_sub(start);
  assert!(
    (300 * NS_PER_MS..550 * NS_PER_MS).contains(&elapsed),
    "the first IPv4 attempt must win at its own pace, got {elapsed} ns"
  );
}

#[test]
fn failed_attempt_starts_next_address() {
  let (driver, _wake) = MockDriver::new(&DriverCfg::new()).expect("mock driver");
  let exec = Executor::with_driver_clock(Rc::clone(&driver));
  let core = NetCore::new(Rc::clone(&driver));
  let listener = open_stream(&core);
  driver
    .tcp_bind(&listener, v4_addr(0))
    .expect("bind listener");
  driver.tcp_listen(&listener, 16).expect("listen");
  let reachable = driver.tcp_local_addr(&listener).expect("listener address");
  let dead = v4_addr(9);
  let dial_core = core.clone();
  let start = driver.now_ns();
  let out = exec.block_on(async move {
    race_connect(
      vec![dead, reachable],
      Duration::from_millis(STAGGER_MS),
      move |addr| {
        let core = dial_core.clone();
        async move {
          if addr == dead {
            return Err(IoError::from(io::Error::from(
              io::ErrorKind::ConnectionRefused,
            )));
          }
          let sock = open_stream(&core);
          core.driver().tcp_connect(&sock, addr).await?;
          Ok(sock)
        }
      },
    )
    .await
  });
  let sock = out.expect("reachable connection");
  let elapsed = driver.now_ns().saturating_sub(start);
  assert!(
    elapsed < STAGGER_MS * NS_PER_MS,
    "a failure with no sibling in flight must start the next address early, got {elapsed} ns"
  );
  assert_eq!(
    driver.tcp_peer_addr(&sock).expect("peer address"),
    reachable
  );
}
