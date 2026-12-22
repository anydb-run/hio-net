### Linux x86_64

#### Linux x86_64 · 4 core

Event reactor: io_uring. Unit ng latensya: nanosegundo (ns); Ratio ng pagpapabilis = Medyan na latensya ng kalabang solusyon / Medyan na latensya ng hio.

| Scenario | Pinakamabilis na implementation ng hio | Medyan na latensya ng hio | Pinakamahusay na kalabang solusyon | Medyan na latensya ng kalabang solusyon | Ratio ng pagpapabilis |
| --- | --- | ---: | --- | ---: | ---: |
| dns/cache_hit | hio | 12 | tokio-table | 12.3 | 1 |
| dns/codec_decode_reply_a4 | hio | 184.3 | hickory | 725.3 | 3.9 |
| dns/codec_encode_query | hio | 39.1 | hickory | 490.8 | 12.6 |
| dns/local_udp_query | hio | 57,240.9 | tokio-udp | 73,495.8 | 1.3 |
| dns/singleflight_64 | hio | 100,463.1 | tokio-udp | 1,796,537.1 | 17.9 |

#### Linux x86_64 · 8 core

Event reactor: io_uring. Unit ng latensya: nanosegundo (ns); Ratio ng pagpapabilis = Medyan na latensya ng kalabang solusyon / Medyan na latensya ng hio.

| Scenario | Pinakamabilis na implementation ng hio | Medyan na latensya ng hio | Pinakamahusay na kalabang solusyon | Medyan na latensya ng kalabang solusyon | Ratio ng pagpapabilis |
| --- | --- | ---: | --- | ---: | ---: |
| dns/cache_hit | hio | 55.1 | tokio-table | 14.1 | 0.3 |
| dns/codec_decode_reply_a4 | hio | 137.9 | hickory | 837.2 | 6.1 |
| dns/codec_encode_query | hio | 31.9 | hickory | 452.7 | 14.2 |
| dns/local_udp_query | hio | 39,482.6 | tokio-udp | 48,031.4 | 1.2 |
| dns/singleflight_64 | hio | 87,411.2 | tokio-udp | 859,398 | 9.8 |

#### Linux x86_64 · 8 core

Event reactor: io_uring. Unit ng latensya: nanosegundo (ns); Ratio ng pagpapabilis = Medyan na latensya ng kalabang solusyon / Medyan na latensya ng hio.

| Scenario | Pinakamabilis na implementation ng hio | Medyan na latensya ng hio | Pinakamahusay na kalabang solusyon | Medyan na latensya ng kalabang solusyon | Ratio ng pagpapabilis |
| --- | --- | ---: | --- | ---: | ---: |
| dns/cache_hit | hio | 23.7 | tokio-table | 20.1 | 0.8 |
| dns/codec_decode_reply_a4 | hio | 245.5 | hickory | 1,028.3 | 4.2 |
| dns/codec_encode_query | hio | 53.9 | hickory | 669 | 12.4 |
| dns/local_udp_query | hio | 618,197.9 | tokio-udp | 715,151.2 | 1.2 |
| dns/singleflight_64 | hio | 810,477.9 | tokio-udp | 2,146,556.2 | 2.6 |

#### Linux x86_64 · 4 core

Event reactor: io_uring. Unit ng latensya: nanosegundo (ns); Ratio ng pagpapabilis = Medyan na latensya ng kalabang solusyon / Medyan na latensya ng hio.

| Scenario | Pinakamabilis na implementation ng hio | Medyan na latensya ng hio | Pinakamahusay na kalabang solusyon | Medyan na latensya ng kalabang solusyon | Ratio ng pagpapabilis |
| --- | --- | ---: | --- | ---: | ---: |
| dns/cache_hit | hio | 46.8 | tokio-table | 15.3 | 0.3 |
| dns/codec_decode_reply_a4 | hio | 124.2 | hickory | 1,166.7 | 9.4 |
| dns/codec_encode_query | hio | 55 | hickory | 762 | 13.9 |
| dns/local_udp_query | hio | 31,300.5 | tokio-udp | 36,116 | 1.2 |
| dns/singleflight_64 | hio | 114,547.7 | tokio-udp | 803,587.3 | 7 |

#### Linux x86_64 · 8 core

Event reactor: io_uring. Unit ng latensya: nanosegundo (ns); Ratio ng pagpapabilis = Medyan na latensya ng kalabang solusyon / Medyan na latensya ng hio.

| Scenario | Pinakamabilis na implementation ng hio | Medyan na latensya ng hio | Pinakamahusay na kalabang solusyon | Medyan na latensya ng kalabang solusyon | Ratio ng pagpapabilis |
| --- | --- | ---: | --- | ---: | ---: |
| dns/cache_hit | hio | 14.5 | tokio-table | 13.9 | 1 |
| dns/codec_decode_reply_a4 | hio | 137 | hickory | 808.3 | 5.9 |
| dns/codec_encode_query | hio | 28 | hickory | 480.3 | 17.1 |
| dns/local_udp_query | hio | 41,126.9 | tokio-udp | 56,215.6 | 1.4 |
| dns/singleflight_64 | hio | 84,247.7 | tokio-udp | 912,184.6 | 10.8 |

### Linux aarch64

#### Linux aarch64 · 6 core

Event reactor: io_uring. Unit ng latensya: nanosegundo (ns); Ratio ng pagpapabilis = Medyan na latensya ng kalabang solusyon / Medyan na latensya ng hio.

| Scenario | Pinakamabilis na implementation ng hio | Medyan na latensya ng hio | Pinakamahusay na kalabang solusyon | Medyan na latensya ng kalabang solusyon | Ratio ng pagpapabilis |
| --- | --- | ---: | --- | ---: | ---: |
| dns/cache_hit | hio | 16.8 | tokio-table | 21.3 | 1.3 |
| dns/codec_decode_reply_a4 | hio | 206.1 | hickory | 771.7 | 3.7 |
| dns/codec_encode_query | hio | 51.2 | hickory | 553.8 | 10.8 |
| dns/local_udp_query | hio | 154,511 | tokio-udp | 205,070.7 | 1.3 |
| dns/singleflight_64 | hio | 237,349.3 | tokio-udp | 3,472,037.5 | 14.6 |

#### Linux aarch64 · 1 core

Event reactor: epoll. Unit ng latensya: nanosegundo (ns); Ratio ng pagpapabilis = Medyan na latensya ng kalabang solusyon / Medyan na latensya ng hio.

| Scenario | Pinakamabilis na implementation ng hio | Medyan na latensya ng hio | Pinakamahusay na kalabang solusyon | Medyan na latensya ng kalabang solusyon | Ratio ng pagpapabilis |
| --- | --- | ---: | --- | ---: | ---: |
| dns/cache_hit | hio | 67.1 | tokio-table | 68.8 | 1 |
| dns/codec_decode_reply_a4 | hio | 768.2 | hickory | 3,145.7 | 4.1 |
| dns/codec_encode_query | hio | 175.8 | hickory | 2,163.9 | 12.3 |
| dns/local_udp_query | hio | 130,565.6 | tokio-udp | 222,527.5 | 1.7 |
| dns/singleflight_64 | hio | 8,463,609.4 | tokio-udp | 13,532,135.5 | 1.6 |

### macOS aarch64

#### macOS aarch64 · 12 core

Event reactor: kqueue. Unit ng latensya: nanosegundo (ns); Ratio ng pagpapabilis = Medyan na latensya ng kalabang solusyon / Medyan na latensya ng hio.

| Scenario | Pinakamabilis na implementation ng hio | Medyan na latensya ng hio | Pinakamahusay na kalabang solusyon | Medyan na latensya ng kalabang solusyon | Ratio ng pagpapabilis |
| --- | --- | ---: | --- | ---: | ---: |
| dns/cache_hit | hio | 14.9 | tokio-table | 5.7 | 0.4 |
| dns/codec_decode_reply_a4 | hio | 89.7 | hickory | 414.9 | 4.6 |
| dns/codec_encode_query | hio | 23.1 | hickory | 263.3 | 11.4 |
| dns/local_udp_query | hio | 34,104.4 | tokio-udp | 80,086.5 | 2.3 |
| dns/singleflight_64 | hio | 48,808.2 | tokio-udp | 5,427,783.5 | 111.2 |

#### macOS aarch64 · 12 core

Event reactor: kqueue. Unit ng latensya: nanosegundo (ns); Ratio ng pagpapabilis = Medyan na latensya ng kalabang solusyon / Medyan na latensya ng hio.

| Scenario | Pinakamabilis na implementation ng hio | Medyan na latensya ng hio | Pinakamahusay na kalabang solusyon | Medyan na latensya ng kalabang solusyon | Ratio ng pagpapabilis |
| --- | --- | ---: | --- | ---: | ---: |
| dns/cache_hit | hio | 5.9 | tokio-table | 6.1 | 1 |
| dns/codec_decode_reply_a4 | hio | 111.7 | hickory | 334.1 | 3 |
| dns/codec_encode_query | hio | 25.2 | hickory | 273.3 | 10.9 |
| dns/local_udp_query | hio | 41,573.9 | tokio-udp | 90,861.1 | 2.2 |
| dns/singleflight_64 | hio | 83,446.8 | tokio-udp | 4,758,485.6 | 57 |

### Windows x86_64

#### Windows x86_64 · 8 core

Event reactor: iocp. Unit ng latensya: nanosegundo (ns); Ratio ng pagpapabilis = Medyan na latensya ng kalabang solusyon / Medyan na latensya ng hio.

| Scenario | Pinakamabilis na implementation ng hio | Medyan na latensya ng hio | Pinakamahusay na kalabang solusyon | Medyan na latensya ng kalabang solusyon | Ratio ng pagpapabilis |
| --- | --- | ---: | --- | ---: | ---: |
| dns/cache_hit | hio | 13.7 | tokio-table | 14.5 | 1.1 |
| dns/codec_decode_reply_a4 | hio | 156.4 | hickory | 626.6 | 4 |
| dns/codec_encode_query | hio | 34.7 | hickory | 768.2 | 22.1 |
| dns/local_udp_query | hio | 132,582.4 | tokio-udp | 361,124.4 | 2.7 |
| dns/singleflight_64 | hio | 152,621 | tokio-udp | 19,338,766.7 | 126.7 |

### Windows aarch64

#### Windows aarch64 · 8 core

Event reactor: iocp. Unit ng latensya: nanosegundo (ns); Ratio ng pagpapabilis = Medyan na latensya ng kalabang solusyon / Medyan na latensya ng hio.

| Scenario | Pinakamabilis na implementation ng hio | Medyan na latensya ng hio | Pinakamahusay na kalabang solusyon | Medyan na latensya ng kalabang solusyon | Ratio ng pagpapabilis |
| --- | --- | ---: | --- | ---: | ---: |
| dns/cache_hit | hio | 93.6 | tokio-table | 94 | 1 |
| dns/codec_decode_reply_a4 | hio | 747 | hickory | 4,317.1 | 5.8 |
| dns/codec_encode_query | hio | 176.6 | hickory | 5,806.1 | 32.9 |
| dns/local_udp_query | hio | 147,674.3 | tokio-udp | 413,650 | 2.8 |
| dns/singleflight_64 | hio | 851,892.8 | tokio-udp | 29,247,750 | 34.3 |
